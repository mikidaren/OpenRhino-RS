//! Conservative whole-support envelopes. Unknown stays in the broad phase.
//! The authoritative geometry is never tessellated to derive a bound.
use super::{command::KernelEntityV2, measure::Iv, *};
use std::collections::BTreeMap;
use tomo_geom::{Plane, Vec3};
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct WorldAabb {
    pub min: [f64; 3],
    pub max: [f64; 3],
}
impl WorldAabb {
    pub fn valid(&self) -> bool {
        (0..3).all(|i| {
            self.min[i].is_finite() && self.max[i].is_finite() && self.min[i] <= self.max[i]
        })
    }
    pub fn intersects(&self, b: &Self) -> bool {
        !self.valid()
            || !b.valid()
            || (0..3).all(|i| self.min[i] <= b.max[i] && b.min[i] <= self.max[i])
    }
    pub fn union(self, b: Self) -> Self {
        Self {
            min: std::array::from_fn(|i| self.min[i].min(b.min[i])),
            max: std::array::from_fn(|i| self.max[i].max(b.max[i])),
        }
    }
    fn intervals(self) -> [Iv; 3] {
        std::array::from_fn(|i| Iv {
            lo: self.min[i],
            hi: self.max[i],
        })
    }
    fn from_iv(v: [Iv; 3]) -> Option<Self> {
        let b = Self {
            min: v.map(|z| z.lo),
            max: v.map(|z| z.hi),
        };
        b.valid().then_some(b)
    }
    fn point(p: Vec3) -> Option<Self> {
        Self::from_iv(xyz(p).map(Iv::exact))
    }
}
fn xyz(v: Vec3) -> [f64; 3] {
    [v.x, v.y, v.z]
}
fn finite(v: Vec3) -> bool {
    xyz(v).into_iter().all(f64::is_finite)
}
fn frame_ok(f: Plane) -> bool {
    [f.origin, f.x_axis, f.y_axis, f.normal]
        .into_iter()
        .all(finite)
}
fn int(lo: f64, hi: f64) -> Option<Iv> {
    (lo.is_finite() && hi.is_finite() && lo <= hi).then_some(Iv { lo, hi })
}
fn range(p: ParameterRange) -> Option<Iv> {
    (p.min < p.max).then_some(())?;
    int(p.min, p.max)
}
fn signed_axis(v: Vec3) -> bool {
    let q = xyz(v);
    q.iter().all(|x| *x == 0. || x.abs() == 1.) && q.iter().filter(|x| x.abs() == 1.).count() == 1
}
fn cardinal(f: Plane) -> bool {
    frame_ok(f)
        && [f.x_axis, f.y_axis, f.normal].into_iter().all(signed_axis)
        && f.x_axis.cross(f.y_axis) == f.normal
}
// Signed cardinal transforms can use the exact selected endpoint without
// repeatedly inflating the three identically zero terms. Noncardinal authored
// analytic supports use outward intervals. Scene placement is cardinal only.
fn affine(f: Plane, p: [Iv; 3]) -> Option<WorldAabb> {
    if !frame_ok(f) {
        return None;
    }
    let o = xyz(f.origin);
    let x = xyz(f.x_axis);
    let y = xyz(f.y_axis);
    let z = xyz(f.normal);
    if cardinal(f) {
        let mut out = [Iv::exact(0.); 3];
        for i in 0..3 {
            let row = [x[i], y[i], z[i]];
            let j = row.iter().position(|v| v.abs() == 1.)?;
            let v = if row[j] == 1. {
                p[j]
            } else {
                Iv {
                    lo: -p[j].hi,
                    hi: -p[j].lo,
                }
            };
            let bounded_sum = |a: f64, b: f64, lower: bool| {
                let s = a + b;
                let bb = s - a;
                let e = (a - (s - bb)) + (b - bb);
                if !s.is_finite() {
                    return s;
                }
                if e == 0. {
                    s
                } else if lower {
                    s.next_down()
                } else {
                    s.next_up()
                }
            };
            out[i] = Iv {
                lo: bounded_sum(o[i], v.lo, true),
                hi: bounded_sum(o[i], v.hi, false),
            };
        }
        return WorldAabb::from_iv(out);
    }
    WorldAabb::from_iv(std::array::from_fn(|i| {
        Iv::exact(o[i])
            .plus(p[0].scale(x[i]))
            .plus(p[1].scale(y[i]))
            .plus(p[2].scale(z[i]))
    }))
}
fn union(dst: &mut Option<WorldAabb>, b: WorldAabb) {
    *dst = Some(dst.map_or(b, |a| a.union(b)));
}
fn hull<'a>(p: impl IntoIterator<Item = &'a crate::ControlPoint>) -> Option<WorldAabb> {
    let mut out = None;
    for c in p {
        if !c.weight.is_finite() || c.weight <= 0. {
            return None;
        }
        union(&mut out, WorldAabb::point(c.pos)?);
    }
    out
}
fn ball(r: f64) -> Option<Iv> {
    if r <= 0. {
        return None;
    }
    int(-r, r)
}
fn curve_envelope(c: &Curve3D, domain: Option<ParameterRange>) -> Option<WorldAabb> {
    if let Curve3D::Arc { angles, .. } = c {
        range(*angles)?;
    }
    match c {
        Curve3D::Line { start, end } => {
            if !finite(*start) || !finite(*end) {
                return None;
            }
            let t = range(domain.unwrap_or(ParameterRange { min: 0., max: 1. }))?;
            let a = xyz(*start);
            let b = xyz(*end);
            if t.lo >= 0. && t.hi <= 1. {
                return Some(WorldAabb::point(*start)?.union(WorldAabb::point(*end)?));
            }
            let mut q = [Iv::exact(0.); 3];
            for i in 0..3 {
                let d = Iv::exact(b[i]).plus(Iv::exact(-a[i]));
                let r = [d.lo * t.lo, d.lo * t.hi, d.hi * t.lo, d.hi * t.hi];
                if !r.into_iter().all(f64::is_finite) {
                    return None;
                }
                let z = Iv {
                    lo: r.into_iter().fold(f64::INFINITY, f64::min).next_down(),
                    hi: r.into_iter().fold(f64::NEG_INFINITY, f64::max).next_up(),
                };
                q[i] = Iv::exact(a[i]).plus(z);
            }
            WorldAabb::from_iv(q)
        }
        Curve3D::Circle { frame, radius } | Curve3D::Arc { frame, radius, .. } => {
            affine(*frame, [ball(*radius)?, ball(*radius)?, Iv::exact(0.)])
        }
        Curve3D::Ellipse {
            frame,
            radius_x,
            radius_y,
        } => affine(*frame, [ball(*radius_x)?, ball(*radius_y)?, Iv::exact(0.)]),
        Curve3D::NurbsCurve { curve } => {
            if curve.control_points.len() > 1_000_000 || curve.knots.len() > 1_000_032 {
                return None;
            }
            curve.validate().ok()?;
            if let Some(p) = domain {
                range(p)?;
                let (a, b) = curve.domain();
                if p.min < a || p.max > b {
                    return None;
                }
            }
            hull(&curve.control_points)
        }
    }
}
pub fn curve_bounds(c: &Curve3D) -> Option<WorldAabb> {
    curve_envelope(c, None)
}
fn join(a: Iv, b: Iv) -> Iv {
    Iv {
        lo: a.lo.min(b.lo),
        hi: a.hi.max(b.hi),
    }
}
fn uv_envelope(p: &PCurve2D) -> Option<[Iv; 2]> {
    match p {
        PCurve2D::Line { start, end, domain } => {
            range(*domain)?;
            Some([
                int(start[0].min(end[0]), start[0].max(end[0]))?,
                int(start[1].min(end[1]), start[1].max(end[1]))?,
            ])
            .filter(|_| start.iter().chain(end).all(|x| x.is_finite()))
        }
        PCurve2D::Arc {
            center,
            radius,
            angles,
            ..
        } => {
            range(*angles)?;
            let r = ball(*radius)?;
            Some([Iv::exact(center[0]).plus(r), Iv::exact(center[1]).plus(r)])
                .filter(|_| center.iter().all(|x| x.is_finite()))
        }
        PCurve2D::NurbsCurve {
            degree,
            knots,
            control_points,
            domain,
        } => {
            range(*domain)?;
            crate::basis::validate_knots(control_points.len(), *degree, knots).ok()?;
            if domain.min < knots[*degree] || domain.max > knots[control_points.len()] {
                return None;
            }
            let mut lo = [f64::INFINITY; 2];
            let mut hi = [f64::NEG_INFINITY; 2];
            for c in control_points {
                if !c.weight.is_finite()
                    || c.weight <= 0.
                    || !c.position.iter().all(|x| x.is_finite())
                {
                    return None;
                }
                for k in 0..2 {
                    lo[k] = lo[k].min(c.position[k]);
                    hi[k] = hi[k].max(c.position[k]);
                }
            }
            Some([int(lo[0], hi[0])?, int(lo[1], hi[1])?])
        }
    }
}
fn surface_envelope(s: &Surface3D, uv: [Iv; 2]) -> Option<WorldAabb> {
    let [u, v] = uv;
    match s {
        Surface3D::Plane { frame } => affine(*frame, [u, v, Iv::exact(0.)]),
        Surface3D::Cylinder { frame, radius } => {
            affine(*frame, [ball(*radius)?, ball(*radius)?, v])
        }
        Surface3D::Sphere { frame, radius } => affine(*frame, [ball(*radius)?; 3]),
        Surface3D::Torus {
            frame,
            major_radius,
            minor_radius,
        } => {
            ball(*major_radius)?;
            let z = ball(*minor_radius)?;
            let r = ball(Iv::exact(*major_radius).plus(Iv::exact(*minor_radius)).hi)?;
            affine(*frame, [r, r, z])
        }
        Surface3D::NurbsSurface { surface: s } => {
            if s.num_u.checked_mul(s.num_v)? != s.control_points.len() {
                return None;
            }
            crate::basis::validate_knots(s.num_u, s.degree_u, &s.knots_u).ok()?;
            crate::basis::validate_knots(s.num_v, s.degree_v, &s.knots_v).ok()?;
            let (a, b) = s.domain_u();
            let (c, d) = s.domain_v();
            if u.lo < a || u.hi > b || v.lo < c || v.hi > d {
                return None;
            }
            hull(&s.control_points)
        }
        Surface3D::ExtrudedSurface {
            profile,
            displacement,
        } => {
            if !finite(*displacement) {
                return None;
            }
            let p = curve_envelope(
                profile,
                Some(ParameterRange {
                    min: u.lo,
                    max: u.hi,
                }),
            )?
            .intervals();
            let d = xyz(*displacement);
            WorldAabb::from_iv(std::array::from_fn(|i| p[i].plus(v.scale(d[i]))))
        }
        Surface3D::Cone { .. } | Surface3D::RevolvedSurface { .. } => None,
    }
}
/// Broad-phase hull of the factored section law, not of its rounded
/// Cartesian chart. For each world direction the extrema over a ruling
/// occur at its two rail ends; cap extrema also lie on those rails.
pub(super) fn factored_section_enclosure(b: &BrepBodyV2, t: f64) -> Option<WorldAabb> {
    let proof = super::section_sweep::certificate(b, t).ok()?;
    let mut local = None;
    for p in proof.profile() {
        for [x, y, z, w] in proof.homogeneous_row(*p) {
            union(&mut local, WorldAabb::from_iv([x.deweight(w).ok()?, y.deweight(w).ok()?, z.deweight(w).ok()?])?);
        }
    }
    affine(b.placement.frame(), local?.intervals())
}
/// The union encloses every authored support and master, not a display mesh.
/// None means unknown/unbounded; caller must retain it in every query.
pub fn body_bounds(b: &BrepBodyV2) -> Option<WorldAabb> {
    if super::section_sweep::factored(b) {
        return factored_section_enclosure(b, 1e-9);
    }
    let placement = b.placement.frame();
    if !cardinal(placement)
        || b.faces.is_empty()
        || !b.shells.iter().any(|s| s.kind == ShellKind::Outer)
        || b.shells.iter().any(|s| s.kind == ShellKind::Open)
    {
        return None;
    }
    if b.faces.len() > 100_000
        || b.edges.len() > 1_000_000
        || b.vertices.len() > 1_000_000
        || b.loops.len() > 1_000_000
        || b.coedges.len() > 2_000_000
    {
        return None;
    }
    let loops: BTreeMap<_, _> = b.loops.iter().map(|l| (&l.id, l)).collect();
    let uses: BTreeMap<_, _> = b.coedges.iter().map(|c| (&c.id, c)).collect();
    if loops.len() != b.loops.len() || uses.len() != b.coedges.len() {
        return None;
    }
    let mut result = None;
    for p in &b.vertices {
        union(&mut result, WorldAabb::point(p.position)?)
    }
    for e in &b.edges {
        range(e.domain)?;
        union(&mut result, curve_envelope(&e.curve, Some(e.domain))?);
    }
    for f in &b.faces {
        let mut uv = [range(f.domain.u)?, range(f.domain.v)?];
        for lid in f.outer_loop.iter().chain(&f.inner_loops) {
            for cid in &loops.get(lid)?.coedges {
                let p = uv_envelope(&uses.get(cid)?.pcurve)?;
                for k in 0..2 {
                    if !p[k].lo.is_finite() || !p[k].hi.is_finite() {
                        return None;
                    }
                    uv[k] = join(uv[k], p[k]);
                }
            }
        }
        union(&mut result, surface_envelope(&f.surface, uv)?);
    }
    affine(placement, result?.intervals())
}
pub fn entity_bounds(e: &KernelEntityV2) -> Option<WorldAabb> {
    match e {
        KernelEntityV2::Body { body } => body_bounds(body),
        KernelEntityV2::Point { point, .. } => WorldAabb::point(*point),
        KernelEntityV2::Curve { curve, .. } => curve_bounds(curve),
    }
}

/// Exact-source per-face/edge/vertex broad-phase bounds. Unknown subentity
/// support is retained, and no triangle or sampled curve can cull it.
pub fn body_topology_bounds(body: &BrepBodyV2) -> Vec<(TopologyId, Option<WorldAabb>)> {
    if super::section_sweep::factored(body) {
        // The owner hull is conservative for each face, edge and vertex.
        // Retain their IDs rather than culling on rounded chart entries.
        let bounds = body_bounds(body);
        return body.faces.iter().map(|f| TopologyId::Face(f.id.clone()))
            .chain(body.edges.iter().map(|e| TopologyId::Edge(e.id.clone())))
            .chain(body.vertices.iter().map(|v| TopologyId::Vertex(v.id.clone())))
            .map(|id| (id, bounds)).collect();
    }
    let placement = body.placement.frame();
    let world = |b: Option<WorldAabb>| {
        if cardinal(placement) {
            b.and_then(|b| affine(placement, b.intervals()))
        } else {
            None
        }
    };
    let loops: BTreeMap<_, _> = body.loops.iter().map(|l| (&l.id, l)).collect();
    let uses: BTreeMap<_, _> = body.coedges.iter().map(|c| (&c.id, c)).collect();
    let mut out = Vec::new();
    for f in &body.faces {
        let bound = (|| -> Option<WorldAabb> {
            let mut uv = [range(f.domain.u)?, range(f.domain.v)?];
            for lid in f.outer_loop.iter().chain(&f.inner_loops) {
                for cid in &loops.get(lid)?.coedges {
                    let p = uv_envelope(&uses.get(cid)?.pcurve)?;
                    for k in 0..2 {
                        if !p[k].lo.is_finite() || !p[k].hi.is_finite() {
                            return None;
                        }
                        uv[k] = join(uv[k], p[k]);
                    }
                }
            }
            surface_envelope(&f.surface, uv)
        })();
        out.push((TopologyId::Face(f.id.clone()), world(bound)));
    }
    for e in &body.edges {
        out.push((
            TopologyId::Edge(e.id.clone()),
            world(curve_envelope(&e.curve, Some(e.domain))),
        ));
    }
    for v in &body.vertices {
        out.push((
            TopologyId::Vertex(v.id.clone()),
            world(WorldAabb::point(v.position)),
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    fn covers(a: WorldAabb, p: [f64; 3]) -> bool {
        (0..3).all(|i| a.min[i] <= p[i] && p[i] <= a.max[i])
    }
    #[test]
    fn analytic_envelopes() {
        let placement = RigidPlacement::try_from(Plane {
            origin: Vec3::new(1e8, -1e8, 7.),
            x_axis: Vec3::unit_y(),
            y_axis: -Vec3::unit_x(),
            normal: Vec3::unit_z(),
        })
        .unwrap();
        let b = primitives::create_box(BodyId("box".into()), placement, 8., 0.125, 4.).unwrap();
        let a = body_bounds(&b).unwrap();
        for p in &b.vertices {
            assert!(covers(a, xyz(placement.world_point(p.position).unwrap())));
        }
        assert!(
            a.min[0] <= 1e8 - 0.125
                && a.max[0] >= 1e8
                && a.min[1] <= -1e8
                && a.max[1] >= -1e8 + 8.
                && a.min[2] <= 7.
                && a.max[2] >= 11.
        );
        assert!(a.max[0] - a.min[0] < 0.126);
        let p = RigidPlacement::try_from(Plane::xy()).unwrap();
        let c = primitives::create_cylinder(BodyId("c".into()), p, 2., 5.).unwrap();
        let a = body_bounds(&c).unwrap();
        assert!(covers(a, [-2., -2., 0.]) && covers(a, [2., 2., 5.]));
        let s = primitives::create_sphere(BodyId("s".into()), p, 3.).unwrap();
        let a = body_bounds(&s).unwrap();
        assert!(covers(a, [-3.; 3]) && covers(a, [3.; 3]));
        let t = primitives::create_torus(BodyId("t".into()), p, 4., 1.).unwrap();
        let a = body_bounds(&t).unwrap();
        assert!(covers(a, [-5., -5., -1.]) && covers(a, [5., 5., 1.]));
        let k = primitives::create_cone(BodyId("k".into()), p, 2., 4.).unwrap();
        assert!(body_bounds(&k).is_none());
    }
    #[test]
    fn rational_hull_not_just_endpoints() {
        let cps = vec![
            crate::ControlPoint {
                pos: Vec3::new(0., 0., 0.),
                weight: 1.,
            },
            crate::ControlPoint {
                pos: Vec3::new(1., 9., 0.),
                weight: 0.5,
            },
            crate::ControlPoint {
                pos: Vec3::new(2., 0., 0.),
                weight: 1.,
            },
        ];
        let c = crate::NurbsCurve::new(2, vec![0., 0., 0., 1., 1., 1.], cps, false).unwrap();
        let a = curve_bounds(&Curve3D::NurbsCurve { curve: c.clone() }).unwrap();
        assert!(covers(a, [1., 9., 0.]));
        let mut bad = c;
        bad.control_points[1].weight = 0.;
        assert!(curve_bounds(&Curve3D::NurbsCurve { curve: bad }).is_none());
    }
    #[test]
    fn inclusive_query() {
        let a = WorldAabb {
            min: [0.; 3],
            max: [1.; 3],
        };
        let b = WorldAabb {
            min: [1.; 3],
            max: [2.; 3],
        };
        assert!(a.intersects(&b));
        let c = WorldAabb {
            min: [1.00000001, 0., 0.],
            max: [2.; 3],
        };
        assert!(!a.intersects(&c));
    }
}
