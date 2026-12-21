//! Certified body-local planar sections. No rendering/tessellation fallback.
use super::projection::{Dyadic, ProjectionFrame, ProjectionView};
use super::*;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use tomo_geom::{Plane, Vec3};
const UNIT: ParameterRange = ParameterRange { min: 0., max: 1. };
type R<T> = Result<T, BrepV2Error>;
pub mod background;
mod curved;
mod directional_hatch;
pub mod hatch;
mod mixed_background;
mod oblique;
mod rational_roof;
mod round_void;
mod tilted_roof;
fn bad(s: &str) -> BrepV2Error {
    BrepV2Error::UnsupportedGeometry {
        operation: "section",
        reason: s.into(),
    }
}
fn deg(s: &str) -> BrepV2Error {
    BrepV2Error::UnsupportedDegeneracy {
        operation: "section",
        reason: s.into(),
    }
}
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SectionSegment {
    pub(super) curve: Curve3D,
    pub(super) domain: ParameterRange,
    pub(super) orientation: Orientation,
    pub(super) face: FaceId,
    pub(super) source_edges: Vec<EdgeId>,
}
impl SectionSegment {
    pub fn curve(&self) -> &Curve3D {
        &self.curve
    }
    pub fn domain(&self) -> ParameterRange {
        self.domain
    }
    pub fn orientation(&self) -> Orientation {
        self.orientation
    }
    pub fn face(&self) -> &FaceId {
        &self.face
    }
    /// Original boundary masters intersected by this section segment.
    /// A periodic circle can name its seam without that seam fixing the returned phase.
    pub fn source_edges(&self) -> &[EdgeId] {
        &self.source_edges
    }
}
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SectionLoop {
    pub(super) segments: Vec<SectionSegment>,
    pub(super) signed_area_m2: f64,
    pub(super) nesting_depth: usize,
}
impl SectionLoop {
    pub fn segments(&self) -> &[SectionSegment] {
        &self.segments
    }
    pub fn signed_area_m2(&self) -> f64 {
        self.signed_area_m2
    }
    pub fn nesting_depth(&self) -> usize {
        self.nesting_depth
    }
}
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SectionResult {
    pub(super) body: BodyId,
    pub(super) plane: Plane,
    pub(super) placement: RigidPlacement,
    pub(super) loops: Vec<SectionLoop>,
    pub(super) area_m2: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) affine_conic: Option<AffineSectionConic>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) area_bounds_m2: Option<[f64; 2]>,
}
/// Exact conjugate radii of a full affine conic, independent of display frame.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct AffineSectionConic {
    pub center: Vec3,
    pub cosine: Vec3,
    pub sine: Vec3,
}
impl SectionResult {
    pub fn body(&self) -> &BodyId {
        &self.body
    }
    pub fn plane(&self) -> Plane {
        self.plane
    }
    pub fn placement(&self) -> RigidPlacement {
        self.placement
    }
    pub fn loops(&self) -> &[SectionLoop] {
        &self.loops
    }
    pub fn area_bounds_m2(&self) -> Option<[f64; 2]> {
        self.area_bounds_m2
    }
    pub fn affine_conic(&self) -> Option<&AffineSectionConic> {
        self.affine_conic.as_ref()
    }
    pub fn area_m2(&self) -> f64 {
        self.area_m2
    }
}
fn chart(p: Plane) -> R<ProjectionFrame> {
    ProjectionFrame::new(ProjectionView::Custom {
        origin: p.origin,
        right: p.x_axis,
        up: p.y_axis,
        toward_viewer: p.normal,
    })
}
fn result(b: &BrepBodyV2, plane: Plane, loops: Vec<SectionLoop>, area_m2: f64) -> SectionResult {
    SectionResult {
        body: b.id.clone(),
        plane,
        placement: b.placement,
        loops,
        area_m2,
        affine_conic: None,
        area_bounds_m2: None,
    }
}
#[derive(Clone)]
struct Hit {
    p: Vec3,
    uv: [f64; 2],
}
#[derive(Clone)]
struct Link {
    from: EdgeId,
    to: EdgeId,
    face: FaceId,
}
fn exact_uv(frame: Plane, uv: [f64; 2], p: Vec3) -> R<bool> {
    for (o, x, y, q) in [
        (frame.origin.x, frame.x_axis.x, frame.y_axis.x, p.x),
        (frame.origin.y, frame.x_axis.y, frame.y_axis.y, p.y),
        (frame.origin.z, frame.x_axis.z, frame.y_axis.z, p.z),
    ] {
        let d = Dyadic::from_f64;
        if d(o)?
            .add(d(x)?.mul(d(uv[0])?)?)?
            .add(d(y)?.mul(d(uv[1])?)?)?
            .sub(d(q)?)?
            .significand
            != 0
        {
            return Ok(false);
        }
    }
    Ok(true)
}
fn planar_links(
    b: &BrepBodyV2,
    cut: Plane,
    t: f64,
) -> R<(
    ProjectionFrame,
    BTreeMap<EdgeId, Hit>,
    BTreeMap<EdgeId, Link>,
)> {
    if b.vertices.len() > 128
        || b.edges.len() > 384
        || b.faces.len() > 128
        || b.coedges.len() > 768
        || b.loops.len() > 256
        || b.shells.len() != 1
        || b.shells[0].kind != ShellKind::Outer
    {
        return Err(bad("section topology outside bounded closed family"));
    }
    validate::validate(b, t)?;
    let cardinal = |n: Vec3| {
        [
            Vec3::unit_x(),
            Vec3::unit_y(),
            Vec3::unit_z(),
            -Vec3::unit_x(),
            -Vec3::unit_y(),
            -Vec3::unit_z(),
        ]
        .contains(&n)
    };
    if !b
        .faces
        .iter()
        .all(|f| matches!(f.surface, Surface3D::Plane{frame} if cardinal(frame.normal)))
    {
        boolean::classify::CertifiedSolid::from_body(b, t)?;
    }
    let chart = chart(cut)?;
    let v: BTreeMap<_, _> = b
        .vertices
        .iter()
        .map(|v| (v.id.clone(), v.position))
        .collect();
    let edges: BTreeMap<_, _> = b.edges.iter().map(|e| (e.id.clone(), e)).collect();
    let loops: BTreeMap<_, _> = b.loops.iter().map(|l| (l.id.clone(), l)).collect();
    let uses: BTreeMap<_, _> = b.coedges.iter().map(|c| (c.id.clone(), c)).collect();
    if ![cut.origin, cut.normal, cut.x_axis, cut.y_axis]
        .into_iter()
        .all(edit::bounded_dyadic)
        || b.vertices.iter().any(|v| !edit::bounded_dyadic(v.position))
    {
        return Err(bad("section exact arithmetic exponent limit"));
    }
    // Chart verifies signs exactly; tolerance is measured in model units, not arbitrary chart depth.
    let norm = chart.axis_length_squared()[2].sqrt().next_up();
    let band = (t * norm).next_up();
    if !band.is_finite() || band <= 0. {
        return Err(bad("section chart metric range"));
    }
    let d: BTreeMap<_, _> = b
        .vertices
        .iter()
        .map(|v| {
            let depth = chart.project_point(v.position)?[2];
            if depth.abs() <= band {
                return Err(deg("cut meets or is unresolved near source vertex"));
            }
            Ok((v.id.clone(), depth))
        })
        .collect::<R<_>>()?;
    let mut hits = BTreeMap::new();
    for e in &b.edges {
        let (a, z) = (v[&e.start], v[&e.end]);
        if e.curve != (Curve3D::Line { start: a, end: z }) || e.domain != UNIT {
            return Err(bad("line master or domain mismatch"));
        }
        let (da, dz) = (d[&e.start], d[&e.end]);
        if da.signum() != dz.signum() {
            let p = edit::crossing_point(a, z, da, dz, cut)?;
            if ![(p.x, a.x, z.x), (p.y, a.y, z.y), (p.z, a.z, z.z)]
                .iter()
                .all(|&(p, a, z)| p >= a.min(z) && p <= a.max(z))
            {
                return Err(deg("section crossing outside source edge"));
            }
            let [u, w, depth] = chart.project_point(p)?;
            if depth != 0. {
                return Err(bad("nonzero exact section depth"));
            }
            hits.insert(e.id.clone(), Hit { p, uv: [u, w] });
        }
    }
    let mut next = BTreeMap::new();
    let mut incoming = BTreeSet::new();
    for f in &b.faces {
        let Surface3D::Plane { frame } = f.surface else {
            return Err(bad("curved support"));
        };
        // The authored support chart must itself be exactly orthogonal and right handed.
        self::chart(frame)?;
        let outer = f
            .outer_loop
            .as_ref()
            .ok_or_else(|| bad("missing face outer loop"))?;
        let mut face_hits: Vec<(EdgeId, bool)> = vec![];
        for l in std::iter::once(outer).chain(f.inner_loops.iter()) {
            for cid in &loops[l].coedges {
                let c = uses[cid];
                let e = edges[&c.edge];
                let (a, z) = if c.orientation == Orientation::Forward {
                    (&e.start, &e.end)
                } else {
                    (&e.end, &e.start)
                };
                let PCurve2D::Line { start, end, domain } = c.pcurve else {
                    return Err(bad("nonlinear face trim"));
                };
                if domain != UNIT || !exact_uv(frame, start, v[a])? || !exact_uv(frame, end, v[z])?
                {
                    return Err(bad("nonexact source planar trim"));
                }
                if hits.contains_key(&e.id) {
                    face_hits.push((e.id.clone(), d[a] > 0. && d[z] < 0.));
                }
            }
        }
        if face_hits.is_empty() {
            continue;
        }
        let u = hits[&face_hits[0].0].uv[0];
        let k = if face_hits.iter().any(|x| hits[&x.0].uv[0] != u) {
            0
        } else {
            1
        };
        face_hits.sort_by(|a, z| hits[&a.0].uv[k].total_cmp(&hits[&z.0].uv[k]));
        if face_hits.len() % 2 != 0
            || face_hits
                .windows(2)
                .any(|w| hits[&w[0].0].uv[k] == hits[&w[1].0].uv[k])
        {
            return Err(deg("ambiguous face section intervals"));
        }
        for p in face_hits.chunks_exact(2) {
            let (a, z) = (&p[0], &p[1]);
            if a.1 == z.1 {
                return Err(deg("face interval boundary senses disagree"));
            }
            let (from, to) = if a.1 { (&a.0, &z.0) } else { (&z.0, &a.0) };
            if !incoming.insert(to.clone())
                || next
                    .insert(
                        from.clone(),
                        Link {
                            from: from.clone(),
                            to: to.clone(),
                            face: f.id.clone(),
                        },
                    )
                    .is_some()
            {
                return Err(deg("branched section"));
            }
        }
    }
    if next.len() != hits.len() || incoming.len() != hits.len() {
        return Err(deg("open section"));
    }
    Ok((chart, hits, next))
}
fn trace(mut next: BTreeMap<EdgeId, Link>) -> R<Vec<Vec<Link>>> {
    let mut out = vec![];
    while let Some(start) = next.keys().next().cloned() {
        let mut ring = vec![];
        let mut at = start.clone();
        loop {
            let l = next.remove(&at).ok_or_else(|| deg("open section cycle"))?;
            at = l.to.clone();
            ring.push(l);
            if at == start {
                break;
            }
        }
        if ring.len() < 3 {
            return Err(deg("degenerate section loop"));
        }
        out.push(ring);
    }
    Ok(out)
}
type UV = [f64; 2];
type D = Dyadic;
fn orient(a: UV, b: UV, c: UV) -> R<i8> {
    let d = |v: f64| D::from_f64(v);
    let q = d(b[0])?
        .sub(d(a[0])?)?
        .mul(d(c[1])?.sub(d(a[1])?)?)?
        .sub(d(b[1])?.sub(d(a[1])?)?.mul(d(c[0])?.sub(d(a[0])?)?)?)?;
    Ok(q.significand.signum() as i8)
}
fn on(a: UV, b: UV, p: UV) -> R<bool> {
    Ok(orient(a, b, p)? == 0 && (0..2).all(|k| p[k] >= a[k].min(b[k]) && p[k] <= a[k].max(b[k])))
}
fn touch(a: UV, b: UV, c: UV, d: UV) -> R<bool> {
    let (x, y, z, w) = (
        orient(a, b, c)?,
        orient(a, b, d)?,
        orient(c, d, a)?,
        orient(c, d, b)?,
    );
    Ok(x * y < 0 && z * w < 0 || on(a, b, c)? || on(a, b, d)? || on(c, d, a)? || on(c, d, b)?)
}
fn inside(p: UV, q: &[UV]) -> R<bool> {
    let mut w = false;
    for i in 0..q.len() {
        let (a, b) = (q[i], q[(i + 1) % q.len()]);
        if on(a, b, p)? {
            return Err(deg("touching section rings"));
        }
        if a[1] <= p[1] && b[1] > p[1] && orient(a, b, p)? > 0
            || b[1] <= p[1] && a[1] > p[1] && orient(a, b, p)? < 0
        {
            w = !w;
        }
    }
    Ok(w)
}
fn loops_geometry(rings: &[Vec<UV>], chart: &ProjectionFrame) -> R<(Vec<(usize, f64)>, f64)> {
    let mut out = vec![];
    let lens = chart.axis_length_squared();
    let metric = lens[0].sqrt() * lens[1].sqrt();
    if !metric.is_finite() || metric <= 0. {
        return Err(bad("section chart metric overflow"));
    }
    let mut total = D::ZERO;
    for (i, p) in rings.iter().enumerate() {
        for j in 0..p.len() {
            let (a, b, c) = (p[j], p[(j + 1) % p.len()], p[(j + 2) % p.len()]);
            if a == b || on(a, b, c)? || on(b, c, a)? {
                return Err(deg("zero or reversing boundary"));
            }
            for (k, q) in rings.iter().enumerate().skip(i) {
                for l in 0..q.len() {
                    if i == k && (j == l || (j + 1) % p.len() == l || (l + 1) % p.len() == j) {
                        continue;
                    }
                    if touch(a, b, q[l], q[(l + 1) % q.len()])? {
                        return Err(deg("intersecting section boundaries"));
                    }
                }
            }
        }
        let mut depth = 0;
        for (k, q) in rings.iter().enumerate() {
            if i != k && inside(p[0], q)? {
                depth += 1;
            }
        }
        let d = |x: f64| D::from_f64(x);
        let mut sum = D::ZERO;
        for j in 0..p.len() {
            let (a, b) = (p[j], p[(j + 1) % p.len()]);
            let x = d(a[0])?.sub(d(p[0][0])?)?;
            let y = d(a[1])?.sub(d(p[0][1])?)?;
            let u = d(b[0])?.sub(d(p[0][0])?)?;
            let v = d(b[1])?.sub(d(p[0][1])?)?;
            sum = sum.add(x.mul(v)?.sub(y.mul(u)?)?)?;
        }
        if sum.significand == 0 || (sum.significand > 0) != (depth % 2 == 0) {
            return Err(deg("section winding/material nesting disagreement"));
        }
        let area = (0.5 * sum.to_f64()?) / metric;
        if !area.is_finite() || area == 0. || area.abs() > 1e8 {
            return Err(bad("unrepresentable physical section area"));
        }
        out.push((depth, area));
        total = total.add(sum)?;
    }
    let area = 0.5 * total.to_f64()? / metric;
    if !area.is_finite() || area < 0. || area > 1e8 {
        return Err(bad("section area budget"));
    }
    Ok((out, area))
}
/// Exact local section of a certified closed body. An empty result proves disjointness.
pub fn section_body(b: &BrepBodyV2, cut: Plane, t: f64) -> R<SectionResult> {
    if !t.is_finite() || t <= 0. {
        return Err(BrepV2Error::InvalidParameter {
            field: "tolerance",
            reason: "expected finite positive metres".into(),
        });
    }
    if b.vertices.len() > 128
        || b.edges.len() > 384
        || b.faces.len() > 128
        || b.coedges.len() > 768
        || b.loops.len() > 256
        || b.shells.len() != 1
        || b.shells[0].kind != ShellKind::Outer
    {
        return Err(bad("section topology outside bounded closed family"));
    }
    chart(cut)?;
    if let Some(section) = round_void::section(b, cut, t)? {
        return Ok(section);
    }
    if let Some(section) = oblique::section(b, cut, t)? {
        return Ok(section);
    }
    if let Some(section) = curved::section(b, cut, t)? {
        return Ok(section);
    }
    if let Some(section) = rational_roof::section(b, cut, t)? {
        return Ok(section);
    }
    if let Some(section) = curved::roof(b, cut, t)? {
        return Ok(section);
    }
    let (chart, hits, next) = planar_links(b, cut, t)?;
    let rings = trace(next)?;
    let uv: Vec<_> = rings
        .iter()
        .map(|r| r.iter().map(|l| hits[&l.from].uv).collect::<Vec<_>>())
        .collect();
    let (geometry, area) = loops_geometry(&uv, &chart)?;
    let loops = rings
        .into_iter()
        .zip(geometry)
        .map(|(r, (nesting_depth, signed_area_m2))| SectionLoop {
            nesting_depth,
            signed_area_m2,
            segments: r
                .into_iter()
                .map(|l| SectionSegment {
                    curve: Curve3D::Line {
                        start: hits[&l.from].p,
                        end: hits[&l.to].p,
                    },
                    domain: UNIT,
                    orientation: Orientation::Forward,
                    face: l.face,
                    source_edges: vec![l.from, l.to],
                })
                .collect(),
        })
        .collect();
    Ok(result(b, cut, loops, area))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_box_and_diagonal() {
        let b = primitives::create_box(
            BodyId("box".into()),
            RigidPlacement::try_from(Plane::xy()).unwrap(),
            8.,
            4.,
            3.,
        )
        .unwrap();
        let mut p = Plane::xy();
        p.origin.z = 1.;
        let s = section_body(&b, p, 1e-9).unwrap();
        assert_eq!(s.area_m2(), 32.);
        assert_eq!(s.loops()[0].segments().len(), 4);
        assert!(s.loops()[0]
            .segments()
            .iter()
            .all(|a| a.source_edges().len() == 2));
        let diag = Plane {
            origin: Vec3::new(1.5, 1.5, 0.),
            x_axis: Vec3::new(1., -1., 0.),
            y_axis: Vec3::unit_z(),
            normal: Vec3::new(-1., -1., 0.),
        };
        let s = section_body(&b, diag, 1e-9).unwrap();
        assert!((s.area_m2() - 9. * 2f64.sqrt()).abs() < 1e-10);
        p.origin.z = 5.;
        assert!(section_body(&b, p, 1e-9).unwrap().loops().is_empty());
        p.origin.z = 0.;
        assert!(section_body(&b, p, 1e-9).is_err());
    }
}
#[cfg(test)]
mod h2_tests {
    use super::*;
    use sweep_extrude::{PlanarProfile, ProfileSegment};
    fn ring(p: &[[f64; 2]]) -> Vec<ProfileSegment> {
        p.iter()
            .zip(p.iter().cycle().skip(1))
            .map(|(&start, &end)| ProfileSegment::Line { start, end })
            .collect()
    }
    #[test]
    fn real_wall_hole_and_hatch() {
        let pr = PlanarProfile {
            frame: Plane::xy(),
            outer: ring(&[[0., 0.], [8., 0.], [8., 6.], [0., 6.]]),
            holes: vec![ring(&[[2., 2.], [2., 4.], [6., 4.], [6., 2.]])],
        };
        let b = sweep_extrude::create_extrude_profile(
            BodyId("window".into()),
            &pr,
            Vec3::new(0., 0., 2.),
            1e-9,
        )
        .unwrap();
        let mut p = Plane::xy();
        p.origin.z = 1.;
        let s = section_body(&b, p, 1e-9).unwrap();
        assert_eq!(s.area_m2(), 40.);
        assert_eq!(s.loops().len(), 2);
        assert!(s
            .loops()
            .iter()
            .any(|r| r.nesting_depth() == 1 && r.signed_area_m2() == -8.));
        let lines = hatch::hatch_section(&s, 1., 0.5).unwrap();
        assert_eq!(lines.len(), 8);
        assert_eq!(
            lines.iter().map(|l| l.end[0] - l.start[0]).sum::<f64>(),
            40.
        );
        assert!(lines
            .iter()
            .filter(|l| l.start[1] > 2. && l.start[1] < 4.)
            .all(|l| l.end[0] <= 2. || l.start[0] >= 6.));
        assert!(hatch::hatch_section(&s, 1., 0.).is_err());
    }
    #[test]
    fn unrepresentable_crossing_and_large_placement() {
        let pose = RigidPlacement::try_from(Plane {
            origin: Vec3::new(1e8, 1e8, 1e7),
            ..Plane::xy()
        })
        .unwrap();
        let b = primitives::create_box(BodyId("survey-box".into()), pose, 8., 4., 4.).unwrap();
        let p = Plane {
            origin: Vec3::new(0., 1., 0.),
            x_axis: Vec3::new(1., -3., 0.),
            y_axis: Vec3::unit_z(),
            normal: Vec3::new(-3., -1., 0.),
        };
        assert!(section_body(&b, p, 1e-9).is_err());
        let p = Plane {
            origin: Vec3::new(0., 0., 2.),
            ..Plane::xy()
        };
        let s = section_body(&b, p, 1e-9).unwrap();
        assert_eq!(s.placement(), pose);
        assert_eq!(s.area_m2(), 32.);
        let spec = hatch::HatchSpec {
            spacing_m: 1.,
            phase_m: 0.5,
            angle_deg: 90,
            cross: true,
        };
        let h = hatch::hatch_with_spec(&s, spec).unwrap();
        assert_eq!(h.len(), 12);
        assert!(h.iter().any(|s| s.start[0] == s.end[0]));
        assert!(h.iter().any(|s| s.start[1] == s.end[1]));
        assert!(hatch::hatch_with_spec(
            &s,
            hatch::HatchSpec {
                angle_deg: 45,
                ..spec
            }
        )
        .is_err());
    }
    #[test]
    fn canonical_cylinder_sphere() {
        let r = RigidPlacement::try_from(Plane::xy()).unwrap();
        let c = primitives::create_cylinder(BodyId("cyl".into()), r, 5., 10.).unwrap();
        let mut p = Plane::xy();
        p.origin.z = 4.;
        let s = section_body(&c, p, 1e-9).unwrap();
        assert!((s.area_m2() - 25. * std::f64::consts::PI).abs() < 1e-10);
        assert!(matches!(
            s.loops()[0].segments()[0].curve(),
            Curve3D::Circle { radius: 5., .. }
        ));
        assert!(hatch::hatch_section(&s, 1., 0.5).is_err());
        let b = primitives::create_sphere(BodyId("sphere".into()), r, 5.).unwrap();
        p.origin.z = 3.;
        let s = section_body(&b, p, 1e-9).unwrap();
        assert!(matches!(
            s.loops()[0].segments()[0].curve(),
            Curve3D::Circle { radius: 4., .. }
        ));
        p.origin.z = 5.;
        assert!(section_body(&b, p, 1e-9).is_err());
    }
    #[test]
    fn canonical_cone_cut() {
        let r = RigidPlacement::try_from(Plane::xy()).unwrap();
        let b = primitives::create_cone(BodyId("cone".into()), r, 3., 12.).unwrap();
        let p = Plane {
            origin: Vec3::new(0., 0., 8.),
            ..Plane::xy()
        };
        let s = section_body(&b, p, 1e-9).unwrap();
        assert!((s.area_m2() - std::f64::consts::PI).abs() < 1e-10);
        assert!(matches!(
            s.loops()[0].segments()[0].curve(),
            Curve3D::Circle { radius: 1., .. }
        ));
    }
    #[test]
    fn canonical_roof() {
        let knots = vec![0., 0., 0., 1., 1., 1.];
        let mut cp = vec![];
        for i in 0..3 {
            for j in 0..3 {
                cp.push(crate::ControlPoint::unweighted(Vec3::new(
                    4. * i as f64,
                    4. * j as f64,
                    if i == 1 && j == 1 { 8. } else { 4. },
                )));
            }
        }
        let r = crate::NurbsSurface::new(2, 2, knots.clone(), knots, 3, 3, cp).unwrap();
        let b = sweep_extrude::create_heightfield_solid(
            BodyId("roof".into()),
            Plane::xy(),
            8.,
            8.,
            &r,
            1e-9,
        )
        .unwrap();
        let p = Plane {
            origin: Vec3::new(0., 4., 0.),
            x_axis: Vec3::unit_x(),
            y_axis: Vec3::unit_z(),
            normal: -Vec3::unit_y(),
        };
        let s = section_body(&b, p, 1e-9).unwrap();
        assert!((s.area_m2() - 112. / 3.).abs() < 1e-10);
        assert!(s.loops()[0].segments().iter().any(|seg|matches!(seg.curve(),Curve3D::NurbsCurve{curve} if curve.control_points[1].pos.z==6.)));
    }
}
