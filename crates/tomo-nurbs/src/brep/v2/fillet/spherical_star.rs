//! Exact three-rail rolling-ball corner of a certified orthogonal box.
//! The octant, three cylinders, and six cropped planes are actual analytic
//! faces, not an intersection of three independent cylinders. A persisted
//! body is admitted only after reconstructing its complete directed trims.
use crate::brep::v2::{edit::EditedBody, primitives::Builder, *};
use std::{
    collections::{BTreeMap, BTreeSet},
    f64::consts::{FRAC_PI_2 as Q, PI},
};
use tomo_geom::{Plane, Vec3};
type R<T> = Result<T, BrepV2Error>;
const UNIT: ParameterRange = ParameterRange { min: 0., max: 1. };
const ANGLE: ParameterRange = ParameterRange { min: 0., max: Q };
fn bad(reason: &str) -> BrepV2Error {
    BrepV2Error::UnsupportedGeometry {
        operation: "spherical_star",
        reason: reason.into(),
    }
}
fn two_sum(a: f64, b: f64) -> (f64, f64) {
    let s = a + b;
    let z = s - a;
    (s, (a - (s - z)) + (b - z))
}
fn exact_add(a: f64, b: f64) -> R<f64> {
    let (s, err) = two_sum(a, b);
    if s.is_finite() && err == 0. {
        Ok(s)
    } else {
        Err(bad("nonrepresentable dyadic corner coordinate"))
    }
}
fn add(a: Vec3, b: Vec3) -> R<Vec3> {
    Ok(Vec3::new(
        exact_add(a.x, b.x)?,
        exact_add(a.y, b.y)?,
        exact_add(a.z, b.z)?,
    ))
}
fn cardinal(v: Vec3) -> bool {
    [v.x.abs(), v.y.abs(), v.z.abs()]
        .iter()
        .filter(|&&x| x == 1.)
        .count()
        == 1
        && [v.x.abs(), v.y.abs(), v.z.abs()]
            .iter()
            .all(|&x| x == 0. || x == 1.)
}
fn frame(o: Vec3, x: Vec3, y: Vec3) -> Plane {
    Plane {
        origin: o,
        x_axis: x,
        y_axis: y,
        normal: x.cross(y),
    }
}
fn range(a: f64, b: f64) -> ParameterRange {
    ParameterRange { min: a, max: b }
}
fn domain(u: ParameterRange, v: ParameterRange) -> SurfaceDomain {
    SurfaceDomain { u, v }
}
fn line(a: [f64; 2], b: [f64; 2]) -> PCurve2D {
    PCurve2D::Line {
        start: a,
        end: b,
        domain: UNIT,
    }
}
fn f(i: usize, j: usize) -> usize {
    3 + 2 * i + if j < i { j } else { j - 1 }
}
fn b(i: usize) -> usize {
    9 + i
}
fn key(a: usize, b: usize) -> (usize, usize) {
    (a.min(b), a.max(b))
}
fn reverse(o: Orientation) -> Orientation {
    if o == Orientation::Forward {
        Orientation::Reversed
    } else {
        Orientation::Forward
    }
}

#[derive(Clone, Copy)]
enum AxialChart {
    Centered,
    SourceStation,
}

#[derive(Clone, Copy)]
pub(in crate::brep::v2) struct Witness {
    pub(super) corner: Vec3,
    pub(super) e: [Vec3; 3],
    pub(super) length: [f64; 3],
    pub(super) r: f64,
}
impl Witness {
    fn lift(&self, p: [f64; 3]) -> R<Vec3> {
        add(
            add(add(self.corner, self.e[0] * p[0])?, self.e[1] * p[1])?,
            self.e[2] * p[2],
        )
    }
    fn cylinder_stations(&self, i: usize, chart: AxialChart) -> R<ParameterRange> {
        Ok(match chart {
            AxialChart::Centered => range(0., exact_add(self.length[i], -self.r)?),
            AxialChart::SourceStation => range(self.r, self.length[i]),
        })
    }
    fn test(&self, t: f64) -> R<()> {
        if !t.is_finite()
            || t <= 0.
            || !self.r.is_finite()
            || self.r <= t
            || self.e.iter().any(|&e| !cardinal(e))
            || self.e[0].cross(self.e[1]) != self.e[2]
        {
            return Err(bad(
                "requires a finite positive radius and exact cardinal right-handed trihedron",
            ));
        }
        for i in 0..3 {
            // This is a comparison, not a control coordinate. A rounded
            // difference can only straddle a represented t when it equals t.
            let (span, residual) = two_sum(self.length[i], -self.r);
            if !self.length[i].is_finite() || !(span > t || (span == t && residual > 0.)) {
                return Err(bad("radius consumes an incident rail"));
            }
        }
        Ok(())
    }
    fn template(
        &self,
        id: BodyId,
        placement: RigidPlacement,
        charts: [AxialChart; 3],
        t: f64,
    ) -> R<BrepBodyV2> {
        self.test(t)?;
        let e = self.e;
        let l = self.length;
        let r = self.r;
        let c = self.lift([r; 3])?;
        let mut points = [self.corner; 13];
        for i in 0..3 {
            let mut q = [r; 3];
            q[i] = 0.;
            points[i] = self.lift(q)?;
            for j in 0..3 {
                if i == j {
                    continue;
                }
                let mut q = [r; 3];
                q[i] = l[i];
                q[j] = 0.;
                points[f(i, j)] = self.lift(q)?;
            }
            let mut q = l;
            q[i] = 0.;
            points[b(i)] = self.lift(q)?;
        }
        points[12] = self.lift(l)?;
        if points
            .iter()
            .enumerate()
            .any(|(i, p)| points[..i].contains(p))
        {
            return Err(bad("collapsed corner template vertex"));
        }
        let mut builder = Builder::new(id, placement)?;
        for pt in points {
            builder.vertex(pt);
        }
        // Store the one physical circular master of each sphere/cylinder and
        // far-cap/cylinder seam. Their two owners traverse opposite senses.
        let mut masters = BTreeMap::new();
        for i in 0..3 {
            let (j, k) = ((i + 1) % 3, (i + 2) % 3);
            let fr = frame(c, -e[j], -e[k]);
            let mut far = [r; 3];
            far[i] = l[i];
            for (a, z, fr) in [
                (j, k, fr),
                (f(i, j), f(i, k), frame(self.lift(far)?, -e[j], -e[k])),
            ] {
                if add(fr.origin, fr.x_axis * r)? != points[a]
                    || add(fr.origin, fr.y_axis * r)? != points[z]
                {
                    return Err(bad("seam endpoint not exactly representable"));
                }
                let idx = builder.edge(
                    a,
                    z,
                    Curve3D::Arc {
                        frame: fr,
                        radius: r,
                        angles: ANGLE,
                    },
                    ANGLE,
                );
                masters.insert(key(a, z), (idx, a, z));
            }
        }
        let mut add_face =
            |surf: Surface3D, dom: SurfaceDomain, ring: &[usize], pcs: Vec<PCurve2D>| -> R<()> {
                if ring.len() != pcs.len() {
                    return Err(bad("invalid template loop"));
                }
                let mut uses = vec![];
                for (i, pc) in pcs.into_iter().enumerate() {
                    let (a, z) = (ring[i], ring[(i + 1) % ring.len()]);
                    let pair = key(a, z);
                    let (ei, v, w) = *masters
                        .entry(pair)
                        .or_insert_with(|| (builder.line(pair.0, pair.1), pair.0, pair.1));
                    let o = if (a, z) == (v, w) {
                        Orientation::Forward
                    } else {
                        Orientation::Reversed
                    };
                    uses.push((ei, o, pc));
                }
                builder.face(surf, dom, Orientation::Forward, uses);
                Ok(())
            };
        let linear_pc = |uv: &[[f64; 2]]| -> Vec<PCurve2D> {
            (0..uv.len())
                .map(|i| line(uv[i], uv[(i + 1) % uv.len()]))
                .collect()
        };
        for i in 0..3 {
            let (j, k) = ((i + 1) % 3, (i + 2) % 3);
            let lo = frame(self.corner, e[k], e[j]);
            let uv = [[r, r], [l[k], r], [l[k], l[j]], [r, l[j]]];
            add_face(
                Surface3D::Plane { frame: lo },
                domain(range(r, l[k]), range(r, l[j])),
                &[i, f(k, i), b(i), f(j, i)],
                linear_pc(&uv),
            )?;
            let hi = frame(add(self.corner, e[i] * l[i])?, e[j], e[k]);
            let uv = [[r, 0.], [l[j], 0.], [l[j], l[k]], [0., l[k]], [0., r]];
            let mut pc = linear_pc(&uv);
            pc[4] = PCurve2D::Arc {
                center: [r, r],
                radius: r,
                angles: range(2. * Q, 3. * Q),
                reversed: false,
            };
            add_face(
                Surface3D::Plane { frame: hi },
                domain(range(0., l[j]), range(0., l[k])),
                &[f(i, k), b(k), 12, b(j), f(i, j)],
                pc,
            )?;
            // An axial origin shift does not change the cylinder or its
            // tangents. Preserve exact legacy charts where possible; an
            // origin at source station zero uses the authored r and L
            // directly, without first materializing their difference.
            let v = self.cylinder_stations(i, charts[i])?;
            let base = match charts[i] {
                AxialChart::Centered => c,
                AxialChart::SourceStation => points[i],
            };
            let uv = [[0., v.min], [Q, v.min], [Q, v.max], [0., v.max]];
            add_face(
                Surface3D::Cylinder {
                    frame: frame(base, -e[j], -e[k]),
                    radius: r,
                },
                domain(ANGLE, v),
                &[j, k, f(i, k), f(i, j)],
                linear_pc(&uv),
            )?;
        }
        let pc = vec![
            line([0., 0.], [Q, 0.]),
            line([Q, 0.], [Q, Q]),
            line([0., Q], [0., 0.]),
        ];
        add_face(
            Surface3D::Sphere {
                frame: frame(c, -e[1], -e[0]),
                radius: r,
            },
            domain(ANGLE, ANGLE),
            &[1, 0, 2],
            pc,
        )?;
        let result = builder.finish()?;
        if result.vertices.len() != 13
            || result.edges.len() != 21
            || result.faces.len() != 10
            || result.coedges.len() != 42
        {
            return Err(bad("unexpected template incidence"));
        }
        Ok(result)
    }
}

pub(in crate::brep::v2) fn candidate(b: &BrepBodyV2) -> bool {
    b.faces.len() == 10
        && b.faces
            .iter()
            .filter(|f| matches!(f.surface, Surface3D::Sphere { .. }))
            .count()
            == 1
        && b.faces
            .iter()
            .filter(|f| matches!(f.surface, Surface3D::Cylinder { .. }))
            .count()
            == 3
}
fn loop_for<'a>(b: &'a BrepBodyV2, f: &Face) -> Option<&'a Loop> {
    b.loops
        .iter()
        .find(|l| Some(&l.id) == f.outer_loop.as_ref())
}
fn eq_cycle<T: PartialEq>(a: &[T], b: &[T]) -> bool {
    a.len() == b.len()
        && !a.is_empty()
        && (0..a.len()).any(|j| (0..a.len()).all(|i| a[i] == b[(i + j) % a.len()]))
}
/// Verify solely from native topology/surfaces (no constructor marker).
pub(in crate::brep::v2) fn certificate(actual: &BrepBodyV2, t: f64) -> R<Witness> {
    if !candidate(actual)
        || !matches!(actual.shells.as_slice(),[s] if s.kind==ShellKind::Outer)
        || actual.vertices.len() != 13
        || actual.edges.len() != 21
        || actual.coedges.len() != 42
        || actual.loops.len() != 10
    {
        return Err(bad("not a complete spherical star"));
    }
    let (sf, r) = actual
        .faces
        .iter()
        .find_map(|f| match f.surface {
            Surface3D::Sphere { frame, radius } => Some((frame, radius)),
            _ => None,
        })
        .ok_or_else(|| bad("missing sphere"))?;
    let e = [-sf.y_axis, -sf.x_axis, -sf.normal];
    let mut length = [0.; 3];
    let mut charts = [AxialChart::Centered; 3];
    let mut corner = sf.origin;
    for i in 0..3 {
        let fs = actual
            .faces
            .iter()
            .filter(|f| matches!(f.surface,Surface3D::Cylinder{frame,..}if frame.normal==e[i]))
            .collect::<Vec<_>>();
        let [face] = fs.as_slice() else {
            return Err(bad("missing distinct cylinder axis"));
        };
        let v = face.domain.v;
        if v.min == 0. {
            length[i] = exact_add(v.max, r)?;
        } else if v.min == r {
            charts[i] = AxialChart::SourceStation;
            length[i] = v.max;
        } else {
            return Err(bad("cylinder stations are not tied to the star radius"));
        }
        corner = add(corner, -e[i] * r)?;
    }
    let proof = Witness {
        corner,
        e,
        length,
        r,
    };
    let expected = proof.template(actual.id.clone(), actual.placement, charts, t)?;
    // Unique point/curve/face correspondences plus complete directed trim
    // comparison. Persistent IDs need not use constructor-local numbering.
    let mut vm = BTreeMap::new();
    for v in &expected.vertices {
        let vs = actual
            .vertices
            .iter()
            .filter(|w| w.position == v.position)
            .collect::<Vec<_>>();
        let [w] = vs.as_slice() else {
            return Err(bad("nonbijective star vertices"));
        };
        vm.insert(v.id.clone(), w.id.clone());
    }
    let mut em = BTreeMap::new();
    for ed in &expected.edges {
        let hits=actual.edges.iter().filter_map(|a|{
        if a.domain!=ed.domain{return None;}
        if a.start==vm[&ed.start]&&a.end==vm[&ed.end]&&a.curve==ed.curve{return Some((a.id.clone(),false));}
        if a.start==vm[&ed.end]&&a.end==vm[&ed.start]&&matches!((&a.curve,&ed.curve),(Curve3D::Line{start:x,end:y},Curve3D::Line{start:u,end:v})if x==v&&y==u){return Some((a.id.clone(),true));}None
    }).collect::<Vec<_>>();
        let [hit] = hits.as_slice() else {
            return Err(bad("invalid shared circular or linear master"));
        };
        em.insert(ed.id.clone(), hit.clone());
    }
    let mut seen = BTreeSet::new();
    for ef in &expected.faces {
        let fs = actual
            .faces
            .iter()
            .filter(|f| {
                f.surface == ef.surface
                    && f.domain == ef.domain
                    && f.orientation == ef.orientation
                    && f.inner_loops.is_empty()
            })
            .collect::<Vec<_>>();
        let [af] = fs.as_slice() else {
            return Err(bad("invalid analytic star support/trim domain"));
        };
        if !seen.insert(&af.id) {
            return Err(bad("duplicate star face"));
        }
        let el = loop_for(&expected, ef).ok_or_else(|| bad("missing template loop"))?;
        let al = loop_for(actual, af).ok_or_else(|| bad("missing star loop"))?;
        let mut a = vec![];
        let mut z = vec![];
        for id in &el.coedges {
            let x = expected
                .coedges
                .iter()
                .find(|c| &c.id == id)
                .ok_or_else(|| bad("missing template coedge"))?;
            let (eid, rev) = &em[&x.edge];
            a.push((
                eid.clone(),
                if *rev {
                    reverse(x.orientation)
                } else {
                    x.orientation
                },
                x.pcurve.clone(),
            ));
        }
        for id in &al.coedges {
            let x = actual
                .coedges
                .iter()
                .find(|c| &c.id == id)
                .ok_or_else(|| bad("missing star coedge"))?;
            z.push((x.edge.clone(), x.orientation, x.pcurve.clone()));
        }
        if !eq_cycle(&a, &z) {
            return Err(bad("star trim not the exact shared tangent boundary"));
        }
    }
    Ok(proof)
}
fn picked_corner(b: &BrepBodyV2, edges: &[EdgeId]) -> Option<VertexId> {
    if edges.len() != 3 || edges.iter().collect::<BTreeSet<_>>().len() != 3 {
        return None;
    }
    let rails = edges
        .iter()
        .map(|id| b.edges.iter().find(|e| &e.id == id))
        .collect::<Option<Vec<_>>>()?;
    if rails
        .iter()
        .any(|e| !matches!(e.curve, Curve3D::Line { .. }))
    {
        return None;
    }
    let c = [&rails[0].start, &rails[0].end]
        .into_iter()
        .filter(|v| rails.iter().all(|e| &e.start == *v || &e.end == *v))
        .collect::<Vec<_>>();
    if let [v] = c.as_slice() {
        Some((*v).clone())
    } else {
        None
    }
}
pub(super) fn picked_star(b: &BrepBodyV2, edges: &[EdgeId]) -> bool {
    picked_corner(b, edges).is_some()
}
fn source(b: &BrepBodyV2, edges: &[EdgeId], r: f64, t: f64) -> R<Witness> {
    super::super::boolean::classify::CertifiedSolid::from_body(b, t)?;
    if b.faces.len() != 6
        || b.vertices.len() != 8
        || b.edges.len() != 12
        || b.coedges.len() != 24
        || b.loops.len() != 6
        || b.faces
            .iter()
            .any(|f| !matches!(f.surface, Surface3D::Plane { .. }))
    {
        return Err(bad("source must be a complete convex orthogonal box"));
    }
    if b.edges.iter().any(|e| {
        e.domain != UNIT
            || !matches!(e.curve,Curve3D::Line{start,end} if [
    start.x!=end.x,start.y!=end.y,start.z!=end.z].into_iter().filter(|v|*v).count()==1)
    }) || b
        .faces
        .iter()
        .any(|f| outward(f).is_none_or(|(_, n)| !cardinal(n)))
    {
        return Err(bad("source box uses a non-cardinal master/support"));
    }
    let cv = picked_corner(b, edges)
        .ok_or_else(|| bad("requires three distinct incident line rails"))?;
    let pos = |id: &VertexId| {
        b.vertices
            .iter()
            .find(|v| &v.id == id)
            .map(|v| v.position)
            .ok_or_else(|| bad("source endpoint missing"))
    };
    let corner = pos(&cv)?;
    let mut pairs = vec![];
    for id in edges {
        let ed = b
            .edges
            .iter()
            .find(|e| &e.id == id)
            .ok_or_else(|| bad("source rail missing"))?;
        let other = pos(if ed.start == cv { &ed.end } else { &ed.start })?;
        let d = add(other, -corner)?;
        let l = d.x.abs() + d.y.abs() + d.z.abs();
        if l <= t || !l.is_finite() {
            return Err(bad("degenerate source rail"));
        }
        let e = Vec3::new(
            d.x.signum() * if d.x == 0. { 0. } else { 1. },
            d.y.signum() * if d.y == 0. { 0. } else { 1. },
            d.z.signum() * if d.z == 0. { 0. } else { 1. },
        );
        if !cardinal(e) || d != e * l {
            return Err(bad("source rail is not an exact cardinal axis"));
        }
        pairs.push((e, l));
    }
    pairs.sort_by_key(|(e, _)| {
        if e.x != 0. {
            0
        } else if e.y != 0. {
            1
        } else {
            2
        }
    });
    if pairs[0].0.cross(pairs[1].0) == -pairs[2].0 {
        pairs.swap(1, 2);
    }
    let w = Witness {
        corner,
        e: [pairs[0].0, pairs[1].0, pairs[2].0],
        length: [pairs[0].1, pairs[1].1, pairs[2].1],
        r,
    };
    w.test(t)?;
    for mask in 0..8 {
        let q = std::array::from_fn(|i| {
            if mask & (1 << i) == 0 {
                0.
            } else {
                w.length[i]
            }
        });
        let pt = w.lift(q)?;
        if b.vertices.iter().filter(|v| v.position == pt).count() != 1 {
            return Err(bad("source box corner lattice differs"));
        }
    }
    // Each selected rail spans the complete source to its far plane; the
    // exact convex source and eight corners certify the whole box.
    Ok(w)
}
fn outward(f: &Face) -> Option<(Vec3, Vec3)> {
    match f.surface {
        Surface3D::Plane { frame } => Some((
            frame.origin,
            if f.orientation == Orientation::Forward {
                frame.normal
            } else {
                -frame.normal
            },
        )),
        _ => None,
    }
}
fn on_segment(p: Vec3, a: Vec3, b: Vec3) -> bool {
    let (aa, bb, pp) = ([a.x, a.y, a.z], [b.x, b.y, b.z], [p.x, p.y, p.z]);
    (0..3).all(|i| pp[i] >= aa[i].min(bb[i]) && pp[i] <= aa[i].max(bb[i]))
}
// Retain each surviving source face, vertex, rail, loop and owner use.
fn remap(
    before: &BrepBodyV2,
    after: &mut BrepBodyV2,
    prefix: &FaceId,
    selected: &[EdgeId],
) -> R<()> {
    let gen = |k: &str, id: &str| format!("{}/{}/{}", prefix.0, k, id);
    let mut vm = BTreeMap::new();
    let mut em = BTreeMap::new();
    let mut fm = BTreeMap::new();
    let mut lm = BTreeMap::new();
    let mut cm = BTreeMap::new();
    for v in &after.vertices {
        let src = before.vertices.iter().find(|x| x.position == v.position);
        let id = src
            .map(|x| x.id.clone())
            .unwrap_or_else(|| VertexId(gen("vertex", &v.id.0)));
        if src.is_none() && before.vertices.iter().any(|v| v.id == id) {
            return Err(bad("new vertex ID collides with source"));
        }
        vm.insert(v.id.clone(), id);
    }
    for ed in &mut after.edges {
        let src=match ed.curve{Curve3D::Line{start,end}=>before.edges.iter().find(|x|!selected.contains(&x.id)&&matches!(x.curve,Curve3D::Line{start:a,end:b} if on_segment(start,a,b)&&on_segment(end,a,b))),_=>None};
        let id = src
            .map(|x| x.id.clone())
            .unwrap_or_else(|| EdgeId(gen("edge", &ed.id.0)));
        if src.is_none() && before.edges.iter().any(|x| x.id == id) {
            return Err(bad("new edge ID collides with source"));
        }
        if let (Some(src), Curve3D::Line { start, end }) = (src, &mut ed.curve) {
            if let Curve3D::Line { start: a, end: b } = src.curve {
                if (*end - *start).dot(b - a) < 0. {
                    std::mem::swap(start, end);
                    std::mem::swap(&mut ed.start, &mut ed.end);
                    for c in &mut after.coedges {
                        if c.edge == ed.id {
                            c.orientation = reverse(c.orientation);
                        }
                    }
                }
            }
        }
        em.insert(ed.id.clone(), id);
    }
    for face in &after.faces {
        let orig = outward(face).and_then(|(p, n)| {
            before
                .faces
                .iter()
                .find(|f| outward(f).is_some_and(|(q, m)| m == n && (p - q).dot(n) == 0.))
        });
        let id = orig.map(|f| f.id.clone()).unwrap_or_else(|| {
            if matches!(face.surface, Surface3D::Sphere { .. }) {
                prefix.clone()
            } else {
                FaceId(gen("roll", &face.id.0))
            }
        });
        if orig.is_none() && before.faces.iter().any(|f| f.id == id) {
            return Err(bad("new face ID collides with source"));
        }
        fm.insert(face.id.clone(), id);
        let lp = loop_for(after, face).ok_or_else(|| bad("new loop absent"))?;
        let old = orig.and_then(|f| loop_for(before, f));
        let lid = old
            .map(|l| l.id.clone())
            .unwrap_or_else(|| LoopId(gen("loop", &lp.id.0)));
        if old.is_none() && before.loops.iter().any(|l| l.id == lid) {
            return Err(bad("new loop ID collides with source"));
        }
        lm.insert(lp.id.clone(), lid);
        for cid in &lp.coedges {
            let co = after
                .coedges
                .iter()
                .find(|c| &c.id == cid)
                .ok_or_else(|| bad("new coedge absent"))?;
            let oldco = old.and_then(|l| {
                l.coedges
                    .iter()
                    .filter_map(|id| before.coedges.iter().find(|c| &c.id == id))
                    .find(|c| c.edge == em[&co.edge])
            });
            let id = oldco
                .map(|c| c.id.clone())
                .unwrap_or_else(|| CoedgeId(gen("coedge", &cid.0)));
            if oldco.is_none() && before.coedges.iter().any(|c| c.id == id) {
                return Err(bad("new coedge ID collides with source"));
            }
            cm.insert(cid.clone(), id);
        }
    }
    if vm.values().collect::<BTreeSet<_>>().len() != 13
        || em.values().collect::<BTreeSet<_>>().len() != 21
        || fm.values().collect::<BTreeSet<_>>().len() != 10
        || lm.values().collect::<BTreeSet<_>>().len() != 10
        || cm.values().collect::<BTreeSet<_>>().len() != 42
    {
        return Err(bad("nonbijective persistent topology mapping"));
    }
    if before
        .faces
        .iter()
        .any(|f| !fm.values().any(|id| id == &f.id))
        || before
            .loops
            .iter()
            .any(|l| !lm.values().any(|id| id == &l.id))
        || before
            .edges
            .iter()
            .any(|e| !selected.contains(&e.id) && !em.values().any(|id| id == &e.id))
        || selected.iter().any(|id| em.values().any(|e| e == id))
        || before
            .vertices
            .iter()
            .filter(|v| vm.values().any(|id| id == &v.id))
            .count()
            != 4
        || before
            .coedges
            .iter()
            .filter(|c| cm.values().any(|id| id == &c.id))
            .count()
            != 18
    {
        return Err(bad("incomplete surviving source star lineage"));
    }
    for v in &mut after.vertices {
        v.id = vm[&v.id].clone();
    }
    for e in &mut after.edges {
        e.id = em[&e.id].clone();
        e.start = vm[&e.start].clone();
        e.end = vm[&e.end].clone();
    }
    for c in &mut after.coedges {
        c.id = cm[&c.id].clone();
        c.edge = em[&c.edge].clone();
        c.twin = c.twin.as_ref().map(|id| cm[id].clone());
    }
    for l in &mut after.loops {
        l.id = lm[&l.id].clone();
        for c in &mut l.coedges {
            *c = cm[c].clone();
        }
    }
    for f in &mut after.faces {
        f.id = fm[&f.id].clone();
        f.outer_loop = f.outer_loop.as_ref().map(|id| lm[id].clone());
    }
    after.shells[0].id = before.shells[0].id.clone();
    for f in &mut after.shells[0].faces {
        *f = fm[f].clone();
    }
    Ok(())
}
pub(super) fn roll(
    body: &BrepBodyV2,
    edges: &[EdgeId],
    r: f64,
    new_face: FaceId,
    t: f64,
) -> R<EditedBody> {
    let w = source(body, edges, r, t)?;
    let charts = w.length.map(|l| {
        if two_sum(l, -r).1 == 0. {
            AxialChart::Centered
        } else {
            AxialChart::SourceStation
        }
    });
    let mut result = w.template(body.id.clone(), body.placement, charts, t)?;
    remap(body, &mut result, &new_face, edges)?;
    super::super::validate::validate(&result, t)?;
    let evolution = super::edge_chamfer::lineage(body, &result);
    Ok(EditedBody {
        body: result,
        evolution,
    })
}

pub(in crate::brep::v2) fn properties(body: &BrepBodyV2, t: f64) -> R<measure::MassProperties> {
    let w = certificate(body, t)?;
    let pr = w.r;
    let pa = w.length.map(|l| l - pr);
    // Nondimensionalize fourth-order first moments before integration.
    // Avoid a falsely zero centroid caused by an underflowed raw moment.
    let scale = w.length.iter().copied().fold(0., f64::max);
    let r = pr / scale;
    let a = pa.map(|x| x / scale);
    if r < 2f64.powi(-100) || a.iter().any(|&x| x < 2f64.powi(-100)) {
        return Err(bad(
            "star mass ratio outside representable integration range",
        ));
    }
    let pair = a[0] * a[1] + a[0] * a[2] + a[1] * a[2];
    let sum = a.iter().sum::<f64>();
    let v = a[0] * a[1] * a[2] + r * pair + PI * r * r * sum / 4. + PI * r.powi(3) / 6.;
    let area = 2. * pair + (2. + PI / 2.) * r * sum + 5. * PI * r * r / 4.;
    let mut c = [0.; 3];
    for i in 0..3 {
        let (j, k) = ((i + 1) % 3, (i + 2) % 3);
        let m = a[i] * a[i] / 2. * (a[j] * a[k] + r * (a[j] + a[k]) + PI * r * r / 4.)
            - r * r * a[j] * a[k] / 2.
            - r.powi(3) * (a[j] + a[k]) / 3.
            - PI * r.powi(4) / 16.;
        c[i] = (m / v) * scale;
    }
    let o = body.placement.world_vector(w.lift([pr; 3])?)?;
    let e = [
        body.placement.world_vector(w.e[0])?,
        body.placement.world_vector(w.e[1])?,
        body.placement.world_vector(w.e[2])?,
    ];
    let support = |d: Vec3| {
        let q = e.map(|x| x.dot(d));
        pa[0] * q[0].max(0.)
            + pa[1] * q[1].max(0.)
            + pa[2] * q[2].max(0.)
            + pr * q[0].min(0.).hypot(q[1].min(0.)).hypot(q[2].min(0.))
    };
    let extent = |s: f64| {
        Vec3::new(
            support(Vec3::unit_x() * s),
            support(Vec3::unit_y() * s),
            support(Vec3::unit_z() * s),
        )
    };
    let budget = pr
        .min(pa[0])
        .min(pa[1])
        .min(pa[2])
        .mul_add(1e-6, 0.)
        .min(1e-6);
    measure::checked(
        (area * scale) * scale,
        ((v * scale) * scale) * scale,
        measure::placed(o, e[0] * c[0] + e[1] * c[1] + e[2] * c[2], budget)?,
        measure::placed(o, -extent(-1.), budget)?,
        measure::placed(o, extent(1.), budget)?,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brep::v2::{
        command::{EntityIdV2, KernelCommandV2 as Cmd, KernelOutputV2},
        session::KernelSessionV2,
        step_io::{read_step, write_step, StepSchema},
    };
    const T: f64 = 1e-8;
    fn stock() -> BrepBodyV2 {
        primitives::create_box(
            BodyId("star-source".into()),
            RigidPlacement::try_from(Plane::xy()).unwrap(),
            8.,
            6.,
            4.,
        )
        .unwrap()
    }
    fn rails(body: &BrepBodyV2, corner: Vec3) -> Vec<EdgeId> {
        body.edges
            .iter()
            .filter(|e| matches!(e.curve,Curve3D::Line{start,end} if start==corner||end==corner))
            .map(|e| e.id.clone())
            .collect()
    }
    #[test]
    fn true_spherical_corner_exact_topology_and_metrics() {
        let before = stock();
        let edges = rails(&before, Vec3::zero());
        let after = roll(&before, &edges, 1., FaceId("sphere".into()), T).unwrap();
        let body = &after.body;
        validate::validate(body, T).unwrap();
        assert_eq!(
            (body.vertices.len(), body.edges.len(), body.faces.len()),
            (13, 21, 10)
        );
        let mut reversed = edges.clone();
        reversed.reverse();
        assert_eq!(
            roll(&before, &reversed, 1., FaceId("sphere".into()), T)
                .unwrap()
                .body,
            *body
        );
        assert_eq!(
            body.faces
                .iter()
                .filter(|f| matches!(f.surface, Surface3D::Sphere { radius: 1., .. }))
                .count(),
            1
        );
        assert_eq!(
            body.faces
                .iter()
                .filter(|f| matches!(f.surface, Surface3D::Cylinder { radius: 1., .. }))
                .count(),
            3
        );
        assert!(body
            .faces
            .iter()
            .all(|f| { !matches!(f.surface, Surface3D::Cylinder { .. }) || f.domain.v.min == 0. }));
        assert!(before
            .faces
            .iter()
            .all(|f| body.faces.iter().any(|g| f.id == g.id)));
        assert!(before
            .edges
            .iter()
            .filter(|e| !edges.contains(&e.id))
            .all(|e| body.edges.iter().any(|g| e.id == g.id)));
        assert!(edges
            .iter()
            .all(|id| !body.edges.iter().any(|e| e.id == *id)));
        let m = measure::measure(body).unwrap();
        assert!((m.volume - 188.30457122656).abs() < 1e-10, "{:?}", m);
        assert!((m.area - 199.48893571891068).abs() < 1e-10);
        assert!(
            m.centroid.distance(Vec3::new(
                4.039646011073514,
                3.0354672840476606,
                2.026729945720878
            )) < 1e-10
        );
        assert_eq!(m.bounds.min, Vec3::zero());
        assert_eq!(m.bounds.max, Vec3::new(8., 6., 4.));
        let mut altered = body.clone();
        let sph = altered
            .faces
            .iter_mut()
            .find(|f| matches!(f.surface, Surface3D::Sphere { .. }))
            .unwrap();
        if let Surface3D::Sphere { radius, .. } = &mut sph.surface {
            *radius = f64::from_bits(radius.to_bits() + 1);
        }
        assert!(validate::validate(&altered, T).is_err());
        assert!(measure::measure(&altered).is_err());
    }
    fn assert_closed_presentation(after: &BrepBodyV2) {
        let view = super::super::super::tessellate::tessellate(after, 0.002).unwrap();
        assert_eq!(
            view.triangle_face_ids
                .iter()
                .cloned()
                .collect::<BTreeSet<_>>(),
            after.faces.iter().map(|f| f.id.clone()).collect()
        );
        assert_eq!(
            view.edge_segment_ids
                .iter()
                .cloned()
                .collect::<BTreeSet<_>>(),
            after.edges.iter().map(|e| e.id.clone()).collect()
        );
        assert_eq!(view.mesh.indices.len() / 3, view.triangle_face_ids.len());
        let mut incidence = BTreeMap::new();
        let key =
            |i: u32| view.mesh.positions[i as usize].map(|x| if x == 0. { 0 } else { x.to_bits() });
        for tri in view.mesh.indices.chunks_exact(3) {
            for (u, v) in [(tri[0], tri[1]), (tri[1], tri[2]), (tri[2], tri[0])] {
                let (a, b) = (key(u), key(v));
                assert_ne!(a, b);
                let pair = if a < b { (a, b) } else { (b, a) };
                let count = incidence.entry(pair).or_insert((0, 0));
                if a < b {
                    count.0 += 1
                } else {
                    count.1 += 1
                };
            }
        }
        assert!(incidence.values().all(|&p| p == (1, 1)));
    }
    #[test]
    fn presentation_uses_every_exact_face_and_master() {
        let before = stock();
        let after = roll(
            &before,
            &rails(&before, Vec3::zero()),
            1.,
            FaceId("display-star".into()),
            T,
        )
        .unwrap()
        .body;
        assert_closed_presentation(&after);
    }
    #[test]
    fn decimal_source_stations_keep_tangent_rims_preview_history_and_step() {
        let (x, y, z) = (4.886078133288393, 3.4066739112031152, 3.1380336017795747);
        let radius = 0.22545560754161922;
        // All three span differences need more than one binary64, although
        // both actual authored stations and all master points fit exactly.
        assert!([x, y, z].iter().all(|&l| two_sum(l, -radius).1 != 0.));
        let before = primitives::create_box(
            BodyId("decimal-star".into()),
            RigidPlacement::try_from(Plane::xy()).unwrap(),
            x,
            y,
            z,
        )
        .unwrap();
        let id = EntityIdV2::from(&before.id);
        let mut s = KernelSessionV2::new("decimal-star-preview").unwrap();
        s.import_bodies_atomic_at(0, vec![before.clone()]).unwrap();
        let checkpoint = s.export_checkpoint_json().unwrap();
        let revision = s.revision();
        let KernelOutputV2::Preview { lease, .. } = s
            .execute(Cmd::Preview {
                owner: "decimal-star".into(),
                base_revision: revision,
                edit: Box::new(Cmd::FilletEdgeChain {
                    body: before.id.clone(),
                    edges: rails(&before, Vec3::zero()),
                    radius,
                    new_face: FaceId("round".into()),
                }),
            })
            .unwrap()
            .output
        else {
            panic!("expected the native spherical star preview");
        };
        assert_eq!(s.export_checkpoint_json().unwrap(), checkpoint);
        let after = s
            .preview_entity(&lease, &id)
            .unwrap()
            .unwrap()
            .body()
            .unwrap()
            .clone();
        let center = Vec3::new(radius, radius, radius);
        for (axis, length) in [
            (Vec3::unit_x(), x),
            (Vec3::unit_y(), y),
            (Vec3::unit_z(), z),
        ] {
            let (face, frame) = after
                .faces
                .iter()
                .find_map(|f| match f.surface {
                    Surface3D::Cylinder { frame, radius: r }
                        if r == radius && frame.normal == axis =>
                    {
                        Some((f, frame))
                    }
                    _ => None,
                })
                .unwrap();
            assert_eq!(face.domain.v, range(radius, length));
            assert_eq!(frame.origin + axis * face.domain.v.min, center);
            let far = frame.origin + axis * face.domain.v.max;
            assert_eq!(far.dot(axis), length);
            for origin in [center, far] {
                let master = Curve3D::Arc {
                    frame: Plane { origin, ..frame },
                    radius,
                    angles: ANGLE,
                };
                assert_eq!(after.edges.iter().filter(|e| e.curve == master).count(), 1);
            }
            let (sn, cs) = (Q * 0.37).sin_cos();
            let radial = frame.x_axis * cs + frame.y_axis * sn;
            let circumferential = (frame.y_axis * cs - frame.x_axis * sn) * radius;
            let point = frame.origin + axis * face.domain.v.min + radial * radius;
            let sphere_normal = (point - center).normalize();
            assert!(sphere_normal.distance(radial) < 1e-14);
            assert!(sphere_normal.dot(axis).abs() < 1e-14);
            assert!(sphere_normal.dot(circumferential).abs() < 1e-14);
        }
        let mass = measure::measure(&after).unwrap();
        assert!((mass.volume - 52.1106604161863).abs() < 1e-10);
        assert!((mass.area - 84.19038128391163).abs() < 1e-10);
        assert!(
            mass.centroid.distance(Vec3::new(
                2.446228595279714,
                1.7060522247511611,
                1.5715968008696601,
            )) < 1e-10
        );
        assert_closed_presentation(&after);
        s.execute(Cmd::CommitPreview { lease }).unwrap();
        assert_eq!(s.revision(), revision + 1);
        assert_eq!(s.body(&id).unwrap(), &after);
        let bytes = s.export_checkpoint_json().unwrap();
        let mut cold =
            KernelSessionV2::import_checkpoint_json("cold-decimal-star", &bytes).unwrap();
        assert_eq!(cold.body(&id).unwrap(), &after);
        cold.execute(Cmd::Undo {}).unwrap();
        assert_eq!(cold.body(&id).unwrap(), &before);
        cold.execute(Cmd::Redo {}).unwrap();
        assert_eq!(cold.body(&id).unwrap(), &after);
        for schema in [StepSchema::Ap214, StepSchema::Ap242] {
            let text = write_step(&after, schema).unwrap();
            let opened = read_step(&text).unwrap();
            assert_eq!(opened, after);
            assert_eq!(write_step(&opened, schema).unwrap(), text);
        }
    }
    #[test]
    fn rotated_star_bounds_and_centroid_use_analytic_support() {
        let mut body = stock();
        let c = std::f64::consts::FRAC_1_SQRT_2;
        body.placement = RigidPlacement::try_from(Plane {
            origin: Vec3::new(10., 20., 30.),
            x_axis: Vec3::new(c, c, 0.),
            y_axis: Vec3::new(-c, c, 0.),
            normal: Vec3::unit_z(),
        })
        .unwrap();
        let result = roll(
            &body,
            &rails(&body, Vec3::zero()),
            1.,
            FaceId("rotated".into()),
            T,
        )
        .unwrap()
        .body;
        let m = measure::measure(&result).unwrap();
        assert!(
            m.bounds
                .min
                .distance(Vec3::new(10. - 6. * c, 20. + 2. * c - 1., 30.))
                < 1e-9
        );
        assert!(
            m.bounds
                .max
                .distance(Vec3::new(10. + 8. * c, 20. + 14. * c, 34.))
                < 1e-9
        );
        let (x, y, z) = (4.039646011073514, 3.0354672840476606, 2.026729945720878);
        assert!(
            m.centroid
                .distance(Vec3::new(10. + c * (x - y), 20. + c * (x + y), 30. + z))
                < 1e-9
        );
    }
    #[test]
    fn all_eight_box_corners_preserve_geometry_and_atomic_history() {
        let before = stock();
        for x in [0., 8.] {
            for y in [0., 6.] {
                for z in [0., 4.] {
                    let p = Vec3::new(x, y, z);
                    let edges = rails(&before, p);
                    let entity = EntityIdV2::from(&before.id);
                    let mut s = KernelSessionV2::new("i1-star").unwrap();
                    s.import_bodies_atomic_at(0, vec![before.clone()]).unwrap();
                    let frozen = s.export_checkpoint_json().unwrap();
                    assert!(s
                        .execute(Cmd::FilletEdgeChain {
                            body: before.id.clone(),
                            edges: edges.clone(),
                            radius: 4.,
                            new_face: FaceId("star".into())
                        })
                        .is_err());
                    assert_eq!(s.export_checkpoint_json().unwrap(), frozen);
                    s.execute(Cmd::FilletEdgeChain {
                        body: before.id.clone(),
                        edges: edges.clone(),
                        radius: 1.,
                        new_face: FaceId("star".into()),
                    })
                    .unwrap();
                    let result = s.body(&entity).unwrap().clone();
                    let m = measure::measure(&result).unwrap();
                    assert!((m.volume - 188.30457122656).abs() < 1e-10);
                    let archive = s.export_checkpoint_json().unwrap();
                    let mut cold =
                        KernelSessionV2::import_checkpoint_json("i1-cold", &archive).unwrap();
                    cold.execute(Cmd::Undo {}).unwrap();
                    assert_eq!(cold.body(&entity).unwrap(), &before);
                    cold.execute(Cmd::Redo {}).unwrap();
                    assert_eq!(cold.body(&entity).unwrap(), &result);
                }
            }
        }
    }
}

#[cfg(test)]
mod exchange_tests {
    use super::*;
    use crate::brep::v2::step_io::{read_step, write_step, StepSchema};
    #[test]
    fn i1_round_star_and_nonbox_chamfer_step_exact() {
        let pose = RigidPlacement::try_from(Plane::xy()).unwrap();
        let stock = primitives::create_box(BodyId("star-step".into()), pose, 8., 6., 4.).unwrap();
        let edges=stock.edges.iter().filter(|e|matches!(e.curve,Curve3D::Line{start,end} if start==Vec3::zero()||end==Vec3::zero())).map(|e|e.id.clone()).collect::<Vec<_>>();
        let star = roll(&stock, &edges, 1., FaceId("star-round".into()), 1e-9)
            .unwrap()
            .body;
        use crate::brep::v2::sweep_extrude::{
            create_extrude_profile, PlanarProfile, ProfileSegment,
        };
        let xy = [[0., 0.], [4., 0.], [0., 4.]];
        let triangle = create_extrude_profile(
            BodyId("triangle-step".into()),
            &PlanarProfile {
                frame: Plane::xy(),
                outer: (0..3)
                    .map(|i| ProfileSegment::Line {
                        start: xy[i],
                        end: xy[(i + 1) % 3],
                    })
                    .collect(),
                holes: vec![],
            },
            Vec3::new(0., 0., 2.),
            1e-9,
        )
        .unwrap();
        let members=triangle.edges.iter().filter(|e|matches!(e.curve,Curve3D::Line{start,end} if start==Vec3::zero()||end==Vec3::zero())).enumerate().map(|(i,e)|super::super::edge_chamfer::ChamferStarMemberV2{edge:e.id.clone(),setback:0.5,new_face:FaceId(format!("bevel-{i}"))}).collect::<Vec<_>>();
        let oblique = super::super::edge_chamfer::chamfer_edge_star(&triangle, &members, 1e-9)
            .unwrap()
            .body;
        let m = measure::measure(&oblique).unwrap();
        assert!((m.volume - 1429. / 96.).abs() < 1e-10);
        assert!((m.area - (183. / 8. + 191. * 2f64.sqrt() / 16.)).abs() < 1e-10);
        for body in [&star, &oblique] {
            for schema in [StepSchema::Ap214, StepSchema::Ap242] {
                let step =
                    write_step(body, schema).unwrap_or_else(|e| panic!("{}: {e:?}", body.id.0));
                let back = read_step(&step).unwrap();
                assert_eq!(&back, body);
                assert_eq!(write_step(&back, schema).unwrap(), step);
                // Actual STEP mutation, not a source-text predicate:
                // claim a different real support for an incident PCURVE.
                let charts = step
                    .lines()
                    .filter_map(|ln| ln.split_once("=PCURVE('',"))
                    .collect::<Vec<_>>();
                let (name, first) = charts[0];
                let (support, rep) = first.split_once(',').unwrap();
                let other = charts
                    .iter()
                    .find_map(|(_, x)| x.split_once(',').map(|(s, _)| s).filter(|s| *s != support))
                    .unwrap();
                let original = format!("{name}=PCURVE('',{first}");
                let changed = format!("{name}=PCURVE('',{other},{rep}");
                assert!(read_step(&step.replacen(&original, &changed, 1)).is_err());
                // An unreferenced duplicate chart must not be silently dropped.
                let extra = format!("#999999=PCURVE('',{first}\nENDSEC;\nEND-ISO-10303-21;");
                assert!(
                    read_step(&step.replacen("ENDSEC;\nEND-ISO-10303-21;", &extra, 1)).is_err()
                );
            }
        }
    }
}
