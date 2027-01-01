//! General pure-Rust exact planar B-Rep Boolean fallback for closed solids
//! with planar faces and linear edges. Handles arbitrary rigid placements
//! (floating-point mouse-drawn boxes, rotated solids), coplanar faces
//! (`z = 0`, shared height, shared walls), and non-convex solids (chained
//! Booleans, L-shapes, punched openings) when the strict cardinal fast lanes
//! refuse. Every emitted body passes `validate::validate`.
use super::super::*;
use super::ops::{identity, BooleanOpV2, BooleanResultV2};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::f64::consts::PI;
use tomo_geom::{Plane, Vec3};

type R<T> = Result<T, BrepV2Error>;

const EPS_PLANE: f64 = 1e-7;
const EPS_SNAP: f64 = 1e-6;
const EPS_AREA: f64 = 1e-10;
const EPS_VOL: f64 = 1e-9;
const MAX_SPLIT_POLYS: usize = 8192;
const UNIT: ParameterRange = ParameterRange { min: 0., max: 1. };

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PointClass {
    Inside,
    On,
    Outside,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PolyClass {
    Inside,
    Outside,
    CoplanarSame,
    CoplanarOpposite,
}

#[derive(Clone, Copy)]
struct SplitTolerance {
    plane: f64,
    snap: f64,
    support: f64,
    contact: bool,
}

impl SplitTolerance {
    fn coplanar(self, polygon: &ConvexPoly, origin: Vec3, normal: Vec3) -> bool {
        // A shallow angled face may share the first vertex—or a whole
        // hinge edge—without sharing the support. Its projected edge walls
        // then differ from its true trimming planes.
        polygon.normal.dot(normal).abs() > 1. - 1e-7
            && polygon
                .verts
                .iter()
                .all(|p| (*p - origin).dot(normal).abs() <= self.support)
    }
}

#[derive(Clone, Debug)]
struct ConvexPoly {
    verts: Vec<Vec3>,
    normal: Vec3,
}

#[derive(Clone, Debug)]
struct Tri {
    a: Vec3,
    b: Vec3,
    c: Vec3,
    n: Vec3,
}

#[derive(Clone, Copy, Debug)]
struct Aabb {
    min: Vec3,
    max: Vec3,
}

impl Aabb {
    fn from_points(pts: &[Vec3]) -> Self {
        let mut min = Vec3::new(f64::INFINITY, f64::INFINITY, f64::INFINITY);
        let mut max = Vec3::new(f64::NEG_INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
        for p in pts {
            min.x = min.x.min(p.x);
            min.y = min.y.min(p.y);
            min.z = min.z.min(p.z);
            max.x = max.x.max(p.x);
            max.y = max.y.max(p.y);
            max.z = max.z.max(p.z);
        }
        Self { min, max }
    }

    fn overlaps(self, other: Self, eps: f64) -> bool {
        self.min.x <= other.max.x + eps
            && self.max.x >= other.min.x - eps
            && self.min.y <= other.max.y + eps
            && self.max.y >= other.min.y - eps
            && self.min.z <= other.max.z + eps
            && self.max.z >= other.min.z - eps
    }

    fn strictly_overlaps(self, other: Self, eps: f64) -> bool {
        self.min.x < other.max.x - eps
            && self.max.x > other.min.x + eps
            && self.min.y < other.max.y - eps
            && self.max.y > other.min.y + eps
            && self.min.z < other.max.z - eps
            && self.max.z > other.min.z + eps
    }
}

fn poly_area_and_normal(pts: &[Vec3]) -> (f64, Vec3) {
    if pts.len() < 3 {
        return (0., Vec3::new(0., 0., 1.));
    }
    let o = pts[0];
    let mut sum = Vec3::new(0., 0., 0.);
    for i in 1..pts.len() - 1 {
        sum = sum + (pts[i] - o).cross(pts[i + 1] - o);
    }
    let twice = sum.length();
    if !twice.is_finite() || twice <= 0. {
        return (0., Vec3::new(0., 0., 1.));
    }
    (0.5 * twice, sum * (1. / twice))
}

fn poly_centroid(pts: &[Vec3]) -> Vec3 {
    let mut sum = Vec3::new(0., 0., 0.);
    for p in pts {
        sum = sum + *p;
    }
    sum * (1. / pts.len() as f64)
}

fn ortho_basis(normal: Vec3) -> (Vec3, Vec3) {
    let seed = if normal.z.abs() < 0.9 {
        Vec3::new(0., 0., 1.)
    } else {
        Vec3::new(1., 0., 0.)
    };
    let u = seed.cross(normal).normalize();
    let v = normal.cross(u).normalize();
    (u, v)
}

fn signed_area_2d(pts: &[[f64; 2]]) -> f64 {
    let n = pts.len();
    if n < 3 {
        return 0.;
    }
    let mut s = 0.;
    for i in 0..n {
        let a = pts[i];
        let b = pts[(i + 1) % n];
        s += a[0] * b[1] - b[0] * a[1];
    }
    0.5 * s
}

fn cross_2d(o: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
    (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0])
}

fn point_in_tri_2d(p: [f64; 2], a: [f64; 2], b: [f64; 2], c: [f64; 2], eps: f64) -> bool {
    let c1 = cross_2d(a, b, p);
    let c2 = cross_2d(b, c, p);
    let c3 = cross_2d(c, a, p);
    (c1 >= -eps && c2 >= -eps && c3 >= -eps) || (c1 <= eps && c2 <= eps && c3 <= eps)
}

fn point_in_poly_2d(p: [f64; 2], ring: &[[f64; 2]]) -> bool {
    let mut inside = false;
    let n = ring.len();
    let mut j = n - 1;
    for i in 0..n {
        let a = ring[i];
        let b = ring[j];
        if (a[1] > p[1]) != (b[1] > p[1]) {
            let x_int = a[0] + (p[1] - a[1]) * (b[0] - a[0]) / (b[1] - a[1]);
            if p[0] < x_int {
                inside = !inside;
            }
        }
        j = i;
    }
    inside
}

fn point_in_convex_3d(p: Vec3, poly: &ConvexPoly, eps: f64) -> bool {
    let n = poly.normal;
    if (p - poly.verts[0]).dot(n).abs() > eps {
        return false;
    }
    let m = poly.verts.len();
    for i in 0..m {
        let a = poly.verts[i];
        let b = poly.verts[(i + 1) % m];
        let e = b - a;
        let len = e.length();
        if len <= 1e-12 {
            continue;
        }
        let inward = n.cross(e) * (1. / len);
        if (p - a).dot(inward) < -eps {
            return false;
        }
    }
    true
}

fn is_convex_2d(ring: &[[f64; 2]]) -> bool {
    let n = ring.len();
    if n < 3 {
        return false;
    }
    for i in 0..n {
        let c = cross_2d(ring[i], ring[(i + 1) % n], ring[(i + 2) % n]);
        if c < -1e-9 {
            return false;
        }
    }
    true
}

fn ear_clip_2d(ring: &[[f64; 2]]) -> Option<Vec<[usize; 3]>> {
    let n = ring.len();
    if n < 3 {
        return None;
    }
    let mut idx: Vec<usize> = (0..n).collect();
    if signed_area_2d(ring) < 0. {
        idx.reverse();
    }
    let mut tris = Vec::with_capacity(n - 2);
    let mut guard = n * n + 8;
    while idx.len() > 3 && guard > 0 {
        guard -= 1;
        let m = idx.len();
        let mut clipped = false;
        for i in 0..m {
            let prev = idx[(i + m - 1) % m];
            let curr = idx[i];
            let next = idx[(i + 1) % m];
            let area2 = cross_2d(ring[prev], ring[curr], ring[next]);
            if area2 <= 1e-12 {
                continue;
            }
            let mut has_inside = false;
            for &k in &idx {
                if k == prev || k == curr || k == next {
                    continue;
                }
                if point_in_tri_2d(ring[k], ring[prev], ring[curr], ring[next], 1e-12) {
                    has_inside = true;
                    break;
                }
            }
            if !has_inside {
                tris.push([prev, curr, next]);
                idx.remove(i);
                clipped = true;
                break;
            }
        }
        if !clipped {
            // Fallback for nearly collinear vertices: clip the widest remaining positive ear.
            let mut best = None;
            let mut best_area = -1.;
            for i in 0..m {
                let prev = idx[(i + m - 1) % m];
                let curr = idx[i];
                let next = idx[(i + 1) % m];
                let area2 = cross_2d(ring[prev], ring[curr], ring[next]);
                if area2 > best_area {
                    best_area = area2;
                    best = Some((i, prev, curr, next));
                }
            }
            let (i, prev, curr, next) = best?;
            if best_area < -1e-9 {
                return None;
            }
            tris.push([prev, curr, next]);
            idx.remove(i);
        }
    }
    if idx.len() == 3 {
        tris.push([idx[0], idx[1], idx[2]]);
    }
    Some(tris)
}

fn ear_clip_perforated(ring: &[[f64; 2]]) -> Option<Vec<[usize; 3]>> {
    // Only the predicates are normalized; triangle indices retain the exact
    // authored boundary vertices. No display mesh is read or produced here.
    let origin = ring[0];
    let size = ring.iter().map(|p| (p[0] - origin[0]).abs().max((p[1] - origin[1]).abs()))
        .fold(0.0_f64, f64::max);
    if !size.is_finite() || size <= 0. { return None; }
    let unit: Vec<_> = ring.iter().map(|p| [(p[0] - origin[0]) / size, (p[1] - origin[1]) / size]).collect();
    // Strict ear clipping knows the duplicate visits to the bridge endpoints
    // are the same vertex and does not force a cut across any concavity.
    let tris = crate::planar_display_trim::ear_clip_impl(&unit, true);
    if tris.len() + 2 != ring.len() { return None; }

    let visits = ring.iter().map(|p| ring.iter().position(|q| q == p)).collect::<Option<Vec<_>>>()?;
    let rim: BTreeSet<_> = (0..visits.len()).map(|i| (visits[i], visits[(i + 1) % visits.len()])).collect();
    let mut edges = BTreeSet::new();
    let mut area = 0.;
    for &[a, b, c] in &tris {
        let cross = cross_2d(unit[a], unit[b], unit[c]);
        if cross <= 0. { return None; }
        area += 0.5 * cross;
        let (a, b, c) = (visits[a], visits[b], visits[c]);
        if ![(a,b),(b,c),(c,a)].into_iter().all(|e| edges.insert(e)) { return None; }
    }
    // Internal diagonals and the two bridge visits cancel in opposite pairs.
    // The noncancelled edges must reproduce every oriented trim boundary.
    let boundary = |s: &BTreeSet<(usize, usize)>| s.iter().filter(|&&(a, b)| !s.contains(&(b, a)))
        .copied().collect::<BTreeSet<_>>();
    let rounding = 64. * f64::EPSILON * ring.len() as f64;
    if boundary(&edges) != boundary(&rim) || (area - signed_area_2d(&unit)).abs() > rounding {
        return None;
    }
    Some(tris)
}

fn triangulate_with_holes_3d(
    outer: &[Vec3],
    holes: &[Vec<Vec3>],
    normal: Vec3,
) -> Option<Vec<ConvexPoly>> {
    let origin = outer[0];
    let (u_ax, v_ax) = ortho_basis(normal);
    let proj = |p: Vec3| -> [f64; 2] {
        let d = p - origin;
        [d.dot(u_ax), d.dot(v_ax)]
    };

    let mut all_3d: Vec<Vec3> = outer.to_vec();
    let mut outer_2d: Vec<[f64; 2]> = outer.iter().copied().map(proj).collect();
    if signed_area_2d(&outer_2d) < 0. {
        all_3d.reverse();
        outer_2d.reverse();
    }

    if holes.is_empty() && is_convex_2d(&outer_2d) {
        let (area, _) = poly_area_and_normal(&all_3d);
        return if area > EPS_AREA {
            Some(vec![ConvexPoly {
                verts: all_3d,
                normal,
            }])
        } else {
            Some(vec![])
        };
    }

    let mut merged_3d = all_3d;
    let mut merged_2d = outer_2d;

    // Sort holes by rightmost X descending for reliable bridge visibility.
    let mut hole_list: Vec<(f64, Vec<Vec3>, Vec<[f64; 2]>)> = holes
        .iter()
        .map(|h| {
            let mut h3 = h.clone();
            let mut h2: Vec<[f64; 2]> = h3.iter().copied().map(proj).collect();
            if signed_area_2d(&h2) > 0. {
                h3.reverse();
                h2.reverse();
            }
            let max_x = h2.iter().map(|p| p[0]).fold(f64::NEG_INFINITY, f64::max);
            (max_x, h3, h2)
        })
        .collect();
    hole_list.sort_by(|a, b| b.0.total_cmp(&a.0));

    for (_, h3, h2) in hole_list {
        // The UV bridge utility connects original vertices, rather than
        // inventing an approximate trim along the infinite face plane.
        let (mi, h_idx) = crate::planar_display_trim::bridge_hole(&merged_2d, &h2)?;
        let mut next_3d = Vec::with_capacity(merged_3d.len() + h3.len() + 2);
        next_3d.extend_from_slice(&merged_3d[..=mi]);
        next_3d.extend((0..=h3.len()).map(|k| h3[(h_idx + k) % h3.len()]));
        next_3d.extend_from_slice(&merged_3d[mi..]);
        merged_3d = next_3d;
        crate::planar_display_trim::merge_hole(&mut merged_2d, &h2, mi, h_idx);
    }

    let tris = if holes.is_empty() { ear_clip_2d(&merged_2d)? } else { ear_clip_perforated(&merged_2d)? };
    let mut out = Vec::with_capacity(tris.len());
    for [i, j, k] in tris {
        let verts = vec![merged_3d[i], merged_3d[j], merged_3d[k]];
        let (area, _) = poly_area_and_normal(&verts);
        if area > EPS_AREA || (!holes.is_empty() && area > 0.) {
            out.push(ConvexPoly { verts, normal });
        }
    }
    Some(out)
}

fn world_point(frame: Plane, p: Vec3) -> Vec3 {
    frame.origin + frame.x_axis * p.x + frame.y_axis * p.y + frame.normal * p.z
}

fn extract_loop_world(
    loop_id: &LoopId,
    loops: &BTreeMap<&LoopId, &Loop>,
    coedges: &BTreeMap<&CoedgeId, &Coedge>,
    edges: &BTreeMap<&EdgeId, &Edge>,
    verts: &BTreeMap<&VertexId, Vec3>,
    frame: Plane,
) -> Option<Vec<Vec3>> {
    let l = loops.get(loop_id)?;
    let mut pts = Vec::with_capacity(l.coedges.len());
    for cid in &l.coedges {
        let c = coedges.get(cid)?;
        let e = edges.get(&c.edge)?;
        let vid = if c.orientation == Orientation::Forward {
            &e.start
        } else {
            &e.end
        };
        let p = *verts.get(vid)?;
        pts.push(world_point(frame, p));
    }
    (pts.len() >= 3).then_some(pts)
}

fn extract_solid(body: &BrepBodyV2, origin_shift: Vec3) -> Option<(Vec<ConvexPoly>, Vec<Tri>, Aabb)> {
    let loops: BTreeMap<_, _> = body.loops.iter().map(|l| (&l.id, l)).collect();
    let coedges: BTreeMap<_, _> = body.coedges.iter().map(|c| (&c.id, c)).collect();
    let edges: BTreeMap<_, _> = body.edges.iter().map(|e| (&e.id, e)).collect();
    let verts: BTreeMap<_, _> = body.vertices.iter().map(|v| (&v.id, v.position)).collect();
    let mut frame = body.placement.frame();
    // Rebase the placement before projecting vertices, rather than rounding
    // every local corner at the survey origin and subtracting it afterwards.
    frame.origin = frame.origin - origin_shift;
    let mut polys = Vec::new();
    let mut tris = Vec::new();
    let mut all_pts = Vec::new();

    for f in &body.faces {
        let Surface3D::Plane { frame: sf } = f.surface else {
            return None;
        };
        let local_n = if f.orientation == Orientation::Forward {
            sf.normal
        } else {
            -sf.normal
        };
        let world_n =
            (frame.x_axis * local_n.x + frame.y_axis * local_n.y + frame.normal * local_n.z)
                .normalize();
        if !world_n.x.is_finite() || !world_n.y.is_finite() || !world_n.z.is_finite() {
            return None;
        }
        let outer_id = f.outer_loop.as_ref()?;
        let outer = extract_loop_world(outer_id, &loops, &coedges, &edges, &verts, frame)?;
        all_pts.extend_from_slice(&outer);
        let mut holes = Vec::with_capacity(f.inner_loops.len());
        for hid in &f.inner_loops {
            holes.push(extract_loop_world(hid, &loops, &coedges, &edges, &verts, frame)?);
        }
        let mut face_polys = triangulate_with_holes_3d(&outer, &holes, world_n)?;
        for poly in &face_polys {
            let a = poly.verts[0];
            for i in 1..poly.verts.len() - 1 {
                tris.push(Tri {
                    a,
                    b: poly.verts[i],
                    c: poly.verts[i + 1],
                    n: poly.normal,
                });
            }
        }
        polys.append(&mut face_polys);
    }
    if polys.is_empty() || tris.is_empty() {
        return None;
    }
    let aabb = Aabb::from_points(&all_pts);
    Some((polys, tris, aabb))
}

fn classify_point(tris: &[Tri], p: Vec3, eps: f64) -> PointClass {
    let mut solid_angle = 0.;
    for t in tris {
        let a = t.a - p;
        let b = t.b - p;
        let c = t.c - p;
        if a.dot(t.n).abs() <= eps {
            let (u, v) = ortho_basis(t.n);
            let proj = |q: Vec3| -> [f64; 2] {
                let d = q - t.a;
                [d.dot(u), d.dot(v)]
            };
            if point_in_tri_2d(proj(p), [0., 0.], proj(t.b), proj(t.c), eps) {
                return PointClass::On;
            }
        }
        let la = a.length();
        let lb = b.length();
        let lc = c.length();
        if la <= eps || lb <= eps || lc <= eps {
            return PointClass::On;
        }
        let num = a.dot(b.cross(c));
        let den = la * lb * lc + a.dot(b) * lc + b.dot(c) * la + c.dot(a) * lb;
        solid_angle += 2. * num.atan2(den);
    }
    if solid_angle.abs() / (4. * PI) > 0.5 {
        PointClass::Inside
    } else {
        PointClass::Outside
    }
}

/// Splits a convex polygon by plane (origin, normal) into (front_or_none, back_or_none).
/// Returns None if the polygon lies wholly coplanar with the plane.
fn split_poly_by_plane(
    poly: &ConvexPoly,
    origin: Vec3,
    normal: Vec3,
    eps: f64,
) -> (Option<ConvexPoly>, Option<ConvexPoly>) {
    let n = poly.verts.len();
    let dists: Vec<f64> = poly.verts.iter().map(|v| (*v - origin).dot(normal)).collect();
    let mut pos = false;
    let mut neg = false;
    for &d in &dists {
        if d > eps {
            pos = true;
        } else if d < -eps {
            neg = true;
        }
    }
    if pos && !neg {
        return (Some(poly.clone()), None);
    }
    if neg && !pos {
        return (None, Some(poly.clone()));
    }
    if !pos && !neg {
        return (Some(poly.clone()), None);
    }
    let mut front = Vec::new();
    let mut back = Vec::new();
    for i in 0..n {
        let j = (i + 1) % n;
        let vi = poly.verts[i];
        let vj = poly.verts[j];
        let di = dists[i];
        let dj = dists[j];
        if di >= -eps {
            front.push(vi);
        }
        if di <= eps {
            back.push(vi);
        }
        if (di > eps && dj < -eps) || (di < -eps && dj > eps) {
            let t = di / (di - dj);
            let inter = vi + (vj - vi) * t;
            front.push(inter);
            back.push(inter);
        }
    }
    let clean = |mut vs: Vec<Vec3>| -> Option<ConvexPoly> {
        vs.dedup_by(|a, b| (*a - *b).length() <= 1e-10);
        if vs.len() >= 2 && (vs[0] - *vs.last().unwrap()).length() <= 1e-10 {
            vs.pop();
        }
        if vs.len() < 3 {
            return None;
        }
        let (area, _) = poly_area_and_normal(&vs);
        (area > EPS_AREA).then_some(ConvexPoly {
            verts: vs,
            normal: poly.normal,
        })
    };
    (clean(front), clean(back))
}

fn split_and_classify(
    source_polys: &[ConvexPoly],
    peer_polys: &[ConvexPoly],
    peer_tris: &[Tri],
    eps: SplitTolerance,
) -> Option<Vec<(ConvexPoly, PolyClass)>> {
    // Collect unique non-degenerate planes of peer.
    let mut peer_planes: Vec<(Vec3, Vec3)> = Vec::new();
    for p in peer_polys {
        let o = p.verts[0];
        let n = p.normal;
        let dup = peer_planes.iter().any(|(po, pn)| {
            n.dot(*pn).abs() > 1. - 1e-9 && eps.coplanar(p, *po, *pn)
        });
        if !dup {
            peer_planes.push((o, n));
        }
    }

    let mut out = Vec::new();
    for sp in source_polys {
        let mut pieces = vec![sp.clone()];
        for &(po, pn) in &peer_planes {
            if eps.coplanar(sp, po, pn) {
                continue;
            }
            let mut next = Vec::with_capacity(pieces.len());
            for piece in pieces {
                let (f, b) = split_poly_by_plane(&piece, po, pn, eps.plane);
                if let Some(fp) = f {
                    next.push(fp);
                }
                if let Some(bp) = b {
                    next.push(bp);
                }
            }
            pieces = next;
            if pieces.len() > MAX_SPLIT_POLYS {
                return None;
            }
        }

        // Also split against 2D edge wall planes of any coplanar peer polygon.
        let coplanar_peer: Vec<&ConvexPoly> = peer_polys
            .iter()
            .filter(|pp| {
                eps.coplanar(pp, sp.verts[0], sp.normal)
                    && eps.coplanar(sp, pp.verts[0], pp.normal)
            })
            .collect();
        for pp in &coplanar_peer {
            let m = pp.verts.len();
            for i in 0..m {
                let e0 = pp.verts[i];
                let e1 = pp.verts[(i + 1) % m];
                let edge = e1 - e0;
                let len = edge.length();
                if len <= 1e-10 {
                    continue;
                }
                let wall_n = sp.normal.cross(edge) * (1. / len);
                let mut next = Vec::with_capacity(pieces.len());
                for piece in pieces {
                    let (f, b) = split_poly_by_plane(&piece, e0, wall_n, eps.plane);
                    if let Some(fp) = f {
                        next.push(fp);
                    }
                    if let Some(bp) = b {
                        next.push(bp);
                    }
                }
                pieces = next;
                if pieces.len() > MAX_SPLIT_POLYS {
                    return None;
                }
            }
        }

        for piece in pieces {
            let c = poly_centroid(&piece.verts);
            let mut coplanar_hit = None;
            for pp in &coplanar_peer {
                if point_in_convex_3d(c, pp, eps.snap) {
                    coplanar_hit = Some(if piece.normal.dot(pp.normal) > 0. {
                        PolyClass::CoplanarSame
                    } else {
                        PolyClass::CoplanarOpposite
                    });
                    break;
                }
            }
            let cls = if let Some(ch) = coplanar_hit {
                ch
            } else {
                match classify_point(peer_tris, c, eps.snap) {
                    PointClass::Inside => PolyClass::Inside,
                    PointClass::Outside => PolyClass::Outside,
                    PointClass::On => {
                        let (step, on) = if eps.contact {
                            (10. * eps.snap, eps.snap)
                        } else {
                            (1e-5, 1e-8)
                        };
                        let back = c - piece.normal * step;
                        match classify_point(peer_tris, back, on) {
                            PointClass::Inside => PolyClass::Inside,
                            _ => PolyClass::Outside,
                        }
                    }
                }
            };
            out.push((piece, cls));
        }
    }
    Some(out)
}

fn signed_volume(polys: &[ConvexPoly]) -> f64 {
    let mut sum = 0.;
    for p in polys {
        let a = p.verts[0];
        for i in 1..p.verts.len() - 1 {
            sum += a.dot(p.verts[i].cross(p.verts[i + 1]));
        }
    }
    sum / 6.
}

struct VertexPool {
    positions: Vec<Vec3>,
    snap: f64,
}

impl VertexPool {
    fn new(snap: f64) -> Self {
        Self {
            positions: Vec::new(),
            snap,
        }
    }
    fn intern(&mut self, p: Vec3) -> usize {
        for (i, q) in self.positions.iter().enumerate() {
            if (*q - p).length() <= self.snap {
                return i;
            }
        }
        let id = self.positions.len();
        self.positions.push(p);
        id
    }
}

fn split_tjunctions(indices: &[usize], positions: &[Vec3], eps: SplitTolerance) -> Vec<usize> {
    let mut out = Vec::with_capacity(indices.len());
    let n = indices.len();
    for i in 0..n {
        let u = indices[i];
        let v = indices[(i + 1) % n];
        out.push(u);
        if u == v {
            continue;
        }
        let a = positions[u];
        let b = positions[v];
        let ab = b - a;
        let len_sq = ab.dot(ab);
        if len_sq <= 1e-18 {
            continue;
        }
        let end = if eps.contact { eps.snap / len_sq.sqrt() } else { eps.snap };
        let mut mids: Vec<(f64, usize)> = Vec::new();
        for (w, &pw) in positions.iter().enumerate() {
            if w == u || w == v {
                continue;
            }
            let t = (pw - a).dot(ab) / len_sq;
            if t <= end || t >= 1. - end {
                continue;
            }
            let proj = a + ab * t;
            if (pw - proj).length() <= eps.snap {
                mids.push((t, w));
            }
        }
        mids.sort_by(|x, y| x.0.total_cmp(&y.0));
        for (_, w) in mids {
            if out.last().copied() != Some(w) {
                out.push(w);
            }
        }
    }
    out.dedup();
    if out.len() >= 2 && out.first() == out.last() {
        out.pop();
    }
    out
}

#[derive(Clone, Debug)]
struct MergedFace {
    normal: Vec3,
    outer: Vec<usize>,
    holes: Vec<Vec<usize>>,
}

fn collapse_redundant_collinear_vertices(faces: &mut [MergedFace], positions: &[Vec3]) {
    loop {
        let mut all_verts = BTreeSet::new();
        for f in faces.iter() {
            for ring in std::iter::once(&f.outer).chain(f.holes.iter()) {
                all_verts.extend(ring.iter().copied());
            }
        }
        let mut remove_set = BTreeSet::new();
        for &v in &all_verts {
            let mut eligible = true;
            for f in faces.iter() {
                for ring in std::iter::once(&f.outer).chain(f.holes.iter()) {
                    let count = ring.iter().filter(|&&x| x == v).count();
                    if count == 0 {
                        continue;
                    }
                    if count > 1 || ring.len() <= 3 {
                        eligible = false;
                        break;
                    }
                    let idx = ring.iter().position(|&x| x == v).unwrap();
                    let prev = ring[(idx + ring.len() - 1) % ring.len()];
                    let next = ring[(idx + 1) % ring.len()];
                    let d1 = positions[v] - positions[prev];
                    let d2 = positions[next] - positions[v];
                    let l1 = d1.length();
                    let l2 = d2.length();
                    if l1 <= 1e-12
                        || l2 <= 1e-12
                        || d1.dot(d2) <= 0.
                        || d1.cross(d2).length() > 1e-10 * l1 * l2
                    {
                        eligible = false;
                        break;
                    }
                }
                if !eligible {
                    break;
                }
            }
            if eligible {
                remove_set.insert(v);
            }
        }
        if remove_set.is_empty() {
            break;
        }
        for f in faces.iter_mut() {
            f.outer.retain(|x| !remove_set.contains(x));
            for h in &mut f.holes {
                h.retain(|x| !remove_set.contains(x));
            }
        }
    }
}

fn try_merge_coplanar_group(
    group: &[(&Vec<usize>, Vec3)],
    positions: &[Vec3],
    normal: Vec3,
) -> Option<Vec<MergedFace>> {
    // Directed edge cancellation across all polygons in the coplanar group.
    let mut dir_counts: BTreeMap<(usize, usize), i64> = BTreeMap::new();
    for (ring, _) in group {
        let m = ring.len();
        for i in 0..m {
            let u = ring[i];
            let v = ring[(i + 1) % m];
            if u == v {
                continue;
            }
            if let Some(c) = dir_counts.get_mut(&(v, u)) {
                *c -= 1;
                if *c == 0 {
                    dir_counts.remove(&(v, u));
                }
            } else {
                *dir_counts.entry((u, v)).or_insert(0) += 1;
            }
        }
    }
    if dir_counts.is_empty() {
        return Some(vec![]);
    }
    if dir_counts.values().any(|&c| c != 1) {
        return None;
    }
    // Check clean simple loops: every vertex has in_degree == 1 && out_degree == 1.
    let mut out_edge: BTreeMap<usize, usize> = BTreeMap::new();
    let mut in_deg: BTreeMap<usize, usize> = BTreeMap::new();
    for &(u, v) in dir_counts.keys() {
        if out_edge.insert(u, v).is_some() {
            return None;
        }
        *in_deg.entry(v).or_insert(0) += 1;
    }
    if out_edge.len() != in_deg.len() || in_deg.values().any(|&c| c != 1) {
        return None;
    }
    // Trace loops.
    let mut visited = BTreeSet::new();
    let mut loops = Vec::new();
    for &start in out_edge.keys() {
        if visited.contains(&start) {
            continue;
        }
        let mut ring = Vec::new();
        let mut cur = start;
        while visited.insert(cur) {
            ring.push(cur);
            cur = *out_edge.get(&cur)?;
        }
        if cur != start || ring.len() < 3 {
            return None;
        }
        loops.push(ring);
    }

    let origin = positions[loops[0][0]];
    let (u_ax, v_ax) = ortho_basis(normal);
    let proj = |vid: usize| -> [f64; 2] {
        let d = positions[vid] - origin;
        [d.dot(u_ax), d.dot(v_ax)]
    };

    let mut outers: Vec<(f64, Vec<usize>, Vec<[f64; 2]>)> = Vec::new();
    let mut holes: Vec<(Vec<usize>, Vec<[f64; 2]>)> = Vec::new();
    for ring in loops {
        let r2: Vec<[f64; 2]> = ring.iter().copied().map(proj).collect();
        let a = signed_area_2d(&r2);
        if a > EPS_AREA {
            outers.push((a, ring, r2));
        } else if a < -EPS_AREA {
            holes.push((ring, r2));
        } else {
            return None;
        }
    }
    if outers.is_empty() {
        return None;
    }
    // Assign each hole to its smallest enclosing outer loop.
    outers.sort_by(|x, y| x.0.total_cmp(&y.0));
    let mut faces: Vec<MergedFace> = outers
        .iter()
        .map(|(_, ring, _)| MergedFace {
            normal,
            outer: ring.clone(),
            holes: Vec::new(),
        })
        .collect();
    for (hring, hr2) in holes {
        let sample = hr2[0];
        let mut owner = None;
        for (i, (_, _, or2)) in outers.iter().enumerate() {
            if point_in_poly_2d(sample, or2) {
                owner = Some(i);
                break;
            }
        }
        faces[owner?].holes.push(hring);
    }
    Some(faces)
}

fn assemble_body(
    id: BodyId,
    placement: RigidPlacement,
    faces_in: &[MergedFace],
    positions: &[Vec3],
    tol: f64,
) -> Option<BrepBodyV2> {
    if faces_in.is_empty() {
        return None;
    }
    // Verify every directed edge has exactly one opposing twin.
    let mut directed_count: BTreeMap<(usize, usize), usize> = BTreeMap::new();
    for f in faces_in {
        for ring in std::iter::once(&f.outer).chain(f.holes.iter()) {
            let m = ring.len();
            for i in 0..m {
                let u = ring[i];
                let v = ring[(i + 1) % m];
                if u == v {
                    return None;
                }
                *directed_count.entry((u, v)).or_insert(0) += 1;
            }
        }
    }
    for (&(u, v), &cnt) in &directed_count {
        if cnt != 1 || directed_count.get(&(v, u)).copied() != Some(1) {
            return None;
        }
    }

    // Collect connected face components into closed outer shells.
    let mut edge_to_faces: BTreeMap<(usize, usize), Vec<usize>> = BTreeMap::new();
    for (fi, f) in faces_in.iter().enumerate() {
        for ring in std::iter::once(&f.outer).chain(f.holes.iter()) {
            let m = ring.len();
            for i in 0..m {
                let u = ring[i];
                let v = ring[(i + 1) % m];
                let key = if u < v { (u, v) } else { (v, u) };
                edge_to_faces.entry(key).or_default().push(fi);
            }
        }
    }
    let mut visited = vec![false; faces_in.len()];
    let mut shell_face_groups: Vec<Vec<usize>> = Vec::new();
    for start in 0..faces_in.len() {
        if visited[start] {
            continue;
        }
        let mut comp = Vec::new();
        let mut queue = VecDeque::new();
        visited[start] = true;
        queue.push_back(start);
        while let Some(fi) = queue.pop_front() {
            comp.push(fi);
            let f = &faces_in[fi];
            for ring in std::iter::once(&f.outer).chain(f.holes.iter()) {
                let m = ring.len();
                for i in 0..m {
                    let u = ring[i];
                    let v = ring[(i + 1) % m];
                    let key = if u < v { (u, v) } else { (v, u) };
                    if let Some(nbrs) = edge_to_faces.get(&key) {
                        for &nb in nbrs {
                            if !visited[nb] {
                                visited[nb] = true;
                                queue.push_back(nb);
                            }
                        }
                    }
                }
            }
        }
        shell_face_groups.push(comp);
    }

    // Intern only used vertices.
    let mut used_v_map: BTreeMap<usize, VertexId> = BTreeMap::new();
    let mut vertices = Vec::new();
    let mut get_vid = |vi: usize| -> VertexId {
        if let Some(id) = used_v_map.get(&vi) {
            return id.clone();
        }
        let vid = VertexId(format!("bool-v:{}", vertices.len()));
        vertices.push(Vertex {
            id: vid.clone(),
            position: positions[vi],
        });
        used_v_map.insert(vi, vid.clone());
        vid
    };

    let mut edge_map: BTreeMap<(usize, usize), EdgeId> = BTreeMap::new();
    let mut edges = Vec::new();
    let mut get_edge = |u: usize, v: usize| -> (EdgeId, Orientation) {
        let (a, b, orient) = if u < v {
            (u, v, Orientation::Forward)
        } else {
            (v, u, Orientation::Reversed)
        };
        if let Some(eid) = edge_map.get(&(a, b)) {
            return (eid.clone(), orient);
        }
        let eid = EdgeId(format!("bool-e:{}", edges.len()));
        let va = get_vid(a);
        let vb = get_vid(b);
        edges.push(Edge {
            id: eid.clone(),
            start: va,
            end: vb,
            curve: Curve3D::Line {
                start: positions[a],
                end: positions[b],
            },
            domain: UNIT,
        });
        edge_map.insert((a, b), eid.clone());
        (eid, orient)
    };

    let mut coedges: Vec<Coedge> = Vec::new();
    let mut loops: Vec<Loop> = Vec::new();
    let mut faces: Vec<Face> = Vec::new();
    let mut dir_to_coedge: BTreeMap<(usize, usize), usize> = BTreeMap::new();

    for f in faces_in {
        let origin = positions[f.outer[0]];
        let (u_ax, v_ax) = ortho_basis(f.normal);
        let frame = Plane {
            origin,
            x_axis: u_ax,
            y_axis: v_ax,
            normal: f.normal,
        };
        let to_uv = |vi: usize| -> [f64; 2] {
            let d = positions[vi] - origin;
            [d.dot(u_ax), d.dot(v_ax)]
        };
        let mut u_min = f64::INFINITY;
        let mut u_max = f64::NEG_INFINITY;
        let mut v_min = f64::INFINITY;
        let mut v_max = f64::NEG_INFINITY;

        let mut build_loop = |ring: &[usize]| -> LoopId {
            let mut cids = Vec::with_capacity(ring.len());
            let m = ring.len();
            for i in 0..m {
                let u = ring[i];
                let v = ring[(i + 1) % m];
                let uv0 = to_uv(u);
                let uv1 = to_uv(v);
                u_min = u_min.min(uv0[0]).min(uv1[0]);
                u_max = u_max.max(uv0[0]).max(uv1[0]);
                v_min = v_min.min(uv0[1]).min(uv1[1]);
                v_max = v_max.max(uv0[1]).max(uv1[1]);
                let (eid, orient) = get_edge(u, v);
                let c_idx = coedges.len();
                let cid = CoedgeId(format!("bool-c:{c_idx}"));
                dir_to_coedge.insert((u, v), c_idx);
                coedges.push(Coedge {
                    id: cid.clone(),
                    edge: eid,
                    twin: None,
                    orientation: orient,
                    pcurve: PCurve2D::Line {
                        start: uv0,
                        end: uv1,
                        domain: UNIT,
                    },
                });
                cids.push(cid);
            }
            let lid = LoopId(format!("bool-l:{}", loops.len()));
            loops.push(Loop {
                id: lid.clone(),
                coedges: cids,
            });
            lid
        };

        let outer_loop = build_loop(&f.outer);
        let inner_loops: Vec<LoopId> = f.holes.iter().map(|h| build_loop(h)).collect();
        let fid = FaceId(format!("bool-f:{}", faces.len()));
        faces.push(Face {
            id: fid,
            surface: Surface3D::Plane { frame },
            domain: SurfaceDomain {
                u: ParameterRange {
                    min: u_min,
                    max: u_max,
                },
                v: ParameterRange {
                    min: v_min,
                    max: v_max,
                },
            },
            orientation: Orientation::Forward,
            outer_loop: Some(outer_loop),
            inner_loops,
        });
    }

    // Wire coedge twins.
    for (&(u, v), &ci) in &dir_to_coedge {
        let ti = *dir_to_coedge.get(&(v, u))?;
        coedges[ci].twin = Some(coedges[ti].id.clone());
    }

    let shells: Vec<Shell> = shell_face_groups
        .into_iter()
        .enumerate()
        .map(|(si, group)| {
            let mut vol6 = 0.;
            for &fi in &group {
                let f = &faces_in[fi];
                for ring in std::iter::once(&f.outer).chain(f.holes.iter()) {
                    let a = positions[ring[0]];
                    for k in 1..ring.len() - 1 {
                        vol6 += a.dot(positions[ring[k]].cross(positions[ring[k + 1]]));
                    }
                }
            }
            Shell {
                id: ShellId(format!("bool-s:{si}")),
                kind: if vol6 < 0. {
                    ShellKind::Void
                } else {
                    ShellKind::Outer
                },
                faces: group.into_iter().map(|fi| faces[fi].id.clone()).collect(),
            }
        })
        .collect();

    let body = BrepBodyV2 {
        schema: BrepSchemaV2::V2,
        id,
        placement,
        shells,
        faces,
        loops,
        coedges,
        edges,
        vertices,
    };
    validate::validate(&body, tol).ok()?;
    Some(body)
}

fn body_refs(body: &BrepBodyV2) -> Vec<TopologyRef> {
    let mut out = Vec::new();
    let r = |e: TopologyId| TopologyRef {
        body: body.id.clone(),
        entity: e,
    };
    out.push(r(TopologyId::Body(body.id.clone())));
    for s in &body.shells {
        out.push(r(TopologyId::Shell(s.id.clone())));
    }
    for f in &body.faces {
        out.push(r(TopologyId::Face(f.id.clone())));
    }
    for l in &body.loops {
        out.push(r(TopologyId::Loop(l.id.clone())));
    }
    for c in &body.coedges {
        out.push(r(TopologyId::Coedge(c.id.clone())));
    }
    for e in &body.edges {
        out.push(r(TopologyId::Edge(e.id.clone())));
    }
    for v in &body.vertices {
        out.push(r(TopologyId::Vertex(v.id.clone())));
    }
    out
}

fn build_evolution(
    left: &BrepBodyV2,
    right: &BrepBodyV2,
    op: BooleanOpV2,
    outputs: &[BrepBodyV2],
) -> TopologyEvolution {
    let mut evo = TopologyEvolution::default();
    let body_ref = |b: &BrepBodyV2| TopologyRef {
        body: b.id.clone(),
        entity: TopologyId::Body(b.id.clone()),
    };
    for b in [left, right] {
        for r in body_refs(b) {
            if !matches!(r.entity, TopologyId::Body(_)) {
                evo.deleted.push(r);
            }
        }
    }
    if let Some(out) = outputs.first() {
        for r in body_refs(out) {
            if !matches!(r.entity, TopologyId::Body(_)) {
                evo.created.push(r);
            }
        }
        match op {
            BooleanOpV2::Difference => {
                evo.preserved.push(PreservedTopology {
                    from: body_ref(left),
                    to: body_ref(out),
                });
                evo.deleted.push(body_ref(right));
            }
            BooleanOpV2::Union | BooleanOpV2::Intersection => {
                evo.merged.push(MergedTopology {
                    from: vec![body_ref(left), body_ref(right)],
                    into: body_ref(out),
                });
            }
        }
    } else {
        evo.deleted.push(body_ref(left));
        evo.deleted.push(body_ref(right));
    }
    evo
}

fn is_closed_planar_linear(body: &BrepBodyV2, tol: f64) -> bool {
    if body.shells.is_empty()
        || !body.shells.iter().any(|s| s.kind == ShellKind::Outer)
        || body.shells.iter().any(|s| s.kind == ShellKind::Open)
    {
        return false;
    }
    if body
        .faces
        .iter()
        .any(|f| !matches!(f.surface, Surface3D::Plane { .. }))
    {
        return false;
    }
    if body
        .edges
        .iter()
        .any(|e| !matches!(e.curve, Curve3D::Line { .. }))
    {
        return false;
    }
    validate::validate(body, tol).is_ok()
}

// A face only separates the interiors if its complete solid lies behind it
// and the complete peer lies in front. This also proves contact for rotated
// bodies whose world-axis bounding boxes overlap.
fn separating_gap(source: &[ConvexPoly], peer: &[ConvexPoly], tol: f64) -> Option<f64> {
    source.iter().filter_map(|p| {
        let dist = |q: &Vec3| (*q - p.verts[0]).dot(p.normal);
        let mut gap = f64::INFINITY;
        for q in peer.iter().flat_map(|face| &face.verts) {
            gap = gap.min(dist(q));
            if gap < -tol { return None; }
        }
        source.iter().flat_map(|face| &face.verts).all(|q| dist(q) <= tol).then_some(gap)
    }).max_by(f64::total_cmp)
}

/// Prove that near-parallel supports belong to physically separated finite
/// patches. A gap in any unit tangent direction also exceeds the spatial
/// snap radius, so neither entire infinite plane should veto this edit.
fn separated_footprints(a: &ConvexPoly, b: &ConvexPoly, snap: f64) -> bool {
    [a, b].into_iter().any(|p| {
        (0..p.verts.len()).any(|i| {
            let tangent = a.normal.cross(p.verts[(i + 1) % p.verts.len()] - p.verts[i]);
            let length = tangent.length();
            if length <= snap { return false; }
            let axis = tangent * length.recip();
            let range = |poly: &ConvexPoly| {
                poly.verts.iter().map(|v| (*v - a.verts[0]).dot(axis))
                    .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), x| (lo.min(x), hi.max(x)))
            };
            let (al, ah) = range(a);
            let (bl, bh) = range(b);
            bl - ah > snap || al - bh > snap
        })
    })
}

fn separated_result(left: &BrepBodyV2, right: &BrepBodyV2, op: BooleanOpV2, tol: f64) -> R<BooleanResultV2> {
    match op {
        BooleanOpV2::Union => identity(left, right, &[left, right], tol),
        BooleanOpV2::Difference => identity(left, right, &[left], tol),
        BooleanOpV2::Intersection => identity(left, right, &[], tol),
    }
}

fn areas(polys: impl Iterator<Item = impl AsRef<[Vec3]>>) -> f64 {
    polys.map(|p| poly_area_and_normal(p.as_ref()).0).sum()
}

pub(in crate::brep::v2) fn try_boolean(
    left: &BrepBodyV2,
    right: &BrepBodyV2,
    op: BooleanOpV2,
    tol: f64,
) -> Option<R<BooleanResultV2>> {
    if left.id == right.id || !tol.is_finite() || tol <= 0. {
        return None;
    }
    // When the complete box supports can be ordered in their authored
    // common chart, keep the positive clearance. The generic snap lane
    // cannot distinguish a blind pocket from a through opening here.
    if let Some(result) = super::aligned_opening::try_boolean(left, right, op, tol) {
        return Some(result);
    }
    if !is_closed_planar_linear(left, tol) || !is_closed_planar_linear(right, tol) {
        return None;
    }

    // A world-space f64 must still resolve the requested geometric length.
    // This is independent of the much finer local working-frame arithmetic.
    // Keep rejecting unresolved coordinates such as a four-metre box at 2^58.
    for body in [left, right] {
        let frame = body.placement.frame();
        for v in &body.vertices {
            let wp = world_point(frame, v.position);
            if [wp.x, wp.y, wp.z].into_iter().any(|coord| {
                let magnitude = coord.abs();
                !magnitude.is_finite() || magnitude.next_up() - magnitude > tol
            }) {
                return None;
            }
        }
    }

    // Compare support and AABB coordinates in a common nearby frame as well
    // as running the final split there; neither may depend on survey offset.
    let reference = left.placement.frame().origin;
    let (a_ref_polys, _, a_raw_aabb) = extract_solid(left, reference)?;
    let (b_ref_polys, _, b_raw_aabb) = extract_solid(right, reference)?;
    if !a_raw_aabb.overlaps(b_raw_aabb, tol) {
        return Some(separated_result(left, right, op, tol));
    }
    let separation = separating_gap(&a_ref_polys, &b_ref_polys, tol)
        .into_iter().chain(separating_gap(&b_ref_polys, &a_ref_polys, tol))
        .max_by(f64::total_cmp);
    if let Some(gap) = separation {
        if gap > tol || op != BooleanOpV2::Union {
            return Some(separated_result(left, right, op, tol));
        }
    } else {
        if !a_raw_aabb.strictly_overlaps(b_raw_aabb, tol) { return None; }
        // Preserve the strict snap guard for interacting near supports. A
        // pair of distant finite patches at nominally the same height (for
        // example the sills of two windows) cannot weld to each other.
        for pa in &a_ref_polys {
            for pb in &b_ref_polys {
                if pa.normal == pb.normal || pa.normal == -pb.normal {
                    let gap = (pb.verts[0] - pa.verts[0]).dot(pa.normal).abs();
                    if gap > 0. && gap <= EPS_SNAP && !separated_footprints(pa, pb, EPS_SNAP) {
                        return None;
                    }
                }
            }
        }
    }
    let contact = separation.is_some();
    let eps = if contact {
        SplitTolerance { plane: tol, snap: tol, support: tol, contact: true }
    } else {
        SplitTolerance { plane: EPS_PLANE, snap: EPS_SNAP, support: tol, contact: false }
    };
    let min = Vec3::new(
        a_raw_aabb.min.x.min(b_raw_aabb.min.x),
        a_raw_aabb.min.y.min(b_raw_aabb.min.y),
        a_raw_aabb.min.z.min(b_raw_aabb.min.z),
    );
    let max = Vec3::new(
        a_raw_aabb.max.x.max(b_raw_aabb.max.x),
        a_raw_aabb.max.y.max(b_raw_aabb.max.y),
        a_raw_aabb.max.z.max(b_raw_aabb.max.z),
    );
    let shift = reference + (min + max) * 0.5;
    let common_placement = RigidPlacement::try_from(Plane {
        origin: shift,
        ..Plane::xy()
    })
    .ok()?;

    let (a_polys, a_tris, a_aabb) = extract_solid(left, shift)?;
    let (b_polys, b_tris, b_aabb) = extract_solid(right, shift)?;
    if !a_aabb.overlaps(b_aabb, eps.snap) {
        return None;
    }

    let a_cls = split_and_classify(&a_polys, &b_polys, &b_tris, eps)?;
    let b_cls = split_and_classify(&b_polys, &a_polys, &a_tris, eps)?;

    let mut inter_polys = Vec::new();
    for (p, c) in &a_cls {
        if *c == PolyClass::Inside || *c == PolyClass::CoplanarSame {
            inter_polys.push(p.clone());
        }
    }
    for (p, c) in &b_cls {
        if *c == PolyClass::Inside {
            inter_polys.push(p.clone());
        }
    }
    if contact {
        // Only opposing positive-area patches are weldable. Edge/point
        // contact leaves two separate manifold solids, not a pinched shell.
        let opposite_area = |parts: &[(ConvexPoly, PolyClass)]| {
            areas(parts.iter().filter(|(_, c)| *c == PolyClass::CoplanarOpposite).map(|(p, _)| &p.verts))
        };
        let (a, b) = (opposite_area(&a_cls), opposite_area(&b_cls));
        if a <= EPS_AREA && b <= EPS_AREA {
            return Some(separated_result(left, right, op, tol));
        }
        if a <= EPS_AREA || b <= EPS_AREA {
            return None;
        }
    } else {
        let inter_vol = signed_volume(&inter_polys);
        if !inter_vol.is_finite() || inter_vol <= EPS_VOL { return None; }
    }

    let mut kept: Vec<ConvexPoly> = Vec::new();
    match op {
        BooleanOpV2::Union => {
            for (p, c) in a_cls {
                if c == PolyClass::Outside || c == PolyClass::CoplanarSame {
                    kept.push(p);
                }
            }
            for (p, c) in b_cls {
                if c == PolyClass::Outside {
                    kept.push(p);
                }
            }
        }
        BooleanOpV2::Intersection => {
            kept = inter_polys;
        }
        BooleanOpV2::Difference => {
            for (p, c) in a_cls {
                if c == PolyClass::Outside || c == PolyClass::CoplanarOpposite {
                    kept.push(p);
                }
            }
            for (mut p, c) in b_cls {
                if c == PolyClass::Inside {
                    p.verts.reverse();
                    p.normal = -p.normal;
                    kept.push(p);
                }
            }
        }
    }

    if kept.is_empty() {
        let evolution = build_evolution(left, right, op, &[]);
        return Some(Ok(BooleanResultV2 {
            bodies: vec![],
            evolution,
        }));
    }

    // Global vertex snapping + T-junction splitting.
    let mut pool = VertexPool::new(eps.snap);
    let raw_rings: Vec<(Vec<usize>, Vec3)> = kept
        .iter()
        .map(|p| {
            let mut r: Vec<usize> = p.verts.iter().map(|&v| pool.intern(v)).collect();
            r.dedup();
            if r.len() >= 2 && r.first() == r.last() {
                r.pop();
            }
            (r, p.normal)
        })
        .filter(|(r, _)| r.len() >= 3)
        .collect();

    let split_rings: Vec<(Vec<usize>, Vec3)> = raw_rings
        .iter()
        .map(|(r, n)| (split_tjunctions(r, &pool.positions, eps), *n))
        .filter(|(r, _)| r.len() >= 3)
        .collect();

    // Group coplanar faces by exact normal/plane tolerance and merge cleanly when free of pinch vertices.
    let mut groups: Vec<(Vec3, Vec3, Vec<(&Vec<usize>, Vec3)>)> = Vec::new();
    for (r, n) in &split_rings {
        let p0 = pool.positions[r[0]];
        if let Some((_, _, grp)) = groups
            .iter_mut()
            .find(|(gn, gp, _)| gn.dot(*n) > 1. - 1e-9
                && (p0 - *gp).dot(*gn).abs() <= if contact { tol } else { 1e-8 }
                && (!contact || r.iter().all(|&i| (pool.positions[i] - *gp).dot(*gn).abs() <= tol)))
        {
            grp.push((r, *n));
        } else {
            groups.push((*n, p0, vec![(r, *n)]));
        }
    }
    let mut merged_faces = Vec::new();
    for (normal, _, grp) in groups {
        if let Some(m) = try_merge_coplanar_group(&grp, &pool.positions, normal) {
            merged_faces.extend(m);
        } else {
            for (r, n) in grp {
                merged_faces.push(MergedFace {
                    normal: n,
                    outer: r.clone(),
                    holes: Vec::new(),
                });
            }
        }
    }
    collapse_redundant_collinear_vertices(&mut merged_faces, &pool.positions);

    let max_local = pool
        .positions
        .iter()
        .map(|p| p.x.abs().max(p.y.abs()).max(p.z.abs()))
        .fold(0_f64, f64::max);
    let display_tol = 1e-3_f64.max(max_local * 1e-5);
    let contact_volume = contact.then(|| {
        (signed_volume(&a_polys) + signed_volume(&b_polys),
         areas(a_polys.iter().chain(&b_polys).map(|p| &p.verts)))
    });
    let try_certified = |faces: &[MergedFace], positions: &[Vec3]| -> Option<BrepBodyV2> {
        let candidate = assemble_body(left.id.clone(), common_placement, faces, positions, tol)?;
        if let Some((expected, area)) = contact_volume {
            let actual = measure::measure(&candidate).ok()?.volume;
            // The seam is an equal-volume regularized union, bounded by
            // the length tolerance applied along its planar supports.
            if !actual.is_finite() || actual <= 0. || (actual - expected).abs() > 4. * tol * area {
                return None;
            }
        }
        crate::brep::v2::tessellate::tessellate_for_boolean_certificate(&candidate, display_tol).ok()?;
        Some(candidate)
    };

    let body = try_certified(&merged_faces, &pool.positions)
        .or_else(|| {
            let unmerged: Vec<MergedFace> = split_rings
                .iter()
                .map(|(r, n)| MergedFace {
                    normal: *n,
                    outer: r.clone(),
                    holes: Vec::new(),
                })
                .collect();
            try_certified(&unmerged, &pool.positions)
        })
        .or_else(|| {
            if contact { return None; }
            let mut tri_pos = pool.positions.clone();
            let mut tri_faces = Vec::new();
            for (r, n) in &split_rings {
                if r.len() == 3 {
                    tri_faces.push(MergedFace {
                        normal: *n,
                        outer: r.clone(),
                        holes: Vec::new(),
                    });
                } else {
                    let mut sum = Vec3::new(0., 0., 0.);
                    for &vi in r {
                        sum = sum + tri_pos[vi];
                    }
                    let ci = tri_pos.len();
                    tri_pos.push(sum * (1. / r.len() as f64));
                    let m = r.len();
                    for i in 0..m {
                        tri_faces.push(MergedFace {
                            normal: *n,
                            outer: vec![ci, r[i], r[(i + 1) % m]],
                            holes: Vec::new(),
                        });
                    }
                }
            }
            try_certified(&tri_faces, &tri_pos)
        })?;
    let outputs = vec![body];
    let evolution = build_evolution(left, right, op, &outputs);
    Some(Ok(BooleanResultV2 {
        bodies: outputs,
        evolution,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brep::v2::{measure::measure, primitives::create_box};

    fn make_box(id: &str, origin: Vec3, angle_rad: f64, w: f64, d: f64, h: f64) -> BrepBodyV2 {
        let (s, c) = angle_rad.sin_cos();
        let placement = RigidPlacement::try_from(Plane {
            origin,
            x_axis: Vec3::new(c, s, 0.),
            y_axis: Vec3::new(-s, c, 0.),
            normal: Vec3::new(0., 0., 1.),
        })
        .unwrap();
        create_box(BodyId(id.into()), placement, w, d, h).unwrap()
    }

    #[test]
    fn planar_general_coplanar_integer_boxes_union_diff_inter() {
        let a = make_box("a", Vec3::new(0., 0., 0.), 0., 4., 4., 4.);
        let b = make_box("b", Vec3::new(2., 2., 0.), 0., 4., 4., 4.);
        let u = try_boolean(&a, &b, BooleanOpV2::Union, 1e-9).unwrap().unwrap();
        assert!((measure(&u.bodies[0]).unwrap().volume - 112.).abs() < 1e-6);
        assert!(crate::brep::v2::tessellate::tessellate(&u.bodies[0], 1e-3).is_ok());
        let d = try_boolean(&a, &b, BooleanOpV2::Difference, 1e-9).unwrap().unwrap();
        assert!((measure(&d.bodies[0]).unwrap().volume - 48.).abs() < 1e-6);
        assert!(crate::brep::v2::tessellate::tessellate(&d.bodies[0], 1e-3).is_ok());
        let i = try_boolean(&a, &b, BooleanOpV2::Intersection, 1e-9).unwrap().unwrap();
        assert!((measure(&i.bodies[0]).unwrap().volume - 16.).abs() < 1e-6);
        assert!(crate::brep::v2::tessellate::tessellate(&i.bodies[0], 1e-3).is_ok());
    }

    #[test]
    fn planar_general_mouse_float_boxes_and_chained_nonconvex() {
        let a = make_box("a", Vec3::new(0.1234567, -1.9876543, 0.), 0., 3.456789, 2.345678, 4.111222);
        let b = make_box("b", Vec3::new(1.5432109, -0.8765432, 0.), 0., 3.123456, 2.987654, 4.111222);
        let va = measure(&a).unwrap().volume;
        let vb = measure(&b).unwrap().volume;
        let u = try_boolean(&a, &b, BooleanOpV2::Union, 1e-9).unwrap().unwrap();
        let d = try_boolean(&a, &b, BooleanOpV2::Difference, 1e-9).unwrap().unwrap();
        let i = try_boolean(&a, &b, BooleanOpV2::Intersection, 1e-9).unwrap().unwrap();
        assert!(crate::brep::v2::tessellate::tessellate(&u.bodies[0], 1e-3).is_ok());
        assert!(crate::brep::v2::tessellate::tessellate(&d.bodies[0], 1e-3).is_ok());
        assert!(crate::brep::v2::tessellate::tessellate(&i.bodies[0], 1e-3).is_ok());
        let vu = measure(&u.bodies[0]).unwrap().volume;
        let vd = measure(&d.bodies[0]).unwrap().volume;
        let vi = measure(&i.bodies[0]).unwrap().volume;
        assert!((vu - (va + vb - vi)).abs() < 1e-4, "vu={vu} va={va} vb={vb} vi={vi}");
        assert!((vd - (va - vi)).abs() < 1e-4, "vd={vd} va={va} vi={vi}");

        // Chain a second cut (notch) into the non-convex union solid.
        let c = make_box("c", Vec3::new(2.0, -2.5, 1.0), 0., 1.0, 2.0, 2.0);
        let chained = try_boolean(&u.bodies[0], &c, BooleanOpV2::Difference, 1e-9).unwrap().unwrap();
        assert!(crate::brep::v2::tessellate::tessellate(&chained.bodies[0], 1e-3).is_ok());
        let vc = measure(&chained.bodies[0]).unwrap().volume;
        let expected_cut = 1.0 * (0.358 - (-0.5));
        assert!(vc < vu - 0.5 && vc > vu - 4.0, "vc={vc} vu={vu} hint={expected_cut}");
    }

    #[test]
    fn planar_general_two_decimal_sills_do_not_weld_distant_supports() {
        use crate::brep::v2::{
            command::{EntityIdV2, KernelCommandV2, KernelOutputV2},
            session::KernelSessionV2,
        };

        for (height, sill, angle, expected) in [(3., 0.65, 0., 19.8), (5.6, 0.63, 0., 38.52),
                                                (3., 0.65, 30_f64.to_radians(), 19.8)] {
            let (sin, cos) = angle.sin_cos();
            let rotated = |x, y, z| Vec3::new(cos * x - sin * y, sin * x + cos * y, z);
            let a = make_box("a", rotated(0.15, 0.23, 0.), angle, 12., 0.6, height);
            let b = make_box("b", rotated(2.15, -0.77, sill), angle, 1.2, 2., 1.5);
            let c = make_box("c", rotated(7.15, -0.77, sill), angle, 1., 2., 1.2);
            let mut live = KernelSessionV2::new("decimal-sills").unwrap();
            for b in [&a, &b, &c] {
                live.execute(KernelCommandV2::ImportBrep { archive: serde_json::to_string(b).unwrap() }).unwrap();
            }
            let stock = EntityIdV2(a.id.0.clone());
            let tool = EntityIdV2(c.id.0.clone());
            let cut = |tool: &BrepBodyV2| KernelCommandV2::Boolean {
                operation: BooleanOpV2::Difference, left: a.id.clone(), right: tool.id.clone(),
            };
            live.execute(cut(&b)).unwrap();
            let first = live.body(&stock).unwrap().clone();
            let first_save = live.export_checkpoint_json().unwrap();
            let rev = live.revision();
            assert!(matches!(live.execute(cut(&c)).unwrap().output, KernelOutputV2::Edited { .. }));
            assert_eq!(live.revision(), rev + 1);
            let body = live.body(&stock).unwrap().clone();
            assert!(matches!(body.shells.as_slice(), [s] if s.kind == ShellKind::Outer));
            let measured = measure(&body).unwrap();
            let expected_area = 2. * (12. * 0.6 + (12. + 0.6) * height) - 0.12;
            assert!((measured.volume - expected).abs() < 1e-8);
            assert!((measured.area - expected_area).abs() < 1e-8);
            if angle == 0. {
                assert_eq!(body.faces.iter().filter(|f| f.inner_loops.len() == 2).count(), 2);
            }
            let (cells, _, _) = extract_solid(&body, Vec3::zero()).unwrap();
            let cell_areas = cells.iter().map(|p| poly_area_and_normal(&p.verts).0).collect::<Vec<_>>();
            assert!(cell_areas.iter().all(|a| *a > 0.));
            assert!((cell_areas.iter().sum::<f64>() - expected_area).abs() < 1e-8);
            let saved = live.export_checkpoint_json().unwrap();
            let mut cold = KernelSessionV2::import_checkpoint_json("decimal-sills-cold", &saved).unwrap();
            assert_eq!(cold.export_checkpoint_json().unwrap(), saved);
            assert_eq!(cold.body(&stock).unwrap(), &body);
            cold.execute(KernelCommandV2::Undo {}).unwrap();
            assert_eq!(cold.body(&stock).unwrap(), &first);
            cold.execute(KernelCommandV2::Redo {}).unwrap();
            assert_eq!(cold.body(&stock).unwrap(), &body);

            let inside = BodyId("inside-second-window".into());
            let inside_entity = EntityIdV2(inside.0.clone());
            let mut split = KernelSessionV2::import_checkpoint_json("second-sill-split", &first_save).unwrap();
            assert!(matches!(split.execute(KernelCommandV2::SplitSolid {
                body: a.id.clone(), cutter: c.id.clone(), inside_body: inside,
            }).unwrap().output, KernelOutputV2::Edited { .. }));
            assert_eq!(split.revision(), rev + 1);
            assert_eq!(split.body(&tool).unwrap(), &c);
            let outside = split.body(&stock).unwrap().clone();
            let inside = split.body(&inside_entity).unwrap().clone();
            assert!((measure(&outside).unwrap().volume - expected).abs() < 1e-8);
            assert!((measure(&inside).unwrap().volume - 0.72).abs() < 1e-8);
            let saved = split.export_checkpoint_json().unwrap();
            let mut reopened = KernelSessionV2::import_checkpoint_json("second-sill-split-cold", &saved).unwrap();
            assert_eq!(reopened.export_checkpoint_json().unwrap(), saved);
            reopened.execute(KernelCommandV2::Undo {}).unwrap();
            assert_eq!(reopened.body(&stock).unwrap(), &first);
            assert!(reopened.entity(&inside_entity).is_none());
            reopened.execute(KernelCommandV2::Redo {}).unwrap();
            assert_eq!(reopened.body(&stock).unwrap(), &outside);
            assert_eq!(reopened.body(&inside_entity).unwrap(), &inside);
            assert_eq!(reopened.body(&tool).unwrap(), &c);
        }
    }

    #[test]
    fn planar_general_different_height_boxes_tessellate_cleanly() {
        let cases = [
            // Corner overlap with different heights
            (
                make_box("a", Vec3::new(0.12, -0.34, 0.), 0., 5.1, 4.2, 3.3),
                make_box("b", Vec3::new(2.45, 1.15, 0.), 0., 4.7, 3.8, 5.9),
            ),
            // Midpoint / shared-front-edge overlap (different heights)
            (
                make_box("a", Vec3::new(-4.5, -2.0, 0.), 0., 6.0, 4.0, 3.2),
                make_box("b", Vec3::new(-1.5, -2.0, 0.), 0., 7.0, 4.0, 5.4),
            ),
            // T-protrusion / inverted-U notch
            (
                make_box("a", Vec3::new(-5.0, -3.0, 0.), 0., 10.0, 4.0, 3.5),
                make_box("b", Vec3::new(-2.0, -3.0, 0.), 0., 4.0, 6.0, 6.1),
            ),
        ];
        for (idx, (a, b)) in cases.into_iter().enumerate() {
            let va = measure(&a).unwrap().volume;
            let vb = measure(&b).unwrap().volume;
            let u = try_boolean(&a, &b, BooleanOpV2::Union, 1e-9).unwrap().unwrap();
            let d = try_boolean(&a, &b, BooleanOpV2::Difference, 1e-9).unwrap().unwrap();
            let i = try_boolean(&a, &b, BooleanOpV2::Intersection, 1e-9).unwrap().unwrap();
            for (op_name, res) in [("union", &u), ("diff", &d), ("inter", &i)] {
                validate::validate(&res.bodies[0], 1e-9).unwrap();
                let disp = crate::brep::v2::tessellate::tessellate(&res.bodies[0], 1e-3)
                    .unwrap_or_else(|e| panic!("case {idx} {op_name} tessellate failed: {e:?}"));
                assert!(!disp.mesh.indices.is_empty(), "case {idx} {op_name} empty mesh");
            }
            let vu = measure(&u.bodies[0]).unwrap().volume;
            let vi = measure(&i.bodies[0]).unwrap().volume;
            assert!(
                (vu - (va + vb - vi)).abs() < 1e-4,
                "case {idx} vu={vu} va={va} vb={vb} vi={vi}"
            );
            if d.bodies[0].shells.len() == 1 {
                let vd = measure(&d.bodies[0]).unwrap().volume;
                assert!(
                    (vd - (va - vi)).abs() < 1e-4,
                    "case {idx} vd={vd} va={va} vi={vi}"
                );
            } else {
                // Disjoint cut (e.g. T-protrusion splits a bar into 2 closed outer shells).
                assert_eq!(d.bodies[0].shells.len(), 2, "case {idx} shells");
                assert!(d.bodies[0].shells.iter().all(|s| s.kind == ShellKind::Outer));
            }
        }
    }

    #[test]
    fn planar_general_rotated_box_volume_conservation() {
        let a = make_box("a", Vec3::new(0., 0., 0.), 0., 4., 4., 4.);
        let b = make_box("b", Vec3::new(2., 2., 0.), 30_f64.to_radians(), 3., 3., 4.);
        let va = measure(&a).unwrap().volume;
        let vb = measure(&b).unwrap().volume;
        let u = try_boolean(&a, &b, BooleanOpV2::Union, 1e-9).unwrap().unwrap();
        let d = try_boolean(&a, &b, BooleanOpV2::Difference, 1e-9).unwrap().unwrap();
        let i = try_boolean(&a, &b, BooleanOpV2::Intersection, 1e-9).unwrap().unwrap();
        let vu = measure(&u.bodies[0]).unwrap().volume;
        let vd = measure(&d.bodies[0]).unwrap().volume;
        let vi = measure(&i.bodies[0]).unwrap().volume;
        assert!(vi > 1., "vi={vi}");
        assert!((vu - (va + vb - vi)).abs() < 1e-4);
        assert!((vd - (va - vi)).abs() < 1e-4);
    }

    #[test]
    fn planar_general_welds_full_partial_and_rotated_face_contacts() {
        let rotate = 30_f64.to_radians();
        let (s, c) = rotate.sin_cos();
        let o = Vec3::new(0.15, 0.23, 0.);
        let offset = o + Vec3::new(c, s, 0.) * 4. + Vec3::new(-s, c, 0.);
        let cases = [
            (make_box("a", Vec3::zero(), 0., 4., 4., 4.),
             make_box("b", Vec3::new(4., 0., 0.), 0., 4., 4., 4.), 16.),
            (make_box("a", o, 0., 4., 4., 4.),
             make_box("b", Vec3::new(4.15, 1.23, 0.), 0., 4., 2., 4.), 8.),
            (make_box("a", Vec3::zero(), 0., 6., 5., 4.),
             make_box("b", Vec3::new(6., 1., 1.), 0., 2., 2., 2.), 4.),
            (make_box("a", o, rotate, 4., 4., 4.),
             make_box("b", offset, rotate, 4., 2., 4.), 8.),
            (make_box("a", o, 0., 4., 4., 4.),
             make_box("b", Vec3::new(1.25, 1.15, 4.), rotate, 2., 2., 4.), 4.),
        ];
        for (a, b, contact_area) in cases {
            let am = measure(&a).unwrap();
            let bm = measure(&b).unwrap();
            let result = try_boolean(&a, &b, BooleanOpV2::Union, 1e-9).unwrap().unwrap();
            let [body] = result.bodies.as_slice() else { panic!("connected union required") };
            assert_eq!(body.id, a.id);
            assert!(matches!(body.shells.as_slice(), [s] if s.kind == ShellKind::Outer));
            let union = measure(body).unwrap();
            assert!((union.volume - am.volume - bm.volume).abs() < 1e-8);
            assert!((union.area - am.area - bm.area + 2. * contact_area).abs() < 1e-8);
            assert!(body.faces.iter().all(|f| matches!(f.surface, Surface3D::Plane { .. })));
            assert!(try_boolean(&a, &b, BooleanOpV2::Intersection, 1e-9).unwrap().unwrap().bodies.is_empty());
            assert_eq!(try_boolean(&a, &b, BooleanOpV2::Difference, 1e-9).unwrap().unwrap().bodies, [a]);
        }
    }

    #[test]
    fn planar_general_keeps_edge_point_and_resolvable_gap_as_distinct_solids() {
        let a = make_box("a", Vec3::new(0., 0., 0.), 0., 4., 4., 4.);
        for origin in [Vec3::new(4., 4., 0.), Vec3::new(4., 4., 4.), Vec3::new(4.0000001, 0., 0.)] {
            let b = make_box("b", origin, 0., 4., 4., 4.);
            let u = try_boolean(&a, &b, BooleanOpV2::Union, 1e-9).unwrap().unwrap();
            assert_eq!(u.bodies, [a.clone(), b.clone()]);
            assert!(u.evolution.created.is_empty() && u.evolution.deleted.is_empty());
            assert!(try_boolean(&a, &b, BooleanOpV2::Intersection, 1e-9).unwrap().unwrap().bodies.is_empty());
            assert_eq!(try_boolean(&a, &b, BooleanOpV2::Difference, 1e-9).unwrap().unwrap().bodies, [a.clone()]);
        }
    }

    #[test]
    fn planar_general_keeps_precision_and_crossing_gap_guards() {
        let a = make_box("a", Vec3::new(0., 0., 0.), 0., 4., 4., 4.);
        let far = make_box("f", Vec3::new(2.0_f64.powi(58), 0., 0.), 0., 4., 4., 4.);
        assert!(try_boolean(&a, &far, BooleanOpV2::Union, 1e-9).is_none());
        let l = make_box("l", Vec3::new(0., 0., 1.), 0., 8., 1., 4.);
        let u = make_box("u", Vec3::new(2., -1., 1_f64.next_up()), 0., 3., 4., 3.);
        assert!(try_boolean(&l, &u, BooleanOpV2::Difference, 1e-9).is_none());
    }
}
