//! General pure-Rust exact planar B-Rep Boolean fallback for closed solids
//! with planar faces and linear edges. Handles arbitrary rigid placements
//! (floating-point mouse-drawn boxes, rotated solids), coplanar faces
//! (`z = 0`, shared height, shared walls), and non-convex solids (chained
//! Booleans, L-shapes, punched openings) when the strict cardinal fast lanes
//! refuse. Every emitted body passes `validate::validate`.
use super::super::*;
use super::ops::{BooleanOpV2, BooleanResultV2};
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

fn segs_properly_cross(a: [f64; 2], b: [f64; 2], c: [f64; 2], d: [f64; 2]) -> bool {
    let o1 = cross_2d(a, b, c);
    let o2 = cross_2d(a, b, d);
    let o3 = cross_2d(c, d, a);
    let o4 = cross_2d(c, d, b);
    (o1 > 1e-12 && o2 < -1e-12 || o1 < -1e-12 && o2 > 1e-12)
        && (o3 > 1e-12 && o4 < -1e-12 || o3 < -1e-12 && o4 > 1e-12)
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
        let mut h_idx = 0;
        for (i, p) in h2.iter().enumerate() {
            if p[0] > h2[h_idx][0] {
                h_idx = i;
            }
        }
        let hp = h2[h_idx];
        // Find a visible vertex on merged_2d (prefer rightmost visible).
        let mut best_m = None;
        let mut best_dist = f64::INFINITY;
        let mlen = merged_2d.len();
        for mi in 0..mlen {
            let mp = merged_2d[mi];
            let d = (mp[0] - hp[0]).hypot(mp[1] - hp[1]);
            if d >= best_dist {
                continue;
            }
            let mut blocked = false;
            for ei in 0..mlen {
                if ei == mi || (ei + 1) % mlen == mi {
                    continue;
                }
                if segs_properly_cross(hp, mp, merged_2d[ei], merged_2d[(ei + 1) % mlen]) {
                    blocked = true;
                    break;
                }
            }
            if !blocked {
                best_dist = d;
                best_m = Some(mi);
            }
        }
        let mi = best_m?;
        let mut next_3d = Vec::with_capacity(merged_3d.len() + h3.len() + 2);
        let mut next_2d = Vec::with_capacity(merged_2d.len() + h2.len() + 2);
        for i in 0..=mi {
            next_3d.push(merged_3d[i]);
            next_2d.push(merged_2d[i]);
        }
        for k in 0..=h3.len() {
            let idx = (h_idx + k) % h3.len();
            next_3d.push(h3[idx]);
            next_2d.push(h2[idx]);
        }
        next_3d.push(merged_3d[mi]);
        next_2d.push(merged_2d[mi]);
        for i in (mi + 1)..merged_3d.len() {
            next_3d.push(merged_3d[i]);
            next_2d.push(merged_2d[i]);
        }
        merged_3d = next_3d;
        merged_2d = next_2d;
    }

    let tris = ear_clip_2d(&merged_2d)?;
    let mut out = Vec::with_capacity(tris.len());
    for [i, j, k] in tris {
        let verts = vec![merged_3d[i], merged_3d[j], merged_3d[k]];
        let (area, _) = poly_area_and_normal(&verts);
        if area > EPS_AREA {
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
    let frame = body.placement.frame();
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
        let mut outer = extract_loop_world(outer_id, &loops, &coedges, &edges, &verts, frame)?;
        for p in &mut outer {
            *p = *p - origin_shift;
            all_pts.push(*p);
        }
        let mut holes = Vec::with_capacity(f.inner_loops.len());
        for hid in &f.inner_loops {
            let mut h = extract_loop_world(hid, &loops, &coedges, &edges, &verts, frame)?;
            for p in &mut h {
                *p = *p - origin_shift;
            }
            holes.push(h);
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
) -> Option<Vec<(ConvexPoly, PolyClass)>> {
    // Collect unique non-degenerate planes of peer.
    let mut peer_planes: Vec<(Vec3, Vec3)> = Vec::new();
    for p in peer_polys {
        let o = p.verts[0];
        let n = p.normal;
        let dup = peer_planes.iter().any(|(po, pn)| {
            (n.dot(*pn).abs() > 1. - 1e-9) && ((o - *po).dot(*pn).abs() <= EPS_PLANE)
        });
        if !dup {
            peer_planes.push((o, n));
        }
    }

    let mut out = Vec::new();
    for sp in source_polys {
        let mut pieces = vec![sp.clone()];
        for &(po, pn) in &peer_planes {
            if sp.normal.dot(pn).abs() > 1. - 1e-7 && (sp.verts[0] - po).dot(pn).abs() <= EPS_SNAP {
                continue;
            }
            let mut next = Vec::with_capacity(pieces.len());
            for piece in pieces {
                let (f, b) = split_poly_by_plane(&piece, po, pn, EPS_PLANE);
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
                sp.normal.dot(pp.normal).abs() > 1. - 1e-7
                    && (pp.verts[0] - sp.verts[0]).dot(sp.normal).abs() <= EPS_SNAP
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
                    let (f, b) = split_poly_by_plane(&piece, e0, wall_n, EPS_PLANE);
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
                if point_in_convex_3d(c, pp, EPS_SNAP) {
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
                match classify_point(peer_tris, c, EPS_SNAP) {
                    PointClass::Inside => PolyClass::Inside,
                    PointClass::Outside => PolyClass::Outside,
                    PointClass::On => {
                        let back = c - piece.normal * 1e-5;
                        match classify_point(peer_tris, back, 1e-8) {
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
}

impl VertexPool {
    fn new() -> Self {
        Self {
            positions: Vec::new(),
        }
    }
    fn intern(&mut self, p: Vec3) -> usize {
        for (i, q) in self.positions.iter().enumerate() {
            if (*q - p).length() <= EPS_SNAP {
                return i;
            }
        }
        let id = self.positions.len();
        self.positions.push(p);
        id
    }
}

fn split_tjunctions(indices: &[usize], positions: &[Vec3]) -> Vec<usize> {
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
        let mut mids: Vec<(f64, usize)> = Vec::new();
        for (w, &pw) in positions.iter().enumerate() {
            if w == u || w == v {
                continue;
            }
            let t = (pw - a).dot(ab) / len_sq;
            if t <= EPS_SNAP || t >= 1. - EPS_SNAP {
                continue;
            }
            let proj = a + ab * t;
            if (pw - proj).length() <= EPS_SNAP {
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

pub(in crate::brep::v2) fn try_boolean(
    left: &BrepBodyV2,
    right: &BrepBodyV2,
    op: BooleanOpV2,
    tol: f64,
) -> Option<R<BooleanResultV2>> {
    if left.id == right.id || !tol.is_finite() || tol <= 0. {
        return None;
    }
    if !is_closed_planar_linear(left, tol) || !is_closed_planar_linear(right, tol) {
        return None;
    }

    // Precision budget guard (e.g. rejects astronomical coordinates like 2^58).
    let mut max_abs = 0_f64;
    for body in [left, right] {
        let frame = body.placement.frame();
        for v in &body.vertices {
            let wp = world_point(frame, v.position);
            if !wp.x.is_finite() || !wp.y.is_finite() || !wp.z.is_finite() {
                return None;
            }
            max_abs = max_abs.max(wp.x.abs()).max(wp.y.abs()).max(wp.z.abs());
        }
    }
    if !max_abs.is_finite() || max_abs * f64::EPSILON > tol * 1e-3 {
        return None;
    }

    // Compute world AABBs and choose a centered world-aligned working frame.
    let (a_world_polys, _, a_raw_aabb) = extract_solid(left, Vec3::new(0., 0., 0.))?;
    let (b_world_polys, _, b_raw_aabb) = extract_solid(right, Vec3::new(0., 0., 0.))?;
    if a_world_polys.is_empty()
        || b_world_polys.is_empty()
        || !a_raw_aabb.strictly_overlaps(b_raw_aabb, tol)
    {
        return None;
    }
    // Reject near-coplanar sub-snap gaps (e.g. 1-ULP offsets like 1_f64.next_up())
    // so EPS_SNAP never silently welds distinct parallel planes together.
    for pa in &a_world_polys {
        for pb in &b_world_polys {
            if pa.normal == pb.normal || pa.normal == -pb.normal {
                let gap = (pb.verts[0] - pa.verts[0]).dot(pa.normal).abs();
                if gap > 0. && gap <= EPS_SNAP {
                    return None;
                }
            }
        }
    }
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
    let shift = (min + max) * 0.5;
    let common_placement = RigidPlacement::try_from(Plane {
        origin: shift,
        ..Plane::xy()
    })
    .ok()?;

    let (a_polys, a_tris, a_aabb) = extract_solid(left, shift)?;
    let (b_polys, b_tris, b_aabb) = extract_solid(right, shift)?;
    if !a_aabb.overlaps(b_aabb, EPS_SNAP) {
        return None;
    }

    let a_cls = split_and_classify(&a_polys, &b_polys, &b_tris)?;
    let b_cls = split_and_classify(&b_polys, &a_polys, &a_tris)?;

    // Strict interior overlap guard (refuses pure kissing / face-only contacts).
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
    let inter_vol = signed_volume(&inter_polys);
    if !inter_vol.is_finite() || inter_vol <= EPS_VOL {
        return None;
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
    let mut pool = VertexPool::new();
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
        .map(|(r, n)| (split_tjunctions(r, &pool.positions), *n))
        .filter(|(r, _)| r.len() >= 3)
        .collect();

    // Group coplanar faces by exact normal/plane tolerance and merge cleanly when free of pinch vertices.
    let mut groups: Vec<(Vec3, Vec3, Vec<(&Vec<usize>, Vec3)>)> = Vec::new();
    for (r, n) in &split_rings {
        let p0 = pool.positions[r[0]];
        if let Some((_, _, grp)) = groups
            .iter_mut()
            .find(|(gn, gp, _)| gn.dot(*n) > 1. - 1e-9 && (p0 - *gp).dot(*gn).abs() <= 1e-8)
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
    let try_certified = |faces: &[MergedFace], positions: &[Vec3]| -> Option<BrepBodyV2> {
        let candidate = assemble_body(left.id.clone(), common_placement, faces, positions, tol)?;
        crate::brep::v2::tessellate::tessellate(&candidate, display_tol).ok()?;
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
    fn planar_general_refuses_kissing_and_astronomical_coords() {
        let a = make_box("a", Vec3::new(0., 0., 0.), 0., 4., 4., 4.);
        let kiss = make_box("k", Vec3::new(4., 0., 0.), 0., 4., 4., 4.);
        assert!(try_boolean(&a, &kiss, BooleanOpV2::Union, 1e-9).is_none());
        let far = make_box("f", Vec3::new(2.0_f64.powi(58), 0., 0.), 0., 4., 4., 4.);
        assert!(try_boolean(&a, &far, BooleanOpV2::Union, 1e-9).is_none());
        let l = make_box("l", Vec3::new(0., 0., 1.), 0., 8., 1., 4.);
        let u = make_box("u", Vec3::new(2., -1., 1_f64.next_up()), 0., 3., 4., 3.);
        assert!(try_boolean(&l, &u, BooleanOpV2::Difference, 1e-9).is_none());
    }
}
