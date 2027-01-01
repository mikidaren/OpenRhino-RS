//! Read-only exact-body presentation on a bounded CPU raster with orthographic and finite ground-view projection.
//! B-Rep remains authoritative; display triangles and semantic rails are
//! transient and are neither returned as model geometry nor written to disk.
use super::{
    camera_scene::CameraProjection,
    environment::{SceneRenderOptions, SunLight},
    sky_scene::{self, SkyRadiance},
};
use super::{
    draw_dividers, draw_label, encode_png, light_dir, studio, studio_light_rgb, to_byte, Bg, Panel,
    PALETTE,
};
use crate::scene::CliResult;
use std::collections::{BTreeMap, BTreeSet};
use std::f64::consts::TAU;
#[path = "exact_occurrence_transform.rs"]
mod occurrence_transform;
use occurrence_transform::OccurrenceTransform;
#[path = "exact_occurrences.rs"]
mod occurrences;
pub(crate) use occurrences::{render_document_assembly, render_document_assembly_with_batch_limit};
#[path = "exact_annulus.rs"]
mod annulus;
#[path = "exact_arc_profile.rs"]
mod arc_profile;
#[path = "exact_shadow.rs"]
mod shadow;
#[path = "exact_stream.rs"]
mod stream;
use shadow::ShadowIndex;
use tomo_geom::Vec3;
use tomo_nurbs::brep::v2::{
    command::EntityIdV2, tessellate::tessellate, BrepBodyV2, Curve3D, EdgeId, Face, Orientation,
    PCurve2D, RigidPlacement, ShellKind, Surface3D,
};

const MAX_SIDE: u32 = 4096;
// Render-specific occurrence budget; other exact CLI tools retain their own limits.
// Allow larger exact document assemblies without relaxing the independent raster work budgets.
pub(crate) const MAX_RENDER_ASSEMBLY_BODIES: usize = 16_384;
// Admission limits remain working-set bounds per partition. The global
// raster work cap independently bounds total native assembly CPU work.
const MAX_ASSEMBLY_PIXEL_VISITS: u64 = 768_000_000;
const DEFAULT_ASSEMBLY_BATCH_BODIES: usize = 1024;
const MAX_PIXELS: usize = 4_194_304;
const MAX_BODIES: usize = 64;
const MAX_TRIANGLES: usize = 100_000;
const MAX_POSITIONS: usize = 200_000;
const MAX_RAIL_SEGMENTS: usize = 200_000;
const MAX_PLANAR_RING_WORK: usize = 2_000_000;
const MAX_PIXEL_VISITS: u64 = 48_000_000;
const MAX_PNG_BYTES: usize = 13 * 1024 * 1024;

type Rgb = [u8; 3];

#[derive(Clone, Copy, Debug)]
struct Diffuse {
    rgb: Rgb,
    opacity: f64,
}

#[derive(Clone, Copy)]
struct Fragment {
    pixel: usize,
    z: f64,
    body: usize,
    rgb: Rgb,
    opacity: f64,
}

// Sort actual projected fragments back to front, then blend only those in
// front of the final global opaque depth. Shared triangle seams of one
// surface contribute once; genuine separate depth layers remain distinct.
fn composite_translucent(fragments: &mut Vec<Fragment>, frame: &mut [Rgb], depth: &mut [f64]) {
    fragments.sort_by(|a, b| {
        a.pixel
            .cmp(&b.pixel)
            .then(a.z.total_cmp(&b.z))
            .then(b.body.cmp(&a.body))
    });
    let mut prior: Option<Fragment> = None;
    for &f in fragments.iter() {
        if f.z <= depth[f.pixel] {
            continue;
        }
        if prior.is_some_and(|p| {
            p.pixel == f.pixel
                && p.body == f.body
                && (p.z - f.z).abs() <= f64::EPSILON * 16. * p.z.abs().max(f.z.abs()).max(1.)
        }) {
            continue;
        }
        prior = Some(f);
        frame[f.pixel] = std::array::from_fn(|i| {
            (f.opacity * f64::from(f.rgb[i]) + (1. - f.opacity) * f64::from(frame[f.pixel][i]))
                .round()
                .clamp(0., 255.) as u8
        });
    }
    // CAD edge overlays retain the original closest-surface depth convention.
    for f in fragments.drain(..) {
        depth[f.pixel] = depth[f.pixel].max(f.z);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExactView {
    Front,
    Top,
    Right,
    Iso,
    LowIso,
    Ground,
    Camera,
    Quad,
}
impl ExactView {
    pub fn parse(s: &str) -> CliResult<Self> {
        match s {
            "front" => Ok(Self::Front),
            "top" => Ok(Self::Top),
            "right" => Ok(Self::Right),
            "iso" => Ok(Self::Iso),
            "low-iso" => Ok(Self::LowIso),
            "ground" => Ok(Self::Ground),
            "camera" => Ok(Self::Camera),
            "4view" => Ok(Self::Quad),
            _ => Err(
                "exact render view must be front, top, right, iso, low-iso, ground, camera or 4view".into(),
            ),
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::Front => "front",
            Self::Top => "top",
            Self::Right => "right",
            Self::Iso => "iso",
            Self::LowIso => "low-iso",
            Self::Ground => "ground",
            Self::Camera => "camera",
            Self::Quad => "4view",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExactStyle {
    Edges,
    Shaded,
}
impl ExactStyle {
    pub fn parse(s: &str) -> CliResult<Self> {
        match s {
            "edges" => Ok(Self::Edges),
            "shaded" => Ok(Self::Shaded),
            _ => Err("exact render style must be edges or shaded".into()),
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct ExactRasterOptions {
    pub width: u32,
    pub height: u32,
    pub view: ExactView,
    pub chord_tolerance: f64,
    pub background: Bg,
    pub style: ExactStyle,
    pub environment: Option<SceneRenderOptions>,
}
#[derive(Debug)]
pub struct ExactRaster {
    pub png: Vec<u8>,
    pub triangle_count: usize,
    /// Count of sampled authoritative edges used as crease/open rails, not
    /// generated triangle edges or a contractual hidden-line drawing.
    pub edge_segment_count: usize,
    /// Raster work bound checked before publication (legacy before allocation).
    pub projection_visit_budget: u64,
    pub camera: Option<serde_json::Value>,
    pub directional_shadow: Option<serde_json::Value>,
    /// Actual orthographic raster mapping; display coordinates, not a survey.
    pub orthographic_projection: Option<serde_json::Value>,
    /// Bounded native assembly working-set and global depth composition
    /// evidence. Ordinary body/curve views do not carry partition metadata.
    pub assembly_partition: Option<serde_json::Value>,
}

fn bad(reason: &str) -> String {
    format!("exact render: {reason}")
}
fn pixels(o: ExactRasterOptions) -> CliResult<usize> {
    if (o.view == ExactView::Camera) != o.environment.and_then(|e| e.camera).is_some() {
        return Err(bad("camera view requires explicit scene camera"));
    }
    if !(8..=MAX_SIDE).contains(&o.width) || !(8..=MAX_SIDE).contains(&o.height) {
        return Err(bad("dimensions must be 8..=4096"));
    }
    let n = o.width as usize * o.height as usize;
    if n > MAX_PIXELS {
        return Err(bad("pixel budget exceeded"));
    }
    if !(1e-6..=0.1).contains(&o.chord_tolerance) {
        return Err(bad("chord tolerance must be in 0.000001..=0.1 metres"));
    }
    Ok(n)
}

#[derive(Clone, Copy, Debug, Default)]
struct Admission {
    triangles: usize,
    points: usize,
    wire_segments: usize,
    ring_work: usize,
    annulus: bool,
    arc_profile: bool,
    rounded_loft: bool,
    convex_quad: bool,
}
impl Admission {
    fn sum(self, b: Self) -> CliResult<Self> {
        let checked = |a: usize, b: usize, dimension: &str| {
            a.checked_add(b).ok_or_else(|| {
                bad(&format!(
                    "display geometry budget exceeded: {dimension} count overflow"
                ))
            })
        };
        Ok(Self {
            triangles: checked(self.triangles, b.triangles, "triangles")?,
            points: checked(self.points, b.points, "points")?,
            wire_segments: checked(self.wire_segments, b.wire_segments, "wire_segments")?,
            ring_work: checked(self.ring_work, b.ring_work, "ring_work")?,
            // A caller may be accumulating the display budget of a single
            // authored curved body. Retain its semantic tessellation flags;
            // only aggregate counts, exactly as the original add() did.
            ..self
        })
    }
    fn check(self) -> CliResult<()> {
        for (dimension, actual, limit) in [
            ("triangles", self.triangles, MAX_TRIANGLES),
            ("points", self.points, MAX_POSITIONS),
            ("wire_segments", self.wire_segments, MAX_RAIL_SEGMENTS),
            ("ring_work", self.ring_work, MAX_PLANAR_RING_WORK),
        ] {
            if actual > limit {
                return Err(bad(&format!(
                    "display geometry budget exceeded: {dimension}={actual} limit={limit}"
                )));
            }
        }
        Ok(())
    }
    fn add(&mut self, b: Self) -> CliResult<()> {
        let summed = self.sum(b)?;
        summed.check()?;
        *self = summed;
        Ok(())
    }
}

fn reserve<T>(n: usize) -> CliResult<Vec<T>> {
    let mut v = Vec::new();
    v.try_reserve_exact(n)
        .map_err(|_| bad("allocation budget"))?;
    Ok(v)
}

fn admitted(b: &BrepBodyV2, tol: f64) -> CliResult<Admission> {
    let [shell] = b.shells.as_slice() else {
        return Err(bad("expected one supported shell per exact body"));
    };
    if shell.kind == ShellKind::Void {
        return Err(bad("unsupported void shell"));
    }
    if b.faces.is_empty() {
        return Err(bad("source shell has no faces"));
    }
    let source_limit = |name: &str, actual: usize, limit: usize| -> CliResult<()> {
        if actual > limit {
            Err(bad(&format!(
                "source topology budget exceeded: {name}={actual} limit={limit}"
            )))
        } else {
            Ok(())
        }
    };
    for (name, count, limit) in [
        ("body_id_bytes", b.id.0.len(), 256),
        ("faces", b.faces.len(), 256),
        ("edges", b.edges.len(), 4096),
        ("coedges", b.coedges.len(), 4096),
        ("loops", b.loops.len(), 1024),
        ("vertices", b.vertices.len(), 4096),
    ] {
        source_limit(name, count, limit)?;
    }
    for face in &b.faces {
        source_limit("face_id_bytes", face.id.0.len(), 256)?;
        source_limit("face_inner_loop_references", face.inner_loops.len(), 32)?;
    }
    for edge in &b.edges {
        source_limit("edge_id_bytes", edge.id.0.len(), 256)?;
    }
    // Also bound submitted incidence lengths before the strict validator
    // builds its own indexes. Include a conservative pairwise shell-work
    // allowance, not merely the projected triangle count.
    let refs = b
        .loops
        .iter()
        .try_fold(0usize, |n, l| n.checked_add(l.coedges.len()))
        .ok_or_else(|| {
            bad("source loop reference budget exceeded: loop_references count overflow")
        })?;
    source_limit("loop_references", refs, 4096)?;
    if refs != b.coedges.len() {
        return Err(bad("source loop reference ownership mismatch"));
    }
    let shell_work = b.edges.len() * b.edges.len() + b.edges.len() * b.faces.len();
    source_limit("shell_pairwise_work", shell_work, MAX_PLANAR_RING_WORK)?;
    if let Some([triangles, points, wire_segments]) =
        tomo_nurbs::brep::v2::tessellate::rounded_loft_display_bounds(b, tol)
            .map_err(|e| format!("exact render rounded loft: {e}"))?
    {
        let result = Admission {
            triangles,
            points,
            wire_segments,
            ring_work: shell_work + triangles,
            rounded_loft: b.faces.len() == 10,
            ..Admission::default()
        };
        let mut budget = Admission::default();
        budget.add(result)?;
        return Ok(result);
    }
    if let Some([triangles, points, wire_segments]) =
        tomo_nurbs::brep::v2::tessellate::convex_quad_display_bounds(b, tol)
            .map_err(|e| format!("exact render quad boundary: {e}"))?
    {
        return Ok(Admission {
            triangles,
            points,
            wire_segments,
            ring_work: shell_work + triangles,
            convex_quad: true,
            ..Admission::default()
        });
    }
    let planar = b
        .faces
        .iter()
        .all(|f| matches!(f.surface, Surface3D::Plane { .. }));
    if planar
        && b.edges
            .iter()
            .all(|e| matches!(e.curve, Curve3D::Line { .. }))
        && b.coedges
            .iter()
            .all(|e| matches!(e.pcurve, PCurve2D::Line { .. }))
    {
        let loops: BTreeMap<_, _> = b.loops.iter().map(|l| (&l.id, l.coedges.len())).collect();
        let mut result = Admission {
            wire_segments: b.edges.len(),
            ring_work: shell_work,
            ..Admission::default()
        };
        for face in &b.faces {
            let mut n = 0;
            for id in face.outer_loop.iter().chain(&face.inner_loops) {
                n += loops
                    .get(id)
                    .copied()
                    .ok_or_else(|| bad("unowned display ring"))?;
            }
            let clips = n + 2 * face.inner_loops.len();
            if !(3..=512).contains(&clips) {
                return Err(bad("planar clipping budget exceeded"));
            }
            result.triangles += clips;
            result.points += n;
            result.ring_work += clips * clips;
        }
        return Ok(result);
    }
    // The canonical axial carrier is the only curved family admitted here.
    // Its fixed subdivision count can be reserved before kernel allocation.
    // The kernel still verifies the actual analytic topology, trims and
    // orientation. No probing of unsupported families with uncharged work.
    if shell.kind == ShellKind::Outer
        && b.faces.len() == 6
        && b.edges.len() == 12
        && b.faces
            .iter()
            .filter(|f| matches!(f.surface, Surface3D::ExtrudedSurface { .. }))
            .count()
            == 4
    {
        match annulus::admit_display_annulus(b, tol, shell_work) {
            // A valid noncanonical native annulus can still be displayed by
            // the certified kernel. Do not bypass explicit work-budget errors.
            Err(e) if e == bad("only the canonical full coaxial annulus is admitted") => {
                return native_display_admission(b, tol, shell_work);
            }
            result => return result,
        }
    }
    if shell.kind == ShellKind::Outer
        && b.faces.iter().any(|f| {
            matches!(
                f.surface,
                Surface3D::ExtrudedSurface {
                    profile: Curve3D::Arc { .. },
                    ..
                }
            )
        })
    {
        return arc_profile::admit_display(b, tol, shell_work);
    }
    if shell.kind != ShellKind::Outer || b.faces.len() != 3 || b.edges.len() != 3 {
        return native_display_admission(b, tol, shell_work);
    }
    let cylinder = b
        .faces
        .iter()
        .filter_map(|f| {
            if let Surface3D::Cylinder { radius, .. } = f.surface {
                Some((radius, &f.domain))
            } else {
                None
            }
        })
        .collect::<Vec<_>>();
    let [(r, domain)] = cylinder.as_slice() else {
        return Err(bad("unsupported curved body"));
    };
    if !(0.0 < *r && r.is_finite())
        || domain.u.min != 0.
        || domain.u.max != TAU
        || b.faces.iter().any(|f| !f.inner_loops.is_empty())
        || b.faces
            .iter()
            .filter(|f| matches!(f.surface, Surface3D::Plane { .. }))
            .count()
            != 2
        || b.edges
            .iter()
            .filter(|e| {
                matches!(e.curve, Curve3D::Circle { radius, .. } if radius == *r)
                    && e.domain.min == 0.
                    && e.domain.max == TAU
            })
            .count()
            != 2
        || b.edges
            .iter()
            .filter(|e| matches!(e.curve, Curve3D::Line { .. }))
            .count()
            != 1
    {
        return Err(bad(
            "partial or noncanonical cylinder display is unsupported",
        ));
    }
    let n = (TAU / ((4. * tol / r).sqrt().min(std::f64::consts::FRAC_PI_2)))
        .ceil()
        .max(4.);
    if !n.is_finite() || n > (MAX_POSITIONS / 12).saturating_sub(2) as f64 {
        return Err(bad("cylinder chord budget exceeded"));
    }
    let n = n as usize + 2; // reserve both algebraically equivalent kernel rounding variants
    Ok(Admission {
        triangles: 4 * n,
        points: 12 * n,
        wire_segments: 2 * n + 1,
        ring_work: shell_work,
        annulus: false,
        arc_profile: false,
        rounded_loft: false,
        convex_quad: false,
    })
}

fn native_display_admission(b: &BrepBodyV2, tol: f64, shell_work: usize) -> CliResult<Admission> {
    // For other certified finite native carriers, count the actual
    // bounded kernel display; no geometric proxy or hull is admitted.
    let display = tessellate(b, tol).map_err(|e| format!("exact render body {}: {e}", b.id.0))?;
    let counts = Admission {
        triangles: display.triangle_face_ids.len(),
        points: display.mesh.positions.len(),
        wire_segments: display.edge_segment_ids.len(),
        ring_work: shell_work + display.triangle_face_ids.len(),
        ..Admission::default()
    };
    counts.check()?;
    Ok(counts)
}

#[derive(Clone, Copy)]
struct Vertex {
    color: Option<Diffuse>,
    p: Vec3,
    n: Vec3,
    body: usize,
}
struct Display {
    world_origin: Vec3,
    points: Vec<Vertex>,
    triangles: Vec<[usize; 3]>,
    rails: Vec<[Vec3; 2]>,
    curve_only: bool,
}

fn add(a: f64, b: f64, tol: f64) -> CliResult<f64> {
    let z = a + b;
    let tail = if a.abs() >= b.abs() {
        (z - a) - b
    } else {
        (z - b) - a
    };
    if z.is_finite() && tail.is_finite() && tail.abs() <= tol / 64. {
        Ok(if z == 0. { 0. } else { z })
    } else {
        Err(bad("placement cannot retain presentation precision"))
    }
}
fn add3(a: Vec3, b: Vec3, tol: f64) -> CliResult<Vec3> {
    Ok(Vec3::new(
        add(a.x, b.x, tol)?,
        add(a.y, b.y, tol)?,
        add(a.z, b.z, tol)?,
    ))
}

fn face_normal(f: &Face) -> Option<Vec3> {
    let Surface3D::Plane { frame } = f.surface else {
        return None;
    };
    Some(if f.orientation == Orientation::Forward {
        frame.normal
    } else {
        -frame.normal
    })
}
#[cfg(test)]
fn semantic_rails(b: &BrepBodyV2) -> CliResult<BTreeSet<&EdgeId>> {
    semantic_rails_for(b, false, false, false)
}
fn semantic_rails_for(
    b: &BrepBodyV2,
    annulus: bool,
    arc_profile: bool,
    rounded_loft: bool,
) -> CliResult<BTreeSet<&EdgeId>> {
    let loops: BTreeMap<_, _> = b.loops.iter().map(|l| (&l.id, l)).collect();
    let coedges: BTreeMap<_, _> = b.coedges.iter().map(|c| (&c.id, c)).collect();
    let mut by_edge: BTreeMap<&EdgeId, Vec<(&Face, &PCurve2D)>> = BTreeMap::new();
    for face in &b.faces {
        for id in face.outer_loop.iter().chain(&face.inner_loops) {
            let l = loops.get(id).ok_or_else(|| bad("missing display loop"))?;
            for id in &l.coedges {
                let c = coedges
                    .get(id)
                    .ok_or_else(|| bad("missing display coedge"))?;
                by_edge.entry(&c.edge).or_default().push((face, &c.pcurve));
            }
        }
    }
    let mut eligible = BTreeSet::new();
    for (edge, sides) in by_edge {
        let crease = match sides.as_slice() {
            [_] => true,
            [(a, _), (z, _)] if a.id == z.id => false, // periodic self-seam
            [(a, _), (z, _)]
                if annulus
                    && matches!(a.surface, Surface3D::ExtrudedSurface { .. })
                    && matches!(z.surface, Surface3D::ExtrudedSurface { .. }) =>
            {
                false
            }
            [(a, _), (z, _)]
                if rounded_loft
                    && matches!(a.surface, Surface3D::NurbsSurface { .. })
                    && matches!(z.surface, Surface3D::NurbsSurface { .. }) =>
            {
                false
            }
            [(a, ap), (z, zp)] if arc_profile => match (
                arc_profile::rail_normal(a, ap),
                arc_profile::rail_normal(z, zp),
            ) {
                (Some(a), Some(z)) => a.dot(z) < 1. - 1e-12,
                _ => true,
            },
            [(a, _), (z, _)] => match (face_normal(a), face_normal(z)) {
                (Some(a), Some(z)) => a.dot(z) < 1. - 1e-12, // genuine face-normal break, not triangulation
                _ => true, // capped-cylinder rim (the only admitted mixed support)
            },
            _ => return Err(bad("invalid edge-use count")),
        };
        if crease {
            eligible.insert(edge);
        }
    }
    Ok(eligible)
}

fn display(input: &[&BrepBodyV2], tol: f64) -> CliResult<Display> {
    display_bounded(input, tol, MAX_BODIES)
}

fn sorted_body_rows<'a>(input: &[&'a BrepBodyV2], cap: usize) -> CliResult<Vec<DisplayBody<'a>>> {
    if !(1..=cap).contains(&input.len()) {
        return Err(bad(&format!("expected 1..={cap} exact display bodies")));
    }
    let mut bodies = input.to_vec();
    bodies.sort_by(|a, b| a.id.0.cmp(&b.id.0));
    if bodies.windows(2).any(|b| b[0].id == b[1].id) {
        return Err(bad("duplicate body identity"));
    }
    Ok(bodies
        .into_iter()
        .map(|body| DisplayBody {
            body,
            translation: Vec3::zero(),
            transform: None,
            color: None,
        })
        .collect())
}

fn display_bounded(input: &[&BrepBodyV2], tol: f64, cap: usize) -> CliResult<Display> {
    display_rows(&sorted_body_rows(input, cap)?, tol, cap)
}
#[derive(Clone)]
struct DisplayBody<'a> {
    body: &'a BrepBodyV2,
    translation: Vec3,
    transform: Option<OccurrenceTransform>,
    color: Option<Diffuse>,
}
impl DisplayBody<'_> {
    fn local_tolerance(&self, tol: f64) -> CliResult<f64> {
        self.transform.as_ref().map_or(Ok(tol), |t| t.local_tolerance(tol))
    }
    fn placed_origin(&self, tol: f64) -> CliResult<Vec3> {
        let p = self.body.placement.frame().origin;
        if let Some(t) = &self.transform {
            t.point(p, tol)
        } else {
            add3(p, self.translation, tol)
        }
    }
}
fn display_rows(rows: &[DisplayBody<'_>], tol: f64, cap: usize) -> CliResult<Display> {
    if !(1..=cap).contains(&rows.len()) {
        return Err(bad(&format!(
            "expected 1..={cap} visible native display bodies"
        )));
    }
    let plans = rows
        .iter()
        .map(|r| admitted(r.body, r.local_tolerance(tol)?))
        .collect::<CliResult<Vec<_>>>()?;
    let origin = rows[0].placed_origin(tol)?;
    display_planned_rows(rows, &plans, tol, origin, 0)
}

/// Render one bounded partition without changing the global scene origin or
/// body sort index. Every emitted triangle/rail uses its real kernel owner.
fn display_planned_rows(
    rows: &[DisplayBody<'_>],
    plans: &[Admission],
    tol: f64,
    origin: Vec3,
    body_offset: usize,
) -> CliResult<Display> {
    if rows.len() != plans.len() {
        return Err(bad("display plan/body count mismatch"));
    }
    let mut budget = Admission::default();
    for plan in plans {
        budget.add(*plan)?;
    }
    let mut out = Display {
        world_origin: origin,
        points: reserve(budget.points)?,
        triangles: reserve(budget.triangles)?,
        rails: reserve(budget.wire_segments)?,
        curve_only: false,
    };
    for (i, (row, plan)) in rows.iter().zip(plans).enumerate() {
        let body = row.body;
        let local_tol = row.local_tolerance(tol)?;
        let derived = if plan.convex_quad {
            tomo_nurbs::brep::v2::tessellate::tessellate_convex_quad_boundary(body, local_tol)
        } else {
            tessellate(body, local_tol)
        }
        .map_err(|e| format!("exact render body {}: {e}", body.id.0))?;
        let mesh = derived.mesh;
        if derived.placement != body.placement
            || mesh.positions.len() != mesh.normals.len()
            || mesh.positions.len() > plan.points
            || mesh.indices.len() != 3 * derived.triangle_face_ids.len()
            || derived.triangle_face_ids.len() > plan.triangles
            || mesh.edges.len() != 2 * derived.edge_segment_ids.len()
            || derived.edge_segment_ids.len() > plan.wire_segments
            || mesh.indices.is_empty()
        {
            return Err(bad("kernel display data violated its admitted layout"));
        }
        let frame = body.placement;
        let placed_origin = row.placed_origin(tol)?;
        let delta = add3(placed_origin, -origin, tol)?;
        let p = |v: [f32; 3]| {
            let v = frame
                .world_vector(Vec3::from_f32(v))
                .map_err(|e| bad(&e.to_string()))?;
            let v = if let Some(t) = &row.transform {
                t.vector(v, tol)?
            } else {
                v
            };
            add3(delta, v, tol)
        };
        let base = out.points.len();
        for (point, normal) in mesh.positions.iter().zip(&mesh.normals) {
            let n = frame
                .world_vector(Vec3::from_f32(*normal))
                .map_err(|e| bad(&e.to_string()))?;
            if n.dot(n) < 0.5 || n.dot(n) > 2. {
                return Err(bad("kernel display contains an invalid normal"));
            }
            let n = if let Some(t) = &row.transform {
                t.normal(n)?
            } else {
                n.normalize()
            };
            out.points.push(Vertex {
                color: row.color,
                p: p(*point)?,
                n,
                body: body_offset + i,
            });
        }
        let known_faces = body.faces.iter().map(|f| &f.id).collect::<BTreeSet<_>>();
        for (idx, face) in mesh.indices.chunks_exact(3).zip(&derived.triangle_face_ids) {
            if !known_faces.contains(face)
                || idx.iter().any(|&i| i as usize >= mesh.positions.len())
            {
                return Err(bad("unowned display triangle"));
            }
            let mut q = [idx[0], idx[1], idx[2]].map(|i| i as usize + base);
            if row.transform.as_ref().is_some_and(|t| t.reflected()) {
                q.swap(1, 2);
            }
            let [a, b, c] = q.map(|i| out.points[i].p);
            let orient = (b - a)
                .cross(c - a)
                .dot(q.iter().fold(Vec3::zero(), |s, &i| s + out.points[i].n));
            if !(orient.is_finite() && orient > 0.) {
                return Err(bad("placement collapsed or inverted a display triangle"));
            }
            out.triangles.push(q);
        }
        let creases = semantic_rails_for(body, plan.annulus, plan.arc_profile, plan.rounded_loft)?;
        let known_edges = body.edges.iter().map(|e| &e.id).collect::<BTreeSet<_>>();
        for (pair, id) in mesh.edges.chunks_exact(2).zip(&derived.edge_segment_ids) {
            if !known_edges.contains(id) {
                return Err(bad("unowned display rail"));
            }
            if creases.contains(id) {
                let (a, z) = (p(pair[0])?, p(pair[1])?);
                if a == z {
                    return Err(bad("placement collapsed a display rail"));
                }
                out.rails.push([a, z]);
            }
        }
    }
    Ok(out)
}

type Screen = [f64; 3];
struct View {
    panel: Panel,
    right: Vec3,
    up: Vec3,
    mid: [f64; 2],
    px_per_m: f64,
    eye: Option<Vec3>,
    explicit: Option<CameraProjection>,
}

fn panel(view: ExactView, ox: u32, oy: u32, w: u32, h: u32) -> Panel {
    let (eye_dir, up_hint, label) = match view {
        ExactView::Front => (-Vec3::unit_y(), Vec3::unit_z(), "FRONT"),
        ExactView::Top => (Vec3::unit_z(), Vec3::unit_y(), "TOP"),
        ExactView::Right => (Vec3::unit_x(), Vec3::unit_z(), "RIGHT"),
        ExactView::LowIso => (
            Vec3::new(1., -1., -0.5).normalize(),
            Vec3::unit_z(),
            "LOW ISO",
        ),
        ExactView::Ground => (Vec3::new(1., -1., 0.).normalize(), Vec3::unit_z(), "GROUND"),
        ExactView::Camera => (Vec3::new(0., -1., 0.), Vec3::unit_z(), "CAMERA"),
        ExactView::Iso | ExactView::Quad => {
            (Vec3::new(1., -1., 1.).normalize(), Vec3::unit_z(), "ISO")
        }
    };
    Panel {
        ox,
        oy,
        w,
        h,
        eye_dir,
        up_hint,
        perspective: false,
        label,
    }
}

fn render_panels(o: ExactRasterOptions) -> Vec<Panel> {
    let (w, h) = (o.width, o.height);
    if o.view == ExactView::Quad {
        let (a, b) = (w / 2, h / 2);
        vec![
            panel(ExactView::Iso, 0, 0, a, b),
            panel(ExactView::Front, a, 0, w - a, b),
            panel(ExactView::Right, 0, b, a, h - b),
            panel(ExactView::Top, a, b, w - a, h - b),
        ]
    } else {
        vec![panel(o.view, 0, 0, w, h)]
    }
}

struct DisplayBounds {
    lo: [f64; 3],
    hi: [f64; 3],
}
impl DisplayBounds {
    fn new() -> Self {
        Self {
            lo: [f64::INFINITY; 3],
            hi: [f64::NEG_INFINITY; 3],
        }
    }
    fn observe(&mut self, v: Vec3) {
        for (i, p) in [v.x, v.y, v.z].into_iter().enumerate() {
            self.lo[i] = self.lo[i].min(p);
            self.hi[i] = self.hi[i].max(p);
        }
    }
}

struct ViewFit {
    panel: Panel,
    right: Vec3,
    up: Vec3,
    eye: Option<Vec3>,
    lo: [f64; 2],
    hi: [f64; 2],
}
impl ViewFit {
    fn new(mut panel: Panel, ground: Option<&DisplayBounds>) -> Self {
        // Identical finite whole-model ground camera convention. Geometry is
        // neither moved nor hidden, and the actual physical model fixes the eye.
        let eye = ground.map(|bounds| {
            let lo = bounds.lo;
            let hi = bounds.hi;
            let span = Vec3::new(hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]);
            let center = Vec3::new(
                lo[0] + span.x * 0.5,
                lo[1] + span.y * 0.5,
                lo[2] + span.z * 0.5,
            );
            let distance = 2.0 * span.x.hypot(span.y).hypot(span.z).max(0.1);
            let pos = center + panel.eye_dir * distance;
            let pos = Vec3::new(pos.x, pos.y, lo[2] + (span.z * 0.25).clamp(0.05, 1.7));
            panel.eye_dir = (pos - center).normalize();
            panel.perspective = true;
            pos
        });
        let right = panel.up_hint.cross(panel.eye_dir).normalize();
        let up = panel.eye_dir.cross(right).normalize();
        Self {
            panel,
            right,
            up,
            eye,
            lo: [f64::INFINITY; 2],
            hi: [f64::NEG_INFINITY; 2],
        }
    }
    fn observe(&mut self, p: Vec3) -> CliResult<()> {
        let xy = if let Some(eye) = self.eye {
            let rel = p - eye;
            let depth = -rel.dot(self.panel.eye_dir);
            if !(depth.is_finite() && depth > 0.0) {
                return Err(bad("ground camera requires positive forward depth"));
            }
            [rel.dot(self.right) / depth, rel.dot(self.up) / depth]
        } else {
            [p.dot(self.right), p.dot(self.up)]
        };
        if xy.iter().any(|x| !x.is_finite()) {
            return Err(bad("nonfinite projected bounds"));
        }
        for axis in 0..2 {
            self.lo[axis] = self.lo[axis].min(xy[axis]);
            self.hi[axis] = self.hi[axis].max(xy[axis]);
        }
        Ok(())
    }
    fn finish(self, curve_only: bool) -> CliResult<View> {
        let dx = self.hi[0] - self.lo[0];
        let dy = self.hi[1] - self.lo[1];
        let scale = if curve_only && dx == 0. && dy == 0. {
            1.
        } else {
            (0.90 * f64::from(self.panel.w) / dx).min(0.86 * f64::from(self.panel.h) / dy)
        };
        if !dx.is_finite() || !dy.is_finite() || !(scale.is_finite() && scale > 0.) {
            return Err(bad("no finite view fit"));
        }
        Ok(View {
            panel: self.panel,
            right: self.right,
            up: self.up,
            mid: [self.lo[0] + 0.5 * dx, self.lo[1] + 0.5 * dy],
            px_per_m: scale,
            eye: self.eye,
            explicit: None,
        })
    }
}

fn explicit_camera_view(o: ExactRasterOptions, world_origin: Vec3) -> Option<View> {
    let scene = o.environment?.camera?;
    let mut panel = panel(ExactView::Camera, 0, 0, o.width, o.height);
    let camera = CameraProjection::new(scene, world_origin, panel.w, panel.h);
    panel.eye_dir = -camera.forward;
    panel.up_hint = camera.up;
    panel.perspective = true;
    Some(View {
        panel,
        right: camera.right,
        up: camera.up,
        mid: [0., 0.],
        px_per_m: camera.focal_pixels,
        eye: Some(camera.eye),
        explicit: Some(camera),
    })
}

fn views(o: ExactRasterOptions, display: &Display) -> CliResult<Vec<View>> {
    if let Some(view) = explicit_camera_view(o, display.world_origin) {
        return Ok(vec![view]);
    }

    let bounds = if o.view == ExactView::Ground {
        let mut bounds = DisplayBounds::new();
        for vertex in &display.points {
            bounds.observe(vertex.p);
        }
        Some(bounds)
    } else {
        None
    };
    render_panels(o)
        .into_iter()
        .map(|panel| {
            let mut fit = ViewFit::new(panel, bounds.as_ref());
            for vertex in &display.points {
                fit.observe(vertex.p)?;
            }
            fit.finish(display.curve_only)
        })
        .collect()
}

impl View {
    fn screen(&self, p: Vec3) -> Screen {
        if let Some(eye) = self.eye {
            let rel = p - eye;
            let depth = -rel.dot(self.panel.eye_dir);
            // Reciprocal camera depth is affine across a projected triangle;
            // greater means nearer, as in the original orthographic path.
            let z = 1.0 / depth;
            return [
                (rel.dot(self.right) * z - self.mid[0]) * self.px_per_m
                    + f64::from(self.panel.w) * 0.5,
                f64::from(self.panel.h) * 0.5
                    - (rel.dot(self.up) * z - self.mid[1]) * self.px_per_m,
                z,
            ];
        }
        [
            (p.dot(self.right) - self.mid[0]) * self.px_per_m + f64::from(self.panel.w) * 0.5,
            f64::from(self.panel.h) * 0.5 - (p.dot(self.up) - self.mid[1]) * self.px_per_m,
            p.dot(self.panel.eye_dir),
        ]
    }
    fn at(&self, width: u32, x: u32, y: u32) -> usize {
        ((self.panel.oy + y) * width + self.panel.ox + x) as usize
    }
    fn bbox(&self, t: &[Screen; 3]) -> [u32; 4] {
        let ends = |dim: usize, limit: u32| {
            let lo = t.iter().map(|p| p[dim]).fold(f64::INFINITY, f64::min);
            let hi = t.iter().map(|p| p[dim]).fold(f64::NEG_INFINITY, f64::max);
            [
                lo.floor().clamp(0., f64::from(limit)) as u32,
                (hi.ceil() + 1.).clamp(0., f64::from(limit)) as u32,
            ]
        };
        let [x, z] = ends(0, self.panel.w);
        let [y, w] = ends(1, self.panel.h);
        [x, y, z, w]
    }
}

/// For an explicit camera, clip transient display primitives only. Keep the
/// full world display on its original shadow-caster and native authority path.
fn camera_display(d: &Display, view: &View) -> CliResult<Option<Display>> {
    let Some(camera) = view.explicit else {
        return Ok(None);
    };
    let mut result = Display {
        world_origin: d.world_origin,
        points: reserve(d.triangles.len() * 3)?,
        triangles: reserve(d.triangles.len())?,
        rails: reserve(d.rails.len())?,
        curve_only: d.curve_only,
    };
    let mut allocation_failed = false;
    for &ids in &d.triangles {
        camera.triangles(
            ids.map(|id| d.points[id]),
            |v| v.p,
            |a, b, t| Vertex {
                p: a.p.lerp(b.p, t),
                n: a.n.lerp(b.n, t).normalize(),
                ..a
            },
            |tri| {
                if allocation_failed {
                    return;
                }
                if result.points.try_reserve(3).is_err() || result.triangles.try_reserve(1).is_err()
                {
                    allocation_failed = true;
                    return;
                }
                let index = result.points.len();
                result.points.extend_from_slice(&tri);
                result.triangles.push([index, index + 1, index + 2]);
            },
        );
        if allocation_failed {
            return Err(bad("camera clipped display allocation"));
        }
    }
    result
        .rails
        .extend(d.rails.iter().filter_map(|rail| camera.rail(*rail)));
    Ok(Some(result))
}

fn determinant(a: Screen, b: Screen, x: f64, y: f64) -> f64 {
    (b[0] - a[0]) * (y - a[1]) - (b[1] - a[1]) * (x - a[0])
}
fn steps(a: Screen, b: Screen) -> u32 {
    let span = (b[0] - a[0]).abs().max((b[1] - a[1]).abs());
    if span < 0.5 {
        0
    } else {
        span.ceil() as u32
    }
}
fn project_all(view: &View, display: &Display) -> CliResult<Vec<Screen>> {
    let mut p = reserve(display.points.len())?;
    for v in &display.points {
        let q = view.screen(v.p);
        if q.iter().any(|v| !v.is_finite()) {
            return Err(bad("nonfinite screen projection"));
        }
        p.push(q);
    }
    Ok(p)
}

fn work(views: &[View], display: &Display) -> CliResult<u64> {
    let mut total = 0;
    work_into(views, display, &mut total, MAX_PIXEL_VISITS)?;
    Ok(total)
}

fn charge_visits(total: &mut u64, visits: u64, limit: u64, dimension: &str) -> CliResult<()> {
    *total = total
        .checked_add(visits)
        .ok_or_else(|| bad("projected raster visit count overflow"))?;
    if *total > limit {
        return Err(bad(&format!(
            "projected {dimension} raster budget exceeded: visits={} limit={limit}",
            *total
        )));
    }
    Ok(())
}
fn work_into(views: &[View], display: &Display, total: &mut u64, limit: u64) -> CliResult<()> {
    for view in views {
        let clipped = camera_display(display, view)?;
        let display = clipped.as_ref().unwrap_or(display);
        let p = project_all(view, display)?;
        for &tri in &display.triangles {
            let t = tri.map(|i| p[i]);
            if determinant(t[0], t[1], t[2][0], t[2][1]).abs() <= 1e-12 {
                continue;
            }
            let [x, y, w, z] = view.bbox(&t);
            charge_visits(
                total,
                u64::from(w - x) * u64::from(z - y),
                limit,
                "triangle",
            )?;
        }
        for &rail in &display.rails {
            let [a, b] = rail.map(|p| view.screen(p));
            if a.iter().chain(&b).any(|v| !v.is_finite()) {
                return Err(bad("nonfinite rail projection"));
            }
            let n = steps(a, b).max(u32::from(display.curve_only));
            if n > MAX_SIDE.saturating_mul(2) {
                return Err(bad(&format!(
                    "projected rail raster budget exceeded: steps={n} limit={}",
                    MAX_SIDE.saturating_mul(2)
                )));
            }
            charge_visits(total, u64::from(n) + 1, limit, "rail")?;
        }
    }
    Ok(())
}

fn shade(v: Vertex, eye: Vec3, light: Vec3) -> Rgb {
    let n = if v.n.dot(eye) < 0. { -v.n } else { v.n };
    let half = (eye + light).normalize();
    let base = v
        .color
        .map(|material| material.rgb.map(|c| f64::from(c) / 255.))
        .unwrap_or(PALETTE[v.body % PALETTE.len()]);
    let (diff, spec) = studio::response(
        base,
        studio_light_rgb(n),
        0.6,
        0.,
        [n.dot(light), n.dot(eye), n.dot(half), eye.dot(half)],
    );
    std::array::from_fn(|i| to_byte(base[i] * diff[i] + spec[i]))
}

// Native vertex normals are oriented in world space; do not flip them
// toward the camera for geographic lighting.
fn sun_shade(
    d: &Display,
    tri: [usize; 3],
    ws: [f64; 3],
    sun: SunLight,
    shadow: Option<&ShadowIndex>,
) -> CliResult<Rgb> {
    let [a, b, c] = tri.map(|i| d.points[i]);
    let n = (a.n * ws[0] + b.n * ws[1] + c.n * ws[2]).normalize();
    let p = a.p * ws[0] + b.p * ws[1] + c.p * ws[2];
    let base = a
        .color
        .map(|m| m.rgb.map(|c| f64::from(c) / 255.))
        .unwrap_or(PALETTE[a.body % PALETTE.len()]);
    let direct = n.dot(sun.direction).max(0.) * sun.intensity;
    let visible = if direct > 0. {
        shadow
            .map(|map| map.visibility(p))
            .transpose()?
            .unwrap_or(1.)
    } else {
        1.
    };
    let light = sun.ambient + (1. - sun.ambient) * direct * visible;
    Ok(base.map(|chan| to_byte(chan * light)))
}
fn new_shadow(o: ExactRasterOptions) -> Option<ShadowIndex> {
    o.environment
        .and_then(|e| e.sun)
        .filter(|sun| sun.shadows && sun.intensity > 0.)
        .map(|sun| ShadowIndex::new(sun.direction, o.chord_tolerance))
}
fn single_shadow(d: &Display, o: ExactRasterOptions) -> CliResult<Option<ShadowIndex>> {
    let Some(mut index) = new_shadow(o) else {
        return Ok(None);
    };
    index.add(d)?;
    index.finish()?;
    Ok(Some(index))
}

fn paint_surfaces(
    d: &Display,
    view: &View,
    o: ExactRasterOptions,
    frame: &mut [Rgb],
    depth: &mut [f64],
    translucent: &mut Vec<Fragment>,
    shadow: Option<&ShadowIndex>,
) -> CliResult<()> {
    let clipped = camera_display(d, view)?;
    let d = clipped.as_ref().unwrap_or(d);
    let light = light_dir();
    let p = project_all(view, d)?;
    let sun = o.environment.and_then(|e| e.sun);
    let mut colors = Vec::new();
    if sun.is_none() {
        colors = reserve(d.points.len())?;
        colors.extend(
            d.points
                .iter()
                .map(|&v| shade(v, view.panel.eye_dir, light)),
        );
    }
    for &tri in &d.triangles {
        let [a, b, c] = tri.map(|i| p[i]);
        let opacity = d.points[tri[0]].color.map_or(1., |m| m.opacity);
        if opacity == 0. {
            continue;
        }
        let area = determinant(a, b, c[0], c[1]);
        if area.abs() <= 1e-12 {
            continue;
        }
        let [x0, y0, x1, y1] = view.bbox(&[a, b, c]);
        for y in y0..y1 {
            for x in x0..x1 {
                let (px, py) = (f64::from(x) + 0.5, f64::from(y) + 0.5);
                let ws = [
                    determinant(b, c, px, py) / area,
                    determinant(c, a, px, py) / area,
                    determinant(a, b, px, py) / area,
                ];
                if ws.iter().any(|&w| w < -1e-9) {
                    continue;
                }
                let z = ws[0] * a[2] + ws[1] * b[2] + ws[2] * c[2];
                let k = view.at(o.width, x, y);
                // Stable body/triangle order breaks ties independently of hash order.
                if z > depth[k] {
                    let ws = if view.eye.is_some() {
                        [ws[0] * a[2] / z, ws[1] * b[2] / z, ws[2] * c[2] / z]
                    } else {
                        ws
                    };
                    let rgb = if let Some(sun) = sun {
                        sun_shade(d, tri, ws, sun, shadow)?
                    } else {
                        std::array::from_fn(|chan| {
                            (ws[0] * f64::from(colors[tri[0]][chan])
                                + ws[1] * f64::from(colors[tri[1]][chan])
                                + ws[2] * f64::from(colors[tri[2]][chan]))
                            .round()
                            .clamp(0., 255.) as u8
                        })
                    };
                    if opacity == 1. {
                        depth[k] = z;
                        frame[k] = rgb;
                    } else {
                        translucent
                            .try_reserve(1)
                            .map_err(|_| bad("translucent raster allocation"))?;
                        translucent.push(Fragment {
                            pixel: k,
                            z,
                            body: d.points[tri[0]].body,
                            rgb,
                            opacity,
                        });
                    }
                }
            }
        }
    }
    Ok(())
}
fn paint_rails(
    rails: &[[Vec3; 2]],
    curve_only: bool,
    view: &View,
    o: ExactRasterOptions,
    frame: &mut [Rgb],
    depth: &[f64],
) {
    // Pixel-depth presentation only, never a geometric HLR decision.
    // Chord error plus a small fraction of a pixel is allowed to avoid
    // turning coincident real rails into z-fighting noise.
    let bias = o.chord_tolerance + 0.70 / view.px_per_m;
    let ink = if curve_only {
        o.background.text_rgb()
    } else {
        match o.background {
            Bg::Dark => [33, 38, 45],
            Bg::Light => [38, 41, 47],
        }
    };
    // Shaded presentation omits only the edge overlay; surface depth and
    // conservative work admission remain identical.
    let rails = if o.style == ExactStyle::Edges {
        rails
    } else {
        &[]
    };
    for &rail in rails {
        let rail = if let Some(camera) = view.explicit {
            let Some(segment) = camera.rail(rail) else {
                continue;
            };
            segment
        } else {
            rail
        };
        let [a, b] = rail.map(|p| view.screen(p));
        let n = steps(a, b).max(u32::from(curve_only));
        if n == 0 {
            continue;
        }
        for i in 0..=n {
            let t = f64::from(i) / f64::from(n);
            let x = (a[0] + (b[0] - a[0]) * t).floor();
            let y = (a[1] + (b[1] - a[1]) * t).floor();
            if x < 0. || y < 0. || x >= f64::from(view.panel.w) || y >= f64::from(view.panel.h) {
                continue;
            }
            let k = view.at(o.width, x as u32, y as u32);
            let z = a[2] + (b[2] - a[2]) * t;
            let edge_bias = if view.eye.is_some() {
                (o.chord_tolerance + 0.70 / (view.px_per_m * z)) * z * z
            } else {
                bias
            };
            if z >= depth[k] - edge_bias {
                frame[k] = ink;
            }
        }
    }
}
/// Sky is drawn behind all ordinary/transparent body raster passes. For a
/// perspective panel the inverse projection gives the actual world ray per
/// pixel, including the existing ground preset's fitted film center. Parallel
/// orthographic rays naturally see one constant environment direction.
fn sky_background(frame: &mut [Rgb], views: &[View], o: ExactRasterOptions, world_origin: Vec3) {
    let Some(environment) = o.environment else {
        return;
    };
    let Some(sky) = environment.sky else {
        return;
    };
    let sun = environment.sun.map(|s| s.direction);
    let srgb = |v: f64| {
        to_byte(if v <= 0.0031308 {
            12.92 * v
        } else {
            1.055 * v.powf(1. / 2.4) - 0.055
        })
    };
    for view in views {
        let forward = -view.panel.eye_dir;
        if let Some(eye) = view.eye {
            let map = SkyRadiance::new(sky, eye + world_origin, sun);
            for y in 0..view.panel.h {
                let dy = view.mid[1]
                    + (f64::from(view.panel.h) * 0.5 - (f64::from(y) + 0.5)) / view.px_per_m;
                for x in 0..view.panel.w {
                    let dx = view.mid[0]
                        + ((f64::from(x) + 0.5) - f64::from(view.panel.w) * 0.5) / view.px_per_m;
                    let ray = forward + view.right * dx + view.up * dy;
                    frame[view.at(o.width, x, y)] = map.direction(ray).map(srgb);
                }
            }
        } else {
            let color = sky_scene::sample(sky, forward, world_origin, sun)
                .rgb
                .map(srgb);
            for y in 0..view.panel.h {
                for x in 0..view.panel.w {
                    frame[view.at(o.width, x, y)] = color;
                }
            }
        }
    }
}

fn finish_labels(frame: &mut [Rgb], views: &[View], o: ExactRasterOptions) {
    for view in views {
        draw_label(
            frame,
            o.width,
            o.height,
            &view.panel,
            view.panel.label,
            o.background,
        );
    }
    if o.view == ExactView::Quad {
        draw_dividers(frame, o.width, o.height, o.background.divider_rgb());
    }
}
fn paint(
    d: &Display,
    views: &[View],
    o: ExactRasterOptions,
    frame: Vec<Rgb>,
    depth: Vec<f64>,
) -> CliResult<Vec<Rgb>> {
    let shadow = single_shadow(d, o)?;
    paint_with_shadow(d, views, o, frame, depth, shadow.as_ref())
}
fn paint_with_shadow(
    d: &Display,
    views: &[View],
    o: ExactRasterOptions,
    mut frame: Vec<Rgb>,
    mut depth: Vec<f64>,
    shadow: Option<&ShadowIndex>,
) -> CliResult<Vec<Rgb>> {
    for view in views {
        let mut translucent = Vec::new();
        paint_surfaces(d, view, o, &mut frame, &mut depth, &mut translucent, shadow)?;
        composite_translucent(&mut translucent, &mut frame, &mut depth);
        paint_rails(&d.rails, d.curve_only, view, o, &mut frame, &depth);
    }
    finish_labels(&mut frame, views, o);
    Ok(frame)
}

/// Produces a complete RGB PNG from exact bodies, or fails without output.
/// This method owns no loader, edit session, background GPU, or model I/O.
pub fn render_exact_bodies(
    bodies: &[&BrepBodyV2],
    options: ExactRasterOptions,
) -> CliResult<ExactRaster> {
    let n = pixels(options)?;
    let d = display(bodies, options.chord_tolerance)?;
    render_display(d, options, n)
}

/// Explicit bounded assembly view. All existing geometry, position,
/// projection, work and encoded-byte budgets still apply.
pub fn render_exact_assembly(
    bodies: &[&BrepBodyV2],
    options: ExactRasterOptions,
) -> CliResult<ExactRaster> {
    render_exact_assembly_with_batch_limit(bodies, options, DEFAULT_ASSEMBLY_BATCH_BODIES)
}
pub fn render_exact_assembly_with_batch_limit(
    bodies: &[&BrepBodyV2],
    options: ExactRasterOptions,
    max_batch_bodies: usize,
) -> CliResult<ExactRaster> {
    let n = pixels(options)?;
    let rows = sorted_body_rows(bodies, MAX_RENDER_ASSEMBLY_BODIES)?;
    stream::render_rows(&rows, options, n, max_batch_bodies)
}

/// Curve-only read-only raster. Lines and sampled analytic circles are
/// display rails, not new model geometry or a hidden-line drawing.
pub fn render_exact_curves(
    input: &[(&EntityIdV2, &Curve3D)],
    o: ExactRasterOptions,
) -> CliResult<ExactRaster> {
    let pixels_count = pixels(o)?;
    if !(1..=1024).contains(&input.len()) {
        return Err(bad("expected 1..=1024 exact display curves"));
    }
    let mut rows = input.to_vec();
    rows.sort_by(|a, b| a.0.cmp(b.0));
    if rows.windows(2).any(|r| r[0].0 == r[1].0) {
        return Err(bad("duplicate curve identity"));
    }
    let anchor = match rows[0].1 {
        Curve3D::Line { start, .. } => *start,
        Curve3D::Circle { frame, .. } => frame.origin,
        _ => return Err(bad("only native Line and Circle curves are admitted")),
    };
    let mut ns = reserve(rows.len())?;
    let mut count = 0usize;
    for &(_, c) in &rows {
        let n = match c {
            Curve3D::Line { .. } => 1,
            Curve3D::Circle { frame, radius } => {
                RigidPlacement::try_from(*frame).map_err(|e| bad(&e.to_string()))?;
                if !radius.is_finite() || *radius <= 0. {
                    return Err(bad("invalid circle radius"));
                }
                let q = (TAU
                    / (4. * (o.chord_tolerance / *radius))
                        .sqrt()
                        .min(std::f64::consts::FRAC_PI_2))
                .ceil()
                .max(4.);
                if !q.is_finite() || q > MAX_RAIL_SEGMENTS as f64 {
                    return Err(bad("circle chord budget exceeded"));
                }
                (q as usize).div_ceil(4) * 4
            }
            _ => return Err(bad("only native Line and Circle curves are admitted")),
        };
        count = count
            .checked_add(n)
            .ok_or_else(|| bad("curve segment budget exceeded"))?;
        if count > MAX_RAIL_SEGMENTS || count + rows.len() > MAX_POSITIONS {
            return Err(bad("curve segment budget exceeded"));
        }
        ns.push(n);
    }
    let mut d = Display {
        world_origin: anchor,
        points: reserve(count + rows.len())?,
        triangles: Vec::new(),
        rails: reserve(count)?,
        curve_only: true,
    };
    for ((_, curve), n) in rows.into_iter().zip(ns) {
        let origin = match curve {
            Curve3D::Circle { frame, .. } => add3(frame.origin, -anchor, o.chord_tolerance)?,
            _ => Vec3::zero(),
        };
        let point = |i: usize| -> CliResult<Vec3> {
            match curve {
                Curve3D::Line { start, end } => add3(
                    if i == 0 { *start } else { *end },
                    -anchor,
                    o.chord_tolerance,
                ),
                Curve3D::Circle { frame, radius } => {
                    let (s, c) = (TAU * (i as f64 / n as f64)).sin_cos();
                    let local = add3(
                        frame.x_axis * (*radius * c),
                        frame.y_axis * (*radius * s),
                        o.chord_tolerance,
                    )?;
                    add3(origin, local, o.chord_tolerance)
                }
                _ => Err(bad("only native Line and Circle curves are admitted")),
            }
        };
        let first = point(0)?;
        let mut prev = first;
        for i in 1..=n {
            let next = if i == n && n > 1 { first } else { point(i)? };
            if prev == next {
                return Err(bad("curve display segment collapsed"));
            }
            d.points.push(Vertex {
                color: None,
                p: prev,
                n: Vec3::unit_z(),
                body: 0,
            });
            d.rails.push([prev, next]);
            prev = next;
        }
        d.points.push(Vertex {
            color: None,
            p: prev,
            n: Vec3::unit_z(),
            body: 0,
        });
    }
    render_display(d, o, pixels_count)
}

fn render_display(d: Display, options: ExactRasterOptions, n: usize) -> CliResult<ExactRaster> {
    if d.curve_only
        && (options.style == ExactStyle::Shaded
            || options.environment.and_then(|e| e.sun).is_some())
    {
        return Err(bad("shaded style requires body surfaces"));
    }
    let panels = views(options, &d)?;
    let visited = work(&panels, &d)?;
    let mut frame = reserve(n)?;
    frame.resize(n, options.background.rgb());
    sky_background(&mut frame, &panels, options, d.world_origin);
    let mut depth = reserve(n)?;
    depth.resize(n, f64::NEG_INFINITY);
    let shadow = single_shadow(&d, options)?;
    let image = paint_with_shadow(&d, &panels, options, frame, depth, shadow.as_ref())?;
    raster_result(
        options,
        &panels,
        d.world_origin,
        d.triangles.len(),
        d.rails.len(),
        visited,
        image,
        None,
        shadow.as_ref().map(ShadowIndex::receipt),
    )
}
fn raster_result(
    options: ExactRasterOptions,
    panels: &[View],
    world_origin: Vec3,
    triangles: usize,
    rails: usize,
    visited: u64,
    image: Vec<Rgb>,
    assembly_partition: Option<serde_json::Value>,
    directional_shadow: Option<serde_json::Value>,
) -> CliResult<ExactRaster> {
    let png = encode_png(options.width, options.height, &image);
    if png.len() > MAX_PNG_BYTES {
        return Err(bad("PNG byte budget exceeded"));
    }
    Ok(ExactRaster {
        png,
        triangle_count: triangles,
        edge_segment_count: if options.style == ExactStyle::Edges {
            rails
        } else {
            0
        },
        projection_visit_budget: visited,
        assembly_partition,
        directional_shadow,
        orthographic_projection: panels.iter().all(|v| v.eye.is_none()).then(|| {
            let xyz = |v: Vec3| [v.x, v.y, v.z];
            serde_json::json!({
                "schema":"tomo.render-orthographic/1",
                "coordinate_frame":"native_world_metres",
                "renderer_world_origin_m":xyz(world_origin),
                "raster_size_px":[options.width,options.height],
                "geometry_scope":"visible_rendered_geometry",
                "display_derived":true,
                "panels":panels.iter().map(|v| serde_json::json!({
                    "view":v.panel.label.to_ascii_lowercase().replace(' ', "-"),
                    "rect_px":[v.panel.ox,v.panel.oy,v.panel.w,v.panel.h],
                    "toward_viewer":xyz(v.panel.eye_dir),
                    "screen_right":xyz(v.right),
                    "screen_up":xyz(v.up),
                    "fit_center_rebased_m":v.mid,
                    "pixels_per_m":v.px_per_m,
                    "y_direction":"negative"
                })).collect::<Vec<_>>()
            })
        }),
        camera: panels.first().and_then(|view| view.eye.map(|eye| {
            let xyz = |v: Vec3| [v.x,v.y,v.z];
            let mut receipt=serde_json::json!({"projection":"perspective","coordinate_frame":"renderer_rebased_metres",
                "eye":xyz(eye),"forward":xyz(-view.panel.eye_dir),"right":xyz(view.right),"up":xyz(view.up),
                "film_center":view.mid,"focal_pixels":view.px_per_m,
                "depth_representation":"reciprocal_camera_depth","camera_fit":"whole_model_ground_preset"});
            if let Some(scene)=options.environment.and_then(|e|e.camera) {
                receipt["camera_fit"]=serde_json::json!("explicit_world_eye_target_fov");
                receipt["native_world_eye_m"]=serde_json::json!(xyz(scene.eye));
                receipt["native_world_target_m"]=serde_json::json!(xyz(scene.target));
                receipt["vertical_fov_deg"]=serde_json::json!(scene.fov_deg);
                receipt["near_m"]=serde_json::json!(scene.near_m);
                receipt["renderer_world_origin_m"]=serde_json::json!(xyz(world_origin));
            }
            receipt
        })),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use tomo_geom::Plane;
    use tomo_nurbs::brep::v2::{
        boolean::ops::BooleanOpV2,
        primitives::{create_box, create_cylinder, create_sphere},
        BodyId, RigidPlacement,
    };

    fn options(view: ExactView) -> ExactRasterOptions {
        ExactRasterOptions {
            width: 240,
            height: 192,
            view,
            chord_tolerance: 0.001,
            background: Bg::Light,
            style: ExactStyle::Edges,
            environment: None,
        }
    }
    fn box_at(id: &str, p: Vec3, [dx, dy, dz]: [f64; 3]) -> BrepBodyV2 {
        create_box(
            BodyId(id.into()),
            RigidPlacement::try_from(Plane {
                origin: p,
                ..Plane::xy()
            })
            .unwrap(),
            dx,
            dy,
            dz,
        )
        .unwrap()
    }

    #[test]
    fn shaded_style_refuses_curve_only_without_suppressing_default_rails() {
        let id = EntityIdV2("line".into());
        let line = Curve3D::Line {
            start: Vec3::zero(),
            end: Vec3::new(2., 1., 0.),
        };
        let opts = options(ExactView::Top);
        let edges = render_exact_curves(&[(&id, &line)], opts).unwrap();
        assert_eq!(edges.edge_segment_count, 1);
        assert!(render_exact_curves(
            &[(&id, &line)],
            ExactRasterOptions {
                style: ExactStyle::Shaded,
                ..opts
            },
        )
        .unwrap_err()
        .contains("requires body surfaces"));
    }

    #[test]
    fn bonus_render_exact_four_distinct_geometric_views_and_true_edges() {
        let low = panel(ExactView::LowIso, 0, 0, 320, 240);
        assert!(low.eye_dir.dot(Vec3::unit_z()) < 0.0);
        assert!(low.eye_dir.dot(Vec3::unit_x()) > 0.0);
        assert!(!low.perspective);
        let body = box_at("box", Vec3::zero(), [8., 2., 3.]);
        let d = display(&[&body], 0.001).unwrap();
        assert_eq!(d.rails.len(), 12, "no tessellation diagonals");
        let mut pngs = BTreeSet::new();
        for (mode, expected_aspect) in [
            (ExactView::Front, Some(8. / 3.)),
            (ExactView::Top, Some(4.)),
            (ExactView::Right, Some(2. / 3.)),
            (ExactView::Iso, None),
        ] {
            let o = options(mode);
            let vs = views(o, &d).unwrap();
            let v = &vs[0];
            if let Some(expected) = expected_aspect {
                let [x0, y0, x1, y1] = d.points.iter().map(|p| v.screen(p.p)).fold(
                    [
                        f64::INFINITY,
                        f64::INFINITY,
                        f64::NEG_INFINITY,
                        f64::NEG_INFINITY,
                    ],
                    |a, p| {
                        [
                            a[0].min(p[0]),
                            a[1].min(p[1]),
                            a[2].max(p[0]),
                            a[3].max(p[1]),
                        ]
                    },
                );
                assert!(((x1 - x0) / (y1 - y0) - expected).abs() < 1e-12);
            } else {
                // Isometric, not perspective or arbitrary view: projected
                // unit axis lengths are equal in the orthographic plane.
                let c = v.screen(Vec3::zero());
                for a in [Vec3::unit_x(), Vec3::unit_y(), Vec3::unit_z()] {
                    let p = v.screen(a);
                    assert!(
                        ((p[0] - c[0]).hypot(p[1] - c[1]) / v.px_per_m - (2_f64 / 3.).sqrt()).abs()
                            < 1e-12
                    );
                }
            }
            let image = render_exact_bodies(&[&body], o).unwrap();
            assert_eq!(&image.png[..8], b"\x89PNG\r\n\x1a\n");
            assert_eq!(&image.png[16..20], &o.width.to_be_bytes());
            assert_eq!(&image.png[20..24], &o.height.to_be_bytes());
            assert_eq!(image.triangle_count, 12);
            assert_eq!(image.edge_segment_count, 12);
            assert!(image.projection_visit_budget > 0);
            assert_eq!(image.png, render_exact_bodies(&[&body], o).unwrap().png);
            assert!(pngs.insert(image.png));
        }
        assert_eq!(pngs.len(), 4);
        assert_eq!(views(options(ExactView::Quad), &d).unwrap().len(), 4);
    }

    #[test]
    fn bonus_render_exact_rebased_survey_keeps_thickness_and_stable_order() {
        let p = [4., 0.005, 3.];
        let a = box_at("survey", Vec3::zero(), p);
        let b = box_at(
            "survey",
            Vec3::new(100_000_000., -100_000_000., 100_000_000.),
            p,
        );
        let o = options(ExactView::Quad);
        let plain = render_exact_bodies(&[&a], o).unwrap();
        let distant = render_exact_bodies(&[&b], o).unwrap();
        assert_eq!(plain.png, distant.png);
        assert_eq!(plain.edge_segment_count, 12);
        let c = box_at("z-peer", Vec3::new(6., -2., 0.), [1., 2., 1.]);
        assert_eq!(
            render_exact_bodies(&[&a, &c], o).unwrap().png,
            render_exact_bodies(&[&c, &a], o).unwrap().png,
        );
    }

    #[test]
    fn bonus_render_exact_cylinder_admits_smooth_faces_without_periodic_seam() {
        let body = create_cylinder(
            BodyId("column".into()),
            RigidPlacement::try_from(Plane::xy()).unwrap(),
            1.,
            3.,
        )
        .unwrap();
        let seams = semantic_rails(&body).unwrap();
        assert_eq!(seams.len(), 2);
        assert!(body
            .edges
            .iter()
            .filter(|e| seams.contains(&e.id))
            .all(|e| matches!(e.curve, Curve3D::Circle { .. })));
        let result = render_exact_bodies(&[&body], options(ExactView::Iso)).unwrap();
        assert!(result.triangle_count > 100 && result.edge_segment_count > 60);
        assert_eq!(result.edge_segment_count * 2, result.triangle_count);
    }

    #[test]
    fn orthographic_projection_metadata_locates_actual_translated_geometry() {
        let world = Vec3::new(100., 200., 300.);
        let body = box_at("translated", world, [8., 2., 4.]);
        let o = options(ExactView::Quad);
        let d = display(&[&body], o.chord_tolerance).unwrap();
        let vs = views(o, &d).unwrap();
        let n = pixels(o).unwrap();
        let frame = paint(
            &d,
            &vs,
            o,
            vec![o.background.rgb(); n],
            vec![f64::NEG_INFINITY; n],
        )
        .unwrap();
        let r = render_exact_bodies(&[&body], o).unwrap();
        let m = r.orthographic_projection.unwrap();
        assert_eq!(
            m["renderer_world_origin_m"],
            serde_json::json!([100., 200., 300.])
        );
        let panels = m["panels"].as_array().unwrap();
        assert_eq!(panels.len(), 4);
        for (index, name, eye, right, up) in [
            (1, "front", [0., -1., 0.], [1., 0., 0.], [0., 0., 1.]),
            (2, "right", [1., 0., 0.], [0., 1., 0.], [0., 0., 1.]),
            (3, "top", [0., 0., 1.], [1., 0., 0.], [0., 1., 0.]),
        ] {
            let p = &panels[index];
            assert_eq!(p["view"], name);
            assert_eq!(p["toward_viewer"], serde_json::json!(eye));
            assert_eq!(p["screen_right"], serde_json::json!(right));
            assert_eq!(p["screen_up"], serde_json::json!(up));
            let rect: [u32; 4] = serde_json::from_value(p["rect_px"].clone()).unwrap();
            let mid: [f64; 2] = serde_json::from_value(p["fit_center_rebased_m"].clone()).unwrap();
            let scale = p["pixels_per_m"].as_f64().unwrap();
            // Receipt-only projection of asymmetric world-space samples:
            // test both near-edge interior and exterior, not just fit centre.
            let origin: [f64; 3] =
                serde_json::from_value(m["renderer_world_origin_m"].clone()).unwrap();
            let pixel = |world: [f64; 3]| {
                let d = std::array::from_fn::<_, 3, _>(|i| world[i] - origin[i]);
                let dot = |v: [f64; 3]| d.iter().zip(v).map(|(a, b)| a * b).sum::<f64>();
                let x = rect[0] + (f64::from(rect[2]) * 0.5 + (dot(right) - mid[0]) * scale) as u32;
                let y = rect[1] + (f64::from(rect[3]) * 0.5 - (dot(up) - mid[1]) * scale) as u32;
                frame[(y * o.width + x) as usize]
            };
            let outside = match name {
                "front" | "top" => [99.8, 201., 302.],
                _ => [104., 199.8, 302.],
            };
            assert_ne!(pixel([100.5, 200.5, 300.5]), o.background.rgb());
            assert_ne!(pixel([107.5, 201.5, 303.5]), o.background.rgb());
            assert_eq!(pixel(outside), o.background.rgb());
        }
        let ground = render_exact_bodies(&[&body], options(ExactView::Ground)).unwrap();
        assert!(ground.camera.is_some());
        assert!(ground.orthographic_projection.is_none());
    }

    #[test]
    fn bonus_render_exact_front_leaves_real_floor_touch_doorway_empty() {
        let source = box_at("wall", Vec3::zero(), [8., 1., 4.]);
        let tool = box_at("tool", Vec3::new(2., -1., 0.), [3., 4., 3.]);
        // Rebase into a shared, authored frame without lossy transport. Use
        // the public session Boolean to apply the two actual placements.
        use tomo_nurbs::brep::v2::{
            command::{EntityIdV2, KernelCommandV2},
            session::KernelSessionV2,
        };
        let mut session = KernelSessionV2::new("exact-render-doorway").unwrap();
        session
            .import_bodies_atomic_at(0, vec![source.clone(), tool.clone()])
            .unwrap();
        session
            .execute(KernelCommandV2::Boolean {
                operation: BooleanOpV2::Difference,
                left: source.id.clone(),
                right: tool.id.clone(),
            })
            .unwrap();
        let body = session.body(&EntityIdV2::from(&source.id)).unwrap();
        let o = options(ExactView::Front);
        let d = display(&[body], o.chord_tolerance).unwrap();
        let vs = views(o, &d).unwrap();
        let n = pixels(o).unwrap();
        assert!(work(&vs, &d).unwrap() > 0);
        let frame = paint(
            &d,
            &vs,
            o,
            vec![o.background.rgb(); n],
            vec![f64::NEG_INFINITY; n],
        )
        .unwrap();
        let pixel = |x, y, z| {
            let p = vs[0].screen(Vec3::new(x, y, z));
            frame[vs[0].at(o.width, p[0] as u32, p[1] as u32)]
        };
        for (p, material) in [
            ([3.5, 0., 0.01], false),
            ([3.5, 0., 1.], false),
            ([1., 0., 1.], true),
            ([3.5, 0., 3.5], true),
        ] {
            assert_eq!(
                pixel(p[0], p[1], p[2]) != o.background.rgb(),
                material,
                "{p:?}"
            );
        }
        if let Some(dir) = std::env::var_os("TOMO_EXACT_RENDER_WITNESSES") {
            let dir = std::path::Path::new(&dir);
            for view in [
                ExactView::Front,
                ExactView::Top,
                ExactView::Right,
                ExactView::Iso,
                ExactView::Quad,
            ] {
                let o = ExactRasterOptions {
                    width: 1200,
                    height: 600,
                    view,
                    ..o
                };
                let result = render_exact_bodies(&[body], o).unwrap();
                std::fs::write(dir.join(format!("doorway-{}.png", view.name())), result.png)
                    .unwrap();
            }
        }
        // No source B-Rep mutation or legacy scene fallback occurred.
        assert!(session.entity(&EntityIdV2::from(&tool.id)).is_none());
    }

    #[test]
    fn bonus_render_exact_limits_and_certified_curved_geometry() {
        let b = box_at("limit", Vec3::zero(), [1.; 3]);
        let opts = options(ExactView::Top);
        assert!(render_exact_bodies(&[], opts)
            .unwrap_err()
            .contains("1..=64"));
        assert!(render_exact_bodies(&[&b, &b], opts)
            .unwrap_err()
            .contains("duplicate"));
        assert!(render_exact_bodies(
            &[&b],
            ExactRasterOptions {
                width: 4096,
                height: 4096,
                ..opts
            }
        )
        .unwrap_err()
        .contains("pixel budget"));
        assert!(render_exact_bodies(
            &[&b],
            ExactRasterOptions {
                chord_tolerance: f64::NAN,
                ..opts
            }
        )
        .unwrap_err()
        .contains("chord tolerance"));
        let p = RigidPlacement::try_from(Plane::xy()).unwrap();
        // The native tessellator certifies finite spheres; the former
        // renderer family whitelist is no longer an admission restriction.
        let s = create_sphere(BodyId("native-sphere".into()), p, 1.).unwrap();
        let rendered = render_exact_bodies(&[&s], opts).unwrap();
        assert!(rendered.triangle_count > 0);
        assert!(rendered.png.starts_with(b"\x89PNG\r\n\x1a\n"));
        let mut invalid = s.clone();
        invalid.faces.clear();
        assert!(render_exact_bodies(&[&invalid], opts)
            .unwrap_err()
            .contains("source shell has no faces"));
        let c = create_cylinder(BodyId("too-dense".into()), p, 2e4, 1.).unwrap();
        assert!(render_exact_bodies(
            &[&c],
            ExactRasterOptions {
                chord_tolerance: 1e-6,
                ..opts
            }
        )
        .unwrap_err()
        .contains("cylinder chord budget"));
        let boxes = (0..32)
            .map(|i| box_at(&format!("b{i:02}"), Vec3::zero(), [1.; 3]))
            .collect::<Vec<_>>();
        let refs = boxes.iter().collect::<Vec<_>>();
        assert!(render_exact_bodies(
            &refs,
            ExactRasterOptions {
                width: 2048,
                height: 2048,
                ..opts
            }
        )
        .unwrap_err()
        .contains("projected triangle raster budget"));
    }
    #[test]
    fn translated_occurrences_occlude_on_each_iso_pixel_not_by_input_order() {
        let body = box_at("shared-def", Vec3::new(0.3, 0., 0.), [2., 1., 1.5]);
        let near = DisplayBody {
            body: &body,
            translation: Vec3::new(1.95, -2., 2.),
            transform: None,
            color: Some(Diffuse {
                rgb: [230, 0, 0],
                opacity: 1.,
            }),
        };
        let far = DisplayBody {
            body: &body,
            translation: Vec3::new(-0.05, 0., 0.),
            transform: None,
            color: Some(Diffuse {
                rgb: [0, 0, 230],
                opacity: 1.,
            }),
        };
        let o = options(ExactView::Iso);
        for rows in [[near.clone(), far.clone()], [far, near]] {
            let d = display_rows(&rows, o.chord_tolerance, 2).unwrap();
            assert_eq!(d.triangles.len(), 24);
            assert_eq!(d.rails.len(), 24);
            let v = views(o, &d).unwrap();
            let n = pixels(o).unwrap();
            let rgb = paint(
                &d,
                &v,
                o,
                vec![o.background.rgb(); n],
                vec![f64::NEG_INFINITY; n],
            )
            .unwrap();
            let reds = rgb
                .iter()
                .filter(|p| u16::from(p[0]) > 2 * u16::from(p[2]))
                .count();
            let blues = rgb
                .iter()
                .filter(|p| u16::from(p[2]) > 2 * u16::from(p[0]))
                .count();
            assert!(reds > 100 && blues < 4, "near={reds} far={blues}");
        }
    }
    #[test]
    fn native_annular_display_keeps_true_hole_and_bounded_requested_tolerance() {
        use tomo_nurbs::brep::v2::sweep_extrude::{
            create_extrude_profile, PlanarProfile, ProfileSegment,
        };
        let ring = |radius| {
            vec![ProfileSegment::Arc {
                center: [0., 0.],
                radius,
                start_angle: 0.,
                sweep_angle: TAU,
            }]
        };
        let body = create_extrude_profile(
            BodyId("annular-display".into()),
            &PlanarProfile {
                frame: Plane::xy(),
                outer: ring(3.),
                holes: vec![ring(2.75)],
            },
            Vec3::new(0., 0., 3.),
            1e-8,
        )
        .unwrap();
        let mut o = options(ExactView::Top);
        o.chord_tolerance = 0.01;
        let a = admitted(&body, o.chord_tolerance).unwrap();
        assert!(a.annulus);
        let d = display(&[&body], o.chord_tolerance).unwrap();
        let views = views(o, &d).unwrap();
        let n = pixels(o).unwrap();
        let rgb = paint(
            &d,
            &views,
            o,
            vec![o.background.rgb(); n],
            vec![f64::NEG_INFINITY; n],
        )
        .unwrap();
        let at = |x: f64, y: f64| {
            let p = views[0].screen(Vec3::new(x, y, 3.));
            rgb[views[0].at(o.width, p[0] as u32, p[1] as u32)]
        };
        assert_eq!(at(0., 0.), o.background.rgb());
        assert_ne!(at(2.875, 0.), o.background.rgb());
        let png = render_exact_bodies(&[&body], o).unwrap();
        assert_eq!(png.png, render_exact_bodies(&[&body], o).unwrap().png);
        o.chord_tolerance = 1e-6;
        assert!(render_exact_bodies(&[&body], o).is_err());
        let mut bad_body = body.clone();
        bad_body
            .faces
            .iter_mut()
            .find(|f| !f.inner_loops.is_empty())
            .unwrap()
            .inner_loops
            .clear();
        o.chord_tolerance = 0.01;
        assert!(render_exact_bodies(&[&bad_body], o).is_err());
    }

    #[test]
    fn rounded_profile_display_keeps_native_arc_corners_and_shaft() {
        use std::f64::consts::{FRAC_PI_2, PI};
        use tomo_nurbs::brep::v2::sweep_extrude::{
            create_extrude_profile, PlanarProfile, ProfileSegment,
        };
        let line = |start, end| ProfileSegment::Line { start, end };
        let arc = |center, start_angle, sweep_angle| ProfileSegment::Arc {
            center,
            radius: 1.,
            start_angle,
            sweep_angle,
        };
        let body = create_extrude_profile(
            BodyId("rounded-slab-display".into()),
            &PlanarProfile {
                frame: Plane::xy(),
                outer: vec![
                    line([1., 0.], [7., 0.]),
                    arc([7., 1.], -FRAC_PI_2, FRAC_PI_2),
                    line([8., 1.], [8., 5.]),
                    arc([7., 5.], 0., FRAC_PI_2),
                    line([7., 6.], [1., 6.]),
                    arc([1., 5.], FRAC_PI_2, FRAC_PI_2),
                    line([0., 5.], [0., 1.]),
                    arc([1., 1.], PI, FRAC_PI_2),
                ],
                holes: vec![vec![
                    line([3., 2.], [5., 2.]),
                    line([5., 2.], [5., 4.]),
                    line([5., 4.], [3., 4.]),
                    line([3., 4.], [3., 2.]),
                ]],
            },
            Vec3::new(0., 0., 0.25),
            1e-8,
        )
        .unwrap();
        let raw = serde_json::to_vec(&body).unwrap();
        let mut o = options(ExactView::Top);
        o.chord_tolerance = 0.01;
        let plan = admitted(&body, o.chord_tolerance).unwrap();
        assert!(plan.arc_profile && !plan.annulus);
        let d = display(&[&body], o.chord_tolerance).unwrap();
        let v = views(o, &d).unwrap();
        let n = pixels(o).unwrap();
        let rgb = paint(
            &d,
            &v,
            o,
            vec![o.background.rgb(); n],
            vec![f64::NEG_INFINITY; n],
        )
        .unwrap();
        let at = |x: f64, y: f64| {
            let q = v[0].screen(Vec3::new(x, y, 0.25));
            rgb[v[0].at(o.width, q[0] as u32, q[1] as u32)]
        };
        assert_eq!(at(4., 3.), o.background.rgb()); // shaft genuinely open
        assert_eq!(at(0.1, 0.1), o.background.rgb()); // outside circular corner
        assert_ne!(at(0.75, 0.75), o.background.rgb());
        assert_ne!(at(2., 3.), o.background.rgb());
        let rails = semantic_rails_for(&body, false, true, false).unwrap();
        let mut smooth = 0;
        for edge in &body.edges {
            if let Curve3D::Line { start, end } = edge.curve {
                if (start.x - end.x).abs() < 1e-9
                    && (start.y - end.y).abs() < 1e-9
                    && (start.z - end.z).abs() > 0.1
                {
                    let outer = [start.x, (start.x - 8.), start.y, (start.y - 6.)]
                        .iter()
                        .any(|v| v.abs() < 1e-9);
                    if outer {
                        smooth += 1;
                        assert!(
                            !rails.contains(&edge.id),
                            "tangent arc/line seam is not a crease"
                        );
                    } else {
                        assert!(
                            rails.contains(&edge.id),
                            "shaft corner must remain a crease"
                        );
                    }
                }
            }
        }
        assert_eq!(smooth, 8);
        let png = render_exact_bodies(&[&body], o).unwrap();
        assert_eq!(png.png, render_exact_bodies(&[&body], o).unwrap().png);
        assert_eq!(serde_json::to_vec(&body).unwrap(), raw);
        o.chord_tolerance = 1e-6;
        assert!(render_exact_bodies(&[&body], o)
            .unwrap_err()
            .contains("budget"));

        // A genuine capsule has the same six-face/twelve-edge count as a
        // canonical annulus but has planar side faces, not four annular bands.
        let capsule = create_extrude_profile(
            BodyId("capsule-display".into()),
            &PlanarProfile {
                frame: Plane::xy(),
                outer: vec![
                    line([1., 0.], [5., 0.]),
                    arc([5., 1.], -FRAC_PI_2, PI),
                    line([5., 2.], [1., 2.]),
                    arc([1., 1.], FRAC_PI_2, PI),
                ],
                holes: vec![],
            },
            Vec3::new(0., 0., 1.),
            1e-8,
        )
        .unwrap();
        assert_eq!((capsule.faces.len(), capsule.edges.len()), (6, 12));
        o.chord_tolerance = 0.01;
        assert!(admitted(&capsule, o.chord_tolerance).unwrap().arc_profile);
        assert!(!render_exact_bodies(&[&capsule], o).unwrap().png.is_empty());
    }

    #[test]
    fn native_homothetic_rounded_loft_render_shows_closed_curved_silhouette() {
        let body = tomo_nurbs::brep::v2::rounded_rectangle_loft::create_rounded_rectangle_loft(
            BodyId("rounded-taper-display".into()),
            RigidPlacement::try_from(Plane::xy()).unwrap(),
            4.,
            3.,
            1.,
            6.,
            0.5,
            1e-9,
        )
        .unwrap();
        let source = serde_json::to_vec(&body).unwrap();
        let mut o = options(ExactView::Top);
        o.chord_tolerance = 0.01;
        assert!(admitted(&body, o.chord_tolerance).unwrap().rounded_loft);
        let rails = semantic_rails_for(&body, false, false, true).unwrap();
        assert_eq!(rails.len(), 16); // only upper/lower rims, eight tangent rails suppressed
        let d = display(&[&body], o.chord_tolerance).unwrap();
        let views = views(o, &d).unwrap();
        let n = pixels(o).unwrap();
        let rgb = paint(
            &d,
            &views,
            o,
            vec![o.background.rgb(); n],
            vec![f64::NEG_INFINITY; n],
        )
        .unwrap();
        let at = |x: f64, y: f64| {
            let q = views[0].screen(Vec3::new(x, y, 0.));
            rgb[views[0].at(o.width, q[0] as u32, q[1] as u32)]
        };
        assert_eq!(at(3.9, 2.9), o.background.rgb());
        assert_ne!(at(3.2, 2.2), o.background.rgb());
        assert_ne!(at(0., 0.), o.background.rgb()); // both caps closed, not an open sheet
        let png = render_exact_bodies(&[&body], o).unwrap();
        assert_eq!(png.png, render_exact_bodies(&[&body], o).unwrap().png);
        assert_eq!(serde_json::to_vec(&body).unwrap(), source);
    }
}
