//! Structural and geometric validation. Unsupported families fail closed.
//! A successful structural walk alone does not certify a body.
use super::*;
use std::collections::{BTreeMap, BTreeSet};
use std::f64::consts::{FRAC_PI_2, PI, TAU};
use tomo_geom::{Plane, Vec3};

#[path = "sphere_seam.rs"]
mod sphere_seam;

pub(super) fn spherical_seam_candidate(b: &BrepBodyV2) -> bool {
    sphere_seam::candidate(b)
}

type Check<T> = Result<T, BrepV2Error>;
type Uv = [f64; 2];

fn topo(entity: TopologyId, reason: &str) -> BrepV2Error {
    BrepV2Error::InvalidTopology {
        entity,
        reason: reason.into(),
    }
}
fn geom(entity: TopologyId, reason: &str) -> BrepV2Error {
    BrepV2Error::InvalidGeometry {
        entity,
        reason: reason.into(),
    }
}
fn unsupported(reason: &str) -> BrepV2Error {
    BrepV2Error::UnsupportedGeometry {
        operation: "validate",
        reason: reason.into(),
    }
}
fn finite(p: Vec3) -> bool {
    p.x.is_finite() && p.y.is_finite() && p.z.is_finite()
}
fn range(d: ParameterRange) -> bool {
    d.min.is_finite() && d.max.is_finite() && d.min < d.max && (d.max - d.min).is_finite()
}
fn fits(a: Vec3, b: Vec3, t: f64) -> bool {
    a.distance(b) <= t
}
fn index<T>(
    ids: &[T],
    id: impl Fn(&T) -> &str,
    entity: impl Fn(&T) -> TopologyId,
) -> Check<BTreeMap<&str, usize>> {
    let mut map = BTreeMap::new();
    for (i, row) in ids.iter().enumerate() {
        let k = id(row);
        if k.trim().is_empty() {
            return Err(topo(entity(row), "empty identifier"));
        }
        if map.insert(k, i).is_some() {
            return Err(BrepV2Error::DuplicateId(entity(row)));
        }
    }
    Ok(map)
}
struct Links {
    // Indices into the authoritative body arrays.
    edge_of: Vec<usize>,
    ends: Vec<(usize, usize)>,
    uses: Vec<Vec<usize>>,
    rings: Vec<Vec<usize>>,
    face_rings: Vec<Vec<usize>>,
    shell_faces: Vec<Vec<usize>>,
}
fn own(owners: &mut [Option<usize>], child: usize, parent: usize, id: TopologyId) -> Check<()> {
    if owners[child].replace(parent).is_some() {
        Err(topo(id, "more than one owner or repeated child"))
    } else {
        Ok(())
    }
}
fn owned(v: Vec<Option<usize>>, id: impl Fn(usize) -> TopologyId) -> Check<Vec<usize>> {
    v.into_iter()
        .enumerate()
        .map(|(i, x)| x.ok_or_else(|| topo(id(i), "unowned entity")))
        .collect()
}
fn connected(adj: &[Vec<usize>], first: usize) -> BTreeSet<usize> {
    let mut seen = BTreeSet::new();
    let mut stack = vec![first];
    while let Some(i) = stack.pop() {
        if seen.insert(i) {
            stack.extend(adj[i].iter().copied());
        }
    }
    seen
}
impl Links {
    fn build(b: &BrepBodyV2) -> Check<Self> {
        macro_rules! idx {
            ($t:ident,$xs:ident) => {
                index(
                    &b.$xs,
                    |x| x.id.0.as_str(),
                    |x| TopologyId::$t(x.id.clone()),
                )?
            };
        }
        let _shell = idx!(Shell, shells);
        let face = idx!(Face, faces);
        let ring = idx!(Loop, loops);
        let co = idx!(Coedge, coedges);
        let edge = idx!(Edge, edges);
        let vert = idx!(Vertex, vertices);
        macro_rules! find {
            ($m:expr,$id:expr,$t:ident) => {
                *$m.get($id.0.as_str())
                    .ok_or_else(|| BrepV2Error::MissingReference(TopologyId::$t($id.clone())))?
            };
        }
        if b.id.0.trim().is_empty() || b.shells.is_empty() {
            return Err(topo(
                TopologyId::Body(b.id.clone()),
                "body must be named and have a shell",
            ));
        }
        let mut fo = vec![None; b.faces.len()];
        let mut shell_faces = vec![vec![]; b.shells.len()];
        for (i, s) in b.shells.iter().enumerate() {
            if s.faces.is_empty() {
                return Err(topo(TopologyId::Shell(s.id.clone()), "empty shell"));
            }
            for f in &s.faces {
                let j = find!(face, f, Face);
                own(&mut fo, j, i, TopologyId::Face(f.clone()))?;
                shell_faces[i].push(j);
            }
        }
        let face_shell = owned(fo, |i| TopologyId::Face(b.faces[i].id.clone()))?;
        let mut lo = vec![None; b.loops.len()];
        let mut face_rings = vec![vec![]; b.faces.len()];
        for (i, f) in b.faces.iter().enumerate() {
            if f.outer_loop.is_none() && !f.inner_loops.is_empty() {
                return Err(topo(
                    TopologyId::Face(f.id.clone()),
                    "holes without outer loop",
                ));
            }
            for l in f.outer_loop.iter().chain(f.inner_loops.iter()) {
                let j = find!(ring, l, Loop);
                own(&mut lo, j, i, TopologyId::Loop(l.clone()))?;
                face_rings[i].push(j);
            }
        }
        let loop_face = owned(lo, |i| TopologyId::Loop(b.loops[i].id.clone()))?;
        let mut cu = vec![None; b.coedges.len()];
        let mut rings = vec![vec![]; b.loops.len()];
        for (i, l) in b.loops.iter().enumerate() {
            if l.coedges.is_empty() {
                return Err(topo(TopologyId::Loop(l.id.clone()), "empty loop"));
            }
            for c in &l.coedges {
                let j = find!(co, c, Coedge);
                own(&mut cu, j, i, TopologyId::Coedge(c.clone()))?;
                rings[i].push(j);
            }
        }
        let co_loop = owned(cu, |i| TopologyId::Coedge(b.coedges[i].id.clone()))?;
        let mut used = vec![false; b.vertices.len()];
        let mut ends = Vec::new();
        for e in &b.edges {
            let a = find!(vert, e.start, Vertex);
            let z = find!(vert, e.end, Vertex);
            used[a] = true;
            used[z] = true;
            ends.push((a, z));
        }
        if let Some(i) = used.iter().position(|x| !*x) {
            return Err(topo(
                TopologyId::Vertex(b.vertices[i].id.clone()),
                "unreferenced vertex",
            ));
        }
        let mut uses = vec![vec![]; b.edges.len()];
        let mut edge_of = Vec::new();
        for (i, c) in b.coedges.iter().enumerate() {
            let j = find!(edge, c.edge, Edge);
            edge_of.push(j);
            uses[j].push(i);
        }
        let mut adj = vec![vec![]; b.faces.len()];
        for (i, v) in uses.iter().enumerate() {
            let face_of = |c: usize| loop_face[co_loop[c]];
            let err = || {
                topo(
                    TopologyId::Edge(b.edges[i].id.clone()),
                    "non-manifold edge or invalid twin pairing",
                )
            };
            match v.as_slice() {
                &[a] if b.shells[face_shell[face_of(a)]].kind == ShellKind::Open
                    && b.coedges[a].twin.is_none() => {}
                &[a, z] => {
                    let (x, y) = (&b.coedges[a], &b.coedges[z]);
                    let (f, g) = (face_of(a), face_of(z));
                    if x.twin.as_ref() != Some(&y.id)
                        || y.twin.as_ref() != Some(&x.id)
                        || x.orientation == y.orientation
                        || face_shell[f] != face_shell[g]
                    {
                        return Err(err());
                    }
                    adj[f].push(g);
                    adj[g].push(f);
                }
                _ => return Err(err()),
            }
        }
        let inc = Self {
            edge_of,
            ends,
            uses,
            rings,
            face_rings,
            shell_faces,
        };
        for (i, cs) in inc.rings.iter().enumerate() {
            for j in 0..cs.len() {
                if inc.directed(b, cs[j]).1 != inc.directed(b, cs[(j + 1) % cs.len()]).0 {
                    return Err(topo(
                        TopologyId::Loop(b.loops[i].id.clone()),
                        "successive coedges do not meet at the same persistent vertex",
                    ));
                }
            }
        }
        for (i, fs) in inc.shell_faces.iter().enumerate() {
            if connected(&adj, fs[0]).len() != fs.len() {
                return Err(topo(
                    TopologyId::Shell(b.shells[i].id.clone()),
                    "face adjacency is disconnected",
                ));
            }
        }
        Ok(inc)
    }
    fn directed(&self, b: &BrepBodyV2, c: usize) -> (usize, usize) {
        let (a, z) = self.ends[self.edge_of[c]];
        if b.coedges[c].orientation == Orientation::Forward {
            (a, z)
        } else {
            (z, a)
        }
    }
}
fn cross(a: Uv, b: Uv, c: Uv) -> f64 {
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}
fn dist(a: Uv, b: Uv) -> f64 {
    (b[0] - a[0]).hypot(b[1] - a[1])
}
fn segments(r: &[Uv]) -> impl Iterator<Item = (Uv, Uv)> + '_ {
    r.iter().copied().zip(r.iter().copied().cycle().skip(1))
}
fn apart(a: Uv, b: Uv, c: Uv, d: Uv, t: f64) -> bool {
    if (0..2).any(|i| a[i].max(b[i]) + t < c[i].min(d[i]) || c[i].max(d[i]) + t < a[i].min(b[i])) {
        return true;
    }
    let side = |a, b, c, d| {
        let k = dist(a, b) * t;
        let m = cross(a, b, c);
        let n = cross(a, b, d);
        m.min(n) > k || m.max(n) < -k
    };
    side(a, b, c, d) || side(c, d, a, b)
}
fn inside(p: Uv, r: &[Uv]) -> bool {
    segments(r)
        .filter(|&(a, b)| (a[1] > p[1]) != (b[1] > p[1]) && (cross(a, b, p) > 0.) == (b[1] > a[1]))
        .count()
        % 2
        == 1
}
// Returns signed area; subtract a nearby origin before summing, including
// when a face uses large UV offsets. No derived mesh participates.
fn region(rings: &[Vec<Uv>], orientation: Orientation, t: f64) -> Option<f64> {
    let mut total = 0.;
    for (i, r) in rings.iter().enumerate() {
        if r.len() < 3 {
            return None;
        }
        let mut twice = 0.;
        let mut perimeter = 0.;
        for (j, (a, b)) in segments(r).enumerate() {
            let z = r[(j + 2) % r.len()];
            let l = dist(a, b);
            if l <= t || !l.is_finite() {
                return None;
            }
            // Nearly-collinear *backtracking* invalidates a boundary even if
            // its total signed area is nonzero. Straight subdivisions are OK.
            if cross(a, b, z).abs() <= t * l
                && (b[0] - a[0]) * (z[0] - b[0]) + (b[1] - a[1]) * (z[1] - b[1]) < 0.
            {
                return None;
            }
            for (k, (c, d)) in segments(r).enumerate().skip(j + 2) {
                if !(j == 0 && k + 1 == r.len()) && !apart(a, b, c, d, t) {
                    return None;
                }
            }
            twice += cross(r[0], a, b);
            perimeter += l;
        }
        if !twice.is_finite()
            || twice.abs() <= t * perimeter
            || (twice > 0.) != ((i == 0) == (orientation == Orientation::Forward))
        {
            return None;
        }
        for (j, q) in rings[..i].iter().enumerate() {
            if !segments(r).all(|(a, b)| segments(q).all(|(c, d)| apart(a, b, c, d, t))) {
                return None;
            }
            if inside(r[0], q) != (j == 0) || inside(q[0], r) {
                return None;
            }
        }
        total += 0.5 * twice;
    }
    (total.is_finite() && total.abs() > t * t).then_some(total)
}
fn in_d(x: f64, d: ParameterRange, t: f64) -> bool {
    x.is_finite() && x >= d.min - t && x <= d.max + t
}
fn frame_p(f: Plane, uv: Uv) -> Vec3 {
    f.origin + f.x_axis * uv[0] + f.y_axis * uv[1]
}
fn checked_plane(f: &Face) -> Check<Plane> {
    let Surface3D::Plane { frame } = f.surface else {
        return Err(unsupported("nonplanar trimmed face"));
    };
    RigidPlacement::try_from(frame)
        .map_err(|_| geom(TopologyId::Face(f.id.clone()), "invalid surface frame"))?;
    Ok(frame)
}
// Affine lifted segments have their maximum deviation at an endpoint.
fn planar_area(b: &BrepBodyV2, a: &Links, fi: usize, frame: Plane, t: f64) -> Check<f64> {
    let f = &b.faces[fi];
    let id = || TopologyId::Face(f.id.clone());
    let mut loops = vec![];
    for &li in &a.face_rings[fi] {
        let mut uv = vec![];
        let mut prev = None;
        let mut first = None;
        for &ci in &a.rings[li] {
            let c = &b.coedges[ci];
            let e = &b.edges[a.edge_of[ci]];
            let Curve3D::Line { start, end } = e.curve else {
                return Err(unsupported("nonlinear planar boundary"));
            };
            let PCurve2D::Line {
                start: u,
                end: v,
                domain,
            } = c.pcurve
            else {
                return Err(unsupported("nonlinear planar pcurve"));
            };
            if !range(domain)
                || ![u, v]
                    .iter()
                    .all(|q| in_d(q[0], f.domain.u, t) && in_d(q[1], f.domain.v, t))
            {
                return Err(geom(
                    TopologyId::Coedge(c.id.clone()),
                    "invalid pcurve domain or endpoints outside face domain",
                ));
            }
            let (s, z) = if c.orientation == Orientation::Forward {
                (e.domain.min, e.domain.max)
            } else {
                (e.domain.max, e.domain.min)
            };
            if !fits(frame_p(frame, u), start.lerp(end, s), t)
                || !fits(frame_p(frame, v), start.lerp(end, z), t)
            {
                return Err(geom(
                    TopologyId::Coedge(c.id.clone()),
                    "3D edge and lifted UV trim disagree",
                ));
            }
            if prev.is_some_and(|p| dist(p, u) > t) {
                return Err(geom(id(), "UV loop has a gap"));
            }
            prev = Some(v);
            first.get_or_insert(u);
            uv.push(u);
        }
        if !matches!((prev,first),(Some(z),Some(s)) if dist(z,s)<=t) {
            return Err(geom(id(), "UV loop not closed"));
        }
        loops.push(uv);
    }
    if loops.is_empty() {
        return Err(geom(id(), "plane requires finite outer trim"));
    }
    region(&loops, f.orientation, t).ok_or_else(|| {
        geom(
            id(),
            "invalid region: winding, size, separation or containment",
        )
    })
}
fn topo_invariants(b: &BrepBodyV2, a: &Links) -> Check<()> {
    // Links of a vertex must be one cycle (interior) or one path (boundary).
    // Nodes are edge *ends*, distinguishing the two ends of a periodic edge.
    let mut adj = vec![vec![]; 2 * b.edges.len()];
    let mut per_vertex = vec![vec![]; b.vertices.len()];
    for (i, &(s, z)) in a.ends.iter().enumerate() {
        per_vertex[s].push(2 * i);
        per_vertex[z].push(2 * i + 1);
    }
    let begin = |c: usize| {
        2 * a.edge_of[c] + usize::from(b.coedges[c].orientation == Orientation::Reversed)
    };
    for ring in &a.rings {
        for j in 0..ring.len() {
            let i = begin(ring[j]) ^ 1;
            let k = begin(ring[(j + 1) % ring.len()]);
            adj[i].push(k);
            adj[k].push(i);
        }
    }
    for (i, nodes) in per_vertex.iter().enumerate() {
        let n1 = nodes.iter().filter(|&&v| adj[v].len() == 1).count();
        if !matches!(n1, 0 | 2)
            || nodes.iter().any(|&v| !(1..=2).contains(&adj[v].len()))
            || connected(&adj, nodes[0]).len() != nodes.len()
        {
            return Err(topo(
                TopologyId::Vertex(b.vertices[i].id.clone()),
                "disconnected or branched vertex link",
            ));
        }
    }
    for (si, faces) in a.shell_faces.iter().enumerate() {
        // Naturally boundaryless supports have a known intrinsic topology,
        // not a fake disk face in an artificial V-E+F cell decomposition.
        if faces.len() == 1 && a.face_rings[faces[0]].is_empty() {
            continue;
        }
        let mut vertices = BTreeSet::new();
        let mut edges = BTreeSet::new();
        let mut fc = 0_i64;
        for &fi in faces {
            fc += 1 - b.faces[fi].inner_loops.len() as i64;
            for &li in &a.face_rings[fi] {
                for &ci in &a.rings[li] {
                    let ei = a.edge_of[ci];
                    edges.insert(ei);
                    let (x, y) = a.ends[ei];
                    vertices.insert(x);
                    vertices.insert(y);
                }
            }
        }
        let mut badj = BTreeMap::<usize, Vec<usize>>::new();
        for &ei in &edges {
            if a.uses[ei].len() == 1 {
                let (x, y) = a.ends[ei];
                badj.entry(x).or_default().push(y);
                badj.entry(y).or_default().push(x);
            }
        }
        let mut seen = BTreeSet::new();
        let mut boundaries = 0_i64;
        for (&v, nn) in &badj {
            if nn.len() != 2 {
                return Err(topo(
                    TopologyId::Shell(b.shells[si].id.clone()),
                    "boundary is not a simple cycle",
                ));
            }
            if !seen.contains(&v) {
                boundaries += 1;
                let mut stk = vec![v];
                while let Some(n) = stk.pop() {
                    if seen.insert(n) {
                        stk.extend(badj[&n].iter().copied());
                    }
                }
            }
        }
        let defect = 2 - boundaries - (vertices.len() as i64 - edges.len() as i64 + fc);
        if defect < 0
            || defect % 2 != 0
            || ((boundaries > 0) != (b.shells[si].kind == ShellKind::Open))
        {
            return Err(topo(
                TopologyId::Shell(b.shells[si].id.clone()),
                "Euler characteristic or declared closure is inconsistent",
            ));
        }
    }
    Ok(())
}
fn aerr(f: &Face, s: &str) -> BrepV2Error {
    geom(TopologyId::Face(f.id.clone()), s)
}
fn angle_eq(a: f64, b: f64) -> bool {
    (a - b).abs() <= 32. * f64::EPSILON * TAU
}
fn direction(fr: Plane, t: f64) -> Vec3 {
    fr.x_axis * t.cos() + fr.y_axis * t.sin()
}
// A lifted iso-trim is an affine segment or C + A cos(w*s) + B sin(w*s),
// s in [0,1]. Comparing coefficients bounds the *whole* edge, unlike a
// sampled midpoint check which would accept aliased turns or wrong trims.
enum Trace {
    Segment(Vec3, Vec3),
    Harmonic { c: Vec3, a: Vec3, b: Vec3, w: f64 },
}
fn harmonic(o: Vec3, x: Vec3, y: Vec3, from: f64, to: f64) -> Trace {
    let (s, c) = from.sin_cos();
    Trace::Harmonic {
        c: o,
        a: x * c + y * s,
        b: (-x * s + y * c) * (to - from).signum(),
        w: (to - from).abs(),
    }
}
fn trace_edge(e: &Edge, o: Orientation, t: f64) -> Check<Trace> {
    trace_curve(&e.curve, e.domain, o, t, &e.id)
}
fn trace_curve(
    curve: &Curve3D,
    domain: ParameterRange,
    o: Orientation,
    t: f64,
    edge_id: &EdgeId,
) -> Check<Trace> {
    let err = |r| geom(TopologyId::Edge(edge_id.clone()), r);
    let (mut s, mut z) = (domain.min, domain.max);
    if !range(domain) {
        return Err(err("nonincreasing or nonfinite 3D curve domain"));
    }
    if o == Orientation::Reversed {
        std::mem::swap(&mut s, &mut z);
    }
    match curve {
        Curve3D::Line { start, end } => {
            if !finite(*start) || !finite(*end) {
                return Err(err("nonfinite line"));
            }
            let (a, b) = (start.lerp(*end, s), start.lerp(*end, z));
            if !finite(a) || !finite(b) || !(a.distance(b) > t && a.distance(b).is_finite()) {
                return Err(err("degenerate or nonfinite trimmed line"));
            }
            Ok(Trace::Segment(a, b))
        }
        Curve3D::Circle { frame, radius } | Curve3D::Arc { frame, radius, .. } => {
            if let Curve3D::Arc { angles, .. } = curve {
                if !range(*angles) || s.min(z) < angles.min || s.max(z) > angles.max {
                    return Err(err("trim outside arc domain"));
                }
            }
            if RigidPlacement::try_from(*frame).is_err()
                || !radius.is_finite()
                || *radius <= t
                || (s - z).abs() > TAU + 32. * f64::EPSILON * TAU
            {
                return Err(err("invalid circular curve"));
            }
            Ok(harmonic(
                frame.origin,
                frame.x_axis * *radius,
                frame.y_axis * *radius,
                s,
                z,
            ))
        }
        _ => Err(unsupported("cannot bound this 3D curve/trim pair")),
    }
}
impl Trace {
    fn shifted(self, d: Vec3) -> Self {
        match self {
            Self::Segment(x, y) => Self::Segment(x + d, y + d),
            Self::Harmonic { c, a, b, w } => Self::Harmonic { c: c + d, a, b, w },
        }
    }
    fn ends(&self) -> (Vec3, Vec3) {
        match *self {
            Self::Segment(a, b) => (a, b),
            Self::Harmonic { c, a, b, w } => (c + a, c + a * w.cos() + b * w.sin()),
        }
    }
    fn matches(&self, other: &Self, t: f64) -> bool {
        match (self, other) {
            (Self::Segment(a, b), Self::Segment(c, d)) => fits(*a, *c, t) && fits(*b, *d, t),
            (
                Self::Harmonic { c, a, b, w },
                Self::Harmonic {
                    c: d,
                    a: e,
                    b: f,
                    w: g,
                },
            ) => {
                // Differential phase term bounded via |sin x - sin y| <= |x-y|.
                c.distance(*d)
                    + a.distance(*e)
                    + b.distance(*f)
                    + (w - g).abs() * (e.length() + f.length())
                    <= t
            }
            _ => false,
        }
    }
}
fn check_edges(b: &BrepBodyV2, a: &Links, t: f64) -> Check<()> {
    check_edges_except(b, a, t, None)
}
fn check_edges_except(b: &BrepBodyV2, a: &Links, t: f64, curved: Option<usize>) -> Check<()> {
    for v in &b.vertices {
        if !finite(v.position) {
            return Err(geom(TopologyId::Vertex(v.id.clone()), "nonfinite vertex"));
        }
    }
    for (i, e) in b.edges.iter().enumerate() {
        if curved == Some(i) {
            continue;
        }
        let trace = trace_edge(e, Orientation::Forward, t)?;
        let (s, z) = trace.ends();
        let (x, y) = a.ends[i];
        if !fits(s, b.vertices[x].position, t) || !fits(z, b.vertices[y].position, t) {
            return Err(geom(
                TopologyId::Edge(e.id.clone()),
                "3D curve endpoints disagree with vertices",
            ));
        }
        if x == y && !matches!(trace,Trace::Harmonic{w,..} if angle_eq(w,TAU)) {
            return Err(geom(
                TopologyId::Edge(e.id.clone()),
                "collapsed curve is not periodic",
            ));
        }
    }
    Ok(())
}
// A full disk is exactly one circle, including its pcurve traversal sense.
fn disk(b: &BrepBodyV2, a: &Links, i: usize, t: f64) -> Check<()> {
    let f = &b.faces[i];
    let fr = checked_plane(f)?;
    let err = |m| aerr(f, m);
    let [ri] = a.face_rings[i].as_slice() else {
        return Err(unsupported("non-disk cap"));
    };
    let [ci] = a.rings[*ri].as_slice() else {
        return Err(unsupported("non-circular or segmented cap"));
    };
    let c = &b.coedges[*ci];
    let PCurve2D::Arc {
        center,
        radius,
        angles,
        reversed,
    } = c.pcurve
    else {
        return Err(unsupported("disk lacks circular UV trim"));
    };
    if !range(angles)
        || !angle_eq(angles.max - angles.min, TAU)
        || !radius.is_finite()
        || radius <= t
        || reversed != (f.orientation == Orientation::Reversed)
        || ![center[0] - radius, center[0] + radius]
            .iter()
            .all(|&x| in_d(x, f.domain.u, t))
        || ![center[1] - radius, center[1] + radius]
            .iter()
            .all(|&x| in_d(x, f.domain.v, t))
    {
        return Err(err("invalid full disk trim/domain/winding"));
    }
    let (s, z) = if reversed {
        (angles.max, angles.min)
    } else {
        (angles.min, angles.max)
    };
    let trace = harmonic(
        frame_p(fr, center),
        fr.x_axis * radius,
        fr.y_axis * radius,
        s,
        z,
    );
    if !trace.matches(&trace_edge(&b.edges[a.edge_of[*ci]], c.orientation, t)?, t) {
        return Err(err("disk and circular trim disagree in 3D"));
    }
    Ok(())
}
fn analytic_frame(f: &Face, t: f64) -> Check<Plane> {
    let good = |x: f64| x > t && x.is_finite();
    let fr = match f.surface {
        Surface3D::Cylinder { frame, radius } | Surface3D::Sphere { frame, radius }
            if good(radius) =>
        {
            frame
        }
        Surface3D::Cone {
            apex_frame,
            semi_angle,
        } if semi_angle > 0. && semi_angle < FRAC_PI_2 => apex_frame,
        Surface3D::Torus {
            frame,
            major_radius,
            minor_radius,
        } if good(minor_radius) && good(major_radius - minor_radius) => frame,
        _ => return Err(aerr(f, "invalid analytic surface parameters")),
    };
    RigidPlacement::try_from(fr).map_err(|_| aerr(f, "invalid analytic surface frame"))?;
    Ok(fr)
}
// Certify a full rectangle in an analytic support's parameter plane. Allow
// only the documented natural boundaries: collapsed cone apex, sphere pole
// and the identified longitude seam on a spherical cap. Other trim domains
// cannot inherit the primitive's full analytic volume.
// A single bounded analytic face, never a closed cylinder or a periodic seam.
pub(super) fn finite_open_cylinder(b: &BrepBodyV2) -> bool {
    let ([s], [f]) = (b.shells.as_slice(), b.faces.as_slice()) else {
        return false;
    };
    let a = [
        0.,
        FRAC_PI_2,
        std::f64::consts::PI,
        std::f64::consts::PI + FRAC_PI_2,
        TAU,
    ];
    let (Some(lo), Some(hi)) = (
        a.iter().position(|&x| x == f.domain.u.min),
        a.iter().position(|&x| x == f.domain.u.max),
    ) else {
        return false;
    };
    s.kind == ShellKind::Open
        && matches!(f.surface, Surface3D::Cylinder { .. })
        && hi > lo
        && hi - lo <= 2
        && b.vertices.len() == 4
        && b.edges.len() == 4
        && b.coedges.len() == 4
        && b.loops.len() == 1
        && f.inner_loops.is_empty() && b.coedges.iter().all(|c| {
        c.twin.is_none()
            && matches!(c.pcurve, PCurve2D::Line{domain, ..} if domain.min==0. && domain.max==1.)
    })
        && b.edges
            .iter()
            .filter(|e| matches!(e.curve, Curve3D::Arc { .. }))
            .count()
            == 2
        && b.edges
            .iter()
            .filter(|e| matches!(e.curve, Curve3D::Line { .. }))
            .count()
            == 2
}
fn curved_patch(b: &BrepBodyV2, a: &Links, i: usize, t: f64) -> Check<()> {
    let f = &b.faces[i];
    let fr = analytic_frame(f, t)?;
    let err = |m| aerr(f, m);
    let [ri] = a.face_rings[i].as_slice() else {
        return Err(unsupported(
            "analytic face has no explicit rectangular/disk trim or has holes",
        ));
    };
    if f.orientation != Orientation::Forward {
        return Err(unsupported("reversed analytic patch"));
    }
    let (lo, hi) = (f.domain.u.min, f.domain.u.max);
    let (v0, v1) = (f.domain.v.min, f.domain.v.max);
    if !angle_eq(hi - lo, TAU) && !finite_open_cylinder(b) {
        return Err(unsupported("incomplete analytic surface revolution"));
    }
    let std = [[lo, v0], [hi, v0], [hi, v1], [lo, v1]];
    let mut expected = vec![0, 1, 2, 3];
    match f.surface {
        Surface3D::Sphere { .. } => {
            if angle_eq(v0, 0.) && angle_eq(v1, FRAC_PI_2) {
                expected = vec![0]
            } else if angle_eq(v0, -FRAC_PI_2) && angle_eq(v1, 0.) {
                expected = vec![2]
            } else {
                return Err(unsupported(
                    "only hemispherical explicit trims are certified",
                ));
            }
        }
        Surface3D::Cone { .. } => {
            if v0 < 0. || v1 - v0 <= t {
                return Err(unsupported("noncanonical cone trim or degenerate height"));
            }
            if v0 == 0. {
                expected = vec![1, 2, 3]
            }
        }
        Surface3D::Torus { .. }
            if !angle_eq(v1 - v0, TAU)
                && !((v0 == 0. && v1 == FRAC_PI_2) || (v0 == -FRAC_PI_2 && v1 == 0.)) =>
        {
            return Err(unsupported("incomplete toroidal revolution"))
        }
        _ => {}
    }
    let mut sides = vec![];
    for &ci in &a.rings[*ri] {
        let c = &b.coedges[ci];
        let PCurve2D::Line {
            start: p,
            end: q,
            domain,
        } = c.pcurve
        else {
            return Err(unsupported("nonlinear trim in analytic surface UV"));
        };
        if !range(domain) {
            return Err(err("invalid UV parameter interval"));
        }
        // Requiring the actual UV intervals to agree avoids using a length
        // tolerance in angular space or accepting a shrunken/full-turn trim.
        let side = (0..4)
            .find(|&k| p == std[k] && q == std[(k + 1) % 4])
            .ok_or_else(|| err("trim is not a directed full domain side"))?;
        sides.push(side);
        let u = p[0];
        let v = p[1];
        let dir = direction(fr, u);
        let lift = if side % 2 == 0 {
            let (center, rad) = match f.surface {
                Surface3D::Cylinder { radius, .. } => (fr.origin + fr.normal * v, radius),
                Surface3D::Cone { semi_angle, .. } => {
                    (fr.origin + fr.normal * v, v * semi_angle.tan())
                }
                Surface3D::Sphere { radius, .. } => {
                    (fr.origin + fr.normal * (radius * v.sin()), radius * v.cos())
                }
                Surface3D::Torus {
                    major_radius,
                    minor_radius,
                    ..
                } => (
                    fr.origin + fr.normal * (minor_radius * v.sin()),
                    major_radius + minor_radius * v.cos(),
                ),
                _ => return Err(unsupported("nonanalytic trim")),
            };
            harmonic(center, fr.x_axis * rad, fr.y_axis * rad, u, q[0])
        } else {
            match f.surface {
                Surface3D::Cylinder { radius, .. } => Trace::Segment(
                    fr.origin + dir * radius + fr.normal * v,
                    fr.origin + dir * radius + fr.normal * q[1],
                ),
                Surface3D::Cone { semi_angle, .. } => {
                    let step = fr.normal + dir * semi_angle.tan();
                    Trace::Segment(fr.origin + step * v, fr.origin + step * q[1])
                }
                Surface3D::Torus {
                    major_radius,
                    minor_radius,
                    ..
                } => harmonic(
                    fr.origin + dir * major_radius,
                    dir * minor_radius,
                    fr.normal * minor_radius,
                    v,
                    q[1],
                ),
                _ => return Err(unsupported("unsupported analytic meridian")),
            }
        };
        if !lift.matches(&trace_edge(&b.edges[a.edge_of[ci]], c.orientation, t)?, t) {
            return Err(err(
                "lifted analytic trim does not match 3D edge on its full interval",
            ));
        }
    }
    if sides.len() != expected.len()
        || !(0..sides.len()).any(|offset| {
            (0..sides.len()).all(|k| sides[(k + offset) % sides.len()] == expected[k])
        })
    {
        return Err(err("missing, repeated or out-of-order support boundary"));
    }
    Ok(())
}
// Natural closed supports have no physical boundary. Do not invent a
// seam or poles solely to make a polygonal Euler count look like a solid.
fn natural_closed(f: &Face, t: f64) -> Check<()> {
    if f.orientation != Orientation::Forward {
        return Err(aerr(f, "inward boundaryless outer shell"));
    }
    let _ = analytic_frame(f, t)?;
    let d = f.domain;
    if d.u.min != 0. || d.u.max != TAU {
        return Err(unsupported("incomplete natural longitude domain"));
    }
    let volume = match f.surface {
        Surface3D::Sphere { radius, .. } if d.v.min == -FRAC_PI_2 && d.v.max == FRAC_PI_2 => {
            4. * PI * radius.powi(3) / 3.
        }
        Surface3D::Torus {
            major_radius,
            minor_radius,
            ..
        } if d.v.min == 0. && d.v.max == TAU => 2. * PI * PI * major_radius * minor_radius.powi(2),
        _ => {
            return Err(unsupported(
                "only full sphere or regular ring torus may omit every boundary",
            ))
        }
    };
    if volume.is_finite() && volume > t.powi(3) {
        Ok(())
    } else {
        Err(aerr(f, "nonfinite or sub-tolerance volume"))
    }
}
// Call after validation when used outside this module. Shape extraction
// alone does not certify the topology, which solid_analytic checks below.
pub(super) fn hemisphere_support(b: &BrepBodyV2) -> Option<(&Face, &Face, Plane, f64)> {
    let ([shell], [a, b]) = (b.shells.as_slice(), b.faces.as_slice()) else {
        return None;
    };
    if shell.kind != ShellKind::Outer {
        return None;
    }
    let (f, cap) = if matches!(a.surface, Surface3D::Sphere { .. }) {
        (a, b)
    } else {
        (b, a)
    };
    let Surface3D::Sphere { frame, radius } = f.surface else {
        return None;
    };
    let Surface3D::Plane { frame: disk } = cap.surface else {
        return None;
    };
    let periodic = ParameterRange { min: 0., max: TAU };
    let north = ParameterRange {
        min: 0.,
        max: FRAC_PI_2,
    };
    let disk_extent = ParameterRange {
        min: -radius,
        max: radius,
    };
    (frame == disk
        && f.orientation == Orientation::Forward
        && cap.orientation == Orientation::Reversed
        && f.domain.u == periodic
        && f.domain.v == north
        && cap.domain.u == disk_extent
        && cap.domain.v == disk_extent)
        .then_some((f, cap, frame, radius))
}

fn exact_equator_anchor(frame: Plane, radius: f64, point: Vec3) -> bool {
    let v = frame.x_axis;
    let o = frame.origin;
    [
        (o.x, v.x, point.x),
        (o.y, v.y, point.y),
        (o.z, v.z, point.z),
    ]
    .into_iter()
    .all(|(base, axis, end)| {
        let d = axis * radius;
        let sum = base + d;
        // Exact binary addition of the offset, plus a fused check that
        // the radial product itself had no hidden rounding residual.
        let bv = sum - base;
        sum.is_finite()
            && sum == end
            && axis.mul_add(radius, -d) == 0.
            && (base - (sum - bv)) + (d - bv) == 0.
    })
}

fn solid_analytic(b: &BrepBodyV2, a: &Links, fs: &[usize], t: f64) -> Check<()> {
    if let [i] = fs {
        if a.face_rings[*i].is_empty() {
            return natural_closed(&b.faces[*i], t);
        }
    }
    let mut cylinder = vec![];
    let mut cone = vec![];
    let mut sphere = vec![];
    let mut torus = vec![];
    let mut planes = vec![];
    for &i in fs {
        match b.faces[i].surface {
            Surface3D::Plane { .. } => {
                disk(b, a, i, t)?;
                planes.push(i);
                continue;
            }
            Surface3D::Cylinder { .. } => cylinder.push(i),
            Surface3D::Cone { .. } => cone.push(i),
            Surface3D::Sphere { .. } => sphere.push(i),
            Surface3D::Torus { .. } => torus.push(i),
            _ => {
                return Err(unsupported(
                    "freeform shell intersection/volume certificate",
                ))
            }
        };
        curved_patch(b, a, i, t)?;
    }
    if super::fillet::edge_chamfer::has_frustum(b) {
        let profile = super::fillet::edge_chamfer::axial_profile(b, t)?;
        let v = profile.properties(b)?.volume;
        return if v > t.powi(3) {
            Ok(())
        } else {
            Err(unsupported("sub-tolerance frustum chain"))
        };
    }
    // For these connected, manifold templates the curved trims exhaust the
    // physical boundaries; the checked planar disks are exactly their caps.
    let volume = match (
        cylinder.as_slice(),
        cone.as_slice(),
        sphere.as_slice(),
        torus.as_slice(),
        planes.len(),
    ) {
        ([i], [], [], [], 2) => {
            let f = &b.faces[*i];
            let Surface3D::Cylinder { radius, .. } = f.surface else {
                unreachable!()
            };
            PI * radius * radius * (f.domain.v.max - f.domain.v.min)
        }
        ([], [i], [], [], 1) => {
            let f = &b.faces[*i];
            let Surface3D::Cone { semi_angle, .. } = f.surface else {
                unreachable!()
            };
            let h = f.domain.v.max;
            PI * (h * semi_angle.tan()).powi(2) * h / 3.
        }
        ([], [], [i], [], 1) => {
            let f = &b.faces[*i];
            let (_, cap, frame, radius) = hemisphere_support(b).ok_or_else(|| {
                aerr(
                    f,
                    "expected a complete north hemisphere with an outward equatorial disk",
                )
            })?;
            let first = a.rings[a.face_rings[*i][0]][0];
            let last = a.rings[a.face_rings[planes[0]][0]][0];
            let equator = &b.edges[a.edge_of[first]];
            let full = ParameterRange { min: 0., max: TAU };
            if a.edge_of[first] != a.edge_of[last]
                || equator.start != equator.end
                || !exact_equator_anchor(
                    frame,
                    radius,
                    b.vertices[a.ends[a.edge_of[first]].0].position,
                )
                || equator.domain != full
                || equator.curve != (Curve3D::Circle { frame, radius })
                || b.coedges[first].pcurve
                    != (PCurve2D::Line {
                        start: [0., 0.],
                        end: [TAU, 0.],
                        domain: ParameterRange { min: 0., max: 1. },
                    })
                || b.coedges[last].pcurve
                    != (PCurve2D::Arc {
                        center: [0., 0.],
                        radius,
                        angles: full,
                        reversed: true,
                    })
            {
                return Err(aerr(
                    cap,
                    "disk and hemisphere must use the same exact directed equator",
                ));
            }
            (2. * PI / 3.) * radius * radius * radius
        }
        ([], [], [i, j], [], 0) => {
            let f = &b.faces[*i];
            let g = &b.faces[*j];
            let Surface3D::Sphere { frame, radius } = f.surface else {
                unreachable!()
            };
            let Surface3D::Sphere {
                frame: other,
                radius: r,
            } = g.surface
            else {
                unreachable!()
            };
            let pole =
                |fr: Plane, face: &Face| fr.normal * if face.domain.v.max > 0. { 1. } else { -1. };
            if frame.origin.distance(other.origin)
                + (radius - r).abs()
                + (pole(frame, f) + pole(other, g)).length() * radius
                > t
            {
                return Err(aerr(
                    f,
                    "hemispheres do not describe opposite halves of one sphere",
                ));
            }
            4. * PI * radius.powi(3) / 3.
        }
        ([_], [], [], [_] | [_, _], 2) => super::fillet::round_band::support(b)
            .ok_or_else(|| unsupported("unproven tangent rolling band"))?
            .volume(),
        ([], [], [], [i], 0)
            if angle_eq(b.faces[*i].domain.v.max - b.faces[*i].domain.v.min, TAU) =>
        {
            let Surface3D::Torus {
                major_radius,
                minor_radius,
                ..
            } = b.faces[*i].surface
            else {
                unreachable!()
            };
            2. * PI * PI * major_radius * minor_radius.powi(2)
        }
        _ => return Err(unsupported("unproven combination of analytic patches")),
    };
    if volume.is_finite() && volume > t.powi(3) {
        Ok(())
    } else {
        Err(geom(
            TopologyId::Body(b.id.clone()),
            "nonpositive, unrepresentable or sub-tolerance shell volume",
        ))
    }
}
// Reuse the same exact profile intersection and nesting predicates as the
// producer. They accept arbitrary input winding; the stored oriented face
// must additionally pass the signed-area and curve-on-surface checks here.
fn mixed_area(b: &BrepBodyV2, a: &Links, fi: usize, frame: Plane, t: f64) -> Check<f64> {
    use super::sweep_extrude::{validate_profile_rings, PlanarProfile, ProfileSegment};
    let f = &b.faces[fi];
    let mut rings = vec![];
    let mut total = 0.;
    if a.face_rings[fi].is_empty() {
        return Err(aerr(f, "plane requires a finite outer boundary"));
    }
    for (k, &li) in a.face_rings[fi].iter().enumerate() {
        let mut segments = vec![];
        for &ci in &a.rings[li] {
            let c = &b.coedges[ci];
            let (s, tr) = match c.pcurve {
                PCurve2D::Line { start, end, domain } if range(domain) => (
                    ProfileSegment::Line { start, end },
                    Trace::Segment(frame_p(frame, start), frame_p(frame, end)),
                ),
                PCurve2D::Arc {
                    center,
                    radius,
                    angles,
                    reversed,
                } if range(angles) => {
                    let (u, v) = if reversed {
                        (angles.max, angles.min)
                    } else {
                        (angles.min, angles.max)
                    };
                    (
                        ProfileSegment::Arc {
                            center,
                            radius,
                            start_angle: u,
                            sweep_angle: v - u,
                        },
                        harmonic(
                            frame_p(frame, center),
                            frame.x_axis * radius,
                            frame.y_axis * radius,
                            u,
                            v,
                        ),
                    )
                }
                PCurve2D::NurbsCurve { .. } => {
                    return Err(unsupported("NURBS pcurve lifting proof"))
                }
                _ => return Err(aerr(f, "invalid pcurve interval")),
            };
            let (lo, hi) = s.bounds();
            if ![lo, hi]
                .iter()
                .all(|p| in_d(p[0], f.domain.u, t) && in_d(p[1], f.domain.v, t))
            {
                return Err(aerr(f, "pcurve escapes the finite face domain"));
            }
            if !tr.matches(&trace_edge(&b.edges[a.edge_of[ci]], c.orientation, t)?, t) {
                return Err(aerr(f, "trim deviates from the analytic edge"));
            }
            match s {
                ProfileSegment::Arc {
                    center,
                    radius,
                    start_angle,
                    sweep_angle,
                } if sweep_angle.abs() == TAU => {
                    // A single physical periodic edge is legal. Split only
                    // the analytical region witness into two exact halves:
                    // topology IDs and canonical trims remain unchanged.
                    for u in [0., 0.5] {
                        segments.push(ProfileSegment::Arc {
                            center,
                            radius,
                            start_angle: start_angle + u * sweep_angle,
                            sweep_angle: sweep_angle * 0.5,
                        })
                    }
                }
                _ => segments.push(s),
            }
        }
        let origin = segments[0].at(0.);
        let area = segments
            .iter()
            .map(|s| s.twice_area(origin) * 0.5)
            .sum::<f64>();
        if !area.is_finite()
            || area.abs() <= t * t
            || (area > 0.) != ((k == 0) == (f.orientation == Orientation::Forward))
        {
            return Err(aerr(f, "incorrect winding or degenerate mixed boundary"));
        }
        total += area;
        rings.push(segments);
    }
    let mut rings = rings.into_iter();
    let outer = rings
        .next()
        .ok_or_else(|| aerr(f, "missing outer boundary"))?;
    validate_profile_rings(
        &PlanarProfile {
            frame,
            outer,
            holes: rings.collect(),
        },
        t,
    )?;
    if !total.is_finite() || total.abs() <= t * t {
        return Err(aerr(f, "invalid net region area"));
    }
    Ok(total)
}
fn cap_area(b: &BrepBodyV2, a: &Links, fi: usize, t: f64) -> Check<f64> {
    let f = &b.faces[fi];
    let frame = checked_plane(f)?;
    if a.face_rings[fi]
        .iter()
        .flat_map(|&li| a.rings[li].iter())
        .all(|&ci| matches!(b.coedges[ci].pcurve, PCurve2D::Line { .. }))
    {
        planar_area(b, a, fi, frame, t)
    } else {
        mixed_area(b, a, fi, frame, t)
    }
}
// Entire swept side rectangle, not a partial UV trim: the section certificate
// below uses this fact to establish an everywhere-regular displaced profile.
fn swept_side(b: &BrepBodyV2, a: &Links, fi: usize, t: f64) -> Check<()> {
    let f = &b.faces[fi];
    let Surface3D::ExtrudedSurface {
        ref profile,
        displacement,
    } = f.surface
    else {
        return Err(unsupported("not a translated side"));
    };
    if !finite(displacement) || displacement.length() <= t {
        return Err(aerr(f, "invalid sweep displacement"));
    }
    let [li] = a.face_rings[fi].as_slice() else {
        return Err(unsupported("side must have one rectangular boundary"));
    };
    let cs = &a.rings[*li];
    if cs.len() != 4 {
        return Err(unsupported("side rectangle has unexpected number of trims"));
    }
    let (u, v) = (f.domain.u, f.domain.v);
    let corners = [
        [u.min, v.min],
        [u.max, v.min],
        [u.max, v.max],
        [u.min, v.max],
    ];
    let mut labels = vec![];
    for &ci in cs {
        let c = &b.coedges[ci];
        let e = &b.edges[a.edge_of[ci]];
        let PCurve2D::Line {
            start: p,
            end: q,
            domain,
        } = c.pcurve
        else {
            return Err(unsupported("nonlinear swept patch trim"));
        };
        if !range(domain) {
            return Err(aerr(f, "invalid swept trim domain"));
        }
        let next = if f.orientation == Orientation::Forward {
            1
        } else {
            3
        };
        let k = (0..4)
            .find(|&i| corners[i] == p && corners[(i + next) % 4] == q)
            .ok_or_else(|| aerr(f, "trim does not follow oriented parameter rectangle"))?;
        labels.push(k);
        let trace = if p[1] == q[1] {
            let o = if p[0] < q[0] {
                Orientation::Forward
            } else {
                Orientation::Reversed
            };
            trace_curve(profile, u, o, t, &e.id)?.shifted(displacement * p[1])
        } else {
            let (start, end) = trace_curve(profile, u, Orientation::Forward, t, &e.id)?.ends();
            let base = if p[0] == u.min { start } else { end };
            Trace::Segment(base + displacement * p[1], base + displacement * q[1])
        };
        if !trace.matches(&trace_edge(e, c.orientation, t)?, t) {
            return Err(aerr(f, "swept boundary and 3D trim disagree"));
        }
    }
    let step = if f.orientation == Orientation::Forward {
        1
    } else {
        3
    };
    if (0..4).any(|i| labels[(i + 1) % 4] != (labels[i] + step) % 4) {
        return Err(aerr(f, "repeated or out-of-order swept side"));
    }
    Ok(())
}
fn mixed_prism(b: &BrepBodyV2, a: &Links, t: f64) -> Check<()> {
    let mut areas = vec![0.; b.faces.len()];
    for (i, f) in b.faces.iter().enumerate() {
        match f.surface {
            Surface3D::Plane { .. } => areas[i] = cap_area(b, a, i, t)?,
            Surface3D::ExtrudedSurface { .. } => swept_side(b, a, i, t)?,
            _ => {
                return Err(unsupported(
                    "shell mixes swept and general freeform patches",
                ))
            }
        }
    }
    if translated_caps(b, a, &areas, t)? {
        Ok(())
    } else {
        Err(unsupported(
            "swept walls do not prove a single common section translation",
        ))
    }
}
/// Try a parallel-section certificate. Each edge of one trimmed cap must
/// twin to its own quadrilateral wall, whose opposite edge twins to the
/// other cap. The two rail ends for every such edge must share one common
/// non-tangent displacement. This proves injectivity of the translated
/// section (including all holes) without a convexity or hole-count limit.
fn translated_caps(b: &BrepBodyV2, a: &Links, areas: &[f64], t: f64) -> Check<bool> {
    let n = b.faces.len();
    if n < 4 {
        return Ok(false);
    }
    let mut cf = vec![0; b.coedges.len()];
    for (fi, ls) in a.face_rings.iter().enumerate() {
        for &li in ls {
            for &ci in &a.rings[li] {
                cf[ci] = fi;
            }
        }
    }
    let opposite = |c| -> Option<usize> {
        let uses: &Vec<usize> = &a.uses[a.edge_of[c]];
        if uses.len() != 2 {
            return None;
        }
        Some(if uses[0] == c { uses[1] } else { uses[0] })
    };
    'candidate: for cap in 0..n {
        let Surface3D::Plane { frame } = b.faces[cap].surface else {
            continue;
        };
        let cs = a.face_rings[cap]
            .iter()
            .flat_map(|&li| a.rings[li].iter().copied());
        if cs.clone().count() != n - 2 {
            continue;
        }
        let mut occupied = BTreeSet::new();
        let mut target = None;
        let mut delta: Option<Vec3> = None;
        let mut mapped = BTreeMap::new();
        for c in cs {
            let Some(w) = opposite(c) else {
                continue 'candidate;
            };
            let side = cf[w];
            if !occupied.insert(side) || side == cap {
                continue 'candidate;
            }
            let [li] = a.face_rings[side].as_slice() else {
                continue 'candidate;
            };
            let ports = &a.rings[*li];
            if ports.len() != 4 {
                continue 'candidate;
            }
            let Some(j) = ports.iter().position(|&p| p == w) else {
                continue 'candidate;
            };
            let other = ports[(j + 2) % 4];
            let Some(q) = opposite(other) else {
                continue 'candidate;
            };
            let top = cf[q];
            if target.replace(top).is_some_and(|old| old != top) || top == cap {
                continue 'candidate;
            }
            let (x, y) = a.directed(b, w);
            let (y1, x1) = a.directed(b, other);
            for (v, z) in [(x, x1), (y, y1)] {
                if mapped.insert(v, z).is_some_and(|old| old != z) {
                    continue 'candidate;
                }
                let d = b.vertices[z].position - b.vertices[v].position;
                if delta.is_some_and(|first| !fits(first, d, t)) {
                    continue 'candidate;
                }
                delta.get_or_insert(d);
            }
            // The complete opposite trim (not just the endpoints) is the
            // translate of this one, with reverse traversal around the wall.
            let rev = if b.coedges[other].orientation == Orientation::Forward {
                Orientation::Reversed
            } else {
                Orientation::Forward
            };
            let left = &b.edges[a.edge_of[w]];
            let right = &b.edges[a.edge_of[other]];
            if let (Curve3D::NurbsCurve { curve: l }, Curve3D::NurbsCurve { curve: r }) =
                (&left.curve, &right.curve)
            {
                l.validate()?;
                r.validate()?;
                if (left.domain.min, left.domain.max) != l.domain()
                    || (right.domain.min, right.domain.max) != r.domain()
                {
                    continue 'candidate;
                }
                let reversed;
                let src = if b.coedges[w].orientation == rev {
                    l
                } else {
                    reversed = l.reverse();
                    &reversed
                };
                let shift = delta.unwrap();
                if src.degree != r.degree
                    || src.knots != r.knots
                    || src.control_points.len() != r.control_points.len()
                    || !src
                        .control_points
                        .iter()
                        .zip(&r.control_points)
                        .all(|(a, b)| a.weight == b.weight && fits(a.pos + shift, b.pos, t))
                {
                    continue 'candidate;
                }
            } else {
                let tr = trace_edge(left, b.coedges[w].orientation, t)?.shifted(delta.unwrap());
                if !tr.matches(&trace_edge(right, rev, t)?, t) {
                    continue 'candidate;
                }
            }
            for k in [1, 3] {
                if !matches!(
                    b.edges[a.edge_of[ports[(j + k) % 4]]].curve,
                    Curve3D::Line { .. }
                ) {
                    continue 'candidate;
                }
            }
        }
        let (Some(top), Some(d)) = (target, delta) else {
            continue;
        };
        if occupied.contains(&top)
            || a.face_rings[top].len() != a.face_rings[cap].len()
            || a.face_rings[top]
                .iter()
                .map(|&l| a.rings[l].len())
                .sum::<usize>()
                != n - 2
        {
            continue;
        }
        if mapped.values().copied().collect::<BTreeSet<_>>().len() != mapped.len() {
            continue;
        }
        let Surface3D::Plane { frame: other } = b.faces[top].surface else {
            continue;
        };
        let h = -areas[cap].signum() * frame.normal.dot(d);
        let diameter = b
            .vertices
            .iter()
            .map(|v| v.position.distance(frame.origin))
            .fold(0., f64::max);
        if h <= t
            || (frame.normal * areas[cap].signum() + other.normal * areas[top].signum()).length()
                * diameter
                > t
        {
            continue;
        }
        let vol = h * areas[cap].abs();
        if vol.is_finite() && vol > t.powi(3) {
            return Ok(true);
        }
    }
    Ok(false)
}
// Boundary-plane interval tests for simple, straight-trimmed planar faces.
// Nonconvex faces and openings are treated as oriented polygonal *regions*,
// not triangulations. Ambiguous near-coplanar intersections fail closed.
struct Patch {
    frame: Plane,
    exact_cardinal: bool,
    ring_edges: Vec<BTreeSet<usize>>,
    rings: Vec<Vec<Uv>>,
    v: BTreeSet<usize>,
    e: BTreeSet<usize>,
    lo: Vec3,
    hi: Vec3,
}
#[derive(Clone, Copy, PartialEq)]
enum Loc {
    Outside,
    Boundary,
    Inside,
}
fn uv_on(f: Plane, p: Vec3) -> Uv {
    let d = p - f.origin;
    [d.dot(f.x_axis), d.dot(f.y_axis)]
}
fn near_seg(p: Vec3, a: Vec3, b: Vec3, t: f64) -> bool {
    let d = b - a;
    let l = d.dot(d);
    if !l.is_finite() || l <= 0. {
        return false;
    }
    let u = ((p - a).dot(d) / l).clamp(0., 1.);
    fits(p, a + d * u, t)
}
fn loc(p: &Patch, world: Vec3, t: f64) -> Loc {
    let q = uv_on(p.frame, world);
    for r in &p.rings {
        for (x, y) in segments(r) {
            let dx = y[0] - x[0];
            let dy = y[1] - x[1];
            let l = dx * dx + dy * dy;
            let u = (((q[0] - x[0]) * dx + (q[1] - x[1]) * dy) / l).clamp(0., 1.);
            if dist(q, [x[0] + u * dx, x[1] + u * dy]) <= t {
                return Loc::Boundary;
            }
        }
    }
    if inside(q, &p.rings[0]) && !p.rings[1..].iter().any(|r| inside(q, r)) {
        Loc::Inside
    } else {
        Loc::Outside
    }
}
fn patch(b: &BrepBodyV2, a: &Links, fi: usize) -> Check<Patch> {
    let frame = checked_plane(&b.faces[fi])?;
    let cardinal=|v:Vec3| {let q=[v.x,v.y,v.z];q.iter().filter(|x|x.abs()==1.).count()==1&&q.iter().all(|x|*x==0.||x.abs()==1.)};
    let mut exact_cardinal=[frame.x_axis,frame.y_axis,frame.normal].into_iter().all(cardinal)&&frame.x_axis.cross(frame.y_axis)==frame.normal;
    let mut ring_edges=vec![];
    let uv_eq=|uv:Uv,w:Vec3| {
        let d=w-frame.origin;let u=d.dot(frame.x_axis);let v=d.dot(frame.y_axis);
        uv==[u,v]&&frame_p(frame,uv)==w&&[d.x,d.y,d.z].into_iter().zip([w.x,w.y,w.z]).zip([frame.origin.x,frame.origin.y,frame.origin.z]).all(|((r,x),y)|{
            let a=x;let c=-y;let s=a+c;let vv=s-a;
            s.is_finite()&&(a-(s-vv))+(c-vv)==0.&&r==s
        })
    };
    let mut v = BTreeSet::new();
    let mut e = BTreeSet::new();
    let mut rings = vec![];
    let mut lo = Vec3::new(f64::INFINITY, f64::INFINITY, f64::INFINITY);
    let mut hi = -lo;
    for &ri in &a.face_rings[fi] {
        let mut r = vec![];
        let mut re=BTreeSet::new();
        for &ci in &a.rings[ri] {
            let j = a.directed(b, ci).0;
            let ei = a.edge_of[ci];
            if !matches!(b.edges[ei].curve, Curve3D::Line { .. }) {
                return Err(unsupported(
                    "nonlinear boundary intersection needs a separate proof",
                ));
            }
            let p = b.vertices[j].position;
            let q=b.vertices[a.directed(b,ci).1].position;
            let (vs,ve)=a.ends[ei];let e0=b.vertices[vs].position;let e1=b.vertices[ve].position;
            let edge=&b.edges[ei];
            exact_cardinal&=matches!(edge.curve,Curve3D::Line{start,end} if start==e0&&end==e1)
                &&edge.domain.min==0.&&edge.domain.max==1.
                &&matches!(b.coedges[ci].pcurve,PCurve2D::Line{start,end,domain} if domain.min==0.&&domain.max==1.&&uv_eq(start,p)&&uv_eq(end,q));
            exact_cardinal&=re.insert(ei);
            r.push(uv_on(frame, p));
            v.insert(j);
            e.insert(ei);
            lo = Vec3::new(lo.x.min(p.x), lo.y.min(p.y), lo.z.min(p.z));
            hi = Vec3::new(hi.x.max(p.x), hi.y.max(p.y), hi.z.max(p.z));
        }
        ring_edges.push(re);
        rings.push(r)
    }
    Ok(Patch {
        frame,
        exact_cardinal,
        ring_edges,
        rings,
        v,
        e,
        lo,
        hi,
    })
}
fn pair_separated(b: &BrepBodyV2, a: &Links, left: &Patch, right: &Patch, t: f64) -> Check<()> {
    if left.hi.x + t < right.lo.x
        || right.hi.x + t < left.lo.x
        || left.hi.y + t < right.lo.y
        || right.hi.y + t < left.lo.y
        || left.hi.z + t < right.lo.z
        || right.hi.z + t < left.lo.z
    {
        return Ok(());
    }
    let pt = |v: usize| b.vertices[v].position;
    let signed = |p: Vec3, f: Plane| (p - f.origin).dot(f.normal);
    for (x, y) in [(left, right), (right, left)] {
        if x.v.iter().all(|&v| signed(pt(v), y.frame) > t)
            || x.v.iter().all(|&v| signed(pt(v), y.frame) < -t)
        {
            return Ok(());
        }
    }
    let shared_v = left.v.intersection(&right.v).copied().collect::<Vec<_>>();
    let shared_e = left.e.intersection(&right.e).copied().collect::<Vec<_>>();
    let allowed = |p| {
        shared_v.iter().any(|&v| fits(p, pt(v), t))
            || shared_e.iter().any(|&e| {
                let (x, y) = a.ends[e];
                near_seg(p, pt(x), pt(y), t)
            })
    };
    let intersect = || BrepV2Error::UnsupportedDegeneracy {
        operation: "validate",
        reason: "face regions intersect or approach without certified shared incidence".into(),
    };
    let d = left.frame.normal.cross(right.frame.normal);
    let sine = d.length();
    let span = (left.hi - left.lo)
        .length()
        .max((right.hi - right.lo).length());
    if !sine.is_finite() || !span.is_finite() {
        return Err(intersect());
    }
    if sine * span <= 8. * t {
        // Exact coplanar ring-filling partition: all directed trim/master
        // incidences are exact and the outer ring is the *same owned* edge
        // set as a hole of its neighbour. Validated simple rings and hole
        // nesting already prove disjoint material regions.
        let same_plane=left.frame.normal==right.frame.normal&&{
            let n=left.frame.normal;
            if n.x!=0.{left.frame.origin.x==right.frame.origin.x}
            else if n.y!=0.{left.frame.origin.y==right.frame.origin.y}
            else{left.frame.origin.z==right.frame.origin.z}
        };
        if left.exact_cardinal&&right.exact_cardinal&&same_plane&&[(left,right),(right,left)].into_iter().any(|(host,fill)|
            fill.ring_edges.first().is_some_and(|outer|host.ring_edges.iter().skip(1).any(|hole|hole==outer))
        ){return Ok(());}
        // Find a common supporting line whose two regions lie on opposite
        // sides. Accept its overlap interval only if it is the declared
        // shared edge (or vertex), not an accidental tangency.
        for p in [left, right] {
            for &e in &p.e {
                let (x, y) = a.ends[e];
                let (x, y) = (pt(x), pt(y));
                let u = (y - x).normalize();
                let m = p.frame.normal.cross(u);
                if m.length() < 0.5 {
                    continue;
                }
                let span_side = |patch: &Patch| {
                    let mut a = f64::INFINITY;
                    let mut z = f64::NEG_INFINITY;
                    let mut on = vec![];
                    for &i in &patch.v {
                        let q = pt(i) - x;
                        let s = q.dot(m);
                        a = a.min(s);
                        z = z.max(s);
                        if s.abs() <= t {
                            on.push(q.dot(u))
                        }
                    }
                    (a, z, on)
                };
                let (l, h, ls) = span_side(left);
                let (q, r, rs) = span_side(right);
                if h + t < q || r + t < l {
                    return Ok(());
                }
                if !((h <= t && q >= -t) || (r <= t && l >= -t)) {
                    continue;
                }
                if ls.is_empty() || rs.is_empty() {
                    continue;
                }
                let min = |s: &[f64]| s.iter().copied().fold(f64::INFINITY, f64::min);
                let max = |s: &[f64]| s.iter().copied().fold(f64::NEG_INFINITY, f64::max);
                let low = min(&ls).max(min(&rs));
                let high = max(&ls).min(max(&rs));
                if low > high + t {
                    return Ok(());
                }
                if high - low <= t
                    && shared_v
                        .iter()
                        .any(|&v| fits(x + u * ((low + high) * 0.5), pt(v), 2. * t))
                {
                    return Ok(());
                }
                if shared_e.iter().any(|&k| {
                    let (i, j) = a.ends[k];
                    near_seg(x + u * low, pt(i), pt(j), t)
                        && near_seg(x + u * high, pt(i), pt(j), t)
                }) {
                    return Ok(());
                }
            }
        }
        return Err(intersect());
    }
    let magnitude =
        (left.lo.length() + left.hi.length() + right.lo.length() + right.hi.length()).max(span);
    if 128. * f64::EPSILON * magnitude / sine > t {
        return Err(intersect());
    }
    // A line of intersection amplifies off-plane residual by 1/sin(theta).
    // If endpoint or trim fit is too loose for this pair, decline rather
    // than certifying an overlap missed by projected edge intervals.
    for g in [left, right] {
        for &v in &g.v {
            if signed(pt(v), g.frame).abs() > 0.0625 * t * sine {
                return Err(intersect());
            }
        }
    }
    let along = d * (1. / sine);
    let mut events = vec![];
    for (g, h) in [(left, right), (right, left)] {
        for &ei in &g.e {
            let (u, v) = a.ends[ei];
            let (p, q) = (pt(u), pt(v));
            let x = signed(p, h.frame);
            let y = signed(q, h.frame);
            if !x.is_finite() || !y.is_finite() {
                return Err(intersect());
            }
            if x.abs() <= t {
                events.push(p)
            }
            if y.abs() <= t {
                events.push(q)
            }
            // Include the exact mathematical plane crossing even when very
            // close to an endpoint; do not discard short overlap intervals.
            if (x < 0. && y > 0.) || (x > 0. && y < 0.) {
                events.push(p.lerp(q, x / (x - y)))
            }
        }
    }
    if events.is_empty() {
        return Ok(());
    }
    let origin = events[0];
    events.sort_by(|a, b| ((*a - origin).dot(along)).total_cmp(&((*b - origin).dot(along))));
    let inspect = |p| -> Check<()> {
        if !finite(p) {
            return Err(intersect());
        }
        let (x, y) = (loc(left, p, t), loc(right, p, t));
        if x == Loc::Outside
            || y == Loc::Outside
            || (x == Loc::Boundary && y == Loc::Boundary && allowed(p))
        {
            Ok(())
        } else {
            Err(intersect())
        }
    };
    // Membership is constant in the open intervals between consecutive
    // boundary-plane hits. A shared endpoint alone does not certify the
    // intervening interval (interior crossings at a diagonal, for example).
    for &p in &events {
        inspect(p)?
    }
    for w in events.windows(2) {
        inspect(w[0].lerp(w[1], 0.5))?
    }
    Ok(())
}
fn planar_embedded(b: &BrepBodyV2, a: &Links, s: usize, areas: &[f64], t: f64) -> Check<()> {
    let fs = &a.shell_faces[s];
    let mut patches = vec![];
    let mut volume3 = 0.;
    let mut sumarea = 0.;
    let origin = b.vertices[0].position;
    let scale = b
        .vertices
        .iter()
        .map(|v| {
            v.position
                .x
                .abs()
                .max(v.position.y.abs())
                .max(v.position.z.abs())
        })
        .fold(0., f64::max);
    if 256. * f64::EPSILON * scale > t {
        return Err(unsupported(
            "model coordinates exceed planar intersection tolerance",
        ));
    }
    for &i in fs {
        let p = patch(b, a, i)?;
        volume3 += (p.frame.origin - origin).dot(p.frame.normal) * areas[i];
        sumarea += areas[i].abs();
        patches.push(p);
    }
    // Deterministic sweep-and-prune: widely separated face clusters are
    // never sent to exact pair classification.
    patches.sort_by(|l, r| l.lo.x.total_cmp(&r.lo.x));
    let mut active: Vec<&Patch> = vec![];
    for p in &patches {
        active.retain(|q| q.hi.x + 4. * t >= p.lo.x);
        for q in &active {
            pair_separated(b, a, p, q, 4. * t)?
        }
        active.push(p);
    }
    if b.shells[s].kind != ShellKind::Open && (!volume3.is_finite() || volume3 <= t * sumarea) {
        return Err(geom(
            TopologyId::Shell(b.shells[s].id.clone()),
            "embedded polyhedron has nonpositive or marginal signed volume",
        ));
    }
    Ok(())
}
fn planar_shell(b: &BrepBodyV2, a: &Links, s: usize, t: f64) -> Check<()> {
    let fs = &a.shell_faces[s];
    let open = b.shells[s].kind == ShellKind::Open;
    let areas = b
        .faces
        .iter()
        .enumerate()
        .map(|(i, _)| cap_area(b, a, i, t))
        .collect::<Check<Vec<_>>>()?;
    if open && fs.len() == 1 {
        return Ok(());
    }
    if !open && translated_caps(b, a, &areas, t)? {
        return Ok(());
    }
    planar_embedded(b, a, s, &areas, t)
}

// A rigorous finite subset of genuine NURBS: clamped, positive-weight
// rational bilinear patches. No corner triangulation or tessellation.
fn check_homogeneous(p: &crate::ControlPoint, f: &Face) -> Check<()> {
    if !finite(p.pos) || !p.weight.is_finite() || p.weight <= 0. {
        return Err(aerr(f, "nonfinite control or nonpositive weight"));
    }
    if !finite(p.pos * p.weight) || !(1e-250..=1e250).contains(&p.weight) {
        return Err(BrepV2Error::UnsupportedDegeneracy {
            operation: "validate",
            reason: "unrepresentable homogeneous control".into(),
        });
    }
    Ok(())
}
fn bilinear_controls<'a>(f: &Face, s: &'a crate::NurbsSurface) -> Check<&'a [crate::ControlPoint]> {
    if s.num_u.checked_mul(s.num_v) != Some(s.control_points.len()) {
        return Err(aerr(f, "invalid control net dimensions"));
    }
    if (s.degree_u, s.degree_v, s.num_u, s.num_v) != (1, 1, 2, 2) {
        return Err(unsupported(
            "NURBS patch requires a global regularity proof",
        ));
    }
    crate::basis::validate_knots(2, 1, &s.knots_u)?;
    crate::basis::validate_knots(2, 1, &s.knots_v)?;
    if ![&s.knots_u, &s.knots_v]
        .iter()
        .all(|k| k[0] == k[1] && k[2] == k[3])
    {
        return Err(unsupported("unclamped bilinear patch"));
    }
    for p in &s.control_points {
        check_homogeneous(p, f)?;
    }
    Ok(&s.control_points)
}
// On a rational bilinear patch with positive weights, the projected
// Jacobian numerator det(H,H_u,H_v) in homogeneous coordinates is itself
// bilinear. Its four corner values have the signs of successive oriented
// triangles of the projected control quad. Equal strict signs certify
// nonvanishing Jacobian everywhere. The one-to-one convex boundary and
// this regular interior give degree one, hence no self-intersection.
fn regular_bilinear(f: &Face, cp: &[crate::ControlPoint], t: f64) -> Check<()> {
    let p = [cp[0].pos, cp[2].pos, cp[3].pos, cp[1].pos];
    for projection in 0..3 {
        let uv = p.map(|v| match projection {
            0 => [v.x, v.y],
            1 => [v.y, v.z],
            _ => [v.z, v.x],
        });
        let side: Vec<_> = (0..4)
            .map(|i| {
                let (a, b, c) = (uv[i], uv[(i + 1) % 4], uv[(i + 2) % 4]);
                let mag = dist(a, b).max(dist(b, c));
                let margin = t * mag + 64. * f64::EPSILON * mag * mag;
                let z = cross(a, b, c);
                if !z.is_finite() || !margin.is_finite() || z.abs() <= margin {
                    0
                } else if z > 0. {
                    1
                } else {
                    -1
                }
            })
            .collect();
        if side.iter().all(|s| *s == 1) || side.iter().all(|s| *s == -1) {
            return Ok(());
        }
    }
    Err(BrepV2Error::UnsupportedDegeneracy {
        operation: "validate",
        reason: format!("no regular convex projection for bilinear face {:?}", f.id),
    })
}
// Prove equality as parametrized curves over their complete interval.
fn match_iso(
    iso: &crate::NurbsCurve,
    asc: bool,
    e: &Edge,
    c: &Coedge,
    f: &Face,
    t: f64,
) -> Check<()> {
    let (p, q) = if asc {
        (
            iso.control_points[0],
            iso.control_points[iso.control_points.len() - 1],
        )
    } else {
        (
            iso.control_points[iso.control_points.len() - 1],
            iso.control_points[0],
        )
    };
    match &e.curve {
        Curve3D::NurbsCurve { curve } => {
            curve.validate()?;
            let (lo, hi) = curve.domain();
            if curve.closed
                || e.domain.min != lo
                || e.domain.max != hi
                || curve.degree != iso.degree
                || curve.control_points.len() != iso.control_points.len()
            {
                return Err(unsupported(
                    "natural isoedge and 3D edge differ in parameter basis",
                ));
            }
            let reversed = (c.orientation == Orientation::Forward) != asc;
            let reverse;
            let expected = if reversed {
                reverse = iso.reverse();
                &reverse
            } else {
                iso
            };
            if curve.knots != expected.knots {
                return Err(unsupported("differing knots on edge and UV isocurve"));
            }
            // Equal bases and positive, shared control weights: the
            // supremum deviation is bounded by the largest control
            // difference on the complete parameter interval.
            if !curve
                .control_points
                .iter()
                .zip(&expected.control_points)
                .all(|(a, b)| a.weight == b.weight && fits(a.pos, b.pos, t))
            {
                return Err(aerr(
                    f,
                    "rational edge controls or weights differ from isoparametric trim",
                ));
            }
        }
        Curve3D::Line { .. }
            if iso.degree == 1 && iso.control_points.len() == 2 && p.weight == q.weight =>
        {
            if !Trace::Segment(p.pos, q.pos).matches(&trace_edge(e, c.orientation, t)?, t) {
                return Err(aerr(f, "linear edge differs from affine isocurve"));
            }
        }
        _ => {
            return Err(unsupported(
                "unsupported 3D and rational parameter correspondence",
            ))
        }
    }
    Ok(())
}
fn rational_patch(b: &BrepBodyV2, a: &Links, fi: usize, t: f64) -> Check<()> {
    let f = &b.faces[fi];
    let Surface3D::NurbsSurface { surface: s } = &f.surface else {
        return Err(unsupported("not a NURBS surface"));
    };
    if s.num_u.checked_mul(s.num_v) != Some(s.control_points.len())
        || s.num_v < 2
        || s.degree_v == 0
        || s.degree_u == 0
        || s.num_u < 2
    {
        return Err(unsupported("requires a clamped ruled tensor-product patch"));
    }
    crate::basis::validate_knots(s.num_u, s.degree_u, &s.knots_u)?;
    crate::basis::validate_knots(s.num_v, s.degree_v, &s.knots_v)?;
    let clamped = |knots: &[f64], degree: usize, num: usize| {
        knots[..=degree].iter().all(|v| *v == knots[degree])
            && knots[num..].iter().all(|v| *v == knots[num])
    };
    if !clamped(&s.knots_u, s.degree_u, s.num_u) || !clamped(&s.knots_v, s.degree_v, s.num_v) {
        return Err(unsupported("trim proof requires clamped support"));
    }
    let (umin, umax) = s.domain_u();
    let (vmin, vmax) = s.domain_v();
    if !range(ParameterRange {
        min: umin,
        max: umax,
    }) || !range(ParameterRange {
        min: vmin,
        max: vmax,
    }) {
        return Err(aerr(f, "unrepresentable NURBS parameter spans"));
    }
    for p in &s.control_points {
        check_homogeneous(p, f)?;
    }
    let us = [
        crate::brep::surface_u_curve(s, 0),
        crate::brep::surface_u_curve(s, s.num_v - 1),
    ];
    let vs = [
        crate::brep::surface_v_curve(s, 0),
        crate::brep::surface_v_curve(s, s.num_u - 1),
    ];
    if (s.degree_u, s.num_u, s.degree_v, s.num_v) == (1, 2, 1, 2) {
        regular_bilinear(f, bilinear_controls(f, s)?, t)?
    } else if (s.degree_v, s.num_v) == (1, 2) {
        super::sweep_extrude::validate_ruled_sections(&us[0], &us[1], t)?
    } else if (s.degree_u, s.num_u, s.degree_v, s.num_v) == (1, 2, 2, 3)
        && b.faces.len() == 1
        && b.shells.len() == 1
        && b.shells[0].kind == ShellKind::Open
        && s.control_points
            .iter()
            .any(|p| p.weight != s.control_points[0].weight)
    {
        // Two compatible curved Sweep2 rails are the V isocurves;
        // ruling between them is affine in U because the weights match.
        // Keep the authored axes and subsequent natural-trim proof intact.
        super::sweep_extrude::validate_ruled_sections(&vs[0], &vs[1], t)?
    } else if (s.degree_u, s.num_u, s.degree_v, s.num_v) == (2, 3, 2, 3)
        && b.faces.len() == 1
        && b.shells.len() == 1
        && b.shells[0].kind == ShellKind::Open
        && s.control_points.iter().any(|p| p.weight != 1.)
    {
        super::sweep_extrude::validate_three_station_rational_loft(s, t)?
    } else {
        super::sweep_extrude::validate_loft_net(s, t)?
    }

    let (u0, u1) = s.domain_u();
    let (v0, v1) = s.domain_v();
    let corners = [[u0, v0], [u1, v0], [u1, v1], [u0, v1]];
    if (
        f.domain.u.min,
        f.domain.u.max,
        f.domain.v.min,
        f.domain.v.max,
    ) != (u0, u1, v0, v1)
    {
        return Err(unsupported("not the complete natural surface domain"));
    }
    let [li] = a.face_rings[fi].as_slice() else {
        return Err(unsupported("ruled patch has additional trim loops"));
    };
    let cs = &a.rings[*li];
    if cs.len() != 4 {
        return Err(unsupported("ruled patch is not naturally bounded"));
    }
    let mut labels = Vec::new();

    let step = if f.orientation == Orientation::Forward {
        1
    } else {
        3
    };
    for &ci in cs {
        let c = &b.coedges[ci];
        let PCurve2D::Line {
            start: p,
            end: q,
            domain,
        } = c.pcurve
        else {
            return Err(unsupported("nonlinear bilinear patch pcurve"));
        };
        if !range(domain) {
            return Err(aerr(f, "invalid trim domain"));
        }
        let k = (0..4)
            .find(|&i| p == corners[i] && q == corners[(i + step) % 4])
            .ok_or_else(|| unsupported("trim does not span a single oriented natural side"))?;
        labels.push(k);
        let change_u = p[0] != q[0];
        let iso = if change_u {
            &us[usize::from(p[1] == v1)]
        } else {
            &vs[usize::from(p[0] == u1)]
        };
        let asc = if change_u { q[0] > p[0] } else { q[1] > p[1] };
        let e = &b.edges[a.edge_of[ci]];
        let (p, q) = if asc {
            (
                iso.control_points[0],
                iso.control_points[iso.control_points.len() - 1],
            )
        } else {
            (
                iso.control_points[iso.control_points.len() - 1],
                iso.control_points[0],
            )
        };
        match_iso(iso, asc, e, c, f, t)?;
        let (vi, vj) = a.directed(b, ci);
        if !fits(p.pos, b.vertices[vi].position, t) || !fits(q.pos, b.vertices[vj].position, t) {
            return Err(aerr(f, "natural edge and vertex disagree"));
        }
    }
    if (0..4).any(|i| labels[(i + 1) % 4] != (labels[i] + step) % 4) {
        return Err(aerr(f, "incorrect natural patch traversal"));
    }
    Ok(())
}
pub(super) fn ruled_strip_target(b: &BrepBodyV2) -> bool {
    b.shells.len() == 1
        && b.shells[0].kind == ShellKind::Open
        && b.faces.len() == 2
        && b.faces.iter().all(|f| {
            matches!(&f.surface, Surface3D::NurbsSurface{surface:s}
            if (s.degree_u,s.num_u,s.degree_v,s.num_v)==(2,3,1,2))
        })
        && b.faces.iter().any(|f| {
            matches!(&f.surface, Surface3D::NurbsSurface{surface:s}
            if s.control_points.iter().any(|p|p.weight!=1.))
        })
}

fn ruled_strip_certificate(b: &BrepBodyV2, a: &Links, t: f64) -> Check<()> {
    let failure = |reason: &str| BrepV2Error::UnsupportedGeometry {
        operation: "ruled_strip",
        reason: reason.into(),
    };
    let bad = |fi: usize, reason: &str| aerr(&b.faces[fi], reason);
    if (
        b.vertices.len(),
        b.edges.len(),
        b.loops.len(),
        b.coedges.len(),
    ) != (6, 7, 2, 8)
    {
        return Err(failure(
            "expected two natural panels joined by one persistent edge",
        ));
    }
    let net = |i: usize| match &b.faces[i].surface {
        Surface3D::NurbsSurface { surface } => surface,
        _ => unreachable!("only dispatched for two rational panels"),
    };
    for i in 0..2 {
        let s = net(i);
        if s.control_points.len() != 6
            || s.knots_u.len() != 6
            || s.knots_v != [0., 0., 1., 1.]
            || b.faces[i].orientation != Orientation::Forward
        {
            return Err(failure("expected clamped forward quadratic ruled panels"));
        }
        let u = s.knots_u[2];
        let v = s.knots_u[3];
        if s.knots_u != [u, u, u, v, v, v] || !range(ParameterRange { min: u, max: v }) {
            return Err(failure("expected one complete clamped station span"));
        }
        for j in 0..2 {
            let [a, b, c] = [
                s.control_points[j],
                s.control_points[j + 2],
                s.control_points[j + 4],
            ];
            if ![a, b, c]
                .iter()
                .all(|p| finite(p.pos) && p.pos.y == a.pos.y)
                || !(b.pos.x - a.pos.x > t && c.pos.x - b.pos.x > t)
            {
                return Err(failure(
                    "station must have constant Y and strictly increasing X",
                ));
            }
        }
        if !(s.control_points[1].pos.y - s.control_points[0].pos.y > t) {
            return Err(failure("panel folds back or has unresolved Y interval"));
        }
    }
    let (lo, hi) = if net(0).control_points[0].pos.y < net(1).control_points[0].pos.y {
        (0, 1)
    } else {
        (1, 0)
    };
    let l = net(lo);
    let h = net(hi);
    // With equal positive corresponding weights, each panel interpolates
    // its two section curves affinely in V. The two open Y bands are then
    // disjoint; at each Y, the rational X derivative has positive Bernstein
    // numerator because all three weighted control differences are positive.
    let common = [
        l.control_points[1],
        l.control_points[3],
        l.control_points[5],
    ];
    if l.knots_u != h.knots_u
        || common
            != [
                h.control_points[0],
                h.control_points[2],
                h.control_points[4],
            ]
    {
        return Err(bad(
            hi,
            "shared ruled station has different exact poles, weights or knots",
        ));
    }
    for i in 0..3 {
        if l.control_points[2 * i].weight != common[i].weight
            || h.control_points[2 * i + 1].weight != common[i].weight
        {
            return Err(failure("corresponding station weights must match exactly"));
        }
    }
    let shared = a
        .uses
        .iter()
        .enumerate()
        .filter(|(_, x)| x.len() == 2)
        .collect::<Vec<_>>();
    let [(e, uses)] = shared.as_slice() else {
        return Err(failure("expected one shared master edge"));
    };
    let edge = &b.edges[*e];
    let Curve3D::NurbsCurve { curve } = &edge.curve else {
        return Err(bad(
            lo,
            "shared ruled station must use one bounded rational master",
        ));
    };
    let [u, v] = [l.knots_u[2], l.knots_u[3]];
    if curve.degree != 2
        || curve.closed
        || curve.knots != l.knots_u
        || curve.control_points != common
        || edge.domain != (ParameterRange { min: u, max: v })
    {
        return Err(bad(
            lo,
            "shared ruled master has different exact poles, weights or knots",
        ));
    }
    let (x, y) = a.ends[*e];
    if b.vertices[x].position != common[0].pos || b.vertices[y].position != common[2].pos {
        return Err(bad(
            lo,
            "shared ruled master endpoints do not match the vertex IDs",
        ));
    }
    for (fi, orient, start, end) in [
        (lo, Orientation::Reversed, [v, 1.], [u, 1.]),
        (hi, Orientation::Forward, [u, 0.], [v, 0.]),
    ] {
        let Some(ci) = a.face_rings[fi]
            .iter()
            .flat_map(|&r| &a.rings[r])
            .copied()
            .find(|c| uses.contains(c))
        else {
            return Err(bad(fi, "natural panel is missing its owned shared edge"));
        };
        let c = &b.coedges[ci];
        if c.orientation != orient
            || c.pcurve
                != (PCurve2D::Line {
                    start,
                    end,
                    domain: ParameterRange { min: 0., max: 1. },
                })
        {
            return Err(bad(
                fi,
                "shared edge chart does not belong to this natural panel side",
            ));
        }
        rational_patch(b, a, fi, t)?;
    }
    Ok(())
}

// Open monotone surfaces of revolution use real circular endpoint orbits.
// The same meridian has *one* edge with two distinct UV uses at a full turn.
fn revolution_patch(b: &BrepBodyV2, a: &Links, t: f64) -> Check<()> {
    let f = &b.faces[0];
    let Surface3D::RevolvedSurface {
        profile: Curve3D::NurbsCurve { curve },
        axis_origin,
        axis_direction,
    } = &f.surface
    else {
        return Err(unsupported("revolution needs a certified exact meridian"));
    };
    let n = *axis_direction;
    let o = *axis_origin;
    let angle = f.domain.v.max;
    if f.domain.v.min != 0. {
        return Err(unsupported(
            "angular interval must begin at its reference meridian",
        ));
    }
    super::sweep_extrude::validate_revolution_profile(curve, o, n, angle, t)?;
    let (u0, u1) = curve.domain();
    if (f.domain.u.min, f.domain.u.max) != (u0, u1) {
        return Err(unsupported(
            "partial profile trim on a surface of revolution",
        ));
    }
    let full = angle == TAU;
    let expected_points = if full { 2 } else { 4 };
    if b.vertices.len() != expected_points || b.edges.len() != if full { 3 } else { 4 } {
        return Err(aerr(f, "seam topology does not match angular domain"));
    }
    let rotated = curve.rotate_axis(o, n, angle.to_degrees());
    let corners = [[u0, 0.], [u1, 0.], [u1, angle], [u0, angle]];
    let step = if f.orientation == Orientation::Forward {
        1
    } else {
        3
    };
    let [li] = a.face_rings[0].as_slice() else {
        return Err(unsupported("not a single full revolution chart"));
    };
    let cs = &a.rings[*li];
    if cs.len() != 4 {
        return Err(unsupported(
            "revolution chart must have four directed trims",
        ));
    }
    let mut labels = vec![];
    let mut seam = vec![];
    for &ci in cs {
        let c = &b.coedges[ci];
        let PCurve2D::Line {
            start: p,
            end: q,
            domain,
        } = c.pcurve
        else {
            return Err(unsupported("non-isoparametric revolution trim"));
        };
        if !range(domain) {
            return Err(aerr(f, "invalid pcurve parameter range"));
        }
        let k = (0..4)
            .find(|&k| p == corners[k] && q == corners[(k + step) % 4])
            .ok_or_else(|| aerr(f, "partial or reversed revolution trim"))?;
        labels.push(k);
        let e = &b.edges[a.edge_of[ci]];
        let (x, z) = if p[1] == q[1] {
            let meridian = if p[1] == 0. { curve } else { &rotated };
            let asc = p[0] < q[0];
            match_iso(meridian, asc, e, c, f, t)?;
            seam.push(ci);
            if asc {
                (meridian.start_point(), meridian.end_point())
            } else {
                (meridian.end_point(), meridian.start_point())
            }
        } else {
            let base = if p[0] == u0 {
                curve.start_point()
            } else {
                curve.end_point()
            };
            let center = o + n * (base - o).dot(n);
            let radial = base - center;
            let side = n.cross(radial);
            let h = harmonic(center, radial, side, p[1], q[1]);
            if !h.matches(&trace_edge(e, c.orientation, t)?, t) {
                return Err(aerr(
                    f,
                    "circular trim does not match actual endpoint orbit",
                ));
            }
            if c.twin.is_some() || (e.start == e.end) != full {
                return Err(aerr(
                    f,
                    "orbit must be a free boundary and periodic exactly at one turn",
                ));
            }
            h.ends()
        };
        let (vi, vj) = a.directed(b, ci);
        if !fits(x, b.vertices[vi].position, t) || !fits(z, b.vertices[vj].position, t) {
            return Err(aerr(f, "trim and seam vertex disagree"));
        }
    }
    if (0..4).any(|k| labels[(k + 1) % 4] != (labels[k] + step) % 4) || seam.len() != 2 {
        return Err(aerr(f, "incorrect revolution traversal"));
    }
    let (x, y) = (&b.coedges[seam[0]], &b.coedges[seam[1]]);
    if full
        && (x.edge != y.edge || x.twin.as_ref() != Some(&y.id) || y.twin.as_ref() != Some(&x.id))
        || !full && (x.edge == y.edge || x.twin.is_some() || y.twin.is_some())
    {
        return Err(aerr(
            f,
            "missing full-turn seam pairing or spurious partial seam",
        ));
    }
    Ok(())
}
fn affine_nurbs_certificate(b: &BrepBodyV2, a: &Links, t: f64) -> Check<()> {
    // Verification-only affine change of coordinates. No canonical record,
    // persistent ID, control net, knot or trim is ever modified or replaced.
    let mut metric = b.clone();
    for (i, f) in b.faces.iter().enumerate() {
        let s = match &f.surface {
            Surface3D::Plane { .. } => continue,
            Surface3D::NurbsSurface { surface } => surface,
            _ => return Err(unsupported("mixed general NURBS solid")),
        };
        let (orig, du, dv) = if let Some(chart) = super::affine_trim::open_with_hole(b, f) {
            (chart.frame.origin, chart.du, chart.dv)
        } else {
            let p = bilinear_controls(f, s)?;
            let orig = p[0].pos;
            let du = p[2].pos - orig;
            let dv = p[1].pos - orig;
            if p.iter().any(|q| q.weight != p[0].weight)
                || p[3].pos - p[2].pos != dv
                || p[3].pos - p[1].pos != du
            {
                return Err(unsupported("not an affine bilinear NURBS surface"));
            }
            (orig, du, dv)
        };
        let x = du.normalize();
        let n = x.cross(dv).normalize();
        let y = n.cross(x);
        let frame = Plane {
            origin: orig,
            x_axis: x,
            y_axis: y,
            normal: n,
        };
        RigidPlacement::try_from(frame)
            .map_err(|_| aerr(f, "singular or nonfinite affine NURBS support"))?;
        let (u0, u1) = s.domain_u();
        let (v0, v1) = s.domain_v();
        if f.domain.u.min < u0 || f.domain.u.max > u1 || f.domain.v.min < v0 || f.domain.v.max > v1
        {
            return Err(aerr(f, "face domain outside NURBS support"));
        }
        let uv = |q: Uv| {
            let d = du * ((q[0] - u0) / (u1 - u0)) + dv * ((q[1] - v0) / (v1 - v0));
            [d.dot(x), d.dot(y)]
        };
        let corners = [
            [f.domain.u.min, f.domain.v.min],
            [f.domain.u.max, f.domain.v.min],
            [f.domain.u.max, f.domain.v.max],
            [f.domain.u.min, f.domain.v.max],
        ]
        .map(uv);
        let bounds = |k: usize| ParameterRange {
            min: corners.iter().map(|q| q[k]).fold(f64::INFINITY, f64::min),
            max: corners
                .iter()
                .map(|q| q[k])
                .fold(f64::NEG_INFINITY, f64::max),
        };
        metric.faces[i].domain = SurfaceDomain {
            u: bounds(0),
            v: bounds(1),
        };
        metric.faces[i].surface = Surface3D::Plane { frame };
        for &li in &a.face_rings[i] {
            for &ci in &a.rings[li] {
                let PCurve2D::Line { start, end, .. } = &mut metric.coedges[ci].pcurve else {
                    return Err(unsupported("nonlinear trim on affine NURBS support"));
                };
                if ![*start, *end]
                    .iter()
                    .all(|q| in_d(q[0], f.domain.u, 0.) && in_d(q[1], f.domain.v, 0.))
                {
                    return Err(aerr(f, "pcurve outside NURBS face domain"));
                }
                *start = uv(*start);
                *end = uv(*end);
            }
        }
    }
    for e in &mut metric.edges {
        if let Curve3D::NurbsCurve { curve } = &e.curve {
            curve.validate()?;
            let (lo, hi) = curve.domain();
            if curve.degree != 1
                || curve.control_points.len() != 2
                || curve.closed
                || curve.control_points[0].weight != curve.control_points[1].weight
                || curve.knots[0] != lo
                || curve.knots[3] != hi
            {
                return Err(unsupported("nonaffine edge parameterization"));
            }
            if !range(e.domain) || e.domain.min < lo || e.domain.max > hi {
                return Err(geom(
                    TopologyId::Edge(e.id.clone()),
                    "invalid trimmed NURBS edge interval",
                ));
            }
            let start = curve.evaluate(e.domain.min);
            let end = curve.evaluate(e.domain.max);
            e.curve = Curve3D::Line { start, end };
            e.domain = ParameterRange { min: 0., max: 1. };
        }
    }
    check_edges(&metric, a, t)?;
    planar_shell(&metric, a, 0, t)
}
// An exact freeform roof may bulge or dip and need not have coplanar
// eaves. B-spline linear precision (Greville controls) proves the XY map
// affine and one-to-one everywhere. A positive lower bound on all control
// heights keeps the entire roof above the floor. Each wall is independently
// tied to its actual top, bottom and two vertical edges.
pub(super) fn closed_graph_candidate(b: &BrepBodyV2) -> bool {
    matches!(b.shells.as_slice(),[x] if x.kind==ShellKind::Outer)
        && (
            b.faces.len(),
            b.edges.len(),
            b.coedges.len(),
            b.vertices.len(),
        ) == (6, 12, 24, 8)
        && b.faces
            .iter()
            .filter(|f| matches!(f.surface, Surface3D::NurbsSurface { .. }))
            .count()
            == 1
        && b.edges
            .iter()
            .filter(|e| matches!(e.curve, Curve3D::NurbsCurve { .. }))
            .count()
            == 1
        && b.coedges
            .iter()
            .filter(|c| matches!(c.pcurve, PCurve2D::NurbsCurve { .. }))
            .count()
            == 1
}
fn height_graph(b: &BrepBodyV2, a: &Links, i: usize, t: f64) -> Check<()> {
    let f = &b.faces[i];
    let Surface3D::NurbsSurface { surface: s } = &f.surface else {
        return Err(unsupported("not a height graph"));
    };
    if s.num_u.checked_mul(s.num_v) != Some(s.control_points.len())
        || s.degree_u == 0
        || s.degree_v == 0
        || s.num_u < 2
        || s.num_v < 2
    {
        return Err(aerr(f, "invalid heightfield control net"));
    }
    // A curved wall is admissible only when its actual ordered spline is a full
    // roof restriction and the planar use independently verifies its projection.
    let curved = b
        .edges
        .iter()
        .position(|e| matches!(e.curve, Curve3D::NurbsCurve { .. }));
    if curved.is_some() && !closed_graph_candidate(b) {
        return Err(unsupported("uncertified closed curved eave"));
    }
    if b.faces
        .iter()
        .enumerate()
        .any(|(j, g)| j != i && !matches!(g.surface, Surface3D::Plane { .. }))
        || b.edges
            .iter()
            .enumerate()
            .any(|(j, e)| Some(j) != curved && !matches!(e.curve, Curve3D::Line { .. }))
    {
        return Err(unsupported(
            "height graph requires straight perimeter and planar neighbors",
        ));
    }
    fn abscissae(knots: &[f64], num: usize, p: usize) -> Check<(Vec<f64>, Vec<f64>)> {
        crate::basis::validate_knots(num, p, knots)?;
        let (lo, hi) = (knots[p], knots[num]);
        let span = hi - lo;
        if !span.is_finite()
            || knots[..=p].iter().any(|v| *v != lo)
            || knots[num..].iter().any(|v| *v != hi)
            || knots[p + 1..num].windows(p + 1).any(|w| w[0] == w[p])
        {
            return Err(unsupported("nonclamped or discontinuous heightfield"));
        }
        let scale = |v: f64| (v - lo) / span;
        let g = (0..num)
            .map(|i| knots[i + 1..=i + p].iter().map(|&x| scale(x)).sum::<f64>() / p as f64)
            .collect::<Vec<_>>();
        let weights = (0..num)
            .map(|i| (knots[i + p + 1] - knots[i]) / ((p + 1) as f64) / span)
            .collect::<Vec<_>>();
        if !g.iter().all(|v| v.is_finite()) || !weights.iter().all(|v| v.is_finite() && *v > 0.) {
            return Err(unsupported("unrepresentable Greville parameterization"));
        }
        Ok((g, weights))
    }
    let (gu, wu) = abscissae(&s.knots_u, s.num_u, s.degree_u)?;
    let (gv, wv) = abscissae(&s.knots_v, s.num_v, s.degree_v)?;
    let (u0, u1) = s.domain_u();
    let (v0, v1) = s.domain_v();
    if (u0, u1, v0, v1)
        != (
            f.domain.u.min,
            f.domain.u.max,
            f.domain.v.min,
            f.domain.v.max,
        )
    {
        return Err(unsupported("incomplete heightfield domain"));
    }
    let c = &s.control_points;
    let w = c[0].weight;
    let rational = c.iter().any(|p| p.weight != w);
    if !(1e-250..1e250).contains(&w)
        || c.iter()
            .any(|p| !finite(p.pos) || !finite(p.pos * p.weight))
    {
        return Err(unsupported("unrepresentable heightfield controls"));
    }
    let pts = [
        c[0].pos,
        c[(s.num_u - 1) * s.num_v].pos,
        c[c.len() - 1].pos,
        c[s.num_v - 1].pos,
    ];
    let du = pts[1] - pts[0];
    let dv = pts[3] - pts[0];
    if rational
        && (b.shells[0].kind != ShellKind::Outer
            || pts[0].x != 0.
            || pts[0].y != 0.
            || du.y != 0.
            || dv.x != 0.
            || super::roof_graph::bounded_rational_roof(s, du.x, dv.y, t).is_none())
    {
        return Err(unsupported(
            "unequal weights require a certified bounded rational roof",
        ));
    }
    let det = du.x * dv.y - du.y * dv.x;
    let oriented = if f.orientation == Orientation::Forward {
        det
    } else {
        -det
    };
    if !oriented.is_finite() || oriented <= t * (du.x.hypot(du.y) + dv.x.hypot(dv.y)) {
        return Err(unsupported("inward or collapsed projected roof"));
    }
    let mut nonlinear_sides = BTreeSet::new();
    let mut min_h = f64::INFINITY;
    for (iu, &u) in gu.iter().enumerate() {
        for (iv, &v) in gv.iter().enumerate() {
            let p = c[iu * s.num_v + iv].pos;
            let xy = pts[0] + du * u + dv * v;
            if p.x != xy.x || p.y != xy.y {
                return Err(unsupported(
                    "control projection not the exact Greville affine grid",
                ));
            }
            let z = if iu == 0 {
                Some(pts[0].lerp(pts[3], v).z)
            } else if iu + 1 == s.num_u {
                Some(pts[1].lerp(pts[2], v).z)
            } else if iv == 0 {
                Some(pts[0].lerp(pts[1], u).z)
            } else if iv + 1 == s.num_v {
                Some(pts[3].lerp(pts[2], u).z)
            } else {
                None
            };
            if z.is_some_and(|z| z != p.z) {
                nonlinear_sides.insert(if iu == 0 {
                    3
                } else if iu + 1 == s.num_u {
                    1
                } else if iv == 0 {
                    0
                } else {
                    2
                });
                if curved.is_none() {
                    return Err(unsupported(
                        "boundary controls cannot certify straight eaves",
                    ));
                }
            }
            min_h = min_h.min(p.z);
        }
    }
    let [li] = a.face_rings[i].as_slice() else {
        return Err(unsupported("height graph has non-natural trims"));
    };
    let corners = [[u0, v0], [u1, v0], [u1, v1], [u0, v1]];
    let cs = &a.rings[*li];
    if cs.len() != 4 {
        return Err(unsupported(
            "height graph lacks its four distinct natural sides",
        ));
    }
    let step = if f.orientation == Orientation::Forward {
        1
    } else {
        3
    };
    let mut labels = vec![];
    check_edges_except(b, a, t, curved)?;
    let mut bound_curved = false;
    for &ci in cs {
        let u = &b.coedges[ci];
        let PCurve2D::Line { start, end, domain } = u.pcurve else {
            return Err(unsupported("nonlinear heightfield pcurve"));
        };
        if !range(domain) {
            return Err(aerr(f, "invalid trim interval"));
        }
        let k = (0..4)
            .find(|&k| start == corners[k] && end == corners[(k + step) % 4])
            .ok_or_else(|| unsupported("partial roof boundary"))?;
        labels.push(k);
        let next = (k + step) % 4;
        let side = if step == 1 { k } else { next };
        if Some(a.edge_of[ci]) == curved {
            if nonlinear_sides.len() != 1
                || !nonlinear_sides.contains(&side)
                || bound_curved
                || domain != (ParameterRange { min: 0., max: 1. })
            {
                return Err(unsupported("mismatched curved roof boundary"));
            }
            let e = &b.edges[a.edge_of[ci]];
            let Curve3D::NurbsCurve { curve } = &e.curve else {
                return Err(unsupported("expected curved roof eave"));
            };
            let iso = match side {
                0 => crate::brep::surface_u_curve(s, 0),
                1 => crate::brep::surface_v_curve(s, s.num_u - 1),
                2 => crate::brep::surface_u_curve(s, s.num_v - 1),
                _ => crate::brep::surface_v_curve(s, 0),
            };
            // Natural sides 2,3 run against the surface parameters for forward winding.
            let reversed = (side >= 2) ^ (step != 1) ^ (u.orientation == Orientation::Reversed);
            let oracle = if reversed { iso.reverse() } else { iso };
            if curve != &oracle || e.domain != domain {
                return Err(unsupported(
                    "closed eave is not the complete exact roof isocurve",
                ));
            }
            bound_curved = true;
        } else if !Trace::Segment(pts[k], pts[(k + step) % 4])
            .matches(&trace_edge(&b.edges[a.edge_of[ci]], u.orientation, t)?, t)
        {
            return Err(aerr(f, "analytic boundary support disagrees with 3D eave"));
        }
    }
    if bound_curved != curved.is_some() {
        return Err(unsupported("missing closed curved eave"));
    }
    if (0..4).any(|k| labels[(k + 1) % 4] != (labels[k] + step) % 4) {
        return Err(aerr(f, "out-of-order roof trims"));
    }
    if b.shells[0].kind == ShellKind::Open && b.faces.len() == 1 {
        return Ok(());
    }
    if (b.faces.len(), b.edges.len(), b.vertices.len()) != (6, 12, 8)
        || b.shells[0].kind != ShellKind::Outer
    {
        return Err(unsupported(
            "expected one clean roof, floor and four vertical walls",
        ));
    }
    let mut cf = vec![0; b.coedges.len()];
    let mut floor = None;
    for j in 0..b.faces.len() {
        let [l] = a.face_rings[j].as_slice() else {
            return Err(unsupported("trimmed multi-loop heightfield faces"));
        };
        let ring = &a.rings[*l];
        if ring.len() != 4 {
            return Err(unsupported("heightfield has non-quadrilateral faces"));
        }
        for &c in ring {
            cf[c] = j
        }
        if i == j {
            continue;
        }
        let fr = checked_plane(&b.faces[j])?;
        let n = if curved.is_some_and(|eid| ring.iter().any(|&ci| a.edge_of[ci] == eid)) {
            let face = &b.faces[j];
            let uses: [&Coedge; 4] = std::array::from_fn(|n| &b.coedges[ring[n]]);
            super::boolean::mixed_trim::certify_owned_graph_ring(b, face, uses, t)?;
            fr.normal
        } else {
            let area = planar_area(b, a, j, fr, t)?;
            fr.normal * area.signum()
        };
        if n == -Vec3::unit_z() {
            if floor.replace((j, fr.origin.z)).is_some() {
                return Err(aerr(f, "multiple candidate floors"));
            }
        } else if n.z != 0. {
            return Err(unsupported("wall is not vertical or floor is inward"));
        }
    }
    let (floor, floor_z) = floor.ok_or_else(|| unsupported("no downward horizontal floor"))?;
    if rational && floor_z != 0. {
        return Err(unsupported(
            "bounded rational roof requires a local z=0 floor",
        ));
    }
    if min_h - floor_z <= t {
        return Err(unsupported("roof control hull does not clear floor"));
    }
    let opp = |ci: usize| {
        let uses = &a.uses[a.edge_of[ci]];
        if uses[0] == ci {
            uses[1]
        } else {
            uses[0]
        }
    };
    let mut walls = BTreeSet::new();
    for &ci in cs {
        let w = opp(ci);
        let j = cf[w];
        if j == i || j == floor || !walls.insert(j) {
            return Err(aerr(f, "missing distinct wall for eave"));
        }
        let side = &a.rings[a.face_rings[j][0]];
        let k = side
            .iter()
            .position(|&n| n == w)
            .ok_or_else(|| aerr(f, "wall incidence missing"))?;
        let lower = side[(k + 2) % 4];
        if cf[opp(lower)] != floor {
            return Err(aerr(f, "wall opposite edge does not belong to floor"));
        }
        let (x, y) = a.directed(b, w);
        let (y0, x0) = a.directed(b, lower);
        for (high, low) in [(x, x0), (y, y0)] {
            let (h, l) = (b.vertices[high].position, b.vertices[low].position);
            if h.x != l.x || h.y != l.y || (l.z - floor_z).abs() > t || h.z - l.z <= t {
                return Err(unsupported(
                    "rail does not certify a strictly vertical roof/floor correspondence",
                ));
            }
        }
    }
    if rational {
        // The projected graph certificate covers the entire rectangular
        // footprint once. Positive rational basis weights bound height from
        // below by the minimum control height; the integral of that lower
        // envelope proves positive volume, but is not the actual volume.
        let area_below = oriented.next_down();
        let clearance_below = (min_h - floor_z).next_down();
        let volume_below = (area_below * clearance_below).next_down();
        let threshold_above = ((t * t).next_up() * t).next_up();
        if !volume_below.is_finite() || volume_below <= threshold_above {
            return Err(aerr(f, "cannot certify positive rational roof volume"));
        }
        return Ok(());
    }
    // Analytic tensor basis integrals, including uneven interior knots.
    let mut mean = 0.;
    for (i, &u) in wu.iter().enumerate() {
        for (j, &v) in wv.iter().enumerate() {
            mean += (c[i * s.num_v + j].pos.z - floor_z) * u * v
        }
    }
    let volume = oriented * mean;
    if !volume.is_finite() || volume <= t.powi(3) {
        Err(aerr(f, "unrepresentable or nonpositive spline roof volume"))
    } else {
        Ok(())
    }
}
// Project onto an actual represented direction. Its exact equality to the
// candidate edge cross product is unnecessary: a certified projection gap
// separates the entire convex hull on *any* direction.
fn projected_extents(vertices: &[Vec3], origin: Vec3, axis: Vec3) -> Option<(f64, f64)> {
    let mut min = f64::INFINITY;
    let mut max = f64::NEG_INFINITY;
    for p in vertices {
        let mut lo: f64 = 0.;
        let mut hi: f64 = 0.;
        for (coord, center, k) in [
            (p.x, origin.x, axis.x),
            (p.y, origin.y, axis.y),
            (p.z, origin.z, axis.z),
        ] {
            let q = coord - center;
            if !q.is_finite() {
                return None;
            }
            let (a, b) = if k >= 0. {
                (q.next_down() * k, q.next_up() * k)
            } else {
                (q.next_up() * k, q.next_down() * k)
            };
            lo = (lo + a.next_down()).next_down();
            hi = (hi + b.next_up()).next_up();
        }
        if !lo.is_finite() || !hi.is_finite() {
            return None;
        }
        min = min.min(lo);
        max = max.max(hi);
    }
    Some((min, max))
}

// Multiple shells need a geometric relation certificate, not just positive
// volume in each connected component. Convex polyhedra may be separated
// along supporting face normals or along directions from pairs of edges.
fn polyhedral_components(b: &BrepBodyV2, a: &Links, t: f64) -> Check<()> {
    struct Convex {
        planes: Vec<(Vec3, Vec3)>,
        vertices: Vec<Vec3>,
        directions: Vec<Vec3>,
        area: f64,
        volume: f64,
        void: bool,
    }
    fn margin(axis: Vec3, t: f64) -> Option<f64> {
        let l1 = ((axis.x.abs() + axis.y.abs()).next_up() + axis.z.abs()).next_up();
        if !l1.is_finite() || l1 < f64::MIN_POSITIVE {
            return None;
        }
        // Each shell's edge can differ from its stored vertices by t,
        // and its lifted trim can differ from the edge by another t.
        // Reserve those four allowances before enforcing a strict gap.
        let m = ((5. * t).next_up() * l1).next_up();
        m.is_finite().then_some(m)
    }
    fn encloses(a: &Convex, b: &Convex, t: f64) -> bool {
        a.planes.iter().all(|&(origin, axis)| {
            margin(axis, t)
                .zip(projected_extents(&b.vertices, origin, axis))
                .is_some_and(|(m, (_, hi))| hi < -m)
        })
    }
    fn separates_on(a: &Convex, b: &Convex, origin: Vec3, axis: Vec3, t: f64) -> bool {
        let (Some(m), Some((alo, ahi)), Some((blo, bhi))) = (
            margin(axis, t),
            projected_extents(&a.vertices, origin, axis),
            projected_extents(&b.vertices, origin, axis),
        ) else {
            return false;
        };
        (blo - ahi).next_down() > m || (alo - bhi).next_down() > m
    }
    fn separates(a: &Convex, b: &Convex, t: f64) -> bool {
        a.planes
            .iter()
            .any(|&(origin, axis)| separates_on(a, b, origin, axis, t))
    }
    fn cross_separates(a: &Convex, b: &Convex, t: f64) -> bool {
        // Cap the cost only of the fallback. A certified face still bypasses it.
        let work = a
            .directions
            .len()
            .saturating_mul(b.directions.len())
            .saturating_mul(a.vertices.len().saturating_add(b.vertices.len()));
        if work > 2_000_000 {
            return false;
        }
        let origin = a.vertices[0];
        for u in &a.directions {
            for v in &b.directions {
                if separates_on(a, b, origin, u.cross(*v), t) {
                    return true;
                }
            }
        }
        false
    }
    let mut sections = vec![];
    for (si, fs) in a.shell_faces.iter().enumerate() {
        let shell = &b.shells[si];
        if shell.kind == ShellKind::Open {
            return Err(unsupported("intersections across multiple open sheets"));
        }
        let void = shell.kind == ShellKind::Void;
        let sense = if void { -1. } else { 1. };
        let mut all = BTreeSet::new();
        let mut segments = BTreeSet::new();
        for &i in fs {
            if !matches!(b.faces[i].surface, Surface3D::Plane { .. }) || a.face_rings[i].len() != 1
            {
                return Err(unsupported(
                    "multi-shell certificate requires convex polyhedra",
                ));
            }
            for &c in &a.rings[a.face_rings[i][0]] {
                let (start, end) = a.directed(b, c);
                all.insert(start);
                segments.insert((start.min(end), start.max(end)));
            }
        }
        let anchor = all
            .first()
            .map(|&n| b.vertices[n].position)
            .ok_or_else(|| topo(TopologyId::Shell(shell.id.clone()), "shell has no vertices"))?;
        let mut vol3 = 0.;
        let mut area = 0.;
        let mut planes = vec![];
        for &i in fs {
            let f = &b.faces[i];
            let frame = checked_plane(f)?;
            let signed = planar_area(b, a, i, frame, t)?;
            let cs = &a.rings[a.face_rings[i][0]];
            let vs = cs.iter().map(|&c| a.directed(b, c).0).collect::<Vec<_>>();
            let n = frame.normal * (signed.signum() * sense);
            let incident = vs.iter().copied().collect::<BTreeSet<_>>();
            for &v in all.difference(&incident) {
                let d = (b.vertices[v].position - frame.origin).dot(n);
                if !d.is_finite() || d >= -t {
                    return Err(unsupported(
                        "nonconvex component or inconsistent outer/void orientation",
                    ));
                }
            }
            for j in 0..vs.len() {
                let at = |k: usize| b.vertices[vs[k % vs.len()]].position;
                let (x, y, z) = (at(j), at(j + 1), at(j + 2));
                if (y - x).cross(z - y).dot(n) * sense < -t * (y - x).length() {
                    return Err(unsupported("concave component face"));
                }
            }
            planes.push((frame.origin, n));
            area += signed.abs();
            vol3 += (frame.origin - anchor).dot(frame.normal) * signed * sense;
        }
        if !vol3.is_finite() || vol3 <= t * area {
            return Err(geom(
                TopologyId::Shell(shell.id.clone()),
                "wrong shell orientation or sub-tolerance volume",
            ));
        }
        sections.push(Convex {
            planes,
            vertices: all.iter().map(|&i| b.vertices[i].position).collect(),
            directions: segments
                .iter()
                .map(|&(i, j)| b.vertices[j].position - b.vertices[i].position)
                .collect(),
            area,
            volume: vol3 / 3.,
            void,
        });
    }
    let mut owner = vec![None; sections.len()];
    for i in 0..sections.len() {
        for j in i + 1..sections.len() {
            let (x, y) = (&sections[i], &sections[j]);
            if separates(x, y, t) || separates(y, x, t) || cross_separates(x, y, t) {
                continue;
            }
            let nested = if !x.void && y.void && encloses(x, y, t) {
                Some((j, i))
            } else if !y.void && x.void && encloses(y, x, t) {
                Some((i, j))
            } else {
                None
            };
            if let Some((hole, solid)) = nested {
                if owner[hole].replace(solid).is_some() {
                    return Err(topo(
                        TopologyId::Shell(b.shells[hole].id.clone()),
                        "ambiguous void ownership",
                    ));
                }
            } else {
                return Err(BrepV2Error::UnsupportedDegeneracy{operation:"validate",reason:"components touch, overlap, nest improperly, or lack a strict separating axis".into()});
            }
        }
    }
    let mut net: Vec<_> = sections.iter().map(|s| s.volume).collect();
    for (i, s) in sections.iter().enumerate() {
        if s.void {
            let parent = owner[i].ok_or_else(|| {
                topo(
                    TopologyId::Shell(b.shells[i].id.clone()),
                    "void is not strictly inside an outer shell",
                )
            })?;
            net[parent] -= s.volume;
        }
    }
    for (i, s) in sections.iter().enumerate() {
        if !s.void && (!net[i].is_finite() || net[i] <= t * s.area) {
            return Err(geom(
                TopologyId::Shell(b.shells[i].id.clone()),
                "nonpositive volume after subtracting voids",
            ));
        }
    }
    Ok(())
}
// A convex polar-sector certificate is about the *stored rational curve*,
// not a guessed ellipse or sampled circle. One Bézier edge is bounded by
// two straight radii, and supplies the entire cap boundary between them.
fn rational_sector_cap(b: &BrepBodyV2, a: &Links, fi: usize, t: f64) -> Check<f64> {
    let f = &b.faces[fi];
    let fr = checked_plane(f)?;
    let [li] = a.face_rings[fi].as_slice() else {
        return Err(unsupported("sector cap needs one outer loop"));
    };
    let ring = &a.rings[*li];
    if ring.len() != 3 {
        return Err(unsupported(
            "sector must have one polar curve and two radii",
        ));
    }
    let mut spline = None;
    for (j, &ci) in ring.iter().enumerate() {
        let c = &b.coedges[ci];
        let edge = &b.edges[a.edge_of[ci]];
        let (va, vb) = a.directed(b, ci);
        match (&c.pcurve, &edge.curve) {
            (
                PCurve2D::NurbsCurve {
                    degree,
                    knots,
                    control_points,
                    domain,
                },
                Curve3D::NurbsCurve { curve },
            ) => {
                if spline.replace(j).is_some() {
                    return Err(unsupported("multiple curved sector edges"));
                }
                curve.validate()?;
                let p = *degree;
                let n = control_points.len();
                crate::basis::validate_knots(n, p, knots)?;
                if p < 2
                    || n - 1 != p
                    || curve.closed
                    || p != curve.degree
                    || n != curve.control_points.len()
                    || !range(*domain)
                    || (domain.min, domain.max) != (knots[p], knots[n])
                    || (edge.domain.min, edge.domain.max) != curve.domain()
                    || knots[..n].iter().any(|x| *x != domain.min)
                    || knots[n..].iter().any(|x| *x != domain.max)
                {
                    return Err(unsupported(
                        "not a complete common clamped rational Bézier span",
                    ));
                }
                let flipped;
                let e = if c.orientation == Orientation::Forward {
                    curve
                } else {
                    flipped = curve.reverse();
                    &flipped
                };
                if e.knots != *knots {
                    return Err(unsupported(
                        "different parameter basis in spatial edge and trim",
                    ));
                }
                if !control_points.iter().zip(&e.control_points).all(|(q, v)| {
                    q.weight == v.weight
                        && q.weight > 0.
                        && q.weight.is_finite()
                        && finite(v.pos * q.weight)
                        && in_d(q.position[0], f.domain.u, t)
                        && in_d(q.position[1], f.domain.v, t)
                        && fits(frame_p(fr, q.position), v.pos, t)
                }) {
                    return Err(aerr(
                        f,
                        "entire rational trim polygon/weights must lift onto actual 3D edge",
                    ));
                }
                if !fits(b.vertices[va].position, e.control_points[0].pos, t)
                    || !fits(b.vertices[vb].position, e.control_points[n - 1].pos, t)
                {
                    return Err(aerr(f, "rational edge endpoints disagree with topology"));
                }
            }
            (PCurve2D::Line { start, end, domain }, Curve3D::Line { .. }) => {
                if !range(*domain)
                    || ![*start, *end]
                        .iter()
                        .all(|p| in_d(p[0], f.domain.u, t) && in_d(p[1], f.domain.v, t))
                {
                    return Err(aerr(f, "invalid radial trim"));
                }
                let (p, q) = (frame_p(fr, *start), frame_p(fr, *end));
                if !Trace::Segment(p, q).matches(&trace_edge(edge, c.orientation, t)?, t)
                    || !fits(p, b.vertices[va].position, t)
                    || !fits(q, b.vertices[vb].position, t)
                {
                    return Err(aerr(f, "radial trim endpoints disagree"));
                }
            }
            _ => {
                return Err(unsupported(
                    "sector rim requires lines plus a parameter-matched rational trim",
                ))
            }
        }
    }
    let j = spline.ok_or_else(|| unsupported("sector has no rational polar edge"))?;
    let center = uv_on(fr, b.vertices[a.directed(b, ring[(j + 1) % 3]).1].position);
    let PCurve2D::NurbsCurve { control_points, .. } = &b.coedges[ring[j]].pcurve else {
        unreachable!()
    };
    let r = control_points
        .iter()
        .map(|q| [q.position[0] - center[0], q.position[1] - center[1]])
        .collect::<Vec<_>>();
    let sign = if f.orientation == Orientation::Forward {
        1.
    } else {
        -1.
    };
    let norm = |q: Uv| q[0].hypot(q[1]);
    let det = |x: Uv, y: Uv| x[0] * y[1] - x[1] * y[0];
    // For positive Bernstein weights, d(arg R)/dt has the sign of
    // Σ_{i<j} (j-i) B_i B_j w_i w_j det(r_i,r_j) on (0,1).
    // All these determinants must have the same strict sign, including
    // the endpoint tangents. Distinct angles ⇒ no fold/self-intersection.
    for i in 0..r.len() {
        for q in &r[i + 1..] {
            let z = sign * det(r[i], *q);
            let budget = t * (norm(r[i]) + norm(*q)) + 64. * f64::EPSILON * norm(r[i]) * norm(*q);
            if !z.is_finite() || !budget.is_finite() || z <= budget {
                return Err(unsupported(
                    "polar control directions lack a strict ordered wedge",
                ));
            }
        }
    }
    let (x, y) = (r[0], r[r.len() - 1]);
    let bis = [
        x[0] / norm(x) + y[0] / norm(y),
        x[1] / norm(x) + y[1] / norm(y),
    ];
    let len = norm(bis);
    let lower = r
        .iter()
        .map(|q| (q[0] * bis[0] + q[1] * bis[1]) / len)
        .fold(f64::INFINITY, f64::min);
    let angle = det(x, y).abs().atan2(x[0] * y[0] + x[1] * y[1]);
    // A halfspace lower bound on distance to the sector center holds for
    // all positive rational convex combinations. Use only a positive
    // lower bound for signed volume; never call this the exact area.
    let area = 0.5 * angle * lower * lower;
    if !lower.is_finite() || lower <= t || !area.is_finite() || area <= t * t {
        return Err(aerr(f, "no strictly positive polar sector area bound"));
    }
    Ok(sign * area)
}
fn rational_sector_prism(b: &BrepBodyV2, a: &Links, t: f64) -> Check<()> {
    if (
        b.shells.len(),
        b.faces.len(),
        b.edges.len(),
        b.vertices.len(),
    ) != (1, 5, 9, 6)
        || b.shells[0].kind != ShellKind::Outer
    {
        return Err(unsupported("unsupported rational polar sweep topology"));
    }
    // The center rail belongs only to flat side walls. It never enters the
    // curved patch or cap routines; check its domain and canonical endpoints
    // too, even if both side pcurves happen to agree with an invalid domain.
    for (i, edge) in b.edges.iter().enumerate() {
        if !matches!(edge.curve, Curve3D::NurbsCurve { .. }) {
            let (p, q) = trace_edge(edge, Orientation::Forward, t)?.ends();
            let (x, y) = a.ends[i];
            if !fits(p, b.vertices[x].position, t) || !fits(q, b.vertices[y].position, t) {
                return Err(geom(
                    TopologyId::Edge(edge.id.clone()),
                    "sector rail endpoints disagree with vertices",
                ));
            }
        }
    }
    let mut areas = vec![0.; 5];
    let mut curved = 0;
    let mut caps = 0;
    for (i, f) in b.faces.iter().enumerate() {
        match &f.surface {
            Surface3D::Plane { frame } => {
                if a.face_rings[i]
                    .iter()
                    .flat_map(|&l| a.rings[l].iter())
                    .any(|&c| matches!(b.coedges[c].pcurve, PCurve2D::NurbsCurve { .. }))
                {
                    caps += 1;
                    areas[i] = rational_sector_cap(b, a, i, t)?;
                } else {
                    checked_plane(f)?;
                    areas[i] = planar_area(b, a, i, *frame, t)?;
                }
            }
            Surface3D::NurbsSurface { surface: s } => {
                curved += 1;
                rational_patch(b, a, i, t)?;
                if s.degree_v != 1 || s.num_v != 2 || s.degree_u < 2 || s.num_u != s.degree_u + 1 {
                    return Err(unsupported(
                        "polar wall is not an affine translation of a rational Bézier section",
                    ));
                }
                let d = s.control_points[1].pos - s.control_points[0].pos;
                if !finite(d)
                    || d.length() <= t
                    || !s
                        .control_points
                        .chunks_exact(2)
                        .all(|cp| cp[0].weight == cp[1].weight && cp[1].pos - cp[0].pos == d)
                {
                    return Err(unsupported(
                        "polar wall has changing width/weights across its actual net",
                    ));
                }
            }
            _ => {
                return Err(unsupported(
                    "unsupported surface in rational sector extrusion",
                ))
            }
        }
    }
    if !(caps == 2 && curved == 1 && translated_caps(b, a, &areas, t)?) {
        return Err(unsupported(
            "rational polar faces do not bound one oriented constant section translation",
        ));
    }
    Ok(())
}
/// Convert only a mathematically affine spline parameterization into its
/// exact affine trace. Merely collinear controls (wrong parameter spacing)
/// or merely equal end points do not authorize this representation.
fn affine_fraction(knots: &[f64], n: usize, p: usize, domain: ParameterRange) -> Check<Vec<f64>> {
    crate::basis::validate_knots(n, p, knots)?;
    let lo = knots[p];
    let hi = knots[n];
    if p == 0
        || !range(domain)
        || domain.min < lo
        || domain.max > hi
        || !(hi - lo).is_finite()
        || knots[..=p].iter().any(|x| *x != lo)
        || knots[n..].iter().any(|x| *x != hi)
        || knots[p + 1..n].windows(p + 1).any(|k| k[0] == k[p])
    {
        return Err(unsupported("invalid or non-affine clamped spline domain"));
    }
    Ok((0..n)
        .map(|i| {
            knots[i + 1..=i + p]
                .iter()
                .map(|&x| (x - lo) / (hi - lo))
                .sum::<f64>()
                / p as f64
        })
        .collect())
}
fn affine_uv(q: &PCurve2D) -> Check<Option<PCurve2D>> {
    let PCurve2D::NurbsCurve {
        degree,
        knots,
        control_points: cp,
        domain,
    } = q
    else {
        return Ok(None);
    };
    let g = affine_fraction(knots, cp.len(), *degree, *domain)?;
    let (lo, hi) = (knots[*degree], knots[cp.len()]);
    let (a, b) = (cp[0], cp[cp.len() - 1]);
    let at = |u: f64| {
        [
            a.position[0] + (b.position[0] - a.position[0]) * u,
            a.position[1] + (b.position[1] - a.position[1]) * u,
        ]
    };
    if !(1e-250..=1e250).contains(&a.weight)
        || !cp.iter().zip(g).all(|(v, f)| {
            v.weight == a.weight
                && v.position
                    .iter()
                    .all(|x| x.is_finite() && (x * v.weight).is_finite())
                && v.position == at(f)
        })
    {
        return Err(unsupported(
            "general rational UV trim requires interval and region proof",
        ));
    }
    Ok(Some(PCurve2D::Line {
        start: at((domain.min - lo) / (hi - lo)),
        end: at((domain.max - lo) / (hi - lo)),
        domain: *domain,
    }))
}
fn affine_3d(e: &Edge) -> Check<Option<Curve3D>> {
    let Curve3D::NurbsCurve { curve: c } = &e.curve else {
        return Ok(None);
    };
    c.validate()?;
    let cp = &c.control_points;
    let (lo, hi) = c.domain();
    let g = affine_fraction(&c.knots, cp.len(), c.degree, e.domain)?;
    let (a, b) = (cp[0], cp[cp.len() - 1]);
    if c.closed
        || !(1e-250..=1e250).contains(&a.weight)
        || cp.iter().any(|p| !finite(p.pos * p.weight))
        || !cp
            .iter()
            .zip(g)
            .all(|(v, u)| v.weight == a.weight && a.pos.lerp(b.pos, u) == v.pos)
    {
        return Err(unsupported(
            "NURBS edge is not an affine parameterized line",
        ));
    }
    Ok(Some(Curve3D::Line {
        start: a.pos.lerp(b.pos, (e.domain.min - lo) / (hi - lo)),
        end: a.pos.lerp(b.pos, (e.domain.max - lo) / (hi - lo)),
    }))
}
/// Certify the supported manifold/geometry subset, in body-local metres.
/// No points are welded, no display meshes are consulted and caller data
/// is never repaired. Unsupported geometry is distinct from malformed data.
pub fn validate(b: &BrepBodyV2, tolerance: f64) -> Check<()> {
    let t = tolerance;
    if !t.is_finite() || t <= 0. {
        return Err(BrepV2Error::InvalidParameter {
            field: "tolerance",
            reason: "expected a finite positive length".into(),
        });
    }
    if super::fillet::spherical_star::candidate(b) {
        let a=Links::build(b)?;
        topo_invariants(b,&a)?;
        return super::fillet::spherical_star::certificate(b,t).map(|_|());
    }
    if super::subd_limit::periodic::candidate(b) {
        let a=Links::build(b)?;
        topo_invariants(b,&a)?;
        return super::subd_limit::periodic::certificate(b,t).map(|_|());
    }
    if super::subd_limit::sheet_candidate(b) {
        let a=Links::build(b)?;
        topo_invariants(b,&a)?;
        return super::subd_limit::certify_sheet(b,t);
    }
    if super::boolean::level_graph_cone::candidate(b) {
        let a=Links::build(b)?;
        topo_invariants(b,&a)?;
        return super::boolean::level_graph_cone::certificate(b,t).map(|_|());
    }
    if super::boolean::level_graph_cylinder::candidate(b) {
        let a=Links::build(b)?;
        topo_invariants(b,&a)?;
        return super::boolean::level_graph_cylinder::certificate(b,t).map(|_|());
    }
    if super::boolean::height_partition::candidate(b) {
        let a = Links::build(b)?;
        topo_invariants(b, &a)?;
        return super::boolean::height_partition::certificate(b, t).map(|_| ());
    }
    if super::section_sweep::candidate(b) {
        let a = Links::build(b)?;
        topo_invariants(b, &a)?;
        return super::section_sweep::certificate(b, t).map(|_| ());
    }
    if b.faces.len() == 5
        && b.faces
            .iter()
            .filter(|f| matches!(f.surface, Surface3D::NurbsSurface { .. }))
            .count()
            == 1
        && b.coedges
            .iter()
            .filter(|c| matches!(c.pcurve, PCurve2D::NurbsCurve { .. }))
            .count()
            == 2
    {
        let a = Links::build(b)?;
        topo_invariants(b, &a)?;
        for f in &b.faces {
            if !range(f.domain.u) || !range(f.domain.v) {
                return Err(aerr(f, "invalid face domain"));
            }
        }
        return rational_sector_prism(b, &a, t);
    }
    if let ([shell], [f]) = (b.shells.as_slice(), b.faces.as_slice()) {
        if shell.kind == ShellKind::Open
            && !f.inner_loops.is_empty()
            && matches!(&f.surface, Surface3D::NurbsSurface { surface: s }
                if (s.degree_u, s.num_u, s.degree_v, s.num_v) == (2, 3, 2, 3))
        {
            if super::affine_trim::open_with_hole(b, f).is_none() {
                return Err(unsupported(
                    "trimmed quadratic sheet needs an exactly affine chart and linear UV trims",
                ));
            }
            let links = Links::build(b)?;
            topo_invariants(b, &links)?;
            return affine_nurbs_certificate(b, &links, t);
        }
    }
    if let Some(proof) = super::fillet::variable_fillet::certified_closed_variable_fillet(b, t) {
        return proof;
    }
    if let Some(proof) = weighted_closed_ridge_certificate(b, t) {
        return proof.map(|_| ());
    }
    if closed_graph_candidate(b) {
        let links = Links::build(b)?;
        topo_invariants(b, &links)?;
        for f in &b.faces {
            if !range(f.domain.u) || !range(f.domain.v) {
                return Err(aerr(f, "invalid face domain"));
            }
        }
        let i = b
            .faces
            .iter()
            .position(|f| matches!(f.surface, Surface3D::NurbsSurface { .. }))
            .ok_or_else(|| unsupported("missing roof"))?;
        let Surface3D::NurbsSurface { surface: s } = &b.faces[i].surface else {
            return Err(unsupported("missing actual roof"));
        };
        if !(1..=16).contains(&s.degree_u)
            || !(1..=16).contains(&s.degree_v)
            || s.num_u != s.degree_u + 1
            || s.num_v != s.degree_v + 1
            || !s.control_points.iter().all(|p| p.weight == 1.)
        {
            return Err(unsupported(
                "curved shell needs a bounded unit-weight Bezier height graph",
            ));
        }
        return height_graph(b, &links, i, t);
    }
    if super::boolean::mixed_trim::planar_graph_candidate(b) {
        let links = Links::build(b)?;
        topo_invariants(b, &links)?;
        return super::boolean::mixed_trim::certify_planar_graph_trim(b, t);
    }
    // These verification-only changes of coordinates do not change a
    // canonical record. Apply at most once: every matching variant is
    // eliminated before recursion; failures are returned without repair.
    let uv_splines = b
        .coedges
        .iter()
        .any(|c| matches!(c.pcurve, PCurve2D::NurbsCurve { .. }));
    let linear_traces = !b.faces.iter().any(|f| {
        matches!(
            f.surface,
            Surface3D::NurbsSurface { .. } | Surface3D::RevolvedSurface { .. }
        )
    }) && b
        .edges
        .iter()
        .any(|e| matches!(e.curve, Curve3D::NurbsCurve { .. }));
    if uv_splines || linear_traces {
        let mut exact = b.clone();
        if uv_splines {
            for c in &mut exact.coedges {
                if let Some(line) = affine_uv(&c.pcurve)? {
                    c.pcurve = line
                }
            }
        }
        if linear_traces {
            for e in &mut exact.edges {
                if let Some(line) = affine_3d(e)? {
                    e.curve = line;
                    e.domain = ParameterRange { min: 0., max: 1. }
                }
            }
        }
        return validate(&exact, t);
    }
    let a = Links::build(b)?;
    topo_invariants(b, &a)?;
    if b.shells.len() == 1 && b.shells[0].kind == ShellKind::Void {
        return Err(topo(
            TopologyId::Shell(b.shells[0].id.clone()),
            "void shell without enclosing material",
        ));
    }
    for f in &b.faces {
        if !range(f.domain.u) || !range(f.domain.v) {
            return Err(aerr(f, "invalid face domain"));
        }
    }
    if b.shells.len() == 1
        && b.shells[0].kind == ShellKind::Open
        && b.faces.len() == 1
        && matches!(b.faces[0].surface, Surface3D::RevolvedSurface { .. })
    {
        return revolution_patch(b, &a, t);
    }
    if ruled_strip_target(b) {
        return ruled_strip_certificate(b, &a, t);
    }
    if closed_ridge_proof::candidate(b) {
        return closed_ridge_proof::certify(b, &a, t).map(|_| ());
    }
    if b.shells.len() > 1 {
        check_edges(b, &a, t)?;
        match polyhedral_components(b, &a, t) {
            Ok(()) => return Ok(()),
            Err(e) if !orthogonal_box_void::candidate(b) => return Err(e),
            Err(_) => return orthogonal_box_void::certify(b, &a, t),
        }
    }
    if b.faces
        .iter()
        .any(|f| matches!(f.surface, Surface3D::NurbsSurface { .. }))
    {
        if b.faces.len() == 1 && b.shells[0].kind == ShellKind::Open {
            match rational_patch(b, &a, 0, t) {
                Ok(()) => return Ok(()),
                Err(BrepV2Error::UnsupportedGeometry { .. }) => {}
                Err(other) => return Err(other),
            }
        }
        let roofs = b
            .faces
            .iter()
            .enumerate()
            .filter_map(|(i, f)| match &f.surface {
                Surface3D::NurbsSurface { surface } if surface.num_u >= 3 && surface.num_v >= 3 => {
                    Some(i)
                }
                _ => None,
            })
            .collect::<Vec<_>>();
        if let [i] = roofs.as_slice() {
            return height_graph(b, &a, *i, t);
        }
        return affine_nurbs_certificate(b, &a, t);
    }
    check_edges(b, &a, t)?;
    if sphere_seam::candidate(b) {
        return sphere_seam::certify(b, &a, t);
    }
    if super::boolean::curved_opening::candidate(b) {
        return super::boolean::curved_opening::certify(b, t);
    }
    let fs = &a.shell_faces[0];
    if fs
        .iter()
        .all(|&i| matches!(b.faces[i].surface, Surface3D::Plane { .. }))
    {
        return planar_shell(b, &a, 0, t);
    }
    if finite_open_cylinder(b) {
        return curved_patch(b, &a, 0, t);
    }
    if b.shells[0].kind != ShellKind::Outer {
        return Err(unsupported("open nonplanar shell certificate"));
    }
    if fs
        .iter()
        .any(|&i| matches!(b.faces[i].surface, Surface3D::ExtrudedSurface { .. }))
    {
        return mixed_prism(b, &a, t);
    }
    solid_analytic(b, &a, fs, t)
}

#[cfg(test)]
#[path = "validate_tests.rs"]
pub(super) mod tests;

#[path = "orthogonal_box_void.rs"]
mod orthogonal_box_void;

pub(super) fn verified_orthogonal_box_void(b: &BrepBodyV2, t: f64) -> bool {
    orthogonal_box_void::candidate(b)
        && Links::build(b).is_ok_and(|a| orthogonal_box_void::certify(b, &a, t).is_ok())
}

#[path = "sealed_cardinal_box_void.rs"]
mod sealed_cardinal_box_void;

pub(super) use sealed_cardinal_box_void::SealedCardinalBoxVoidProof;

/// Bounded native receipt: only two cardinal rectangular shells with exact
/// authored edge/chart coincidence and strictly interior cavity clearance.
pub(super) fn sealed_cardinal_box_void(
    b: &BrepBodyV2,
    t: f64,
) -> Option<Check<SealedCardinalBoxVoidProof>> {
    if !sealed_cardinal_box_void::candidate(b) {
        return None;
    }
    Some((|| {
        if !t.is_finite() || t <= 0. {
            return Err(BrepV2Error::InvalidParameter {
                field: "tolerance",
                reason: "expected a finite positive length".into(),
            });
        }
        let links = Links::build(b)?;
        topo_invariants(b, &links)?;
        check_edges(b, &links, t)?;
        sealed_cardinal_box_void::certify(b, &links, t)
    })())
}

#[path = "closed_ridge_proof.rs"]
mod closed_ridge_proof;

#[cfg(test)]
#[path = "closed_ridge_cert_tests.rs"]
pub(super) mod closed_ridge_cert_tests;

pub(super) use closed_ridge_proof::ClosedRidgeProof;

pub(super) fn closed_ridge_certificate(b: &BrepBodyV2, t: f64) -> Option<Check<ClosedRidgeProof>> {
    if !closed_ridge_proof::candidate(b) {
        return None;
    }
    Some((|| {
        let links = Links::build(b)?;
        topo_invariants(b, &links)?;
        for f in &b.faces {
            if !range(f.domain.u) || !range(f.domain.v) {
                return Err(aerr(f, "invalid face domain"));
            }
        }
        closed_ridge_proof::certify(b, &links, t)
    })())
}

pub(super) use closed_ridge_proof::BoundedRationalClosedRidgeProof;

#[cfg(test)]
pub(super) fn experimental_rational_ridge_proof(
    b: &BrepBodyV2,
    t: f64,
) -> Check<BoundedRationalClosedRidgeProof> {
    let a = Links::build(b)?;
    topo_invariants(b, &a)?;
    closed_ridge_proof::certify_rational(b, &a, t)
}

pub(super) enum ClosedRidgeExchangeProof {
    Unit(ClosedRidgeProof),
    ExactThreeHalves(BoundedRationalClosedRidgeProof),
}

pub(super) fn weighted_closed_ridge_certificate(
    b: &BrepBodyV2,
    t: f64,
) -> Option<Check<BoundedRationalClosedRidgeProof>> {
    if !closed_ridge_proof::candidate(b)
        || !b.faces.iter().any(|f| {
            matches!(&f.surface, Surface3D::NurbsSurface { surface }
            if surface.control_points.iter().any(|p| p.weight != 1.))
        })
    {
        return None;
    }
    Some((|| {
        let a = Links::build(b)?;
        topo_invariants(b, &a)?;
        for f in &b.faces {
            if !range(f.domain.u) || !range(f.domain.v) {
                return Err(aerr(f, "invalid face domain"));
            }
        }
        closed_ridge_proof::certify_rational(b, &a, t)
    })())
}

pub(super) fn closed_ridge_exchange_proof(
    b: &BrepBodyV2,
    t: f64,
) -> Option<Check<ClosedRidgeExchangeProof>> {
    if let Some(rational) = weighted_closed_ridge_certificate(b, t) {
        return Some(rational.map(ClosedRidgeExchangeProof::ExactThreeHalves));
    }
    closed_ridge_certificate(b, t).map(|result| result.map(ClosedRidgeExchangeProof::Unit))
}
