//! Structural and geometric validation. Unsupported families fail closed.
//! A successful structural walk alone does not certify a body.
use super::*;
use std::collections::{BTreeMap, BTreeSet};
use std::f64::consts::{FRAC_PI_2, PI, TAU};
use tomo_geom::{Plane, Vec3};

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
    for v in &b.vertices {
        if !finite(v.position) {
            return Err(geom(TopologyId::Vertex(v.id.clone()), "nonfinite vertex"));
        }
    }
    for (i, e) in b.edges.iter().enumerate() {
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
    if !angle_eq(hi - lo, TAU) {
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
            if v0 != 0. || v1 <= t {
                return Err(unsupported("noncanonical cone trim or degenerate height"));
            }
            expected = vec![1, 2, 3]
        }
        Surface3D::Torus { .. } if !angle_eq(v1 - v0, TAU) => {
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
        ([], [], [], [i], 0) => {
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
            segments.push(s);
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
            let tr = trace_edge(&b.edges[a.edge_of[w]], b.coedges[w].orientation, t)?;
            let moved = tr.shifted(delta.unwrap());
            if !moved.matches(&trace_edge(&b.edges[a.edge_of[other]], rev, t)?, t) {
                continue 'candidate;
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
fn planar_shell(b: &BrepBodyV2, a: &Links, s: usize, t: f64) -> Check<()> {
    let fs = &a.shell_faces[s];
    let open = b.shells[s].kind == ShellKind::Open;
    if open && fs.len() != 1 {
        return Err(unsupported(
            "intersection certificate for multiple open patches",
        ));
    }
    let mut vol3 = 0.;
    let mut area = 0.;
    let origin = b.vertices.first().map_or(Vec3::zero(), |v| v.position);
    let areas = b
        .faces
        .iter()
        .enumerate()
        .map(|(i, _)| cap_area(b, a, i, t))
        .collect::<Check<Vec<_>>>()?;
    if !open && translated_caps(b, a, &areas, t)? {
        return Ok(());
    }
    for &i in fs {
        let f = &b.faces[i];
        let fr = checked_plane(f)?;
        let signed = areas[i];
        if !open {
            if a.face_rings[i].len() != 1 {
                return Err(unsupported(
                    "nonconvex volume proof for pierced planar shell",
                ));
            }
            let incident = a.rings[a.face_rings[i][0]]
                .iter()
                .map(|&c| a.directed(b, c).0)
                .collect::<BTreeSet<_>>();
            let n = if signed > 0. { fr.normal } else { -fr.normal };
            // Conservatively certify strictly convex face layouts; subdivided
            // coplanar or nonconvex shells need a face/face intersection proof.
            for (v, vertex) in b.vertices.iter().enumerate() {
                if !incident.contains(&v) && (vertex.position - fr.origin).dot(n) >= -t {
                    return Err(unsupported(
                        "not a strictly supporting plane; nonconvex or coplanar faces",
                    ));
                }
            }
            let boundary = &a.rings[a.face_rings[i][0]];
            for j in 0..boundary.len() {
                let p = |k| b.vertices[a.directed(b, boundary[k % boundary.len()]).0].position;
                let (x, y, z) = (p(j), p(j + 1), p(j + 2));
                if (y - x).cross(z - y).dot(n) < -t * (y - x).length() {
                    return Err(unsupported("concave planar boundary"));
                }
            }
            vol3 += (fr.origin - origin).dot(fr.normal) * signed;
            area += signed.abs();
        }
    }
    if !open && (!vol3.is_finite() || vol3 <= t * area) {
        return Err(geom(
            TopologyId::Shell(b.shells[s].id.clone()),
            "nonpositive or sub-tolerance shell volume",
        ));
    }
    Ok(())
}

// A rigorous finite subset of genuine NURBS: clamped, positive-weight
// rational bilinear patches. No corner triangulation or tessellation.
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
    if !s
        .control_points
        .iter()
        .all(|p| finite(p.pos) && p.weight.is_finite() && p.weight > 0.)
    {
        return Err(aerr(f, "invalid weighted control points"));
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
fn rational_full_patch(b: &BrepBodyV2, a: &Links, t: f64) -> Check<()> {
    let f = &b.faces[0];
    let Surface3D::NurbsSurface { surface: s } = &f.surface else {
        return Err(unsupported("not a NURBS surface"));
    };
    if s.num_u.checked_mul(s.num_v) != Some(s.control_points.len())
        || s.num_v != 2
        || s.degree_v != 1
        || s.num_u < 2
    {
        return Err(unsupported("requires a clamped ruled tensor-product patch"));
    }
    crate::basis::validate_knots(s.num_u, s.degree_u, &s.knots_u)?;
    crate::basis::validate_knots(2, 1, &s.knots_v)?;
    let clamped = |knots: &[f64], degree: usize, num: usize| {
        knots[..=degree].iter().all(|v| *v == knots[degree])
            && knots[num..].iter().all(|v| *v == knots[num])
    };
    if !clamped(&s.knots_u, s.degree_u, s.num_u) || !clamped(&s.knots_v, 1, 2) {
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
        if !finite(p.pos) || !p.weight.is_finite() || p.weight <= 0. {
            return Err(aerr(f, "nonfinite control or nonpositive weight"));
        }
        if !finite(p.pos * p.weight) || p.weight < 1e-250 || p.weight > 1e250 {
            return Err(BrepV2Error::UnsupportedDegeneracy {
                operation: "validate",
                reason: "unrepresentable homogeneous control".into(),
            });
        }
    }
    let us = [
        crate::brep::surface_u_curve(s, 0),
        crate::brep::surface_u_curve(s, 1),
    ];
    if (s.degree_u, s.num_u) == (1, 2) {
        regular_bilinear(f, bilinear_controls(f, s)?, t)?
    } else {
        super::sweep_extrude::validate_ruled_sections(&us[0], &us[1], t)?
    }
    let vs = [
        crate::brep::surface_v_curve(s, 0),
        crate::brep::surface_v_curve(s, s.num_u - 1),
    ];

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
    let [li] = a.face_rings[0].as_slice() else {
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
// A genuine closed freeform family: one polynomial Bézier height graph
// over a planar rectangular boundary, with material strictly on its inner
// side and the interior control heights on its outward side. Bernstein
// linear precision proves the projection is a bijection on the ENTIRE
// domain. Positivity proves that the curved replacement cannot cross any
// other face. Neither triangulation nor a mesh shell is used.
fn height_graph(b: &BrepBodyV2, a: &Links, i: usize, t: f64) -> Check<()> {
    let f = &b.faces[i];
    let Surface3D::NurbsSurface { surface: s } = &f.surface else {
        return Err(unsupported("not a height graph"));
    };
    if s.num_u.checked_mul(s.num_v) != Some(s.control_points.len())
        || s.num_u < 3
        || s.num_v < 3
        || s.degree_u != s.num_u - 1
        || s.degree_v != s.num_v - 1
    {
        return Err(unsupported(
            "height certificate requires polynomial tensor Bézier net",
        ));
    }
    if b.faces
        .iter()
        .enumerate()
        .any(|(j, g)| j != i && !matches!(g.surface, Surface3D::Plane { .. }))
        || b.edges
            .iter()
            .any(|e| !matches!(e.curve, Curve3D::Line { .. }))
    {
        return Err(unsupported(
            "height graph must have straight perimeter and planar neighbors",
        ));
    }
    let clamped = |knots: &[f64], n: usize| {
        knots[..n].iter().all(|x| *x == knots[0]) && knots[n..].iter().all(|x| *x == knots[n])
    };
    crate::basis::validate_knots(s.num_u, s.degree_u, &s.knots_u)?;
    crate::basis::validate_knots(s.num_v, s.degree_v, &s.knots_v)?;
    if !clamped(&s.knots_u, s.num_u) || !clamped(&s.knots_v, s.num_v) {
        return Err(unsupported("non-Bézier knot support"));
    }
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
        return Err(unsupported("incomplete height-graph domain"));
    }
    let c = &s.control_points;
    let weight = c[0].weight;
    if !(1e-250..1e250).contains(&weight)
        || c.iter()
            .any(|p| p.weight != weight || !finite(p.pos) || !finite(p.pos * weight))
    {
        return Err(unsupported(
            "height certificate requires regular equal control weights",
        ));
    }
    let origin = c[0].pos;
    let du = c[(s.num_u - 1) * s.num_v].pos - origin;
    let dv = c[s.num_v - 1].pos - origin;
    let n = du.cross(dv).normalize();
    let x = du.normalize();
    let y = n.cross(x);
    let frame = Plane {
        origin,
        x_axis: x,
        y_axis: y,
        normal: n,
    };
    RigidPlacement::try_from(frame).map_err(|_| aerr(f, "collapsed height-graph frame"))?;
    let coord = |v: Vec3, k: usize| [v.x, v.y, v.z][k];
    let axis = (0..3)
        .find(|&k| coord(n, k).abs() == 1. && (0..3).all(|j| j == k || coord(n, j) == 0.))
        .ok_or_else(|| unsupported("height projection requires an axis-parallel base plane"))?;
    let outward = if f.orientation == Orientation::Forward {
        n
    } else {
        -n
    };
    let mut lift_sum = 0.;
    for iu in 0..s.num_u {
        for iv in 0..s.num_v {
            let p = c[iu * s.num_v + iv].pos;
            let q = origin
                + du * (iu as f64 / (s.num_u - 1) as f64)
                + dv * (iv as f64 / (s.num_v - 1) as f64);
            // Deliberately exact component equality: do not replace an almost
            // affine projection or a nearly straight trim with this theorem.
            if (0..3).any(|j| j != axis && coord(p, j) != coord(q, j)) {
                return Err(unsupported(
                    "control projection is not an affine parameter grid",
                ));
            }
            let h = (p - q).dot(outward);
            let boundary = iu == 0 || iv == 0 || iu + 1 == s.num_u || iv + 1 == s.num_v;
            if !h.is_finite() || h < 0. || (boundary && h != 0.) {
                return Err(unsupported(
                    "height graph crosses its support plane or has curved perimeter",
                ));
            }
            lift_sum += h;
        }
    }
    let mut reference = b.clone();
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
    let mut labels = vec![];
    let step = if f.orientation == Orientation::Forward {
        1
    } else {
        3
    };
    let uv = |p: Uv| {
        let d = du * ((p[0] - u0) / (u1 - u0)) + dv * ((p[1] - v0) / (v1 - v0));
        [d.dot(x), d.dot(y)]
    };
    for &ci in cs {
        let c = &mut reference.coedges[ci];
        let PCurve2D::Line { start, end, domain } = &mut c.pcurve else {
            return Err(unsupported("nonlinear height-graph pcurve"));
        };
        if !range(*domain) {
            return Err(aerr(f, "invalid height-graph trim interval"));
        }
        labels.push(
            (0..4)
                .find(|&k| *start == corners[k] && *end == corners[(k + step) % 4])
                .ok_or_else(|| unsupported("trim does not cover full natural graph side"))?,
        );
        *start = uv(*start);
        *end = uv(*end);
    }
    if (0..4).any(|k| labels[(k + 1) % 4] != (labels[k] + step) % 4) {
        return Err(aerr(f, "out-of-order natural boundary"));
    }
    let q = corners.map(uv);
    let limits = |k: usize| ParameterRange {
        min: q.iter().map(|v| v[k]).fold(f64::INFINITY, f64::min),
        max: q.iter().map(|v| v[k]).fold(f64::NEG_INFINITY, f64::max),
    };
    reference.faces[i].surface = Surface3D::Plane { frame };
    reference.faces[i].domain = SurfaceDomain {
        u: limits(0),
        v: limits(1),
    };
    if b.vertices
        .iter()
        .any(|v| (v.position - origin).dot(outward) > 0.)
    {
        return Err(unsupported(
            "other material is not behind the freeform support plane",
        ));
    }
    check_edges(&reference, a, t)?;
    planar_shell(&reference, a, 0, t)?;
    // Each Bernstein basis has integral 1/(degree+1) on the unit
    // interval. This is the signed volume increment, not a mesh estimate.
    let added = du.cross(dv).length() * (lift_sum / (s.control_points.len() as f64));
    if !added.is_finite() || added < 0. {
        Err(aerr(f, "unrepresentable freeform volume increment"))
    } else {
        Ok(())
    }
}
// Multiple shells need a geometric relation certificate, not just positive
// volume in each connected component. For convex polyhedral components,
// exact supporting halfspaces classify containment and prove separation.
// Cases needing edge/edge separating axes or curved support are refused.
fn polyhedral_components(b: &BrepBodyV2, a: &Links, t: f64) -> Check<()> {
    struct Convex {
        planes: Vec<(Vec3, Vec3)>,
        vertices: Vec<Vec3>,
        area: f64,
        volume: f64,
        void: bool,
    }
    fn encloses(a: &Convex, b: &Convex, t: f64) -> bool {
        a.planes
            .iter()
            .all(|(p, n)| b.vertices.iter().all(|v| (*v - *p).dot(*n) < -t))
    }
    fn separates(a: &Convex, b: &Convex, t: f64) -> bool {
        a.planes
            .iter()
            .any(|(p, n)| b.vertices.iter().all(|v| (*v - *p).dot(*n) > t))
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
        for &i in fs {
            if !matches!(b.faces[i].surface, Surface3D::Plane { .. }) || a.face_rings[i].len() != 1
            {
                return Err(unsupported(
                    "multi-shell certificate requires convex polyhedra",
                ));
            }
            for &c in &a.rings[a.face_rings[i][0]] {
                all.insert(a.directed(b, c).0);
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
            area,
            volume: vol3 / 3.,
            void,
        });
    }
    let mut owner = vec![None; sections.len()];
    for i in 0..sections.len() {
        for j in i + 1..sections.len() {
            let (x, y) = (&sections[i], &sections[j]);
            if separates(x, y, t) || separates(y, x, t) {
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
                return Err(BrepV2Error::UnsupportedDegeneracy{operation:"validate",reason:"components touch, overlap, nest improperly, or lack a strict separating face".into()});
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
    if b.shells.len() > 1 {
        check_edges(b, &a, t)?;
        return polyhedral_components(b, &a, t);
    }
    if b.faces
        .iter()
        .any(|f| matches!(f.surface, Surface3D::NurbsSurface { .. }))
    {
        if b.faces.len() == 1 && b.shells[0].kind == ShellKind::Open {
            match rational_full_patch(b, &a, t) {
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
    let fs = &a.shell_faces[0];
    if fs
        .iter()
        .all(|&i| matches!(b.faces[i].surface, Surface3D::Plane { .. }))
    {
        return planar_shell(b, &a, 0, t);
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
mod tests;
