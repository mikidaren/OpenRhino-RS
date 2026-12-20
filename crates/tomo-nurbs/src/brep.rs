//! True B-Rep topology built from exact rational NURBS faces.
//!
//! A [`BrepSolid`] is an ordered collection of [`BrepFace`]s.  Each face
//! carries a [`NurbsSurface`] (already oriented outwards for the solid
//! constructors below), one outer [`TrimLoop`] made of [`BrepEdge`]s
//! following the surface boundaries, and a `reversed` flag for faces
//! supplied by callers.  Degenerate boundary curves (surface poles and
//! seams collapsed to a point) are omitted from loops.

use crate::curve::{ControlPoint, NurbsCurve};
use crate::surface::NurbsSurface;
use crate::{NurbsError, NurbsResult};
use tomo_geom::{BoundingBox, Plane, TriMesh, Vec3};
use serde::{Deserialize, Serialize};
mod shell;
mod prism;
mod prism_command;
mod display;
pub mod body;
pub use body::body_command_json;
pub mod placement;
pub mod v2;
pub mod profile;
pub use prism_command::{prism_archive_read_json, prism_command_json};
pub use prism::{Prism, PrismError, PrismFace, PrismTopology};
pub use shell::ShellCheck;

/// One directed edge of a face loop, wrapping a NURBS curve.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BrepEdge {
    pub curve: NurbsCurve,
    pub reversed: bool,
}

impl BrepEdge {
    pub fn new(curve: NurbsCurve, reversed: bool) -> Self {
        Self { curve, reversed }
    }

    pub fn start(&self) -> Vec3 {
        let (a, b) = self.curve.domain();
        if self.reversed {
            self.curve.evaluate(b)
        } else {
            self.curve.evaluate(a)
        }
    }

    pub fn end(&self) -> Vec3 {
        let (a, b) = self.curve.domain();
        if self.reversed {
            self.curve.evaluate(a)
        } else {
            self.curve.evaluate(b)
        }
    }
}

/// A closed loop of directed edges bounding a face.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TrimLoop {
    pub edges: Vec<BrepEdge>,
    pub closed: bool,
}

impl TrimLoop {
    pub fn new(edges: Vec<BrepEdge>) -> Self {
        Self {
            edges,
            closed: true,
        }
    }

    /// Builds a loop from a polyline of points (closed if the last
    /// point does not repeat the first; a repeated closing point is
    /// dropped before closing the loop).
    pub fn from_points(points: Vec<Vec3>) -> Self {
        let mut pts = points;
        if pts.len() > 1 && pts.first() == pts.last() {
            pts.pop();
        }
        let mut edges = Vec::new();
        let count = pts.len();
        for i in 0..count {
            let a = pts[i];
            let b = pts[(i + 1) % count.max(1)];
            if count > 0 {
                edges.push(BrepEdge {
                    curve: line_curve(a, b),
                    reversed: false,
                });
            }
        }
        Self {
            edges,
            closed: count > 1,
        }
    }

    /// Sampled loop points (16 samples per edge, joint duplicates
    /// removed between consecutive edges).
    pub fn points(&self) -> Vec<Vec3> {
        let mut out: Vec<Vec3> = Vec::new();
        for (index, edge) in self.edges.iter().enumerate() {
            let (a, b) = edge.curve.domain();
            for s in 0..16usize {
                if index > 0 && s == 0 {
                    continue;
                }
                let t = s as f64 / 15.0;
                let parameter = if edge.reversed {
                    b + (a - b) * t
                } else {
                    a + (b - a) * t
                };
                out.push(edge.curve.evaluate(parameter));
            }
        }
        out
    }
}

/// A face of a B-Rep solid.
///
/// `loops[0]` is the outer boundary and `loops[1..]` are inner holes.
/// `uv_loops` stores the matching parameter-space polygons (same order
/// and sample count per loop as `loops`) so trimmed faces can be
/// tessellated and panelized exactly inside their trim curves.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BrepFace {
    pub surface: NurbsSurface,
    pub loops: Vec<TrimLoop>,
    pub reversed: bool,
    /// Exact UV trim polygons, parallel to `loops`.  Empty for
    /// untrimmed faces (full parameter domain).
    #[serde(default)]
    pub uv_loops: Vec<Vec<[f64; 2]>>,
}

impl BrepFace {
    pub fn new(surface: NurbsSurface) -> Self {
        make_face(surface, false)
    }

    /// Builds a trimmed face from a surface plus exact UV trim loops.
    /// `uv_loops[0]` is the outer boundary, `uv_loops[1..]` are holes.
    /// The 3D loops are rebuilt from the UV polygons so both
    /// representations stay consistent.
    pub fn from_uv_loops(
        surface: NurbsSurface,
        uv_loops: Vec<Vec<[f64; 2]>>,
        reversed: bool,
    ) -> NurbsResult<Self> {
        if uv_loops.is_empty() || uv_loops[0].len() < 3 {
            return Err(NurbsError::Invalid(
                "a trimmed face needs an outer UV loop with at least 3 points".to_string(),
            ));
        }
        let mut loops = Vec::with_capacity(uv_loops.len());
        for (index, uv) in uv_loops.iter().enumerate() {
            if uv.len() < 3 {
                return Err(NurbsError::Invalid(format!(
                    "trim loop {index} needs at least 3 UV points"
                )));
            }
            let points: Vec<Vec3> = uv
                .iter()
                .map(|&[u, v]| surface.evaluate(u, v))
                .collect();
            loops.push(TrimLoop::from_points(points));
        }
        Ok(Self {
            surface,
            loops,
            reversed,
            uv_loops,
        })
    }

    /// Builds a trimmed face by pulling 3D trim curves onto `surface`.
    ///
    /// `outer_3d` bounds the face; `None` keeps the natural surface
    /// boundary (the outer UV polygon becomes the full parameter
    /// rectangle so `uv_loops` stays parallel to `loops`).  Every
    /// curve in `holes_3d` adds an inner loop.  Closed curves split
    /// at their parameter midpoint into two [`BrepEdge`]s for clean
    /// STEP import; `uv_loops` holds the matching parameter polygons.
    pub fn trimmed(
        surface: NurbsSurface,
        outer_3d: Option<&NurbsCurve>,
        holes_3d: &[NurbsCurve],
        samples: usize,
    ) -> NurbsResult<Self> {
        let samples = samples.max(3);
        let mut loops = Vec::new();
        let mut uv_loops = Vec::new();
        match outer_3d {
            Some(outer) => {
                let (uv, pulled) = project_curve_to_surface_uv(&surface, outer, samples);
                loops.push(loop_from_trim_curve(pulled, outer.closed)?);
                uv_loops.push(uv);
            }
            None => {
                let natural = make_face(surface.clone(), false);
                loops.extend(natural.loops);
                let (u0, u1) = surface.domain_u();
                let (v0, v1) = surface.domain_v();
                uv_loops.push(vec![[u0, v0], [u1, v0], [u1, v1], [u0, v1]]);
            }
        }
        for hole in holes_3d {
            let (uv, pulled) = project_curve_to_surface_uv(&surface, hole, samples);
            loops.push(loop_from_trim_curve(pulled, hole.closed)?);
            uv_loops.push(uv);
        }
        Ok(Self {
            surface,
            loops,
            reversed: false,
            uv_loops,
        })
    }

    /// Trimmed face on the best-fit plane of `outer_3d`: an exact
    /// degree-1 planar patch spanning the outer bounding box plus a
    /// 2% margin, trimmed by `outer_3d` and every curve in
    /// `holes_3d`.
    pub fn planar_trimmed(
        outer_3d: &NurbsCurve,
        holes_3d: &[NurbsCurve],
        samples: usize,
    ) -> NurbsResult<Self> {
        let frame = best_fit_plane(outer_3d)?;
        let points = sample_curve_points(outer_3d, 64);
        let mut s_min = f64::INFINITY;
        let mut s_max = f64::NEG_INFINITY;
        let mut t_min = f64::INFINITY;
        let mut t_max = f64::NEG_INFINITY;
        for point in &points {
            let d = point.sub(frame.origin);
            let s = d.dot(frame.x_axis);
            let t = d.dot(frame.y_axis);
            s_min = s_min.min(s);
            s_max = s_max.max(s);
            t_min = t_min.min(t);
            t_max = t_max.max(t);
        }
        let span_s = s_max - s_min;
        let span_t = t_max - t_min;
        let span = span_s.max(span_t);
        if !span.is_finite() || span < 1e-12 {
            return Err(NurbsError::Invalid(
                "outer curve has no planar extent to trim".to_string(),
            ));
        }
        let margin = 0.02 * span;
        let centre = frame.point_at((s_min + s_max) * 0.5, (t_min + t_max) * 0.5);
        // `from_origin_normal` derives the in-plane axes purely from
        // the normal, so re-centring keeps the axes the extent was
        // measured in.
        let plane = Plane::from_origin_normal(centre, frame.normal);
        let surface =
            NurbsSurface::plane(plane, span_s + 2.0 * margin, span_t + 2.0 * margin);
        Self::trimmed(surface, Some(outer_3d), holes_3d, samples)
    }

    /// The exact 3D boundary polylines, one per trim loop.
    pub fn loop_points(&self) -> Vec<Vec<Vec3>> {
        self.loops.iter().map(TrimLoop::points).collect()
    }

    /// Tessellation honouring the UV trim loops.
    ///
    /// Faces without `uv_loops` fall back to the plain surface grid.
    /// Trimmed faces are triangulated in parameter space over the
    /// `u_steps x v_steps` grid spanning the outer loop's UV bounding
    /// box: the outer loop (counter-clockwise) and every hole
    /// (clockwise, bridged into the outer ring) are ear-clipped, and
    /// each resulting triangle is clipped against the grid cells it
    /// touches, so curved faces keep their resolution while the trim
    /// boundary stays exact.  Positions and smooth normals come from
    /// `surface.evaluate` / `surface.normal`.
    pub fn tessellate(&self, u_steps: usize, v_steps: usize, name: &str) -> TriMesh {
        if self.uv_loops.is_empty() || self.uv_loops[0].len() < 3 {
            return face_surface(self).tessellate(u_steps, v_steps, name);
        }
        let surface = face_surface(self);
        let loops = if self.reversed {
            mirrored_uv_loops(&self.uv_loops, self.surface.domain_v())
        } else {
            self.uv_loops.clone()
        };
        tessellate_trimmed(&surface, &loops, u_steps, v_steps, name)
    }
}

/// A B-Rep solid: named faces plus whether they form a closed shell.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BrepSolid {
    pub name: String,
    pub faces: Vec<BrepFace>,
    pub closed: bool,
}

fn cp(pos: Vec3, weight: f64) -> ControlPoint {
    ControlPoint { pos, weight }
}

fn line_curve(a: Vec3, b: Vec3) -> NurbsCurve {
    NurbsCurve {
        degree: 1,
        knots: vec![0.0, 0.0, 1.0, 1.0],
        control_points: vec![cp(a, 1.0), cp(b, 1.0)],
        closed: false,
    }
}

/// Evenly sampled curve points.  Closed curves wrap without repeating
/// the seam point; open curves include both ends.
fn sample_curve_points(curve: &NurbsCurve, samples: usize) -> Vec<Vec3> {
    if curve.control_points.is_empty() {
        return Vec::new();
    }
    let count = samples.max(2);
    let (a, b) = curve.domain();
    (0..count)
        .map(|i| {
            let t = if curve.closed {
                a + (b - a) * i as f64 / count as f64
            } else {
                a + (b - a) * i as f64 / (count - 1) as f64
            };
            curve.evaluate(t)
        })
        .collect()
}

/// Degree-1 curve through `points` (fallback when cubic
/// interpolation is impossible); closed input gets an explicit
/// closing point so evaluation still covers the whole loop.
fn polyline_curve(points: Vec<Vec3>, closed: bool) -> NurbsCurve {
    let mut pts = points;
    if closed {
        if let Some(first) = pts.first().copied() {
            if pts.last() != Some(&first) {
                pts.push(first);
            }
        }
    }
    let count = pts.len();
    let mut knots = Vec::with_capacity(count + 2);
    knots.push(0.0);
    knots.push(0.0);
    if count > 2 {
        for i in 1..count - 1 {
            knots.push(i as f64 / (count - 1) as f64);
        }
    }
    knots.push(1.0);
    knots.push(1.0);
    NurbsCurve {
        degree: 1,
        knots,
        control_points: pts.into_iter().map(|p| cp(p, 1.0)).collect(),
        closed: false,
    }
}

/// Pulls a 3D `curve` onto `surface`: every sample maps to its
/// closest surface point, giving the UV trim polygon plus a NURBS
/// curve interpolated through the on-surface points.
pub fn project_curve_to_surface_uv(
    surface: &NurbsSurface,
    curve: &NurbsCurve,
    samples: usize,
) -> (Vec<[f64; 2]>, NurbsCurve) {
    let points = sample_curve_points(curve, samples);
    let uv: Vec<[f64; 2]> = points
        .iter()
        .map(|point| {
            let (u, v, _, _) = surface.closest_uv(*point);
            [u, v]
        })
        .collect();
    let on_surface: Vec<Vec3> = uv
        .iter()
        .map(|&[u, v]| surface.evaluate(u, v))
        .collect();
    let pulled = match NurbsCurve::interpolate_cubic(&on_surface, curve.closed) {
        Ok(pulled) => pulled,
        Err(_) => polyline_curve(on_surface, curve.closed),
    };
    (uv, pulled)
}

/// One trim loop from an on-surface curve.  Closed curves split at
/// their parameter midpoint into two `BrepEdge`s so STEP import sees
/// clean open edges instead of a single periodic one.
fn loop_from_trim_curve(curve: NurbsCurve, closed: bool) -> NurbsResult<TrimLoop> {
    if curve_is_degenerate(&curve) {
        return Err(NurbsError::Invalid(
            "trim curve projects to a single point on the surface".to_string(),
        ));
    }
    if closed {
        let (a, b) = curve.domain();
        if let Ok((first, second)) = curve.split_at((a + b) * 0.5) {
            return Ok(TrimLoop {
                closed: true,
                edges: vec![
                    BrepEdge {
                        curve: first,
                        reversed: false,
                    },
                    BrepEdge {
                        curve: second,
                        reversed: false,
                    },
                ],
            });
        }
        return Ok(TrimLoop {
            closed: true,
            edges: vec![BrepEdge {
                curve,
                reversed: false,
            }],
        });
    }
    Ok(TrimLoop {
        closed: false,
        edges: vec![BrepEdge {
            curve,
            reversed: false,
        }],
    })
}

/// Eigenvector and eigenvalue of the smallest eigenvalue of a
/// symmetric 3x3 matrix, via Jacobi rotations.
fn smallest_eigenvector(matrix: [[f64; 3]; 3]) -> (Vec3, f64) {
    let mut a = matrix;
    let mut v = [
        [1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        [0.0, 0.0, 1.0],
    ];
    let scale = a[0][0].abs().max(a[1][1].abs()).max(a[2][2].abs());
    let tolerance = (scale * 1e-15).max(1e-30);
    for _ in 0..64 {
        let mut p = 0usize;
        let mut q = 1usize;
        let mut off = a[0][1].abs();
        if a[0][2].abs() > off {
            p = 0;
            q = 2;
            off = a[0][2].abs();
        }
        if a[1][2].abs() > off {
            p = 1;
            q = 2;
            off = a[1][2].abs();
        }
        if off <= tolerance {
            break;
        }
        let app = a[p][p];
        let aqq = a[q][q];
        let apq = a[p][q];
        // Stable Jacobi step: tan(theta) is the smaller root of
        // apq t^2 - (app - aqq) t - apq = 0.
        let tau = (aqq - app) / (2.0 * apq);
        let sign = if tau < 0.0 { -1.0 } else { 1.0 };
        let t = sign / (tau.abs() + (1.0 + tau * tau).sqrt());
        let c = 1.0 / (1.0 + t * t).sqrt();
        let s = t * c;
        // A <- J^T A J and V <- V J (column rotation first).
        for i in 0..3 {
            let (x, y) = (a[i][p], a[i][q]);
            a[i][p] = c * x - s * y;
            a[i][q] = s * x + c * y;
            let (vx, vy) = (v[i][p], v[i][q]);
            v[i][p] = c * vx - s * vy;
            v[i][q] = s * vx + c * vy;
        }
        for j in 0..3 {
            let (x, y) = (a[p][j], a[q][j]);
            a[p][j] = c * x - s * y;
            a[q][j] = s * x + c * y;
        }
    }
    let mut index = 0usize;
    if a[1][1] < a[index][index] {
        index = 1;
    }
    if a[2][2] < a[index][index] {
        index = 2;
    }
    (
        Vec3::new(v[0][index], v[1][index], v[2][index]).normalize(),
        a[index][index],
    )
}

/// Least-squares best-fit plane of a curve: the centroid of evenly
/// sampled points plus the smallest-eigenvalue direction of their
/// scatter matrix, signed to follow the curve's Newell winding so a
/// counter-clockwise outer loop faces the resulting normal.
fn best_fit_plane(curve: &NurbsCurve) -> NurbsResult<Plane> {
    let points = sample_curve_points(curve, 64);
    if points.len() < 3 {
        return Err(NurbsError::Invalid(
            "cannot fit a plane to a curve with fewer than 3 samples".to_string(),
        ));
    }
    let mut centre = Vec3::zero();
    for point in &points {
        centre = centre.add(*point);
    }
    centre = centre.scale(1.0 / points.len() as f64);
    let mut scatter = [[0.0f64; 3]; 3];
    for point in &points {
        let d = point.sub(centre);
        let coords = [d.x, d.y, d.z];
        for i in 0..3 {
            for j in 0..3 {
                scatter[i][j] += coords[i] * coords[j];
            }
        }
    }
    let (normal, _) = smallest_eigenvector(scatter);
    if normal == Vec3::zero() {
        return Err(NurbsError::Invalid(
            "outer curve is degenerate; no plane can be fitted".to_string(),
        ));
    }
    let mut winding = Vec3::zero();
    let count = points.len();
    for i in 0..count {
        winding = winding.add(points[i].cross(points[(i + 1) % count]));
    }
    let normal = if winding.dot(normal) < 0.0 {
        normal.scale(-1.0)
    } else {
        normal
    };
    Ok(Plane::from_origin_normal(centre, normal))
}

/// Exact rational circle (9 control points, degree 2, 90-degree
/// segments) in the plane spanned by `e1`/`e2` around `centre`.
fn circle_curve(centre: Vec3, radius: f64, e1: Vec3, e2: Vec3) -> NurbsCurve {
    let cos45 = std::f64::consts::FRAC_1_SQRT_2;
    let mut control_points = Vec::with_capacity(9);
    for segment in 0..4 {
        let theta0 = segment as f64 * std::f64::consts::FRAC_PI_2;
        let mid = theta0 + std::f64::consts::FRAC_PI_4;
        let point = |theta: f64, scale: f64| {
            centre
                .add(e1.scale(radius * scale * theta.cos()))
                .add(e2.scale(radius * scale * theta.sin()))
        };
        control_points.push(cp(point(theta0, 1.0), 1.0));
        control_points.push(cp(point(mid, 1.0 / cos45), cos45));
    }
    control_points.push(cp(
        centre.add(e1.scale(radius)),
        1.0,
    ));
    NurbsCurve {
        degree: 2,
        knots: vec![0.0, 0.0, 0.0, 0.25, 0.25, 0.5, 0.5, 0.75, 0.75, 1.0, 1.0, 1.0],
        control_points,
        closed: true,
    }
}

/// Semicircle profile from the south pole to the north pole in the XZ
/// plane (degree 2, two exact 90-degree rational segments).
fn semicircle_profile(centre: Vec3, radius: f64) -> NurbsCurve {
    let cos45 = std::f64::consts::FRAC_1_SQRT_2;
    let at = |x: f64, z: f64| centre.add(Vec3::new(x, 0.0, z));
    NurbsCurve {
        degree: 2,
        knots: vec![0.0, 0.0, 0.0, 0.5, 0.5, 1.0, 1.0, 1.0],
        control_points: vec![
            cp(at(0.0, -radius), 1.0),
            cp(at(radius, -radius), cos45),
            cp(at(radius, 0.0), 1.0),
            cp(at(radius, radius), cos45),
            cp(at(0.0, radius), 1.0),
        ],
        closed: false,
    }
}

/// Planar fan cap from `centre` to a (planar, closed) profile curve:
/// the `v = 0` row collapses to the centre, the `v = 1` row is the
/// profile itself.  Homogeneous blending keeps every point on the
/// straight segment centre-to-profile, so a planar profile yields an
/// exactly planar cap regardless of the profile weights.
fn cap_fan(profile: &NurbsCurve, centre: Vec3) -> NurbsSurface {
    let mut control_points = Vec::with_capacity(profile.control_points.len() * 2);
    for point in &profile.control_points {
        control_points.push(cp(centre, 1.0));
        control_points.push(*point);
    }
    NurbsSurface {
        degree_u: profile.degree,
        degree_v: 1,
        knots_u: profile.knots.clone(),
        knots_v: vec![0.0, 0.0, 1.0, 1.0],
        num_u: profile.control_points.len(),
        num_v: 2,
        control_points,
    }
}

pub(crate) fn curve_is_degenerate(curve: &NurbsCurve) -> bool {
    match curve.control_points.first() {
        None => true,
        Some(first) => curve
            .control_points
            .iter()
            .all(|point| point.pos.distance(first.pos) < 1e-9),
    }
}

fn surface_u_curve(surface: &NurbsSurface, iv: usize) -> NurbsCurve {
    NurbsCurve {
        degree: surface.degree_u,
        knots: surface.knots_u.clone(),
        control_points: (0..surface.num_u)
            .map(|iu| surface.control_points[iu * surface.num_v + iv])
            .collect(),
        closed: false,
    }
}

fn surface_v_curve(surface: &NurbsSurface, iu: usize) -> NurbsCurve {
    NurbsCurve {
        degree: surface.degree_v,
        knots: surface.knots_v.clone(),
        control_points: (0..surface.num_v)
            .map(|iv| surface.control_points[iu * surface.num_v + iv])
            .collect(),
        closed: false,
    }
}

fn boundary_edge(curve: NurbsCurve, reversed: bool) -> Option<BrepEdge> {
    if curve_is_degenerate(&curve) {
        None
    } else {
        Some(BrepEdge { curve, reversed })
    }
}

/// Natural boundary loop of a surface (degenerate poles and seams
/// omitted), wound counter-clockwise in parameter space.
pub(crate) fn boundary_edges(surface: &NurbsSurface) -> Vec<BrepEdge> {
    let mut edges: Vec<BrepEdge> = Vec::new();
    if surface.num_u > 0 && surface.num_v > 0 {
        let last_u = surface.num_u - 1;
        let last_v = surface.num_v - 1;
        let candidates = [
            (surface_u_curve(surface, 0), false),
            (surface_v_curve(surface, last_u), false),
            (surface_u_curve(surface, last_v), true),
            (surface_v_curve(surface, 0), true),
        ];
        for (curve, rev) in candidates {
            if let Some(edge) = boundary_edge(curve, rev) {
                edges.push(edge);
            }
        }
    }
    edges
}

fn make_face(surface: NurbsSurface, reversed: bool) -> BrepFace {
    let edges = boundary_edges(&surface);
    BrepFace {
        surface,
        loops: vec![TrimLoop {
            closed: true,
            edges,
        }],
        reversed,
        uv_loops: Vec::new(),
    }
}

fn face_surface(face: &BrepFace) -> NurbsSurface {
    if face.reversed {
        face.surface.flip_normal()
    } else {
        face.surface.clone()
    }
}

// ---------------------------------------------------------------------------
// Parameter-space trim helpers
// ---------------------------------------------------------------------------

/// Mirrors parameter-space trim polygons for a face whose surface is
/// flipped: [`NurbsSurface::flip_normal`] maps `v` to `v0 + v1 - v`.
fn mirrored_uv_loops(loops: &[Vec<[f64; 2]>], domain_v: (f64, f64)) -> Vec<Vec<[f64; 2]>> {
    let sum = domain_v.0 + domain_v.1;
    loops
        .iter()
        .map(|loop_uv| loop_uv.iter().map(|&[u, v]| [u, sum - v]).collect())
        .collect()
}

/// Signed area of a UV polygon (positive when counter-clockwise).
pub(crate) fn uv_signed_area(polygon: &[[f64; 2]]) -> f64 {
    let count = polygon.len();
    if count < 3 {
        return 0.0;
    }
    let mut area = 0.0;
    for i in 0..count {
        let a = polygon[i];
        let b = polygon[(i + 1) % count];
        area += a[0] * b[1] - b[0] * a[1];
    }
    0.5 * area
}

/// Drops repeated consecutive points and a repeated closing point.
/// Points closer than `eps` count as the same point; non-finite
/// points are dropped.
pub(crate) fn clean_uv_polygon(points: &[[f64; 2]], eps: f64) -> Vec<[f64; 2]> {
    let mut out: Vec<[f64; 2]> = Vec::with_capacity(points.len());
    for &point in points {
        if !point[0].is_finite() || !point[1].is_finite() {
            continue;
        }
        if let Some(&last) = out.last() {
            if (point[0] - last[0]).abs() <= eps && (point[1] - last[1]).abs() <= eps {
                continue;
            }
        }
        out.push(point);
    }
    while out.len() > 1 {
        let first = out[0];
        let last = out[out.len() - 1];
        if (first[0] - last[0]).abs() <= eps && (first[1] - last[1]).abs() <= eps {
            out.pop();
        } else {
            break;
        }
    }
    out
}

fn uv_cross(a: [f64; 2], b: [f64; 2], c: [f64; 2]) -> f64 {
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}

/// Strictly-inside test (points on an edge do not count).
fn point_strictly_in_triangle(p: [f64; 2], a: [f64; 2], b: [f64; 2], c: [f64; 2]) -> bool {
    const EPS: f64 = 1e-14;
    let d1 = (p[0] - b[0]) * (a[1] - b[1]) - (a[0] - b[0]) * (p[1] - b[1]);
    let d2 = (p[0] - c[0]) * (b[1] - c[1]) - (b[0] - c[0]) * (p[1] - c[1]);
    let d3 = (p[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (p[1] - a[1]);
    (d1 > EPS && d2 > EPS && d3 > EPS) || (d1 < -EPS && d2 < -EPS && d3 < -EPS)
}

fn max_u(polygon: &[[f64; 2]]) -> f64 {
    polygon
        .iter()
        .map(|p| p[0])
        .fold(f64::NEG_INFINITY, f64::max)
}

/// Finds the bridge that splices `hole` into `outer`: a ray from the
/// hole's right-most vertex hits the nearest outer edge, and any outer
/// vertex inside the resulting triangle wins when it is closer to the
/// ray.  Returns `(outer_index, hole_index)`.
pub(crate) fn bridge_hole(outer: &[[f64; 2]], hole: &[[f64; 2]]) -> Option<(usize, usize)> {
    let (hole_index, hole_vertex) = hole
        .iter()
        .enumerate()
        .max_by(|a, b| a.1[0].total_cmp(&b.1[0]))?;
    let mut best_distance = f64::INFINITY;
    let mut best: Option<(usize, [f64; 2])> = None;
    let count = outer.len();
    for i in 0..count {
        let a = outer[i];
        let b = outer[(i + 1) % count];
        let dv = b[1] - a[1];
        if dv.abs() <= 1e-15 {
            continue;
        }
        let s = (hole_vertex[1] - a[1]) / dv;
        if !(0.0..=1.0).contains(&s) {
            continue;
        }
        let x = a[0] + (b[0] - a[0]) * s;
        if x < hole_vertex[0] {
            continue;
        }
        let distance = x - hole_vertex[0];
        if distance >= best_distance {
            continue;
        }
        // Through the interior of an edge the ray leaves next to the
        // endpoint with the larger x; through a vertex, next to that
        // vertex itself.
        let (candidate, hit) = if s <= 1e-12 {
            (i, a)
        } else if s >= 1.0 - 1e-12 {
            ((i + 1) % count, b)
        } else if a[0] >= b[0] {
            (i, [x, hole_vertex[1]])
        } else {
            ((i + 1) % count, [x, hole_vertex[1]])
        };
        best_distance = distance;
        best = Some((candidate, hit));
    }
    let Some((candidate, hit)) = best else {
        // No ray hit: fall back to the nearest outer vertex.
        let (index, _) = outer
            .iter()
            .enumerate()
            .min_by(|a, b| {
                let da = (a.1[0] - hole_vertex[0]).powi(2) + (a.1[1] - hole_vertex[1]).powi(2);
                let db = (b.1[0] - hole_vertex[0]).powi(2) + (b.1[1] - hole_vertex[1]).powi(2);
                da.total_cmp(&db)
            })?;
        return Some((index, hole_index));
    };
    let corner = outer[candidate];
    let mut best = candidate;
    let mut best_tan = f64::INFINITY;
    for (index, point) in outer.iter().enumerate() {
        if point[0] < hole_vertex[0]
            || !point_strictly_in_triangle(*point, *hole_vertex, hit, corner)
        {
            continue;
        }
        let dx = point[0] - hole_vertex[0];
        let tan = if dx.abs() < 1e-15 {
            f64::INFINITY
        } else {
            (point[1] - hole_vertex[1]).abs() / dx
        };
        if tan < best_tan {
            best_tan = tan;
            best = index;
        }
    }
    Some((best, hole_index))
}

/// Splices `hole` into `outer` through a zero-width bridge.
pub(crate) fn merge_hole(outer: &mut Vec<[f64; 2]>, hole: &[[f64; 2]], outer_index: usize, hole_index: usize) {
    let mut merged: Vec<[f64; 2]> = Vec::with_capacity(outer.len() + hole.len() + 2);
    merged.extend_from_slice(&outer[..=outer_index]);
    for k in 0..hole.len() {
        merged.push(hole[(hole_index + k) % hole.len()]);
    }
    merged.push(hole[hole_index]);
    merged.extend_from_slice(&outer[outer_index..]);
    *outer = merged;
}

/// Ear-clipping triangulation of a simple (or hole-bridged) polygon.
/// Every triangle is returned counter-clockwise.
pub(crate) fn ear_clip(polygon: &[[f64; 2]]) -> Vec<[usize; 3]> {
    ear_clip_impl(polygon, false)
}

// For certified simple trims a vertex on an ear diagonal blocks the cut.
// Never silently drop it or force a fallback cut across a concavity.
// Keep the weakly simple hole-bridge path unchanged.
fn ear_clip_impl(polygon: &[[f64; 2]], strict: bool) -> Vec<[usize; 3]> {
    let mut indices: Vec<usize> = (0..polygon.len()).collect();
    let mut triangles: Vec<[usize; 3]> = Vec::new();
    let mut guard = 0usize;
    let max_guard = polygon.len() * polygon.len() + 32;
    while indices.len() > 3 && guard < max_guard {
        guard += 1;
        let count = indices.len();
        let mut best: Option<(usize, f64)> = None;
        let mut clipped = false;
        for k in 0..count {
            let ia = indices[(k + count - 1) % count];
            let ib = indices[k];
            let ic = indices[(k + 1) % count];
            let a = polygon[ia];
            let b = polygon[ib];
            let c = polygon[ic];
            let cross = uv_cross(a, b, c);
            if cross <= 1e-18 {
                continue;
            }
            let mut blocked = false;
            for &index in &indices {
                if index == ia || index == ib || index == ic {
                    continue;
                }
                let p = polygon[index];
                // A zero-width hole bridge visits each endpoint twice.
                // Do not let the duplicate vertex block its own ear.
                if strict && (p == a || p == b || p == c) {
                    continue;
                }
                let inside = if strict {
                    uv_cross(a, b, p) >= -1e-14
                        && uv_cross(b, c, p) >= -1e-14
                        && uv_cross(c, a, p) >= -1e-14
                } else {
                    point_strictly_in_triangle(p, a, b, c)
                };
                if inside {
                    blocked = true;
                    break;
                }
            }
            if blocked {
                continue;
            }
            triangles.push([ia, ib, ic]);
            indices.remove(k);
            clipped = true;
            break;
        }
        if clipped {
            continue;
        }
        if strict {
            return Vec::new();
        }
        // Degenerate configuration: clip the most convex vertex anyway
        // so the loop always terminates.
        for k in 0..count {
            let ia = indices[(k + count - 1) % count];
            let ib = indices[k];
            let ic = indices[(k + 1) % count];
            let cross = uv_cross(polygon[ia], polygon[ib], polygon[ic]);
            if best.is_none() || cross > best.unwrap().1 {
                best = Some((k, cross));
            }
        }
        let Some((k, cross)) = best else { break };
        let ia = indices[(k + count - 1) % count];
        let ib = indices[k];
        let ic = indices[(k + 1) % count];
        if cross.abs() > 1e-18 {
            if cross > 0.0 {
                triangles.push([ia, ib, ic]);
            } else {
                triangles.push([ia, ic, ib]);
            }
        }
        indices.remove(k);
    }
    if indices.len() == 3 {
        let cross = uv_cross(
            polygon[indices[0]],
            polygon[indices[1]],
            polygon[indices[2]],
        );
        if strict && cross <= 1e-18 {
            return Vec::new();
        }
        if cross.abs() > 1e-18 {
            if cross > 0.0 {
                triangles.push([indices[0], indices[1], indices[2]]);
            } else {
                triangles.push([indices[0], indices[2], indices[1]]);
            }
        }
    }
    triangles
}

/// Sutherland-Hodgman clip of a convex polygon against
/// `[u_min, u_max, v_min, v_max]`.
fn clip_to_rect(polygon: &[[f64; 2]], rect: [f64; 4]) -> Vec<[f64; 2]> {
    let [u_min, u_max, v_min, v_max] = rect;
    let planes = [(0usize, u_min, true), (0usize, u_max, false), (1usize, v_min, true), (1usize, v_max, false)];
    let mut current: Vec<[f64; 2]> = polygon.to_vec();
    for (axis, limit, keep_greater) in planes {
        if current.is_empty() {
            break;
        }
        let count = current.len();
        let mut next: Vec<[f64; 2]> = Vec::with_capacity(count + 2);
        for i in 0..count {
            let a = current[i];
            let b = current[(i + 1) % count];
            let a_in = if keep_greater { a[axis] >= limit } else { a[axis] <= limit };
            let b_in = if keep_greater { b[axis] >= limit } else { b[axis] <= limit };
            if a_in && b_in {
                next.push(b);
            } else if a_in != b_in {
                let delta = b[axis] - a[axis];
                let t = if delta.abs() < 1e-300 {
                    0.0
                } else {
                    ((limit - a[axis]) / delta).clamp(0.0, 1.0)
                };
                let crossing = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
                next.push(crossing);
                if b_in {
                    next.push(b);
                }
            }
        }
        current = next;
    }
    current
}

/// The `u_steps x v_steps` parameter grid spanning the UV bounding box
/// of the outer trim loop, together with the frame used by the 2D
/// trim arithmetic: UV points are mapped onto the unit square, so the
/// tolerances of the clipping code are relative to the size of the
/// trimmed region instead of the surface's parameter range.
struct TrimGrid {
    /// UV of the unit square's origin and its extent in UV.
    origin: [f64; 2],
    span: [f64; 2],
    u_steps: usize,
    v_steps: usize,
}

impl TrimGrid {
    fn new(outer: &[[f64; 2]], u_steps: usize, v_steps: usize) -> Self {
        let mut origin = [f64::INFINITY; 2];
        let mut max = [f64::NEG_INFINITY; 2];
        for point in outer {
            for axis in 0..2 {
                if !point[axis].is_finite() {
                    continue;
                }
                origin[axis] = origin[axis].min(point[axis]);
                max[axis] = max[axis].max(point[axis]);
            }
        }
        for axis in 0..2 {
            if !origin[axis].is_finite() {
                origin[axis] = 0.0;
            }
            if !max[axis].is_finite() {
                max[axis] = origin[axis];
            }
        }
        Self {
            origin,
            span: [
                (max[0] - origin[0]).max(1e-300),
                (max[1] - origin[1]).max(1e-300),
            ],
            u_steps: u_steps.max(1),
            v_steps: v_steps.max(1),
        }
    }

    /// Maps a UV point into the unit square.
    fn to_unit(&self, uv: [f64; 2]) -> [f64; 2] {
        [
            (uv[0] - self.origin[0]) / self.span[0],
            (uv[1] - self.origin[1]) / self.span[1],
        ]
    }

    /// Maps a unit-square point back to UV.
    fn to_uv(&self, point: [f64; 2]) -> [f64; 2] {
        [
            self.origin[0] + point[0] * self.span[0],
            self.origin[1] + point[1] * self.span[1],
        ]
    }

    /// Grid cell `(iu, iv)` as a unit-square rectangle
    /// `[x_min, x_max, y_min, y_max]`.
    fn cell_rect(&self, iu: usize, iv: usize) -> [f64; 4] {
        [
            iu as f64 / self.u_steps as f64,
            (iu + 1) as f64 / self.u_steps as f64,
            iv as f64 / self.v_steps as f64,
            (iv + 1) as f64 / self.v_steps as f64,
        ]
    }

    /// Last grid index whose cell starts at or before unit
    /// coordinate `value`.
    fn cell_of(value: f64, steps: usize) -> usize {
        (value * steps as f64)
            .floor()
            .clamp(0.0, steps as f64 - 1.0) as usize
    }
}

/// Welding distance between corners that are the same point up to
/// rounding, in unit-square coordinates.
const WELD_EPS: f64 = 1e-9;

/// Mesh vertices of a trimmed tessellation, welded by position on the
/// trim grid: pieces clipped in neighbouring cells compute a shared
/// corner up to rounding and all get the same mesh vertex, so the
/// result is a connected mesh.  Every vertex carries the analytic
/// surface normal.
struct TrimVertices {
    /// Per grid cell: the vertices lying on that cell's closure.
    buckets: Vec<Vec<([f64; 2], u32)>>,
    u_steps: usize,
    v_steps: usize,
}

impl TrimVertices {
    fn new(u_steps: usize, v_steps: usize) -> Self {
        Self {
            buckets: vec![Vec::new(); u_steps * v_steps],
            u_steps,
            v_steps,
        }
    }

    /// Grid indices whose cell's closure contains unit coordinate
    /// `value`.
    fn touching(value: f64, steps: usize) -> (usize, usize) {
        let first = ((value - WELD_EPS).floor().max(0.0) as i64 - 1).max(0) as usize;
        let last = (value + WELD_EPS)
            .floor()
            .clamp(0.0, steps as f64 - 1.0) as usize;
        (first.min(last), last)
    }

    fn bucket(&mut self, iu: usize, iv: usize) -> &mut Vec<([f64; 2], u32)> {
        &mut self.buckets[iu * self.v_steps + iv]
    }

    /// Index of the mesh vertex at unit-square `point`, added with its
    /// analytic surface normal on first use.
    fn index(
        &mut self,
        mesh: &mut TriMesh,
        surface: &NurbsSurface,
        grid: &TrimGrid,
        point: [f64; 2],
    ) -> u32 {
        let (first_u, last_u) = Self::touching(point[0], self.u_steps);
        let (first_v, last_v) = Self::touching(point[1], self.v_steps);
        for iu in first_u..=last_u {
            for iv in first_v..=last_v {
                let found = self
                    .bucket(iu, iv)
                    .iter()
                    .find(|(other, _)| {
                        (other[0] - point[0]).abs() <= WELD_EPS
                            && (other[1] - point[1]).abs() <= WELD_EPS
                    })
                    .map(|&(_, index)| index);
                if let Some(index) = found {
                    return index;
                }
            }
        }
        let uv = grid.to_uv(point);
        let index = mesh.add_vertex(surface.evaluate(uv[0], uv[1]));
        mesh.normals.push(surface.normal(uv[0], uv[1]).to_f32());
        for iu in first_u..=last_u {
            for iv in first_v..=last_v {
                self.bucket(iu, iv).push((point, index));
            }
        }
        index
    }
}

/// Tessellation of a trimmed face: the outer UV loop (made
/// counter-clockwise) and every hole (made clockwise and bridged into
/// the outer ring) are ear-clipped in parameter space, and every
/// triangle is clipped against the `u_steps x v_steps` parameter grid
/// so curved faces keep their resolution while the trim boundary stays
/// exact.  Positions and normals come from `surface.evaluate` /
/// `surface.normal`.
fn tessellate_trimmed(
    surface: &NurbsSurface,
    loops: &[Vec<[f64; 2]>],
    u_steps: usize,
    v_steps: usize,
    name: &str,
) -> TriMesh {
    let u_steps = u_steps.max(1);
    let v_steps = v_steps.max(1);
    let raw_outer = loops.first().map(Vec::as_slice).unwrap_or(&[]);
    let grid = TrimGrid::new(raw_outer, u_steps, v_steps);
    // All trim arithmetic runs on the unit square, so the fixed
    // tolerances of the clipping and ear-clipping code are relative
    // to the size of the trimmed region rather than the surface's
    // parameter range.
    let to_unit = |points: &[[f64; 2]]| {
        let unit: Vec<[f64; 2]> = points.iter().map(|&point| grid.to_unit(point)).collect();
        clean_uv_polygon(&unit, WELD_EPS)
    };
    let mut outer = to_unit(raw_outer);
    if outer.len() < 3 {
        return surface.tessellate(u_steps, v_steps, name);
    }
    if uv_signed_area(&outer) < 0.0 {
        outer.reverse();
    }
    let mut holes: Vec<Vec<[f64; 2]>> = loops
        .iter()
        .skip(1)
        .map(|hole| to_unit(hole))
        .filter(|hole| hole.len() >= 3)
        .collect();
    for hole in &mut holes {
        if uv_signed_area(hole) > 0.0 {
            hole.reverse();
        }
    }
    holes.sort_by(|a, b| max_u(b).total_cmp(&max_u(a)));
    for hole in &holes {
        if let Some((outer_index, hole_index)) = bridge_hole(&outer, hole) {
            merge_hole(&mut outer, hole, outer_index, hole_index);
        }
    }

    let triangles = ear_clip(&outer);

    let mut mesh = TriMesh::new(name);
    let mut vertices = TrimVertices::new(u_steps, v_steps);
    for [ia, ib, ic] in triangles {
        let tri = [outer[ia], outer[ib], outer[ic]];
        let min_u = tri.iter().map(|p| p[0]).fold(f64::INFINITY, f64::min);
        let max_u = tri.iter().map(|p| p[0]).fold(f64::NEG_INFINITY, f64::max);
        let min_v = tri.iter().map(|p| p[1]).fold(f64::INFINITY, f64::min);
        let max_v = tri.iter().map(|p| p[1]).fold(f64::NEG_INFINITY, f64::max);
        let first_u = TrimGrid::cell_of(min_u, u_steps);
        let last_u = TrimGrid::cell_of(max_u, u_steps);
        let first_v = TrimGrid::cell_of(min_v, v_steps);
        let last_v = TrimGrid::cell_of(max_v, v_steps);
        for iu in first_u..=last_u {
            for iv in first_v..=last_v {
                let rect = grid.cell_rect(iu, iv);
                let clipped = clip_to_rect(&tri, rect);
                if clipped.len() < 3 {
                    continue;
                }
                let base = vertices.index(&mut mesh, surface, &grid, clipped[0]);
                for k in 1..clipped.len() - 1 {
                    let p1 = clipped[k];
                    let p2 = clipped[k + 1];
                    let area = uv_cross(clipped[0], p1, p2);
                    if area.abs() < 1e-18 {
                        continue;
                    }
                    let i1 = vertices.index(&mut mesh, surface, &grid, p1);
                    let i2 = vertices.index(&mut mesh, surface, &grid, p2);
                    if area > 0.0 {
                        mesh.add_triangle_indices(base, i1, i2);
                    } else {
                        mesh.add_triangle_indices(base, i2, i1);
                    }
                }
            }
        }
    }
    mesh
}

// ---------------------------------------------------------------------------
// Offset shell helpers
// ---------------------------------------------------------------------------

/// Greville abscissa of control point `index`.
fn greville_abscissa(knots: &[f64], degree: usize, index: usize) -> f64 {
    if degree == 0 || knots.len() <= index + degree {
        return knots.get(index).copied().unwrap_or(0.0);
    }
    let mut sum = 0.0;
    for k in 1..=degree {
        sum += knots[index + k];
    }
    sum / degree as f64
}

/// Control-net offset of `surface` along its normals: degrees, knots
/// and weights are preserved (so the parameterization is unchanged and
/// UV trim polygons stay valid), and every control point moves by
/// `distance` along the surface normal at its Greville parameter.
/// Exact for planar and translationally ruled patches.
fn offset_surface(surface: &NurbsSurface, distance: f64) -> NurbsSurface {
    let (u0, u1) = surface.domain_u();
    let (v0, v1) = surface.domain_v();
    let control_points = surface
        .control_points
        .iter()
        .enumerate()
        .map(|(index, point)| {
            let iu = index / surface.num_v.max(1);
            let iv = index % surface.num_v.max(1);
            let u = greville_abscissa(&surface.knots_u, surface.degree_u, iu).clamp(u0, u1);
            let v = greville_abscissa(&surface.knots_v, surface.degree_v, iv).clamp(v0, v1);
            let normal = surface.normal(u, v);
            ControlPoint {
                pos: point.pos.add(normal.scale(distance)),
                weight: point.weight,
            }
        })
        .collect();
    NurbsSurface {
        degree_u: surface.degree_u,
        degree_v: surface.degree_v,
        knots_u: surface.knots_u.clone(),
        knots_v: surface.knots_v.clone(),
        num_u: surface.num_u,
        num_v: surface.num_v,
        control_points,
    }
}

/// The curve in its traversal direction.
fn directed_curve(curve: &NurbsCurve, reversed: bool) -> NurbsCurve {
    if reversed {
        curve.reverse()
    } else {
        curve.clone()
    }
}

/// The same curve pulled onto `to` through the parameters it has on
/// `from`: degree, knots and weights are kept, and every control point
/// becomes the offset of the curve point at the matching Greville
/// parameter, so the two curves can rule an exact wall.
fn offset_curve_onto(curve: &NurbsCurve, from: &NurbsSurface, to: &NurbsSurface) -> NurbsCurve {
    let (a, b) = curve.domain();
    let control_points = curve
        .control_points
        .iter()
        .enumerate()
        .map(|(index, point)| {
            let t = greville_abscissa(&curve.knots, curve.degree, index).clamp(a, b);
            let (u, v, _, _) = from.closest_uv(curve.evaluate(t));
            ControlPoint {
                pos: to.evaluate(u, v),
                weight: point.weight,
            }
        })
        .collect();
    NurbsCurve {
        degree: curve.degree,
        knots: curve.knots.clone(),
        control_points,
        closed: curve.closed,
    }
}

/// Exact ruled surface between two curves that share degree, knots and
/// control point count: `v = 0` is `inner` (the trim curve on the
/// offset skin) and `v = 1` is `outer` (the same trim curve on the
/// original skin).  With `u` following the loop direction this makes
/// `S_u x S_v` point out of the shell for outer loops wound
/// counter-clockwise in UV and for holes wound clockwise.
fn ruled_wall(outer: &NurbsCurve, inner: &NurbsCurve) -> NurbsResult<NurbsSurface> {
    if outer.control_points.len() < 2
        || outer.control_points.len() != inner.control_points.len()
        || outer.degree != inner.degree
        || outer.knots.len() != inner.knots.len()
    {
        return Err(NurbsError::Invalid(
            "ruled wall needs two curves with matching degree, knots and control points"
                .to_string(),
        ));
    }
    let mut control_points = Vec::with_capacity(outer.control_points.len() * 2);
    for (a, b) in inner.control_points.iter().zip(outer.control_points.iter()) {
        control_points.push(*a);
        control_points.push(*b);
    }
    NurbsSurface::new(
        outer.degree,
        1,
        outer.knots.clone(),
        vec![0.0, 0.0, 1.0, 1.0],
        outer.control_points.len(),
        2,
        control_points,
    )
}

/// UV polygon of a trim loop in traversal order.
fn loop_uv_polygon(trim: &TrimLoop, surface: &NurbsSurface) -> Vec<[f64; 2]> {
    const PER_EDGE: usize = 8;
    let mut uv: Vec<[f64; 2]> = Vec::with_capacity(trim.edges.len() * PER_EDGE);
    for edge in &trim.edges {
        let (a, b) = edge.curve.domain();
        for s in 0..PER_EDGE {
            let t = s as f64 / PER_EDGE as f64;
            let parameter = if edge.reversed {
                b + (a - b) * t
            } else {
                a + (b - a) * t
            };
            let (u, v, _, _) = surface.closest_uv(edge.curve.evaluate(parameter));
            uv.push([u, v]);
        }
    }
    let scale = uv
        .iter()
        .flat_map(|point| point.iter())
        .fold(1.0_f64, |max, value| max.max(value.abs()));
    clean_uv_polygon(&uv, scale * 1e-12)
}

/// Orients a trim loop on `surface`: outer loops counter-clockwise in
/// UV, holes clockwise, so wall normals point out of the shell.
fn orient_loop(trim: &TrimLoop, surface: &NurbsSurface, outer: bool) -> Vec<BrepEdge> {
    let mut edges: Vec<BrepEdge> = trim.edges.clone();
    let area = uv_signed_area(&loop_uv_polygon(trim, surface));
    let reverse = if outer { area < 0.0 } else { area > 0.0 };
    if reverse {
        edges.reverse();
        for edge in &mut edges {
            edge.reversed = !edge.reversed;
        }
    }
    edges
}

fn centroid(curve: &NurbsCurve) -> Vec3 {
    if curve.control_points.is_empty() {
        return Vec3::zero();
    }
    let mut sum = Vec3::zero();
    for point in &curve.control_points {
        sum = sum.add(point.pos);
    }
    sum.scale(1.0 / curve.control_points.len() as f64)
}

fn orient_outward(surface: NurbsSurface, outward_reference: Vec3, at: Vec3) -> NurbsSurface {
    let (u0, u1) = surface.domain_u();
    let (v0, v1) = surface.domain_v();
    let du = surface.derivatives((u0 + u1) * 0.5, (v0 + v1) * 0.5);
    let _ = at;
    if du.1.cross(du.2).dot(outward_reference) < 0.0 {
        surface.flip_normal()
    } else {
        surface
    }
}

impl BrepSolid {
    /// Axis-aligned box with six planar NURBS faces, outward oriented.
    pub fn box_solid(center: Vec3, width: f64, depth: f64, height: f64) -> Self {
        let hz = height * 0.5;
        let hy = depth * 0.5;
        let hx = width * 0.5;
        let face = |normal: Vec3, offset: Vec3, u_size: f64, v_size: f64| {
            let plane = Plane::from_origin_normal(center.add(offset), normal);
            make_face(NurbsSurface::plane(plane, u_size, v_size), false)
        };
        let faces = vec![
            face(Vec3::unit_z(), Vec3::new(0.0, 0.0, hz), width, depth),
            face(
                Vec3::new(0.0, 0.0, -1.0),
                Vec3::new(0.0, 0.0, -hz),
                width,
                depth,
            ),
            face(Vec3::unit_y(), Vec3::new(0.0, hy, 0.0), height, width),
            face(
                Vec3::new(0.0, -1.0, 0.0),
                Vec3::new(0.0, -hy, 0.0),
                height,
                width,
            ),
            face(Vec3::unit_x(), Vec3::new(hx, 0.0, 0.0), height, depth),
            face(
                Vec3::new(-1.0, 0.0, 0.0),
                Vec3::new(-hx, 0.0, 0.0),
                height,
                depth,
            ),
        ];
        Self {
            name: "Box".to_string(),
            faces,
            closed: true,
        }
    }

    /// Right circular cylinder along +Z from the centre of its bottom
    /// cap at `base`.
    pub fn cylinder(base: Vec3, radius: f64, height: f64) -> Self {
        let top = base.add(Vec3::new(0.0, 0.0, height));
        let profile = line_curve(
            base.add(Vec3::new(radius, 0.0, 0.0)),
            top.add(Vec3::new(radius, 0.0, 0.0)),
        );
        let lateral = NurbsSurface::revolve(&profile, base, Vec3::unit_z(), 360.0)
            .flip_normal();
        let bottom_cap = cap_fan(
            &circle_curve(base, radius, Vec3::unit_x(), Vec3::unit_y()),
            base,
        );
        let top_cap = cap_fan(
            &circle_curve(top, radius, Vec3::unit_x(), Vec3::unit_y()),
            top,
        )
        .flip_normal();
        Self {
            name: "Cylinder".to_string(),
            faces: vec![
                make_face(lateral, false),
                make_face(bottom_cap, false),
                make_face(top_cap, false),
            ],
            closed: true,
        }
    }

    /// Exact rational sphere (revolved semicircle profile).
    pub fn sphere(center: Vec3, radius: f64) -> Self {
        let profile = semicircle_profile(center, radius);
        let surface = NurbsSurface::revolve(&profile, center, Vec3::unit_z(), 360.0)
            .flip_normal();
        Self {
            name: "Sphere".to_string(),
            faces: vec![make_face(surface, false)],
            closed: true,
        }
    }

    /// Right circular cone along +Z from the centre of its base cap at
    /// `base` to an apex at `base + (0, 0, height)`.
    pub fn cone(base: Vec3, radius: f64, height: f64) -> Self {
        let apex = base.add(Vec3::new(0.0, 0.0, height));
        let profile = line_curve(base.add(Vec3::new(radius, 0.0, 0.0)), apex);
        let lateral = NurbsSurface::revolve(&profile, base, Vec3::unit_z(), 360.0)
            .flip_normal();
        let bottom_cap = cap_fan(
            &circle_curve(base, radius, Vec3::unit_x(), Vec3::unit_y()),
            base,
        );
        Self {
            name: "Cone".to_string(),
            faces: vec![make_face(lateral, false), make_face(bottom_cap, false)],
            closed: true,
        }
    }

    /// Torus around the Z axis through `center` (exact rational
    /// revolution of the minor circle).
    pub fn torus(center: Vec3, major: f64, minor: f64) -> Self {
        let minor_centre = center.add(Vec3::new(major, 0.0, 0.0));
        let profile = circle_curve(
            minor_centre,
            minor,
            Vec3::unit_x(),
            Vec3::unit_z(),
        );
        let surface = NurbsSurface::revolve(&profile, center, Vec3::unit_z(), 360.0)
            .flip_normal();
        Self {
            name: "Torus".to_string(),
            faces: vec![make_face(surface, false)],
            closed: true,
        }
    }

    /// Prism obtained by extruding a planar profile curve along `dir`,
    /// capped by planar fan faces at both ends.  Lateral and cap
    /// orientations are checked against the extrusion direction and
    /// the profile centroid so the shell winds outwards for the usual
    /// counter-clockwise profile in its plane.
    pub fn extrude_capped(curve: &NurbsCurve, dir: Vec3) -> Self {
        let centre = centroid(curve);
        let mut lateral = NurbsSurface::extrude(curve, dir);
        if curve.control_points.len() > 1 {
            let (u0, u1) = lateral.domain_u();
            let (v0, v1) = lateral.domain_v();
            let umid = (u0 + u1) * 0.5;
            let vmid = (v0 + v1) * 0.5;
            let point = lateral.evaluate(umid, vmid);
            let outward = point.sub(centre.add(dir.scale(0.5)));
            if outward.length() > 1e-12 {
                lateral = orient_outward(lateral, outward, point);
            }
        }
        let cap = cap_fan(curve, centre);
        // Translate the whole cap, including its rational rim, to the side's end.
        let top = orient_outward(cap.translate(dir), dir, centre.add(dir));
        let bottom = orient_outward(cap, dir.scale(-1.0), centre);
        Self {
            name: "Extrude".to_string(),
            faces: vec![
                make_face(lateral, false),
                make_face(bottom, false),
                make_face(top, false),
            ],
            closed: true,
        }
    }

    /// Wraps a single surface as an open solid.
    pub fn from_surface(surface: NurbsSurface, name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            faces: vec![make_face(surface, false)],
            closed: false,
        }
    }

    /// Only set closed when the boundary is certified; see check_shell for diagnostics.
    pub fn join(faces: Vec<BrepFace>, name: impl Into<String>) -> Self {
        let closed = matches!(shell::check(&faces, 1e-9), ShellCheck::Valid { .. });
        Self {
            name: name.into(),
            faces,
            closed,
        }
    }

    /// Closed shell of a trimmed face offset by `thickness`.
    ///
    /// The shell is exact NURBS throughout: the original trimmed face
    /// becomes the outer skin, the same surface offset by `thickness`
    /// against its normal (control net, degrees, knots and weights
    /// preserved, so the UV trim polygons stay valid) becomes the
    /// reversed inner skin, and every outer and inner trim loop gets an
    /// exact ruled [`NurbsSurface`] side wall that shares the trim
    /// curve with both skins.  Loop orientation (outer loops
    /// counter-clockwise, holes clockwise in UV) makes every wall
    /// normal point out of the shell.
    pub fn offset_trimmed_shell(
        face: &BrepFace,
        thickness: f64,
        name: impl Into<String>,
    ) -> NurbsResult<Self> {
        if !thickness.is_finite() || thickness.abs() < 1e-12 {
            return Err(NurbsError::Invalid(
                "offset thickness must be finite and non-zero".to_string(),
            ));
        }
        if face.uv_loops.is_empty() || face.loops.is_empty() {
            return Err(NurbsError::Invalid(
                "offset_trimmed_shell needs a trimmed face with UV trim loops".to_string(),
            ));
        }
        let outer_surface = face_surface(face);
        let uv_loops = if face.reversed {
            mirrored_uv_loops(&face.uv_loops, face.surface.domain_v())
        } else {
            face.uv_loops.clone()
        };
        // The inner skin sits against the outer normal, so the shell
        // grows downwards when `thickness` is positive.
        let inner_surface = offset_surface(&outer_surface, -thickness);

        let mut outer_loops: Vec<TrimLoop> = Vec::with_capacity(face.loops.len());
        let mut inner_loops: Vec<TrimLoop> = Vec::with_capacity(face.loops.len());
        let mut walls: Vec<BrepFace> = Vec::new();
        for (index, trim) in face.loops.iter().enumerate() {
            let edges = orient_loop(trim, &outer_surface, index == 0);
            let mut outer_edges: Vec<BrepEdge> = Vec::with_capacity(edges.len());
            let mut inner_edges: Vec<BrepEdge> = Vec::with_capacity(edges.len());
            for edge in &edges {
                if curve_is_degenerate(&edge.curve) {
                    continue;
                }
                let top = directed_curve(&edge.curve, edge.reversed);
                let bottom = offset_curve_onto(&top, &outer_surface, &inner_surface);
                let wall = ruled_wall(&top, &bottom)?;
                let top_start = top.start_point();
                let top_end = top.end_point();
                let bottom_start = bottom.start_point();
                let bottom_end = bottom.end_point();
                // Wall loop follows the wall's own (u, v) orientation:
                // v = 0 is the inner curve, v = 1 the outer one.
                walls.push(BrepFace {
                    surface: wall,
                    loops: vec![TrimLoop {
                        edges: vec![
                            BrepEdge {
                                curve: bottom.clone(),
                                reversed: false,
                            },
                            BrepEdge {
                                curve: line_curve(bottom_end, top_end),
                                reversed: false,
                            },
                            BrepEdge {
                                curve: top.clone(),
                                reversed: true,
                            },
                            BrepEdge {
                                curve: line_curve(top_start, bottom_start),
                                reversed: false,
                            },
                        ],
                        closed: true,
                    }],
                    reversed: false,
                    uv_loops: vec![vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]]],
                });
                outer_edges.push(BrepEdge {
                    curve: top,
                    reversed: false,
                });
                inner_edges.push(BrepEdge {
                    curve: bottom,
                    reversed: false,
                });
            }
            outer_loops.push(TrimLoop {
                edges: outer_edges,
                closed: true,
            });
            // The inner skin is reversed, so its loop runs backwards.
            inner_edges.reverse();
            for edge in &mut inner_edges {
                edge.reversed = !edge.reversed;
            }
            inner_loops.push(TrimLoop {
                edges: inner_edges,
                closed: true,
            });
        }

        let mut faces = vec![
            BrepFace {
                surface: outer_surface,
                loops: outer_loops,
                reversed: false,
                uv_loops: uv_loops.clone(),
            },
            BrepFace {
                surface: inner_surface,
                loops: inner_loops,
                reversed: true,
                uv_loops,
            },
        ];
        faces.extend(walls);

        Ok(Self {
            name: name.into(),
            faces,
            closed: true,
        })
    }
    /// The face surfaces (honouring each face's `reversed` flag).
    pub fn explode(&self) -> Vec<NurbsSurface> {
        self.faces.iter().map(face_surface).collect()
    }

    pub fn tessellate(&self, u_steps: usize, v_steps: usize) -> TriMesh {
        let mut mesh = TriMesh::new(self.name.clone());
        for face in &self.faces {
            let part = face.tessellate(u_steps, v_steps, &self.name);
            mesh.merge(&part);
        }
        mesh
    }

    /// UV structure lines of every face.
    pub fn isocurves(&self, density: usize) -> Vec<tomo_geom::Curve> {
        let lines = density.max(1);
        let samples = (density.saturating_mul(8)).max(16);
        let mut curves = Vec::new();
        for face in &self.faces {
            curves.extend(face_surface(face).isocurves(lines, lines, samples));
        }
        curves
    }

    /// Maps a surface transform and the matching curve transform over
    /// every face: surfaces and every `BrepEdge` curve inside the
    /// trim loops move together, and parameter-space `uv_loops` are
    /// carried over untouched (a rigid or scaling transform does not
    /// change surface parameters).
    fn map_faces(
        &self,
        transform: impl Fn(&NurbsSurface) -> NurbsSurface,
        transform_curve: impl Fn(&NurbsCurve) -> NurbsCurve,
    ) -> Self {
        Self {
            name: self.name.clone(),
            faces: self
                .faces
                .iter()
                .map(|face| BrepFace {
                    surface: transform(&face.surface),
                    loops: face
                        .loops
                        .iter()
                        .map(|l| TrimLoop {
                            closed: l.closed,
                            edges: l
                                .edges
                                .iter()
                                .map(|edge| BrepEdge {
                                    curve: transform_curve(&edge.curve),
                                    reversed: edge.reversed,
                                })
                                .collect(),
                        })
                        .collect(),
                    reversed: face.reversed,
                    uv_loops: face.uv_loops.clone(),
                })
                .collect(),
            closed: self.closed,
        }
    }

    pub fn translate(&self, offset: Vec3) -> Self {
        self.map_faces(
            |surface| surface.translate(offset),
            |curve| curve.translate(offset),
        )
    }

    pub fn rotate_axis(&self, origin: Vec3, axis: Vec3, angle_deg: f64) -> Self {
        self.map_faces(
            |surface| surface.rotate_axis(origin, axis, angle_deg),
            |curve| curve.rotate_axis(origin, axis, angle_deg),
        )
    }

    pub fn scale(&self, factor: Vec3, center: Vec3) -> Self {
        self.map_faces(
            |surface| surface.scale(factor, center),
            |curve| curve.scale(factor, center),
        )
    }

    /// Signed volume; NaN for open joins and proven invalid shells.
    /// Legacy analytic constructors can still return a tessellation
    /// estimate. For quantities, require `check_shell` to return Valid.
    pub fn volume(&self) -> f64 {
        if !self.closed {
            return f64::NAN;
        }
        match self.check_shell(1e-9) {
            ShellCheck::Valid { volume } => return volume,
            ShellCheck::Invalid { .. } => return f64::NAN,
            ShellCheck::Unknown { .. } => {}
        }
        let mesh = self.tessellate(24, 24);
        let mut volume = 0.0;
        for tri in mesh.indices.chunks_exact(3) {
            let a = Vec3::from_f32(mesh.positions[tri[0] as usize]);
            let b = Vec3::from_f32(mesh.positions[tri[1] as usize]);
            let c = Vec3::from_f32(mesh.positions[tri[2] as usize]);
            volume += a.dot(b.cross(c)) / 6.0;
        }
        volume
    }

    /// Bounding box sampled densely from the exact face surfaces
    /// (33x33 samples per face, hitting segment boundaries and poles).
    pub fn bounding_box(&self) -> BoundingBox {
        let mut bbox = BoundingBox::empty();
        let steps = 32usize;
        for face in &self.faces {
            let surface = face_surface(face);
            let (u0, u1) = surface.domain_u();
            let (v0, v1) = surface.domain_v();
            for i in 0..=steps {
                let u = u0 + (u1 - u0) * i as f64 / steps as f64;
                for j in 0..=steps {
                    let v = v0 + (v1 - v0) * j as f64 / steps as f64;
                    bbox.expand(surface.evaluate(u, v));
                }
            }
        }
        bbox
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_vec_close(actual: Vec3, expected: Vec3, tol: f64) {
        assert!(
            (actual.x - expected.x).abs() < tol
                && (actual.y - expected.y).abs() < tol
                && (actual.z - expected.z).abs() < tol,
            "expected {expected:?}, got {actual:?}"
        );
    }

    fn mesh_volume(mesh: &TriMesh) -> f64 {
        let mut volume = 0.0;
        for tri in mesh.indices.chunks_exact(3) {
            let a = Vec3::from_f32(mesh.positions[tri[0] as usize]);
            let b = Vec3::from_f32(mesh.positions[tri[1] as usize]);
            let c = Vec3::from_f32(mesh.positions[tri[2] as usize]);
            volume += a.dot(b.cross(c)) / 6.0;
        }
        volume
    }

    #[test]
    fn box_solid_has_six_faces_and_correct_volume() {
        let solid = BrepSolid::box_solid(Vec3::zero(), 2.0, 3.0, 4.0);
        assert!(solid.closed);
        assert_eq!(solid.faces.len(), 6);
        assert_eq!(solid.explode().len(), 6);
        for face in &solid.faces {
            assert_eq!(face.loops.len(), 1);
            assert_eq!(face.loops[0].edges.len(), 4);
            assert!(face.loops[0].points().len() >= 4);
        }
        let bbox = solid.bounding_box();
        assert_vec_close(bbox.min, Vec3::new(-1.0, -1.5, -2.0), 1e-9);
        assert_vec_close(bbox.max, Vec3::new(1.0, 1.5, 2.0), 1e-9);
        let volume = mesh_volume(&solid.tessellate(2, 2));
        assert!((volume - 24.0).abs() < 1e-3, "volume {volume}");
        assert!(volume > 0.0);
    }

    #[test]
    fn cylinder_radius_is_exact_and_volume_matches() {
        let base = Vec3::new(1.0, 2.0, 3.0);
        let solid = BrepSolid::cylinder(base, 2.0, 5.0);
        assert_eq!(solid.faces.len(), 3);
        let lateral = &solid.faces[0].surface;
        for i in 0..=8 {
            for j in 0..=24 {
                let p = lateral.evaluate(i as f64 / 8.0, j as f64 / 24.0);
                let radius = ((p.x - 1.0).powi(2) + (p.y - 2.0).powi(2)).sqrt();
                assert!((radius - 2.0).abs() < 1e-9, "radius {radius} at {p:?}");
                assert!(p.z >= 3.0 - 1e-9 && p.z <= 8.0 + 1e-9);
            }
        }
        let expected = std::f64::consts::PI * 4.0 * 5.0;
        let volume = mesh_volume(&solid.tessellate(48, 48));
        assert!(
            (volume - expected).abs() / expected < 0.01,
            "volume {volume}, expected {expected}"
        );
        let bbox = solid.bounding_box();
        assert_vec_close(bbox.min, Vec3::new(-1.0, 0.0, 3.0), 1e-6);
        assert_vec_close(bbox.max, Vec3::new(3.0, 4.0, 8.0), 1e-6);
    }

    #[test]
    fn sphere_radius_is_exact_everywhere() {
        let centre = Vec3::new(1.0, -2.0, 0.5);
        let solid = BrepSolid::sphere(centre, 3.0);
        assert_eq!(solid.faces.len(), 1);
        assert!(solid.closed);
        let surface = &solid.faces[0].surface;
        for i in 0..=16 {
            for j in 0..=24 {
                let p = surface.evaluate(i as f64 / 16.0, j as f64 / 24.0);
                let distance = p.sub(centre).length();
                assert!(
                    (distance - 3.0).abs() < 1e-9,
                    "distance {distance} at {p:?}"
                );
            }
        }
        let bbox = solid.bounding_box();
        assert_vec_close(bbox.min, Vec3::new(-2.0, -5.0, -2.5), 1e-6);
        assert_vec_close(bbox.max, Vec3::new(4.0, 1.0, 3.5), 1e-6);
        let expected = 4.0 / 3.0 * std::f64::consts::PI * 27.0;
        let volume = mesh_volume(&solid.tessellate(36, 36));
        assert!(
            (volume - expected).abs() / expected < 0.02,
            "volume {volume}, expected {expected}"
        );
        assert!(volume > 0.0);
    }

    #[test]
    fn cone_apex_and_base_and_volume() {
        let solid = BrepSolid::cone(Vec3::zero(), 2.0, 6.0);
        assert_eq!(solid.faces.len(), 2);
        let lateral = &solid.faces[0].surface;
        for v in [0.0, 0.3, 0.75, 1.0] {
            assert_vec_close(
                lateral.evaluate(1.0, v),
                Vec3::new(0.0, 0.0, 6.0),
                1e-12,
            );
            let base_point = lateral.evaluate(0.0, v);
            let radius = (base_point.x.powi(2) + base_point.y.powi(2)).sqrt();
            assert!((radius - 2.0).abs() < 1e-9);
        }
        let expected = std::f64::consts::PI * 4.0 * 6.0 / 3.0;
        let volume = mesh_volume(&solid.tessellate(6, 48));
        assert!(
            (volume - expected).abs() / expected < 0.02,
            "volume {volume}, expected {expected}"
        );
    }

    #[test]
    fn torus_tube_radius_is_exact() {
        let centre = Vec3::new(0.0, 0.0, 1.0);
        let solid = BrepSolid::torus(centre, 3.0, 1.0);
        assert_eq!(solid.faces.len(), 1);
        let surface = &solid.faces[0].surface;
        for i in 0..=16 {
            for j in 0..=24 {
                let p = surface.evaluate(i as f64 / 16.0, j as f64 / 24.0);
                let radial = ((p.x - centre.x).powi(2) + (p.y - centre.y).powi(2)).sqrt();
                let tube = ((radial - 3.0).powi(2) + (p.z - centre.z).powi(2)).sqrt();
                assert!((tube - 1.0).abs() < 1e-9, "tube radius {tube} at {p:?}");
            }
        }
        let bbox = solid.bounding_box();
        assert_vec_close(bbox.min, Vec3::new(-4.0, -4.0, 0.0), 1e-6);
        assert_vec_close(bbox.max, Vec3::new(4.0, 4.0, 2.0), 1e-6);
        let expected = 2.0 * std::f64::consts::PI.powi(2) * 3.0;
        let volume = mesh_volume(&solid.tessellate(48, 48));
        assert!(
            (volume - expected).abs() / expected < 0.02,
            "volume {volume}, expected {expected}"
        );
        assert!(volume > 0.0);
    }

    #[test]
    fn extrude_capped_rectangle_prism() {
        let rectangle = NurbsCurve {
            degree: 2,
            knots: vec![0.0, 0.0, 0.0, 0.25, 0.25, 0.5, 0.5, 0.75, 0.75, 1.0, 1.0, 1.0],
            control_points: circle_curve(
                Vec3::zero(),
                1.0,
                Vec3::new(2.0, 0.0, 0.0),
                Vec3::new(0.0, 3.0, 0.0),
            )
            .control_points,
            closed: true,
        };
        let solid = BrepSolid::extrude_capped(&rectangle, Vec3::new(0.0, 0.0, 4.0));
        assert_eq!(solid.faces.len(), 3);
        assert_eq!(solid.explode().len(), 3);
        // Ellipse area pi*2*3 extruded by 4.
        let expected = std::f64::consts::PI * 2.0 * 3.0 * 4.0;
        let volume = mesh_volume(&solid.tessellate(48, 48));
        assert!(
            (volume - expected).abs() / expected < 0.01,
            "volume {volume}, expected {expected}"
        );
        assert!(volume > 0.0);
    }

    #[test]
    fn extrude_capped_rational_circle_keeps_the_translated_top_rim() {
        let centre = Vec3::new(3.0, -2.0, 5.0);
        let radius = 2.0;
        let dir = Vec3::new(1.25, -0.75, 4.0);
        let profile = circle_curve(centre, radius, Vec3::unit_x(), Vec3::unit_y());
        let solid = BrepSolid::extrude_capped(&profile, dir);
        let top = &solid.faces[2];
        let side = &solid.faces[0];
        assert_eq!(top.surface.degree_u, profile.degree);
        assert_eq!(top.surface.knots_u, profile.knots);

        // The end cap itself must be planar, not a fan sloping from the
        // translated center down to the original base rim.
        let top_z = centre.z + dir.z;
        for cp in &top.surface.control_points {
            assert!(
                (cp.pos.z - top_z).abs() < 1e-12,
                "top cap control point at z={}, expected {top_z}",
                cp.pos.z
            );
        }

        let expected = profile.translate(dir);
        fn rim_on<'a>(face: &'a BrepFace, expected: &NurbsCurve) -> &'a BrepEdge {
            face.loops[0]
                .edges
                .iter()
                .find(|edge| {
                    edge.curve.degree == expected.degree
                        && edge.curve.knots == expected.knots
                        && edge.curve.control_points == expected.control_points
                })
                .expect("missing exact translated rational rim")
        }
        let top_rim = rim_on(top, &expected);
        let side_rim = rim_on(side, &expected);
        assert_ne!(top_rim.reversed, side_rim.reversed);

        // Test non-knot parameters too: a polygonal substitute would not
        // stay on the circle after the oblique translation.
        for u in [0.031, 0.17, 0.43, 0.69, 0.94] {
            let p = top_rim.curve.evaluate(u);
            assert!((p.distance(centre.add(dir)) - radius).abs() < 1e-12);
            assert!((p.z - top_z).abs() < 1e-12);
        }
    }

    #[test]
    fn from_surface_and_join() {
        let surface = NurbsSurface::plane(Plane::xy(), 2.0, 2.0);
        let single = BrepSolid::from_surface(surface, "Sheet");
        assert_eq!(single.name, "Sheet");
        assert_eq!(single.faces.len(), 1);
        assert!(!single.closed);
        assert_eq!(single.explode().len(), 1);

        let boxed = BrepSolid::box_solid(Vec3::zero(), 1.0, 1.0, 1.0);
        let joined = BrepSolid::join(boxed.faces.clone(), "Joined");
        assert_eq!(joined.faces.len(), 6);
        assert!(joined.closed);
        assert_eq!(joined.name, "Joined");
    }

    #[test]
    fn brep_transforms_and_isocurves() {
        let solid = BrepSolid::box_solid(Vec3::zero(), 2.0, 4.0, 2.0);
        let moved = solid.translate(Vec3::new(10.0, 0.0, 0.0));
        let bbox = moved.bounding_box();
        assert_vec_close(bbox.min, Vec3::new(9.0, -2.0, -1.0), 1e-9);

        let rotated = solid.rotate_axis(Vec3::zero(), Vec3::unit_z(), 90.0);
        let bbox = rotated.bounding_box();
        assert_vec_close(bbox.min, Vec3::new(-2.0, -1.0, -1.0), 1e-9);
        assert_vec_close(bbox.max, Vec3::new(2.0, 1.0, 1.0), 1e-9);

        let scaled = solid.scale(Vec3::new(2.0, 1.0, 1.0), Vec3::zero());
        let bbox = scaled.bounding_box();
        assert!((bbox.min.x + 2.0).abs() < 1e-9);
        assert!((bbox.max.x - 2.0).abs() < 1e-9);

        let curves = solid.isocurves(3);
        assert!(!curves.is_empty());
        assert!(curves.iter().all(|curve| curve.points.len() >= 2));
        // Original is untouched by the transforming constructors.
        let original = solid.bounding_box();
        assert_vec_close(original.min, Vec3::new(-1.0, -2.0, -1.0), 1e-9);
    }

    #[test]
    fn trim_loop_points_follow_edges() {
        let solid = BrepSolid::box_solid(Vec3::zero(), 2.0, 2.0, 2.0);
        let top = &solid.faces[0];
        let points = top.loops[0].points();
        assert!(!points.is_empty());
        for point in &points {
            assert!((point.z - 1.0).abs() < 1e-12, "top loop point {point:?}");
        }
        let first_edge = &top.loops[0].edges[0];
        assert!(first_edge.start().distance(*points.first().unwrap()) < 1e-9);
    }

    #[test]
    fn project_curve_pulls_curve_onto_surface() {
        let surface = NurbsSurface::plane(Plane::xy(), 10.0, 10.0);
        // A circle floating half a unit above the plane: pulling it
        // onto the surface must land on the flat circle of radius 2.
        let circle = circle_curve(
            Vec3::new(0.0, 0.0, 0.5),
            2.0,
            Vec3::unit_x(),
            Vec3::unit_y(),
        );
        let (uv, pulled) = project_curve_to_surface_uv(&surface, &circle, 16);
        assert_eq!(uv.len(), 16);
        for &[u, v] in &uv {
            assert!(u > 0.0 && u < 1.0 && v > 0.0 && v < 1.0, "uv ({u}, {v})");
            let radius = ((u - 0.5).powi(2) + (v - 0.5).powi(2)).sqrt();
            assert!((radius - 0.2).abs() < 1e-6, "uv radius {radius}");
        }
        assert!(pulled.closed);
        let (a, b) = pulled.domain();
        for i in 0..=64 {
            let t = a + (b - a) * i as f64 / 64.0;
            let p = pulled.evaluate(t);
            assert!(p.z.abs() < 1e-9, "pulled point off the plane: {p:?}");
            let radius = (p.x.powi(2) + p.y.powi(2)).sqrt();
            assert!((radius - 2.0).abs() < 5e-3, "pulled radius {radius}");
        }
    }

    #[test]
    fn trimmed_face_splits_closed_loops_and_keeps_uv() {
        let surface = NurbsSurface::plane(Plane::xy(), 10.0, 10.0);
        let outer = circle_curve(Vec3::zero(), 2.0, Vec3::unit_x(), Vec3::unit_y());
        let hole = circle_curve(
            Vec3::new(0.8, 0.0, 0.0),
            0.4,
            Vec3::unit_x(),
            Vec3::unit_y(),
        );
        let face = BrepFace::trimmed(surface, Some(&outer), &[hole], 24).unwrap();
        assert!(!face.reversed);
        assert_eq!(face.loops.len(), 2);
        assert_eq!(face.uv_loops.len(), 2);

        let outer_loop = &face.loops[0];
        assert!(outer_loop.closed);
        assert_eq!(outer_loop.edges.len(), 2);
        // The two halves of the split circle chain end to start.
        let seam = outer_loop.edges[0].start();
        assert!(outer_loop.edges[0]
            .end()
            .distance(outer_loop.edges[1].start())
            < 1e-9);
        assert!(outer_loop.edges[1].end().distance(seam) < 1e-9);
        for point in outer_loop.points() {
            assert!(point.z.abs() < 1e-9, "outer point off plane: {point:?}");
            let radius = (point.x.powi(2) + point.y.powi(2)).sqrt();
            assert!((radius - 2.0).abs() < 5e-3, "outer radius {radius}");
        }

        let hole_loop = &face.loops[1];
        assert_eq!(hole_loop.edges.len(), 2);
        for point in hole_loop.points() {
            let radius = ((point.x - 0.8).powi(2) + point.y.powi(2)).sqrt();
            assert!((radius - 0.4).abs() < 5e-3, "hole radius {radius}");
        }

        // UV polygons: radius 2 -> 0.2, hole radius 0.4 -> 0.04.
        assert_eq!(face.uv_loops[0].len(), 24);
        for &[u, v] in &face.uv_loops[0] {
            let radius = ((u - 0.5).powi(2) + (v - 0.5).powi(2)).sqrt();
            assert!((radius - 0.2).abs() < 1e-6);
        }
        assert_eq!(face.uv_loops[1].len(), 24);
        for &[u, v] in &face.uv_loops[1] {
            let radius = ((u - 0.58).powi(2) + (v - 0.5).powi(2)).sqrt();
            assert!((radius - 0.04).abs() < 1e-6, "hole uv radius {radius}");
        }
    }

    #[test]
    fn trimmed_face_without_outer_keeps_full_domain() {
        let surface = NurbsSurface::plane(Plane::xy(), 10.0, 10.0);
        let hole = circle_curve(Vec3::zero(), 1.0, Vec3::unit_x(), Vec3::unit_y());
        let face = BrepFace::trimmed(surface, None, &[hole], 24).unwrap();
        assert_eq!(face.loops.len(), 2);
        assert_eq!(face.uv_loops.len(), 2);
        // Natural boundary of the planar patch: four straight edges.
        assert_eq!(face.loops[0].edges.len(), 4);
        assert_eq!(
            face.uv_loops[0],
            vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]]
        );
        // The hole still trims the interior.
        assert_eq!(face.loops[1].edges.len(), 2);
        for &[u, v] in &face.uv_loops[1] {
            let radius = ((u - 0.5).powi(2) + (v - 0.5).powi(2)).sqrt();
            assert!((radius - 0.1).abs() < 1e-6);
        }
    }

    #[test]
    fn planar_trimmed_fits_exact_plane_with_margin() {
        let tilt = Vec3::new(
            0.0,
            std::f64::consts::FRAC_1_SQRT_2,
            std::f64::consts::FRAC_1_SQRT_2,
        );
        let centre = Vec3::new(1.0, 2.0, 3.0);
        let outer = circle_curve(centre, 2.0, Vec3::unit_x(), tilt);
        let hole_centre = centre.add(Vec3::new(0.5, 0.0, 0.0));
        let hole = circle_curve(hole_centre, 0.3, Vec3::unit_x(), tilt);
        let face = BrepFace::planar_trimmed(&outer, &[hole], 24).unwrap();

        // An exact degree-1 planar patch.
        assert_eq!(face.surface.degree_u, 1);
        assert_eq!(face.surface.degree_v, 1);
        let c00 = face.surface.evaluate(0.0, 0.0);
        let c10 = face.surface.evaluate(1.0, 0.0);
        let c01 = face.surface.evaluate(0.0, 1.0);
        let u_dir = c10.sub(c00);
        let v_dir = c01.sub(c00);
        let normal = u_dir.cross(v_dir).normalize();

        // The fitted plane is exactly the circle's plane.
        for point in sample_curve_points(&outer, 64) {
            assert!(
                point.sub(c00).dot(normal).abs() < 1e-9,
                "outer sample off the fitted plane: {point:?}"
            );
        }

        // Span 4 plus a 2% margin: 0.08 of slack on every side.
        let width = u_dir.length();
        let depth = v_dir.length();
        let patch_centre = c00.add(u_dir.scale(0.5)).add(v_dir.scale(0.5));
        let x_hat = u_dir.normalize();
        let y_hat = v_dir.normalize();
        let mut max_s = 0.0f64;
        let mut max_t = 0.0f64;
        for point in sample_curve_points(&outer, 64) {
            let d = point.sub(patch_centre);
            max_s = max_s.max(d.dot(x_hat).abs());
            max_t = max_t.max(d.dot(y_hat).abs());
        }
        assert!((width * 0.5 - max_s - 0.08).abs() < 1e-9);
        assert!((depth * 0.5 - max_t - 0.08).abs() < 1e-9);

        // Trim structure: outer and hole each split into two edges.
        assert_eq!(face.loops.len(), 2);
        assert_eq!(face.uv_loops.len(), 2);
        assert_eq!(face.loops[0].edges.len(), 2);
        assert_eq!(face.loops[1].edges.len(), 2);
        for point in face.loops[0].points() {
            assert!(point.sub(c00).dot(normal).abs() < 1e-9);
            let radius = point.sub(centre).length();
            assert!((radius - 2.0).abs() < 5e-3, "outer radius {radius}");
        }
        for point in face.loops[1].points() {
            let radius = point.sub(hole_centre).length();
            assert!((radius - 0.3).abs() < 5e-3, "hole radius {radius}");
        }
    }

    #[test]
    fn transforms_map_trim_edges_and_keep_uv_loops() {
        let surface = NurbsSurface::plane(Plane::xy(), 10.0, 10.0);
        let outer = circle_curve(Vec3::zero(), 2.0, Vec3::unit_x(), Vec3::unit_y());
        let face = BrepFace::trimmed(surface, Some(&outer), &[], 24).unwrap();
        let solid = BrepSolid {
            name: "Trimmed".to_string(),
            faces: vec![face],
            closed: false,
        };

        // Translation moves every trim edge with the face.
        let moved = solid.translate(Vec3::new(0.0, 0.0, 5.0));
        let moved_face = &moved.faces[0];
        assert_eq!(moved_face.loops.len(), 1);
        assert_eq!(moved_face.loops[0].edges.len(), 2);
        for point in moved_face.loops[0].points() {
            assert!((point.z - 5.0).abs() < 1e-9, "edge point {point:?}");
            let radius = (point.x.powi(2) + point.y.powi(2)).sqrt();
            assert!((radius - 2.0).abs() < 5e-3, "moved radius {radius}");
        }
        // Parameter-space trim polygons survive transforms untouched.
        assert_eq!(moved_face.uv_loops.len(), 1);
        assert_eq!(moved_face.uv_loops[0].len(), 24);
        for (&[mu, mv], &[ou, ov]) in moved_face
            .uv_loops[0]
            .iter()
            .zip(solid.faces[0].uv_loops[0].iter())
        {
            assert!((mu - ou).abs() < 1e-12 && (mv - ov).abs() < 1e-12);
        }

        // Rotation maps the trim curve too: still a circle in z = 0.
        let rotated = solid.rotate_axis(Vec3::zero(), Vec3::unit_z(), 90.0);
        for point in rotated.faces[0].loops[0].points() {
            assert!(point.z.abs() < 1e-9);
            let radius = (point.x.powi(2) + point.y.powi(2)).sqrt();
            assert!((radius - 2.0).abs() < 5e-3, "rotated radius {radius}");
        }
        assert_eq!(rotated.faces[0].uv_loops.len(), 1);

        // Uniform scaling doubles the trim curve.
        let scaled = solid.scale(Vec3::new(2.0, 2.0, 2.0), Vec3::zero());
        for point in scaled.faces[0].loops[0].points() {
            let radius = (point.x.powi(2) + point.y.powi(2)).sqrt();
            assert!((radius - 4.0).abs() < 1.0e-2, "scaled radius {radius}");
        }
        assert_eq!(scaled.faces[0].uv_loops.len(), 1);
        assert_eq!(scaled.faces[0].uv_loops[0].len(), 24);
    }

    #[test]
    fn trimmed_face_excludes_hole_triangles() {
        let surface = NurbsSurface::plane(Plane::xy(), 10.0, 10.0);
        let outer = circle_curve(Vec3::zero(), 4.0, Vec3::unit_x(), Vec3::unit_y());
        let hole = circle_curve(Vec3::zero(), 1.5, Vec3::unit_x(), Vec3::unit_y());
        let face = BrepFace::trimmed(surface, Some(&outer), &[hole], 48).unwrap();
        assert_eq!(face.uv_loops.len(), 2);

        let mesh = face.tessellate(8, 8, "Trimmed");
        assert!(!mesh.indices.is_empty(), "trimmed face produced no triangles");
        assert_eq!(mesh.positions.len(), mesh.normals.len());
        // Every mesh vertex lies on the plane and inside the outer
        // circle; no triangle centroid falls inside the hole.
        for position in &mesh.positions {
            let point = Vec3::from_f32(*position);
            assert!(point.z.abs() < 1e-6, "vertex off the plane: {point:?}");
            let radius = (point.x.powi(2) + point.y.powi(2)).sqrt();
            assert!(radius < 4.0 + 1e-4, "vertex outside the outer loop: {radius}");
        }
        for tri in mesh.indices.chunks_exact(3) {
            let a = Vec3::from_f32(mesh.positions[tri[0] as usize]);
            let b = Vec3::from_f32(mesh.positions[tri[1] as usize]);
            let c = Vec3::from_f32(mesh.positions[tri[2] as usize]);
            let centroid = a.add(b).add(c).scale(1.0 / 3.0);
            let radius = (centroid.x.powi(2) + centroid.y.powi(2)).sqrt();
            assert!(radius > 1.5 - 0.15, "triangle centroid inside the hole: {radius}");
        }
        // The mesh covers the annulus but not the hole.
        let area: f64 = mesh
            .indices
            .chunks_exact(3)
            .map(|tri| {
                let a = Vec3::from_f32(mesh.positions[tri[0] as usize]);
                let b = Vec3::from_f32(mesh.positions[tri[1] as usize]);
                let c = Vec3::from_f32(mesh.positions[tri[2] as usize]);
                b.sub(a).cross(c.sub(a)).length() * 0.5
            })
            .sum();
        let annulus = std::f64::consts::PI * (16.0 - 2.25);
        assert!(
            (area - annulus).abs() / annulus < 0.03,
            "trimmed area {area}, expected {annulus}"
        );
    }

    #[test]
    fn planar_trimmed_with_hole() {
        // A tilted plane through (1, 2, 3) with normal (0, 0, 1) would
        // be trivial; use an oblique frame instead so the fit matters.
        let normal = Vec3::new(1.0, 1.0, 1.0).normalize();
        let frame = Plane::from_origin_normal(Vec3::new(1.0, 2.0, 3.0), normal);
        let outer = circle_curve(frame.origin, 2.0, frame.x_axis, frame.y_axis);
        let hole = circle_curve(
            frame.origin.add(frame.x_axis.scale(0.7)),
            0.5,
            frame.x_axis,
            frame.y_axis,
        );
        let face = BrepFace::planar_trimmed(&outer, &[hole], 32).unwrap();
        assert_eq!(face.loops.len(), 2);
        assert_eq!(face.uv_loops.len(), 2);
        assert_eq!(face.loops[0].edges.len(), 2, "closed outer loop splits in two");
        assert_eq!(face.loops[1].edges.len(), 2, "closed hole loop splits in two");

        // The fitted surface is planar and contains every trim point.
        let surface = &face.surface;
        for trim in &face.loops {
            for point in trim.points() {
                let distance = point.sub(frame.origin).dot(normal);
                assert!(distance.abs() < 1e-9, "trim point off the plane: {distance}");
                let (u, v, _, gap) = surface.closest_uv(point);
                assert!(gap < 1e-9, "trim point off the surface: {gap} at ({u}, {v})");
            }
        }

        // The hole really is cut out of the tessellation.
        let mesh = face.tessellate(8, 8, "Planar");
        let hole_centre = frame.origin.add(frame.x_axis.scale(0.7));
        for tri in mesh.indices.chunks_exact(3) {
            let a = Vec3::from_f32(mesh.positions[tri[0] as usize]);
            let b = Vec3::from_f32(mesh.positions[tri[1] as usize]);
            let c = Vec3::from_f32(mesh.positions[tri[2] as usize]);
            let centroid = a.add(b).add(c).scale(1.0 / 3.0);
            assert!(
                centroid.sub(hole_centre).length() > 0.5 - 0.08,
                "triangle centroid inside the hole"
            );
        }
    }

    #[test]
    fn offset_trimmed_shell_is_closed_nurbs() {
        let surface = NurbsSurface::plane(Plane::xy(), 10.0, 10.0);
        let outer = circle_curve(Vec3::zero(), 3.0, Vec3::unit_x(), Vec3::unit_y());
        let hole = circle_curve(Vec3::zero(), 1.0, Vec3::unit_x(), Vec3::unit_y());
        let face = BrepFace::trimmed(surface, Some(&outer), &[hole], 32).unwrap();

        let shell = BrepSolid::offset_trimmed_shell(&face, 0.5, "Shell").unwrap();
        assert!(shell.closed);
        // Outer skin, inner skin, and one wall per loop edge (both
        // loops split into two edges).
        assert_eq!(shell.faces.len(), 2 + 4);
        for wall in &shell.faces {
            assert!(!wall.surface.control_points.is_empty());
            assert!(crate::basis::validate_knots(
                wall.surface.num_u,
                wall.surface.degree_u,
                &wall.surface.knots_u
            )
            .is_ok());
            assert!(crate::basis::validate_knots(
                wall.surface.num_v,
                wall.surface.degree_v,
                &wall.surface.knots_v
            )
            .is_ok());
        }

        // Every wall is an exact ruled surface: v = 0 lies on the
        // outer skin and v = 1 on the offset skin.
        let outer_skin = &shell.faces[0].surface;
        let inner_skin = face_surface(&shell.faces[1]);
        assert!(shell.faces[1].reversed, "inner skin is the reversed offset surface");
        for wall in &shell.faces[2..] {
            let wall_surface = face_surface(wall);
            let (u0, u1) = wall_surface.domain_u();
            for i in 0..=16 {
                let u = u0 + (u1 - u0) * i as f64 / 16.0;
                let top = wall_surface.evaluate(u, 1.0);
                let bottom = wall_surface.evaluate(u, 0.0);
                let (du, dv, _, gap_top) = outer_skin.closest_uv(top);
                let (eu, ev, _, gap_bottom) = inner_skin.closest_uv(bottom);
                assert!(gap_top < 1e-9, "wall top off the outer skin: {gap_top} at ({du}, {dv})");
                assert!(
                    gap_bottom < 1e-9,
                    "wall bottom off the inner skin: {gap_bottom} at ({eu}, {ev})"
                );
            }
        }

        // The shell encloses the offset volume of the annulus.
        let volume = mesh_volume(&shell.tessellate(16, 16));
        let expected = std::f64::consts::PI * (9.0 - 1.0) * 0.5;
        assert!(
            (volume.abs() - expected).abs() / expected < 0.05,
            "shell volume {volume}, expected {expected}"
        );
    }

    #[test]
    fn translate_preserves_trim_loops() {
        let surface = NurbsSurface::plane(Plane::xy(), 10.0, 10.0);
        let outer = circle_curve(Vec3::zero(), 2.0, Vec3::unit_x(), Vec3::unit_y());
        let hole = circle_curve(
            Vec3::new(0.5, 0.0, 0.0),
            0.4,
            Vec3::unit_x(),
            Vec3::unit_y(),
        );
        let face = BrepFace::trimmed(surface, Some(&outer), &[hole], 24).unwrap();
        let solid = BrepSolid {
            name: "Trimmed".to_string(),
            faces: vec![face],
            closed: false,
        };
        let offset = Vec3::new(3.0, -4.0, 5.0);
        let moved = solid.translate(offset);

        assert_eq!(moved.faces.len(), 1);
        let moved_face = &moved.faces[0];
        assert_eq!(moved_face.loops.len(), solid.faces[0].loops.len());
        assert_eq!(moved_face.uv_loops.len(), solid.faces[0].uv_loops.len());
        for (index, trim) in moved_face.loops.iter().enumerate() {
            let original = &solid.faces[0].loops[index];
            assert_eq!(trim.edges.len(), original.edges.len());
            assert_eq!(trim.closed, original.closed);
            for (edge, source) in trim.edges.iter().zip(original.edges.iter()) {
                assert_eq!(edge.reversed, source.reversed);
                assert_eq!(edge.curve.control_points.len(), source.curve.control_points.len());
                assert_eq!(edge.curve.knots, source.curve.knots);
                for (moved_cp, source_cp) in edge
                    .curve
                    .control_points
                    .iter()
                    .zip(source.curve.control_points.iter())
                {
                    assert_vec_close(moved_cp.pos, source_cp.pos.add(offset), 1e-9);
                }
            }
            // UV polygons are parameter-space and must not move.
            assert_eq!(trim.edges.len(), 2, "closed loops stay split in two edges");
        }
        for (moved_uv, source_uv) in moved_face.uv_loops.iter().zip(solid.faces[0].uv_loops.iter()) {
            assert_eq!(moved_uv.len(), source_uv.len());
            for (&[mu, mv], &[su, sv]) in moved_uv.iter().zip(source_uv.iter()) {
                assert!((mu - su).abs() < 1e-12 && (mv - sv).abs() < 1e-12);
            }
        }
        // The transformed solid still tessellates inside its trims.
        let mesh = moved.tessellate(8, 8);
        for position in &mesh.positions {
            let point = Vec3::from_f32(*position).sub(offset);
            let radius = (point.x.powi(2) + point.y.powi(2)).sqrt();
            assert!(radius < 2.0 + 1e-4, "vertex outside the translated outer loop");
        }
    }
}
