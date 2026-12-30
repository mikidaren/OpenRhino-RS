//! Exact validation subproof; extracted without geometric changes.
use super::*;

// Boundary-plane interval tests for simple, straight-trimmed planar faces.
// Nonconvex faces and openings are treated as oriented polygonal *regions*,
// not triangulations. Ambiguous near-coplanar intersections fail closed.
struct Patch {
    sense: Orientation,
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
pub(super) fn uv_on(f: Plane, p: Vec3) -> Uv {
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
        sense: b.faces[fi].orientation,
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
// A line in one coordinate projection extrudes to a separating plane
// through the shared master. Each straight-trimmed region is contained in
// the convex hull of its rim: if every nonshared rim vertex is strictly on
// its own side, the only common region can be the owned segment on that
// plane. Unlike the intersection of the face supports, this certificate
// does not divide by the sine of a shallow dihedral angle.
fn separated_at_owned_edge(
    b: &BrepBodyV2,
    a: &Links,
    left: &Patch,
    right: &Patch,
    shared_v: &[usize],
    shared_e: &[usize],
    t: f64,
) -> bool {
    use crate::brep::v2::boolean::classify::projected_line_side;
    use std::cmp::Ordering::{Greater, Less};

    let &[edge] = shared_e else { return false; };
    let (x, y) = a.ends[edge];
    if shared_v.len() != 2 || !shared_v.contains(&x) || !shared_v.contains(&y) {
        return false;
    }
    let point = |i: usize| b.vertices[i].position;
    if !left.e.union(&right.e).all(|&i| {
        let (u, v) = a.ends[i];
        let e = &b.edges[i];
        matches!(e.curve, Curve3D::Line { start, end }
            if start == point(u) && end == point(v) && e.domain.min == 0. && e.domain.max == 1.)
    }) {
        return false;
    }
    for (i, j) in [(0, 1), (1, 2), (2, 0)] {
        let project = |p: Vec3| {
            let c = [p.x, p.y, p.z];
            [c[i], c[j]]
        };
        let (u, v) = (project(point(x)), project(point(y)));
        let side = |patch: &Patch, order| {
            let mut vertices = patch.v.iter().copied().filter(|&k| k != x && k != y).peekable();
            vertices.peek().is_some() && vertices.all(|k| {
                projected_line_side(u, v, project(point(k)), t).ok() == Some(order)
            })
        };
        if (side(left, Less) && side(right, Greater)) || (side(left, Greater) && side(right, Less)) {
            return true;
        }
    }
    false
}

fn pair_separated(b: &BrepBodyV2, a: &Links, left: &Patch, right: &Patch, t: f64) -> Check<()> {
    // Full linear master/trim identity makes the extrema actual station
    // values, not uncertain metric approximations. A strictly ordered pair
    // of endpoint bounds separates the entire finite regions even inside
    // the fit tolerance (a thin wall behind a blind pocket, for example).
    if left.exact_cardinal && right.exact_cardinal
        && (left.hi.x < right.lo.x || right.hi.x < left.lo.x
            || left.hi.y < right.lo.y || right.hi.y < left.lo.y
            || left.hi.z < right.lo.z || right.hi.z < left.lo.z)
    {
        return Ok(());
    }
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
        // Same-chart partitions may meet along a chain of edges (a bent
        // divider, or a divider through a window). Each shared edge already
        // has opposite twin traversal. Equal face sense therefore puts the
        // material on opposite sides. Certify all other segments are outside
        // and cross no boundary, allowing only their common endpoint.
        if left.frame == right.frame && left.sense == right.sense {
            // Non-adjacent cells of a partition may touch at one vertex only.
            let outside = |p: &Patch, q: &Patch| {
                p.e.difference(&q.e).all(|&edge| {
                    let (i, j) = a.ends[edge];
                    if loc(q, (pt(i) + pt(j)) * 0.5, t) != Loc::Outside {
                        return false;
                    }
                    q.e.iter().all(|&other| {
                        let (k, l) = a.ends[other];
                        let uv = |i| uv_on(p.frame, pt(i));
                        for (common, end) in [(i,j),(j,i)] {
                            if common == k || common == l {
                                let u = pt(end) - pt(common);
                                let v = pt(if common == k { l } else { k }) - pt(common);
                                return u.dot(v) <= 0. || u.cross(v).length() > t * u.length().max(v.length());
                            }
                        }
                        apart(uv(i), uv(j), uv(k), uv(l), t)
                    })
                })
            };
            if outside(left,right) && outside(right,left) {
                return Ok(());
            }
        }
        // Matching charts have a common UV metric, including inclined faces.
        // A hole and its fill must share the entire topological ring. A deeper
        // island must be strictly inside and separated from every hole segment.
        if left.frame == right.frame {
            for (host, fill) in [(left, right), (right, left)] {
                let outer = &fill.rings[0];
                for (i, hole) in host.rings.iter().enumerate().skip(1) {
                    let same_ring = host.ring_edges[i] == fill.ring_edges[0]
                        && hole.len() == outer.len()
                        && hole.iter().all(|p| outer.contains(p));
                    let nested = inside(outer[0], hole)
                        && segments(outer).all(|(u, v)| {
                            segments(hole).all(|(a, b)| apart(u, v, a, b, 2. * t))
                        });
                    if same_ring || nested {
                        return Ok(());
                    }
                }
            }
        }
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
        return if separated_at_owned_edge(b, a, left, right, &shared_v, &shared_e, t) {
            Ok(())
        } else {
            Err(intersect())
        };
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
pub(super) fn planar_shell(b: &BrepBodyV2, a: &Links, s: usize, t: f64) -> Check<()> {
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

