//! Definition-local embedded planar shell certificate. Incidence comes only
//! from authored straight coedges. Nothing is welded, triangulated or healed.
use crate::exact_face_rings::{SkpCertifiedFaceRings, SkpCertifiedRing, certify_skp_face_rings};
use crate::{METRES_PER_INCH, SkpExactDefinition, SkpPromotedConvexPolyhedron, SkpSourceId};
use std::collections::{BTreeMap, BTreeSet};
use tomo_geom::{Plane, Vec3};
use tomo_nurbs::brep::v2::{
    BodyId, BrepBodyV2, BrepSchemaV2, Coedge, CoedgeId, Curve3D, Edge, EdgeId, Face, FaceId, Loop,
    LoopId, Orientation, PCurve2D, ParameterRange, RigidPlacement, Shell, ShellId, ShellKind,
    Surface3D, SurfaceDomain, Vertex, VertexId, validate::validate,
};

type Id = SkpSourceId;
type P = [i128; 3];
type Result<T> = std::result::Result<T, SkpPlanarPromotionError>;
const UNIT: ParameterRange = ParameterRange { min: 0., max: 1. };

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, thiserror::Error)]
#[serde(rename_all = "camelCase")]
#[error(
    "SKP planar shell {code} (face {face:?}, other face {other_face:?}, edge {edge:?}, vertex {vertex:?}): {detail}"
)]
pub struct SkpPlanarPromotionError {
    pub code: &'static str,
    pub face: Option<Id>,
    pub other_face: Option<Id>,
    pub edge: Option<Id>,
    pub vertex: Option<Id>,
    pub detail: String,
}
fn error(code: &'static str, detail: impl Into<String>) -> SkpPlanarPromotionError {
    SkpPlanarPromotionError {
        code,
        face: None,
        other_face: None,
        edge: None,
        vertex: None,
        detail: detail.into(),
    }
}

fn dot(a: P, b: P) -> i128 {
    (0..3).map(|k| a[k] * b[k]).sum()
}
fn sub(a: P, b: P) -> P {
    std::array::from_fn(|k| a[k] - b[k])
}
fn cross(a: P, b: P) -> P {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
fn gcd(mut a: i128, mut b: i128) -> i128 {
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a.abs()
}
fn coord(s: [f64; 3]) -> Option<P> {
    let p = s.map(|x| x * 4096.);
    p.iter()
        .all(|x| x.is_finite() && x.fract() == 0. && x.abs() <= (1 << 24) as f64)
        .then(|| p.map(|x| x as i128))
}
fn v3(s: [f64; 3]) -> Vec3 {
    Vec3::new(s[0], s[1], s[2])
}
fn rings(f: &SkpCertifiedFaceRings) -> impl Iterator<Item = &SkpCertifiedRing> {
    std::iter::once(&f.outer).chain(f.holes.iter())
}
#[derive(Clone, Copy)]
struct Seg {
    e: Id,
    a: Id,
    b: Id,
}
struct Patch {
    f: SkpCertifiedFaceRings,
    vs: BTreeSet<Id>,
    es: Vec<Seg>,
    n: P,
    min: P,
    max: P,
}
impl Patch {
    fn new(f: SkpCertifiedFaceRings, p: &BTreeMap<Id, P>) -> Self {
        let es: Vec<_> = rings(&f)
            .flat_map(|r| {
                r.coedges.iter().enumerate().map(|(i, c)| Seg {
                    e: c.edge,
                    a: r.vertices[i],
                    b: r.vertices[(i + 1) % r.vertices.len()],
                })
            })
            .collect();
        let vs: BTreeSet<_> = es.iter().map(|s| s.a).collect();
        let min = std::array::from_fn(|i| vs.iter().map(|v| p[v][i]).min().unwrap());
        let max = std::array::from_fn(|i| vs.iter().map(|v| p[v][i]).max().unwrap());
        let n = f.normal;
        let scale = gcd(gcd(n[0], n[1]), n[2]);
        Self {
            f,
            vs,
            es,
            n: n.map(|v| v / scale),
            min,
            max,
        }
    }
    fn side(&self, x: P, p: &BTreeMap<Id, P>) -> i128 {
        dot(self.n, sub(x, p[&self.f.outer.vertices[0]]))
    }
}
// Query point is (a*w + b*z)/(w+z). We evaluate *signs* of affine
// predicates at this point rather than turning exact plane hits into doubles.
// Checked products refuse the rare out-of-profile rational rather than wrap.
#[derive(Clone, Copy)]
struct Query {
    a: P,
    b: P,
    w: i128,
    z: i128,
}
impl Query {
    fn point(a: P) -> Self {
        Self {
            a,
            b: a,
            w: 1,
            z: 0,
        }
    }
    fn mid(a: P, b: P) -> Self {
        Self { a, b, w: 1, z: 1 }
    }
    fn at(a: P, b: P, sa: i128, sb: i128) -> Self {
        let g = gcd(sa, sb);
        Self {
            a,
            b,
            w: (sb / g).abs(),
            z: (sa / g).abs(),
        }
    }
    fn sign(self, f: impl Fn(P) -> i128) -> Option<i128> {
        let (a, b) = (f(self.a), f(self.b));
        if self.z == 0 {
            return Some(a.signum());
        }
        if a == 0 || b == 0 || a.signum() == b.signum() {
            return Some(if a != 0 { a.signum() } else { b.signum() });
        }
        let g = gcd(a, b);
        (a / g)
            .checked_mul(self.w)?
            .checked_add((b / g).checked_mul(self.z)?)
            .map(|x| x.signum())
    }
}
#[derive(PartialEq, Eq, Copy, Clone)]
enum Loc {
    Out,
    On,
    In,
}
fn orient(a: P, b: P, c: P, i: usize, j: usize) -> i128 {
    (b[i] - a[i]) * (c[j] - a[j]) - (b[j] - a[j]) * (c[i] - a[i])
}
fn loc(g: &Patch, q: Query, p: &BTreeMap<Id, P>) -> Option<Loc> {
    let i = (g.f.drop_axis + 1) % 3;
    let j = (i + 1) % 3;
    let mut inside = false;
    for s in &g.es {
        let (a, b) = (p[&s.a], p[&s.b]);
        let up_a = q.sign(|x| x[j] - a[j])?;
        let up_b = q.sign(|x| x[j] - b[j])?;
        let o = q.sign(|x| orient(a, b, x, i, j))?;
        if o == 0 && up_a * up_b <= 0 && q.sign(|x| x[i] - a[i])? * q.sign(|x| x[i] - b[i])? <= 0 {
            return Some(Loc::On);
        }
        if (up_a < 0) != (up_b < 0) && (o > 0) == (b[j] > a[j]) {
            inside = !inside;
        }
    }
    Some(if inside { Loc::In } else { Loc::Out })
}
fn intervals_overlap(a: i128, b: i128, c: i128, d: i128) -> bool {
    a.min(b) <= c.max(d) && c.min(d) <= a.max(b)
}
// Two coplanar source segments can meet only at a common owned endpoint,
// unless they are the very same edge. No vertex-on-unowned-edge T joints.
fn bad_segment(s: Seg, t: Seg, p: &BTreeMap<Id, P>, axis: usize) -> bool {
    if s.e == t.e {
        return false;
    }
    let (a, b, c, d) = (p[&s.a], p[&s.b], p[&t.a], p[&t.b]);
    let i = (axis + 1) % 3;
    let j = (i + 1) % 3;
    if !intervals_overlap(a[i], b[i], c[i], d[i]) || !intervals_overlap(a[j], b[j], c[j], d[j]) {
        return false;
    }
    let (oc, od) = (
        orient(a, b, c, i, j).signum(),
        orient(a, b, d, i, j).signum(),
    );
    let (oa, ob) = (
        orient(c, d, a, i, j).signum(),
        orient(c, d, b, i, j).signum(),
    );
    if oc * od > 0 || oa * ob > 0 {
        return false;
    }
    if ![s.a, s.b].iter().any(|x| *x == t.a || *x == t.b) {
        return true;
    }
    if oc != 0 || od != 0 {
        return false;
    }
    let k = if a[i] != b[i] { i } else { j };
    a[k].min(b[k]).max(c[k].min(d[k])) < a[k].max(b[k]).min(c[k].max(d[k]))
}
fn check_pair(x: &Patch, y: &Patch, p: &BTreeMap<Id, P>) -> Result<()> {
    if (0..3).any(|k| x.max[k] < y.min[k] || y.max[k] < x.min[k]) {
        return Ok(());
    }
    for (a, b) in [(x, y), (y, x)] {
        let mut sides = a.vs.iter().map(|k| b.side(p[k], p).signum());
        if let Some(s) = sides.next() {
            if s != 0 && sides.all(|v| v == s) {
                return Ok(());
            }
        }
    }
    let err = |code, detail, edge, vertex| SkpPlanarPromotionError {
        face: Some(x.f.face_id),
        other_face: Some(y.f.face_id),
        edge,
        vertex,
        ..error(code, detail)
    };
    let hit = |e, v| {
        err(
            "faceIntersection",
            "regions meet outside authored incidence",
            e,
            v,
        )
    };
    let loc_at = |g: &Patch, q| {
        loc(g, q, p).ok_or_else(|| {
            err(
                "predicateRange",
                "exact plane crossing exceeds bounded arithmetic",
                None,
                None,
            )
        })
    };
    for (a, b) in [(x, y), (y, x)] {
        for &s in &a.es {
            let (u, v) = (p[&s.a], p[&s.b]);
            let (du, dv) = (b.side(u, p), b.side(v, p));
            if du.signum() * dv.signum() > 0 {
                continue;
            }
            if du == 0 && dv == 0 {
                if b.es.iter().any(|t| t.e == s.e) {
                    continue;
                }
                if b.es.iter().any(|&t| bad_segment(s, t, p, b.f.drop_axis))
                    || loc_at(b, Query::mid(u, v))? != Loc::Out
                {
                    return Err(hit(Some(s.e), None));
                }
            } else if du != 0 && dv != 0 {
                if loc_at(b, Query::at(u, v, du, dv))? != Loc::Out {
                    return Err(hit(Some(s.e), None));
                }
            }
            for (k, d, w) in [(s.a, du, u), (s.b, dv, v)] {
                if d == 0 && !b.vs.contains(&k) && loc_at(b, Query::point(w))? != Loc::Out {
                    return Err(hit(Some(s.e), Some(k)));
                }
            }
        }
    }
    // For nonparallel planes, two shared endpoints do not authorize an
    // entire diagonal. Inspect each interval between consecutive shared
    // vertices: all other contact events were excluded in the edge checks.
    // Avoid crossing potentially large integer normals: if all of x's
    // certified noncollinear vertices lie on y, the two planes coincide.
    let shared: Vec<_> = x.vs.intersection(&y.vs).copied().collect();
    if shared.len() < 2 {
        return Ok(());
    }
    if x.vs.iter().all(|k| y.side(p[k], p) == 0) {
        // Twin directions are opposite by the shell check. Opposite supporting
        // normals therefore put both interiors on the same side of a shared edge.
        let axis = x.f.drop_axis;
        if x.n[axis].signum() != y.n[axis].signum() {
            if let Some(s) = x.es.iter().find(|s| y.es.iter().any(|t| t.e == s.e)) {
                return Err(hit(Some(s.e), None));
            }
        }
    } else {
        let mut shared = shared;
        let a = p[&shared[0]];
        let b = p[&shared[1]];
        let k = (0..3).find(|&k| a[k] != b[k]).unwrap(); // source positions globally unique
        shared.sort_by_key(|v| p[v][k]);
        for w in shared.windows(2) {
            if x.es.iter().any(|s| {
                ((s.a == w[0] && s.b == w[1]) || (s.a == w[1] && s.b == w[0]))
                    && y.es.iter().any(|t| s.e == t.e)
            }) {
                continue;
            }
            let m = Query::mid(p[&w[0]], p[&w[1]]);
            if loc_at(x, m)? != Loc::Out && loc_at(y, m)? != Loc::Out {
                return Err(hit(None, Some(w[0])));
            }
        }
    }
    Ok(())
}
fn reached(graph: &BTreeMap<Id, Vec<Id>>) -> BTreeSet<Id> {
    let mut seen = BTreeSet::new();
    let mut todo: Vec<_> = graph.keys().take(1).copied().collect();
    while let Some(k) = todo.pop() {
        if seen.insert(k) {
            todo.extend(graph[&k].iter().copied());
        }
    }
    seen
}

/// Promote one bounded, complete, embedded, outward-oriented planar shell
/// in definition space. Source holes retain their authored coedges and IDs.
/// Returns structured refusal rather than guessing intersections, repairs,
/// inner void shells, curved trims, or off-lattice coordinates.
pub fn promote_skp_exact_planar(
    def: &SkpExactDefinition,
    id: BodyId,
    tolerance: f64,
) -> Result<SkpPromotedConvexPolyhedron> {
    if !def.complete_source_geometry || !def.instances.is_empty() {
        return Err(error(
            "incompleteDefinition",
            "expected all local geometry and no nested instances",
        ));
    }
    if !tolerance.is_finite() || tolerance <= 0. || tolerance > 1e-8 {
        return Err(error("tolerance", "expected (0,1e-8] metres"));
    }
    if def.vertices_in.len() > 128
        || def.edges.len() > 378
        || def.faces.len() > 252
        || def.faces.is_empty()
        || def.vertices_in.len() != def.vertices_m.len()
        || def.faces.values().any(|f| f.loops.len() > 252)
        || !def
            .faces
            .values()
            .flat_map(|f| &f.loops)
            .try_fold(0usize, |x, r| x.checked_add(r.len()))
            .is_some_and(|x| x <= 756)
    {
        return Err(error(
            "sourceBudget",
            "expected 1..252 faces, <=128 vertices, <=378 edges and <=756 coedges on one consistent source chart",
        ));
    }
    let mut p = BTreeMap::new();
    let mut metric = BTreeMap::new();
    let mut unique = BTreeSet::new();
    for (&k, &raw) in &def.vertices_in {
        let fail = |code, msg| SkpPlanarPromotionError {
            vertex: Some(k),
            ..error(code, msg)
        };
        let q = coord(raw).ok_or_else(|| {
            fail(
                "offLattice",
                "source vertex outside bounded 1/4096-inch lattice",
            )
        })?;
        if !unique.insert(q) {
            return Err(fail(
                "duplicatePosition",
                "multiple source IDs at identical point",
            ));
        }
        let m = raw.map(|v| v * METRES_PER_INCH);
        if def.vertices_m.get(&k) != Some(&m) {
            return Err(fail(
                "metricMismatch",
                "SI vertex differs from source inches",
            ));
        }
        p.insert(k, q);
        metric.insert(k, v3(m));
    }
    let vertices: BTreeMap<_, _> = p
        .keys()
        .map(|&k| (k, VertexId(format!("skp-v{k}"))))
        .collect();
    let edges: BTreeMap<_, _> = def
        .edges
        .keys()
        .map(|&k| (k, EdgeId(format!("skp-e{k}"))))
        .collect();
    let faces: BTreeMap<_, _> = def
        .faces
        .keys()
        .map(|&k| (k, FaceId(format!("skp-f{k}"))))
        .collect();
    let mut distinct = BTreeSet::new();
    let mut edge_records = Vec::new();
    for (&k, e) in &def.edges {
        let [a, b] = e.vertices;
        if e.curve_id.is_some()
            || a == b
            || !p.contains_key(&a)
            || !p.contains_key(&b)
            || !distinct.insert((a.min(b), a.max(b)))
        {
            return Err(SkpPlanarPromotionError {
                edge: Some(k),
                ..error(
                    "invalidEdge",
                    "curved, degenerate, unowned or duplicated authored edge",
                )
            });
        }
        edge_records.push(Edge {
            id: edges[&k].clone(),
            start: vertices[&a].clone(),
            end: vertices[&b].clone(),
            curve: Curve3D::Line {
                start: metric[&a],
                end: metric[&b],
            },
            domain: UNIT,
        });
    }
    let mut patches = Vec::new();
    let mut incidence: BTreeMap<Id, Vec<(Id, usize, bool)>> = BTreeMap::new();
    let (mut records, mut loops, mut coedges) = (vec![], vec![], vec![]);
    // Signed boundary integral in lattice units; oriented inner loops subtract.
    // This fan sums determinants, not tessellated geometry. At most 756 terms
    // with coordinate magnitude <=2^24 gives ample signed i128 headroom.
    let mut volume6 = 0i128;
    for &fk in def.faces.keys() {
        let cert = certify_skp_face_rings(def, fk).map_err(|e| SkpPlanarPromotionError {
            face: Some(fk),
            edge: e.edge_id,
            vertex: e.vertex_id,
            ..error("invalidFaceRings", e.to_string())
        })?;
        let patch = Patch::new(cert, &p);
        let origin = metric[&patch.f.outer.vertices[0]];
        let normal = v3(patch.n.map(|q| q as f64)).normalize();
        let frame = Plane::from_origin_normal(origin, normal);
        let mut u = ParameterRange {
            min: f64::INFINITY,
            max: f64::NEG_INFINITY,
        };
        let mut v = u;
        let mut face_loops = Vec::new();
        for r in rings(&patch.f) {
            let base = p[&r.vertices[0]];
            for w in r.vertices[1..].windows(2) {
                volume6 += dot(base, cross(p[&w[0]], p[&w[1]]));
            }
            let mut uv = vec![];
            for k in &r.vertices {
                let d = metric[k] - origin;
                let (x, y) = (d.dot(frame.x_axis), d.dot(frame.y_axis));
                if !x.is_finite()
                    || !y.is_finite()
                    || frame.point_at(x, y).distance(metric[k]) > tolerance / 4.
                {
                    return Err(SkpPlanarPromotionError {
                        face: Some(fk),
                        vertex: Some(*k),
                        ..error("metricChart", "SI plane cannot reproduce authored trim")
                    });
                }
                u.min = u.min.min(x);
                u.max = u.max.max(x);
                v.min = v.min.min(y);
                v.max = v.max.max(y);
                uv.push([x, y]);
            }
            let lid = LoopId(format!("skp-l{fk}:{}", r.source_loop));
            let mut ids = vec![];
            for (i, c) in r.coedges.iter().enumerate() {
                let cid = CoedgeId(format!("skp-c{fk}:{}:{i}", r.source_loop));
                incidence
                    .entry(c.edge)
                    .or_default()
                    .push((fk, coedges.len(), c.forward));
                ids.push(cid.clone());
                coedges.push(Coedge {
                    id: cid,
                    edge: edges[&c.edge].clone(),
                    twin: None,
                    orientation: if c.forward {
                        Orientation::Forward
                    } else {
                        Orientation::Reversed
                    },
                    pcurve: PCurve2D::Line {
                        start: uv[i],
                        end: uv[(i + 1) % uv.len()],
                        domain: UNIT,
                    },
                });
            }
            loops.push(Loop {
                id: lid.clone(),
                coedges: ids,
            });
            face_loops.push(lid);
        }
        records.push(Face {
            id: faces[&fk].clone(),
            surface: Surface3D::Plane { frame },
            domain: SurfaceDomain { u, v },
            orientation: Orientation::Forward,
            outer_loop: Some(face_loops.remove(0)),
            inner_loops: face_loops,
        });
        patches.push(patch);
    }
    let mut dual = BTreeMap::<Id, Vec<Id>>::new();
    let mut stars = BTreeMap::<Id, BTreeMap<Id, Vec<Id>>>::new();
    for (&k, e) in &def.edges {
        let uses = incidence.get(&k).map(Vec::as_slice).unwrap_or(&[]);
        let fail = |code, msg| SkpPlanarPromotionError {
            face: uses.first().map(|u| u.0),
            other_face: uses.get(1).map(|u| u.0),
            edge: Some(k),
            ..error(code, msg)
        };
        let &[(f, a, da), (g, b, db)] = uses else {
            return Err(fail(
                "edgeOwnership",
                "expected exactly two authored face uses",
            ));
        };
        if f == g || da == db {
            return Err(fail(
                "edgeOrientation",
                "two distinct faces must traverse the edge oppositely",
            ));
        }
        coedges[a].twin = Some(coedges[b].id.clone());
        coedges[b].twin = Some(coedges[a].id.clone());
        dual.entry(f).or_default().push(g);
        dual.entry(g).or_default().push(f);
        for k in e.vertices {
            let star = stars.entry(k).or_default();
            star.entry(f).or_default().push(g);
            star.entry(g).or_default().push(f);
        }
    }
    for k in p.keys() {
        let ok = stars
            .get(k)
            .is_some_and(|s| s.values().all(|v| v.len() == 2) && reached(s).len() == s.len());
        if !ok {
            return Err(SkpPlanarPromotionError {
                vertex: Some(*k),
                ..error(
                    "vertexLink",
                    "vertex must have one closed fan of incident faces",
                )
            });
        }
    }
    let seen = reached(&dual);
    if let Some(&fk) = faces.keys().find(|k| !seen.contains(k)) {
        return Err(SkpPlanarPromotionError {
            face: Some(fk),
            ..error(
                "disconnectedShell",
                "definition contains disconnected surface components",
            )
        });
    }
    for (i, x) in patches.iter().enumerate() {
        for y in &patches[i + 1..] {
            check_pair(x, y, &p)?;
        }
    }
    if volume6 <= 0 {
        return Err(error(
            "nonpositiveVolume",
            "outward orientation and positive signed source volume required",
        ));
    }
    let body = BrepBodyV2 {
        schema: BrepSchemaV2::V2,
        id,
        placement: RigidPlacement::try_from(Plane::xy())
            .map_err(|e| error("placement", e.to_string()))?,
        shells: vec![Shell {
            id: ShellId("skp-shell".into()),
            kind: ShellKind::Outer,
            faces: faces.values().cloned().collect(),
        }],
        faces: records,
        loops,
        coedges,
        edges: edge_records,
        vertices: vertices
            .iter()
            .map(|(k, id)| Vertex {
                id: id.clone(),
                position: metric[k],
            })
            .collect(),
    };
    // Kernel's independent SI certificate checks source-to-chart lifts, Euler,
    // trim regions, nonlocal pair intervals, vertex links and volumetric closure.
    validate(&body, tolerance).map_err(|e| {
        use tomo_nurbs::brep::v2::{BrepV2Error::*, TopologyId};
        let mut issue = error("kernelValidation", e.to_string());
        let entity = match &e {
            InvalidGeometry { entity, .. }
            | InvalidTopology { entity, .. }
            | DuplicateId(entity)
            | MissingReference(entity) => Some(entity),
            _ => None,
        };
        match entity {
            Some(TopologyId::Vertex(id)) => {
                issue.vertex = vertices.iter().find_map(|(k, v)| (v == id).then_some(*k))
            }
            Some(TopologyId::Edge(id)) => {
                issue.edge = edges.iter().find_map(|(k, v)| (v == id).then_some(*k))
            }
            Some(TopologyId::Face(id)) => {
                issue.face = faces.iter().find_map(|(k, v)| (v == id).then_some(*k))
            }
            Some(TopologyId::Coedge(id)) => {
                for (edge, uses) in &incidence {
                    if let Some((face, _, _)) =
                        uses.iter().find(|(_, i, _)| body.coedges[*i].id == *id)
                    {
                        issue.edge = Some(*edge);
                        issue.face = Some(*face);
                        break;
                    }
                }
            }
            Some(TopologyId::Loop(id)) => {
                if let Some(f) = body
                    .faces
                    .iter()
                    .find(|f| f.outer_loop.as_ref() == Some(id) || f.inner_loops.contains(id))
                {
                    issue.face = faces.iter().find_map(|(k, v)| (*v == f.id).then_some(*k));
                }
            }
            _ => {}
        }
        issue
    })?;
    Ok(SkpPromotedConvexPolyhedron {
        body,
        vertices,
        edges,
        faces,
    })
}

#[cfg(test)]
#[path = "exact_planar_polyhedron_tests.rs"]
mod tests;
