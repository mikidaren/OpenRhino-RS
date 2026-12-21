//! Pure-Rust architectural engineering kernels: planar curve booleans,
//! mitered 2D offsets, exact section properties, shadow footprints and
//! code-checked parametric stair runs.
//!
//! The boolean kernel subdivides both boundary polylines at every
//! segment intersection (including collinear overlaps), classifies a
//! sample just left of every atomic directed edge, keeps the directed
//! edges whose left face is inside the result while the right face is
//! not, and stitches those edges back into closed loops. That boundary
//! extraction handles disjoint, touching, nested-with-hole and concave
//! configurations uniformly.

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};

use crate::curve::{Curve, CurveKind};
use crate::math::Vec3;
use crate::mesh::TriMesh;

type Pt = [f64; 2];

fn psub(a: Pt, b: Pt) -> Pt {
    [a[0] - b[0], a[1] - b[1]]
}
fn padd(a: Pt, b: Pt) -> Pt {
    [a[0] + b[0], a[1] + b[1]]
}
fn pmul(a: Pt, s: f64) -> Pt {
    [a[0] * s, a[1] * s]
}
fn cross2(a: Pt, b: Pt) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}
fn dot2(a: Pt, b: Pt) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}
fn len2(a: Pt) -> f64 {
    dot2(a, a).sqrt()
}
fn dist_pt(a: Pt, b: Pt) -> f64 {
    len2(psub(a, b))
}
fn lerp_pt(a: Pt, b: Pt, t: f64) -> Pt {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
}
fn unit_pt(a: Pt) -> Option<Pt> {
    let l = len2(a);
    if l > 1e-15 && l.is_finite() {
        Some([a[0] / l, a[1] / l])
    } else {
        None
    }
}

fn signed_area(pts: &[Pt]) -> f64 {
    let mut s = 0.0;
    for i in 0..pts.len() {
        let a = pts[i];
        let b = pts[(i + 1) % pts.len()];
        s += a[0] * b[1] - b[0] * a[1];
    }
    0.5 * s
}

fn clean_2d_points(points: &[Pt]) -> Vec<Pt> {
    let mut out: Vec<Pt> = Vec::new();
    for &p in points {
        if !(p[0].is_finite() && p[1].is_finite()) {
            continue;
        }
        if let Some(last) = out.last() {
            if dist_pt(*last, p) < 1e-12 {
                continue;
            }
        }
        out.push(p);
    }
    if out.len() > 1 {
        let first = out[0];
        let last = *out.last().unwrap();
        if dist_pt(first, last) < 1e-12 {
            out.pop();
        }
    }
    out
}

// The boundary assembler may arrive at any vertex of the same directed
// cycle. Choose a stable representative without changing its orientation.
// Normalize signed zero (the same planar coordinate) before ordering.
fn pt_cmp(a: Pt, b: Pt) -> Ordering {
    a[0].total_cmp(&b[0]).then_with(|| a[1].total_cmp(&b[1]))
}

fn canonical_cycle(pts: &mut [Pt]) {
    for p in pts.iter_mut() {
        for x in p {
            if *x == 0.0 {
                *x = 0.0;
            }
        }
    }
    let n = pts.len();
    if n == 0 {
        return;
    }
    // If a touching cycle has repeated lexicographic minima, compare the
    // following directed points as well instead of picking a seed by chance.
    let mut first = 0;
    for j in 1..n {
        let ord = pt_cmp(pts[j], pts[first]);
        let ord = if ord == Ordering::Equal {
            (1..n)
                .map(|k| pt_cmp(pts[(j + k) % n], pts[(first + k) % n]))
                .find(|v| *v != Ordering::Equal)
                .unwrap_or(Ordering::Equal)
        } else {
            ord
        };
        if ord == Ordering::Less {
            first = j;
        }
    }
    pts.rotate_left(first);
}

/// XY projection cleaned for boolean work, normalized to CCW winding.
fn clean_polygon(curve: &Curve) -> Vec<Pt> {
    let raw: Vec<Pt> = curve.points.iter().map(|p| [p.x, p.y]).collect();
    let mut pts = clean_2d_points(&raw);
    if pts.len() >= 3 && signed_area(&pts) < 0.0 {
        pts.reverse();
    }
    canonical_cycle(&mut pts);
    pts
}

fn polygon_is_empty(pts: &[Pt]) -> bool {
    pts.len() < 3 || signed_area(pts).abs() < 1e-14
}

fn mean_z(curve: &Curve) -> f64 {
    let mut sum = 0.0;
    let mut n = 0usize;
    for p in &curve.points {
        if p.z.is_finite() {
            sum += p.z;
            n += 1;
        }
    }
    if n == 0 {
        0.0
    } else {
        sum / n as f64
    }
}

fn curve_from_pts(pts: &[Pt], z: f64) -> Curve {
    Curve {
        points: pts.iter().map(|p| Vec3::new(p[0], p[1], z)).collect(),
        closed: true,
        kind: CurveKind::Polyline,
    }
}

fn point_in_polygon(pt: Pt, poly: &[Pt]) -> bool {
    if poly.len() < 3 {
        return false;
    }
    let (x, y) = (pt[0], pt[1]);
    let mut inside = false;
    let mut j = poly.len() - 1;
    for i in 0..poly.len() {
        let (xi, yi) = (poly[i][0], poly[i][1]);
        let (xj, yj) = (poly[j][0], poly[j][1]);
        if (yi > y) != (yj > y) {
            let x_int = (xj - xi) * (y - yi) / (yj - yi) + xi;
            if x < x_int {
                inside = !inside;
            }
        }
        j = i;
    }
    inside
}

// ---------------------------------------------------------------------------
// 1. Planar curve boolean
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CurveBool2DOp {
    Union,
    Difference,
    Intersection,
    Xor,
}

fn bool_included(op: CurveBool2DOp, in_a: bool, in_b: bool) -> bool {
    match op {
        CurveBool2DOp::Union => in_a || in_b,
        CurveBool2DOp::Difference => in_a && !in_b,
        CurveBool2DOp::Intersection => in_a && in_b,
        CurveBool2DOp::Xor => in_a ^ in_b,
    }
}

struct PtTable {
    pts: Vec<Pt>,
}

impl PtTable {
    fn get_or_insert(&mut self, p: Pt) -> usize {
        for (i, q) in self.pts.iter().enumerate() {
            let d = psub(p, *q);
            if dot2(d, d) < 1e-14 {
                return i;
            }
        }
        self.pts.push(p);
        self.pts.len() - 1
    }
}

fn simplify_collinear(pts: &[Pt]) -> Vec<Pt> {
    if pts.len() <= 3 {
        return pts.to_vec();
    }
    let mut current: Vec<Pt> = pts.to_vec();
    for _ in 0..4 {
        if current.len() <= 3 {
            break;
        }
        let n = current.len();
        let mut next: Vec<Pt> = Vec::with_capacity(n);
        let mut removed = false;
        for i in 0..n {
            let prev = current[(i + n - 1) % n];
            let cur = current[i];
            let nxt = current[(i + 1) % n];
            let e1 = psub(cur, prev);
            let e2 = psub(nxt, cur);
            let cr = cross2(e1, e2).abs();
            let tol = 1e-9 * (len2(e1) * len2(e2) + 1e-300);
            if cr <= tol && dot2(e1, e2) > 0.0 {
                removed = true;
                continue;
            }
            next.push(cur);
        }
        current = next;
        if !removed {
            break;
        }
    }
    current
}

/// Exact planar boolean over two closed (or implicitly closed) XY
/// polylines. Output loops carry `a`'s mean z (0 when `a` is empty),
/// outer boundaries CCW and hole boundaries CW.
pub fn curve_boolean_2d(a: &Curve, b: &Curve, op: CurveBool2DOp) -> Vec<Curve> {
    let z = mean_z(a);
    let pa = clean_polygon(a);
    let pb = clean_polygon(b);
    let a_empty = polygon_is_empty(&pa);
    let b_empty = polygon_is_empty(&pb);
    if a_empty && b_empty {
        return Vec::new();
    }
    if a_empty {
        return match op {
            CurveBool2DOp::Union | CurveBool2DOp::Xor => vec![curve_from_pts(&pb, z)],
            CurveBool2DOp::Difference | CurveBool2DOp::Intersection => Vec::new(),
        };
    }
    if b_empty {
        return match op {
            CurveBool2DOp::Union | CurveBool2DOp::Xor | CurveBool2DOp::Difference => {
                vec![curve_from_pts(&pa, z)]
            }
            CurveBool2DOp::Intersection => Vec::new(),
        };
    }

    let polys: [&[Pt]; 2] = [&pa, &pb];
    let mut table = PtTable { pts: Vec::new() };
    let mut undirected: BTreeSet<(usize, usize)> = BTreeSet::new();

    for side in 0..2 {
        let poly = polys[side];
        let other = polys[1 - side];
        let n = poly.len();
        let m = other.len();
        for i in 0..n {
            let p = poly[i];
            let q = poly[(i + 1) % n];
            let r = psub(q, p);
            let rlen2 = dot2(r, r);
            if rlen2 < 1e-30 {
                continue;
            }
            let rlen = rlen2.sqrt();
            let mut ts: Vec<f64> = vec![0.0, 1.0];
            for j in 0..m {
                let p2 = other[j];
                let q2 = other[(j + 1) % m];
                let s = psub(q2, p2);
                let slen = len2(s);
                if slen < 1e-15 {
                    continue;
                }
                let qp = psub(p2, p);
                let denom = cross2(r, s);
                if denom.abs() > 1e-12 * rlen * slen {
                    let t = cross2(qp, s) / denom;
                    let u = cross2(qp, r) / denom;
                    if (-1e-9..=1.0 + 1e-9).contains(&t) && (-1e-9..=1.0 + 1e-9).contains(&u) {
                        ts.push(t.clamp(0.0, 1.0));
                    }
                } else if cross2(qp, r).abs() <= 1e-9 * rlen * len2(qp).max(1.0) {
                    // Collinear (parallel and on the same line): split at
                    // the other segment's endpoints projected onto this one.
                    for cand in [p2, q2] {
                        let t = dot2(psub(cand, p), r) / rlen2;
                        if (-1e-9..=1.0 + 1e-9).contains(&t) {
                            ts.push(t.clamp(0.0, 1.0));
                        }
                    }
                }
            }
            ts.sort_by(|x, y| x.partial_cmp(y).unwrap_or(std::cmp::Ordering::Equal));
            let mut deduped: Vec<f64> = Vec::new();
            for t in ts {
                if deduped.last().map_or(true, |&last| (t - last).abs() > 1e-9) {
                    deduped.push(t);
                }
            }
            for w in deduped.windows(2) {
                let p1 = lerp_pt(p, q, w[0]);
                let p2 = lerp_pt(p, q, w[1]);
                if dist_pt(p1, p2) < 1e-12 {
                    continue;
                }
                let u = table.get_or_insert(p1);
                let v = table.get_or_insert(p2);
                if u != v {
                    let key = if u < v { (u, v) } else { (v, u) };
                    undirected.insert(key);
                }
            }
        }
    }

    // Classify the face on the left of every directed atomic edge.
    let mut dir_included: BTreeMap<(usize, usize), bool> = BTreeMap::new();
    let mut directed: Vec<(usize, usize)> = Vec::new();
    for &(u, v) in undirected.iter() {
        for (from, to) in [(u, v), (v, u)] {
            let a_pt = table.pts[from];
            let b_pt = table.pts[to];
            let edge = psub(b_pt, a_pt);
            let elen = len2(edge);
            let inc = if elen < 1e-15 {
                false
            } else {
                let tangent = [edge[0] / elen, edge[1] / elen];
                let left = [-tangent[1], tangent[0]];
                let delta = (elen * 1e-6).clamp(1e-9, 1e-6);
                let mid = pmul(padd(a_pt, b_pt), 0.5);
                let sample = padd(mid, pmul(left, delta));
                let in_a = point_in_polygon(sample, &pa);
                let in_b = point_in_polygon(sample, &pb);
                bool_included(op, in_a, in_b)
            };
            dir_included.insert((from, to), inc);
            directed.push((from, to));
        }
    }

    // Result boundary: left face included, right face excluded.
    let mut selected: Vec<(usize, usize)> = Vec::new();
    for &(from, to) in &directed {
        let left_inc = dir_included.get(&(from, to)).copied().unwrap_or(false);
        let right_inc = dir_included.get(&(to, from)).copied().unwrap_or(false);
        if left_inc && !right_inc {
            selected.push((from, to));
        }
    }
    if selected.is_empty() {
        return Vec::new();
    }

    let mut outgoing: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (idx, &(from, _)) in selected.iter().enumerate() {
        outgoing.entry(from).or_default().push(idx);
    }
    let mut used = vec![false; selected.len()];
    let mut loops: Vec<Curve> = Vec::new();

    for start in 0..selected.len() {
        if used[start] {
            continue;
        }
        let start_from = selected[start].0;
        let mut pts: Vec<Pt> = Vec::new();
        let mut cur = start;
        let mut closed = false;
        for _ in 0..=selected.len() {
            used[cur] = true;
            let (from, to) = selected[cur];
            pts.push(table.pts[from]);
            if to == start_from {
                closed = true;
                break;
            }
            let candidates: Vec<usize> = outgoing
                .get(&to)
                .map(|v| v.iter().copied().filter(|&e| !used[e]).collect())
                .unwrap_or_default();
            if candidates.is_empty() {
                break;
            }
            let head = table.pts[to];
            let tail = table.pts[from];
            let rev = (tail[1] - head[1]).atan2(tail[0] - head[0]);
            let mut best: Option<usize> = None;
            let mut best_score = f64::INFINITY;
            for cand in candidates {
                let (_, cand_to) = selected[cand];
                let cp = table.pts[cand_to];
                let ang = (cp[1] - head[1]).atan2(cp[0] - head[0]);
                let mut score = (rev - ang).rem_euclid(std::f64::consts::TAU);
                if score < 1e-12 {
                    score = std::f64::consts::TAU;
                }
                if score < best_score
                    || (score == best_score
                        && best.is_some_and(|idx| {
                            pt_cmp(cp, table.pts[selected[idx].1]) == Ordering::Less
                        }))
                {
                    best_score = score;
                    best = Some(cand);
                }
            }
            match best {
                Some(next_idx) => cur = next_idx,
                None => break,
            }
        }
        if closed && pts.len() >= 3 {
            let mut simplified = simplify_collinear(&pts);
            if simplified.len() >= 3 && signed_area(&simplified).abs() > 1e-12 {
                canonical_cycle(&mut simplified);
                loops.push(curve_from_pts(&simplified, z));
            }
        }
    }
    // Material is on the left of every selected edge: CCW outer rings and
    // CW holes. Never reverse a cycle during canonicalization. Order loops
    // by their canonical directed sequences, independent of map traversal.
    loops.sort_by(|a, b| {
        a.points
            .iter()
            .zip(&b.points)
            .map(|(a, b)| pt_cmp([a.x, a.y], [b.x, b.y]))
            .find(|v| *v != Ordering::Equal)
            .unwrap_or_else(|| a.points.len().cmp(&b.points.len()))
    });
    loops
}

// ---------------------------------------------------------------------------
// 2. Mitered 2D offset
// ---------------------------------------------------------------------------

fn line_intersection(p1: Pt, d1: Pt, p2: Pt, d2: Pt) -> Option<Pt> {
    let denom = cross2(d1, d2);
    if denom.abs() < 1e-12 {
        return None;
    }
    let t = cross2(psub(p2, p1), d2) / denom;
    Some(padd(p1, pmul(d1, t)))
}

fn right_normal(t: Pt) -> Pt {
    [t[1], -t[0]]
}
fn left_normal(t: Pt) -> Pt {
    [-t[1], t[0]]
}

/// Offset a planar curve along edge normals with miter joins. Closed
/// loops offset outward for positive `distance` (inward for negative)
/// regardless of input winding, preserving the input winding and `z`.
/// Open curves offset to the left of travel for positive distance.
/// Corners whose miter extension exceeds `miter_limit` are beveled.
pub fn curve_offset_2d_miter(curve: &Curve, distance: f64, miter_limit: f64) -> Curve {
    if curve.points.len() < 2 || !distance.is_finite() || distance == 0.0 {
        return curve.clone();
    }
    let limit = if miter_limit.is_finite() {
        miter_limit.max(1.0)
    } else {
        4.0
    };

    // Drop a duplicated closing point for closed curves.
    let mut verts: Vec<Vec3> = Vec::new();
    for &p in &curve.points {
        if !(p.x.is_finite() && p.y.is_finite() && p.z.is_finite()) {
            continue;
        }
        if let Some(last) = verts.last() {
            if last.distance(p) < 1e-12 {
                continue;
            }
        }
        verts.push(p);
    }
    if curve.closed && verts.len() > 1 {
        let first = verts[0];
        let last = *verts.last().unwrap();
        if first.distance(last) < 1e-12 {
            verts.pop();
        }
    }
    if verts.len() < 2 {
        return curve.clone();
    }

    let xy = |p: Vec3| [p.x, p.y];

    if curve.closed {
        if verts.len() < 3 {
            return curve.clone();
        }
        let signed = signed_area(&verts.iter().map(|p| xy(*p)).collect::<Vec<_>>());
        let ccw = signed >= 0.0;
        let work: Vec<Vec3> = if ccw { verts.clone() } else { verts.iter().rev().copied().collect() };
        let n = work.len();
        let mut out: Vec<Vec3> = Vec::new();
        for i in 0..n {
            let v = work[i];
            let prev = work[(i + n - 1) % n];
            let next = work[(i + 1) % n];
            let t_prev = unit_pt(psub(xy(v), xy(prev)));
            let t_next = unit_pt(psub(xy(next), xy(v)));
            let (tp, tn) = match (t_prev, t_next) {
                (Some(a), Some(b)) => (a, b),
                _ => {
                    out.push(v);
                    continue;
                }
            };
            let np = right_normal(tp);
            let nn = right_normal(tn);
            let vp = xy(v);
            let o_prev = padd(vp, pmul(np, distance));
            let o_next = padd(vp, pmul(nn, distance));
            let extension = cross2(tp, tn) * distance > 0.0;
            let miter = line_intersection(o_prev, tp, o_next, tn);
            let ratio = match miter {
                Some(m) if distance.abs() > 1e-15 => dist_pt(vp, m) / distance.abs(),
                _ => f64::INFINITY,
            };
            if extension && ratio > limit {
                out.push(Vec3::new(o_prev[0], o_prev[1], v.z));
                if dist_pt(o_prev, o_next) > 1e-12 {
                    out.push(Vec3::new(o_next[0], o_next[1], v.z));
                }
            } else if let Some(m) = miter {
                out.push(Vec3::new(m[0], m[1], v.z));
            } else {
                let mid = pmul(padd(o_prev, o_next), 0.5);
                out.push(Vec3::new(mid[0], mid[1], v.z));
            }
        }
        if !ccw {
            out.reverse();
        }
        Curve {
            points: out,
            closed: true,
            kind: curve.kind,
        }
    } else {
        let n = verts.len();
        let mut tangents: Vec<Pt> = Vec::with_capacity(n - 1);
        for i in 0..n - 1 {
            match unit_pt(psub(xy(verts[i + 1]), xy(verts[i]))) {
                Some(t) => tangents.push(t),
                None => tangents.push(tangents.last().copied().unwrap_or([1.0, 0.0])),
            }
        }
        let mut out: Vec<Vec3> = Vec::new();
        let first_n = left_normal(tangents[0]);
        let p0 = padd(xy(verts[0]), pmul(first_n, distance));
        out.push(Vec3::new(p0[0], p0[1], verts[0].z));
        for i in 1..n - 1 {
            let v = verts[i];
            let tp = tangents[i - 1];
            let tn = tangents[i];
            let vp = xy(v);
            let o_prev = padd(vp, pmul(left_normal(tp), distance));
            let o_next = padd(vp, pmul(left_normal(tn), distance));
            let extension = cross2(tp, tn) * distance < 0.0;
            let miter = line_intersection(o_prev, tp, o_next, tn);
            let ratio = match miter {
                Some(m) if distance.abs() > 1e-15 => dist_pt(vp, m) / distance.abs(),
                _ => f64::INFINITY,
            };
            if extension && ratio > limit {
                out.push(Vec3::new(o_prev[0], o_prev[1], v.z));
                if dist_pt(o_prev, o_next) > 1e-12 {
                    out.push(Vec3::new(o_next[0], o_next[1], v.z));
                }
            } else if let Some(m) = miter {
                out.push(Vec3::new(m[0], m[1], v.z));
            } else {
                let mid = pmul(padd(o_prev, o_next), 0.5);
                out.push(Vec3::new(mid[0], mid[1], v.z));
            }
        }
        let last_n = left_normal(*tangents.last().unwrap());
        let plast = padd(xy(verts[n - 1]), pmul(last_n, distance));
        out.push(Vec3::new(plast[0], plast[1], verts[n - 1].z));
        Curve {
            points: out,
            closed: false,
            kind: curve.kind,
        }
    }
}

// ---------------------------------------------------------------------------
// 3. Section properties
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SectionProperties2D {
    pub area: f64,
    pub perimeter: f64,
    pub centroid: [f64; 2],
    pub ixx: f64,
    pub iyy: f64,
    pub ixy: f64,
    pub section_modulus_x: f64,
    pub section_modulus_y: f64,
    pub rx: f64,
    pub ry: f64,
}

/// Exact Green's-theorem polygon section properties. CW and CCW input
/// give identical non-negative results.
pub fn cross_section_properties_2d(polygon: &[[f64; 2]]) -> SectionProperties2D {
    let pts = clean_2d_points(polygon);
    if pts.is_empty() {
        return SectionProperties2D {
            area: 0.0,
            perimeter: 0.0,
            centroid: [0.0, 0.0],
            ixx: 0.0,
            iyy: 0.0,
            ixy: 0.0,
            section_modulus_x: 0.0,
            section_modulus_y: 0.0,
            rx: 0.0,
            ry: 0.0,
        };
    }
    let n = pts.len();
    let mut perimeter = 0.0;
    let mut cross_sum = 0.0;
    let mut cx_sum = 0.0;
    let mut cy_sum = 0.0;
    let mut ixx_origin = 0.0;
    let mut iyy_origin = 0.0;
    let mut ixy_origin = 0.0;
    for i in 0..n {
        let p = pts[i];
        let q = pts[(i + 1) % n];
        perimeter += dist_pt(p, q);
        let cr = p[0] * q[1] - q[0] * p[1];
        cross_sum += cr;
        cx_sum += cr * (p[0] + q[0]);
        cy_sum += cr * (p[1] + q[1]);
        ixx_origin += cr * (p[1] * p[1] + p[1] * q[1] + q[1] * q[1]);
        iyy_origin += cr * (p[0] * p[0] + p[0] * q[0] + q[0] * q[0]);
        // ∫∫ xy dA via ∮ (x²y/2) dy, integrated exactly per edge.
        let dx = q[0] - p[0];
        let dy = q[1] - p[1];
        let int_x2y = p[0] * p[0] * p[1]
            + (p[0] * p[0] * dy + 2.0 * p[0] * dx * p[1]) / 2.0
            + (2.0 * p[0] * dx * dy + dx * dx * p[1]) / 3.0
            + dx * dx * dy / 4.0;
        ixy_origin += 0.5 * dy * int_x2y;
    }
    let signed_area_val = 0.5 * cross_sum;
    ixx_origin /= 12.0;
    iyy_origin /= 12.0;
    let area_abs = signed_area_val.abs();
    if area_abs < 1e-14 || n < 3 {
        let mut cx = 0.0;
        let mut cy = 0.0;
        for p in &pts {
            cx += p[0];
            cy += p[1];
        }
        let inv = 1.0 / n as f64;
        return SectionProperties2D {
            area: 0.0,
            perimeter,
            centroid: [cx * inv, cy * inv],
            ixx: 0.0,
            iyy: 0.0,
            ixy: 0.0,
            section_modulus_x: 0.0,
            section_modulus_y: 0.0,
            rx: 0.0,
            ry: 0.0,
        };
    }
    let sign = if signed_area_val < 0.0 { -1.0 } else { 1.0 };
    let centroid = [
        cx_sum / (6.0 * signed_area_val),
        cy_sum / (6.0 * signed_area_val),
    ];
    let ixx_o = ixx_origin * sign;
    let iyy_o = iyy_origin * sign;
    let ixy_o = ixy_origin * sign;
    let ixx = (ixx_o - area_abs * centroid[1] * centroid[1]).max(0.0);
    let iyy = (iyy_o - area_abs * centroid[0] * centroid[0]).max(0.0);
    let ixy = ixy_o - area_abs * centroid[0] * centroid[1];
    let mut ymax = 0.0f64;
    let mut xmax = 0.0f64;
    for p in &pts {
        ymax = ymax.max((p[1] - centroid[1]).abs());
        xmax = xmax.max((p[0] - centroid[0]).abs());
    }
    SectionProperties2D {
        area: area_abs,
        perimeter,
        centroid,
        ixx,
        iyy,
        ixy,
        section_modulus_x: if ymax > 1e-15 { ixx / ymax } else { 0.0 },
        section_modulus_y: if xmax > 1e-15 { iyy / xmax } else { 0.0 },
        rx: if area_abs > 0.0 { (ixx / area_abs).sqrt() } else { 0.0 },
        ry: if area_abs > 0.0 { (iyy / area_abs).sqrt() } else { 0.0 },
    }
}

// ---------------------------------------------------------------------------
// 4. Shadow footprints
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub struct ShadowFootprintResult {
    pub curves: Vec<Curve>,
    pub total_area: f64,
}

fn convex_hull_2d(points: &[Pt]) -> Vec<Pt> {
    let mut pts: Vec<Pt> = points.to_vec();
    pts.sort_by(|a, b| {
        a[0].partial_cmp(&b[0])
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a[1].partial_cmp(&b[1]).unwrap_or(std::cmp::Ordering::Equal))
    });
    pts.dedup_by(|a, b| dist_pt(*a, *b) < 1e-12);
    if pts.len() < 3 {
        return Vec::new();
    }
    let cross = |o: Pt, a: Pt, b: Pt| (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0]);
    let mut lower: Vec<Pt> = Vec::new();
    for &p in &pts {
        while lower.len() >= 2
            && cross(lower[lower.len() - 2], lower[lower.len() - 1], p) <= 0.0
        {
            lower.pop();
        }
        lower.push(p);
    }
    let mut upper: Vec<Pt> = Vec::new();
    for &p in pts.iter().rev() {
        while upper.len() >= 2
            && cross(upper[upper.len() - 2], upper[upper.len() - 1], p) <= 0.0
        {
            upper.pop();
        }
        upper.push(p);
    }
    lower.pop();
    upper.pop();
    lower.extend(upper);
    lower
}

/// Project every mesh vertex above `ground_z` along `-sun_dir` onto
/// `z = ground_z` and emit each mesh's convex shadow hull as a closed
/// curve at `ground_z`.
pub fn shadow_cast_polygons(
    meshes: &[TriMesh],
    sun_dir: Vec3,
    ground_z: f64,
) -> ShadowFootprintResult {
    let ground = if ground_z.is_finite() { ground_z } else { 0.0 };
    let fallback = Vec3::new(0.5, -0.5, 1.0);
    let len = sun_dir.length();
    let d = if !len.is_finite() || len < 1e-12 {
        fallback.normalize()
    } else {
        let n = sun_dir.scale(1.0 / len);
        if n.z <= 1e-6 {
            fallback.normalize()
        } else {
            n
        }
    };
    let mut curves: Vec<Curve> = Vec::new();
    let mut total_area = 0.0;
    for mesh in meshes {
        let mut projected: Vec<Pt> = Vec::new();
        for pos in &mesh.positions {
            let v = Vec3::from_f32(*pos);
            if !v.z.is_finite() || v.z <= ground {
                continue;
            }
            let t = (v.z - ground) / d.z;
            projected.push([v.x - t * d.x, v.y - t * d.y]);
        }
        if projected.len() < 3 {
            continue;
        }
        let hull = convex_hull_2d(&projected);
        if hull.len() < 3 {
            continue;
        }
        let area = signed_area(&hull).abs();
        if area < 1e-14 {
            continue;
        }
        total_area += area;
        curves.push(curve_from_pts(&hull, ground));
    }
    ShadowFootprintResult { curves, total_area }
}

// ---------------------------------------------------------------------------
// 5. Code-checked stair run
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub struct CodeStairResult {
    pub mesh: TriMesh,
    pub blondel: f64,
    pub compliant: bool,
    pub total_rise: f64,
    pub total_run: f64,
}

fn positive_or(v: f64, fallback: f64) -> f64 {
    if v.is_finite() && v > 0.0 {
        v
    } else {
        fallback
    }
}

fn point_in_tri_strict(p: Pt, a: Pt, b: Pt, c: Pt) -> bool {
    cross2(psub(b, a), psub(p, a)) > 1e-12
        && cross2(psub(c, b), psub(p, b)) > 1e-12
        && cross2(psub(a, c), psub(p, c)) > 1e-12
}

/// Ear-clipping triangulation of a simple CCW polygon in the XZ plane.
fn triangulate_profile(poly: &[Pt]) -> Vec<(usize, usize, usize)> {
    let mut idx: Vec<usize> = (0..poly.len()).collect();
    if signed_area(poly) < 0.0 {
        idx.reverse();
    }
    let mut tris: Vec<(usize, usize, usize)> = Vec::new();
    let mut guard = 0usize;
    while idx.len() > 3 {
        guard += 1;
        if guard > 100_000 + poly.len() * 4 {
            break;
        }
        let len = idx.len();
        let mut clipped = false;
        for pos in 0..len {
            let prev_i = idx[(pos + len - 1) % len];
            let cur_i = idx[pos];
            let next_i = idx[(pos + 1) % len];
            let (prev, cur, next) = (poly[prev_i], poly[cur_i], poly[next_i]);
            if cross2(psub(cur, prev), psub(next, cur)) <= 1e-12 {
                continue;
            }
            let blocked = idx.iter().any(|&other_i| {
                other_i != prev_i
                    && other_i != cur_i
                    && other_i != next_i
                    && point_in_tri_strict(poly[other_i], prev, cur, next)
            });
            if blocked {
                continue;
            }
            tris.push((prev_i, cur_i, next_i));
            idx.remove(pos);
            clipped = true;
            break;
        }
        if clipped {
            continue;
        }
        // Fallback: drop a collinear vertex, else force-clip the
        // most convex vertex so triangulation always terminates.
        let mut removed = false;
        for pos in 0..len {
            let prev = poly[idx[(pos + len - 1) % len]];
            let cur = poly[idx[pos]];
            let next = poly[idx[(pos + 1) % len]];
            let e1 = psub(cur, prev);
            let e2 = psub(next, cur);
            if cross2(e1, e2).abs() <= 1e-10 && dot2(e1, e2) > 0.0 {
                idx.remove(pos);
                removed = true;
                break;
            }
        }
        if removed {
            continue;
        }
        let mut best_pos = 0usize;
        let mut best_cross = f64::NEG_INFINITY;
        for pos in 0..len {
            let prev = poly[idx[(pos + len - 1) % len]];
            let cur = poly[idx[pos]];
            let next = poly[idx[(pos + 1) % len]];
            let cr = cross2(psub(cur, prev), psub(next, cur));
            if cr > best_cross {
                best_cross = cr;
                best_pos = pos;
            }
        }
        let prev_i = idx[(best_pos + len - 1) % len];
        let cur_i = idx[best_pos];
        let next_i = idx[(best_pos + 1) % len];
        tris.push((prev_i, cur_i, next_i));
        idx.remove(best_pos);
    }
    if idx.len() == 3 {
        tris.push((idx[0], idx[1], idx[2]));
    }
    tris
}

/// Parametric straight stair flight from the origin along +X rising
/// along +Z, `0..width` along +Y: solid treads/risers over a monolithic
/// sloped waist slab, plus an optional top landing.
pub fn code_stair_run_mesh(
    width: f64,
    rise: f64,
    tread: f64,
    steps: usize,
    landing_depth: f64,
) -> CodeStairResult {
    let w = positive_or(width, 1.2);
    let r = positive_or(rise, 0.17);
    let t = positive_or(tread, 0.29);
    let landing = if landing_depth.is_finite() && landing_depth > 0.0 {
        landing_depth
    } else {
        0.0
    };
    let blondel = 2.0 * r + t;
    let compliant = (0.10..=0.18).contains(&r)
        && t >= 0.28
        && (0.58..=0.66).contains(&blondel);
    let total_rise = steps as f64 * r;
    let total_run = steps as f64 * t + landing;
    if steps == 0 {
        let mut mesh = TriMesh::new("CodeStair");
        mesh.compute_flat_normals();
        return CodeStairResult {
            mesh,
            blondel,
            compliant,
            total_rise,
            total_run,
        };
    }

    let steps_end_x = steps as f64 * t;
    let waist = (0.20f64).min(0.85 * total_rise);
    let ground_x = (waist * t / r).min(steps_end_x);
    let under_end_z = total_rise - waist;

    // Side profile in XZ, CCW: ground, waist underside, landing end,
    // tread tops westward, first riser back to the origin.
    let mut profile: Vec<Pt> = Vec::new();
    profile.push([0.0, 0.0]);
    if ground_x > 1e-12 {
        profile.push([ground_x, 0.0]);
    }
    profile.push([steps_end_x, under_end_z]);
    if landing > 0.0 {
        profile.push([total_run, under_end_z]);
        profile.push([total_run, total_rise]);
        profile.push([steps_end_x, total_rise]);
    } else {
        profile.push([steps_end_x, total_rise]);
    }
    for i in (0..steps).rev() {
        let fi = i as f64;
        profile.push([fi * t, (fi + 1.0) * r]);
        if i > 0 {
            profile.push([fi * t, fi * r]);
        }
    }
    // Dedupe consecutive points.
    let mut clean: Vec<Pt> = Vec::new();
    for p in profile {
        if clean.last().map_or(true, |&last| dist_pt(last, p) > 1e-12) {
            clean.push(p);
        }
    }
    if clean.len() > 1 {
        let first = clean[0];
        let last = *clean.last().unwrap();
        if dist_pt(first, last) < 1e-12 {
            clean.pop();
        }
    }
    let profile = clean;

    let pt3 = |p: Pt, y: f64| Vec3::new(p[0], y, p[1]);
    let mut mesh = TriMesh::new("CodeStair");
    // Side caps (y = 0 faces -Y, y = width faces +Y).
    for &(a, b, c) in &triangulate_profile(&profile) {
        mesh.add_triangle(pt3(profile[a], 0.0), pt3(profile[b], 0.0), pt3(profile[c], 0.0));
        mesh.add_triangle(pt3(profile[a], w), pt3(profile[c], w), pt3(profile[b], w));
    }
    // Lateral faces, one quad per profile edge.
    let n = profile.len();
    for i in 0..n {
        let from = profile[i];
        let to = profile[(i + 1) % n];
        mesh.add_quad(pt3(from, 0.0), pt3(from, w), pt3(to, w), pt3(to, 0.0));
    }
    for i in 0..n {
        let from = profile[i];
        let to = profile[(i + 1) % n];
        mesh.add_edge(pt3(from, 0.0), pt3(to, 0.0));
        mesh.add_edge(pt3(from, w), pt3(to, w));
    }
    mesh.compute_flat_normals();
    CodeStairResult {
        mesh,
        blondel,
        compliant,
        total_rise,
        total_run,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mesh_watertight_diagnostics;

    fn rect(x0: f64, y0: f64, x1: f64, y1: f64, z: f64) -> Curve {
        Curve {
            points: vec![
                Vec3::new(x0, y0, z),
                Vec3::new(x1, y0, z),
                Vec3::new(x1, y1, z),
                Vec3::new(x0, y1, z),
            ],
            closed: true,
            kind: CurveKind::Polyline,
        }
    }

    fn poly_curve(pts: &[[f64; 2]], z: f64, closed: bool) -> Curve {
        Curve {
            points: pts.iter().map(|p| Vec3::new(p[0], p[1], z)).collect(),
            closed,
            kind: CurveKind::Polyline,
        }
    }

    fn curve_signed_area(c: &Curve) -> f64 {
        let pts: Vec<Pt> = c.points.iter().map(|p| [p.x, p.y]).collect();
        signed_area(&pts)
    }

    fn total_abs_area(curves: &[Curve]) -> f64 {
        curves.iter().map(|c| curve_signed_area(c).abs()).sum()
    }

    fn total_signed_area(curves: &[Curve]) -> f64 {
        curves.iter().map(curve_signed_area).sum()
    }

    fn plain_area(pts: &[[f64; 2]]) -> f64 {
        let c = poly_curve(pts, 0.0, true);
        curve_signed_area(&c).abs()
    }

    fn approx(a: f64, b: f64) {
        assert!((a - b).abs() < 1e-6, "expected {a} ~= {b}");
    }

    fn mesh_volume(mesh: &TriMesh) -> f64 {
        let mut v = 0.0;
        for tri in mesh.indices.chunks_exact(3) {
            let pa = Vec3::from_f32(mesh.positions[tri[0] as usize]);
            let pb = Vec3::from_f32(mesh.positions[tri[1] as usize]);
            let pc = Vec3::from_f32(mesh.positions[tri[2] as usize]);
            v += pa.dot(pb.cross(pc)) / 6.0;
        }
        v
    }

    fn bbox_xy(c: &Curve) -> (f64, f64, f64, f64) {
        let xs: Vec<f64> = c.points.iter().map(|p| p.x).collect();
        let ys: Vec<f64> = c.points.iter().map(|p| p.y).collect();
        (
            xs.iter().copied().fold(f64::INFINITY, f64::min),
            xs.iter().copied().fold(f64::NEG_INFINITY, f64::max),
            ys.iter().copied().fold(f64::INFINITY, f64::min),
            ys.iter().copied().fold(f64::NEG_INFINITY, f64::max),
        )
    }

    #[test]
    fn boolean_union_intersection_difference_xor_areas() {
        let a = rect(0.0, 0.0, 4.0, 4.0, 0.0);
        let b = rect(2.0, 2.0, 6.0, 6.0, 0.0);
        let union = curve_boolean_2d(&a, &b, CurveBool2DOp::Union);
        approx(total_abs_area(&union), 28.0);
        assert_eq!(union.len(), 1);
        let inter = curve_boolean_2d(&a, &b, CurveBool2DOp::Intersection);
        approx(total_abs_area(&inter), 4.0);
        approx(total_signed_area(&inter), 4.0);
        let diff = curve_boolean_2d(&a, &b, CurveBool2DOp::Difference);
        approx(total_abs_area(&diff), 12.0);
        let xor = curve_boolean_2d(&a, &b, CurveBool2DOp::Xor);
        approx(total_abs_area(&xor), 24.0);
        assert_eq!(xor.len(), 2);
        // Exact area identities.
        approx(
            total_abs_area(&union) + total_abs_area(&inter),
            plain_area(&[[0.0, 0.0], [4.0, 0.0], [4.0, 4.0], [0.0, 4.0]])
                + plain_area(&[[2.0, 2.0], [6.0, 2.0], [6.0, 6.0], [2.0, 6.0]]),
        );
        approx(
            total_abs_area(&diff),
            plain_area(&[[0.0, 0.0], [4.0, 0.0], [4.0, 4.0], [0.0, 4.0]])
                - total_abs_area(&inter),
        );
        approx(
            total_abs_area(&xor),
            total_abs_area(&union) - total_abs_area(&inter),
        );
        for c in union.iter().chain(inter.iter()).chain(diff.iter()).chain(xor.iter()) {
            assert!(c.closed);
            assert!(c.points.iter().all(|p| p.z.abs() < 1e-9));
        }
    }

    #[test]
    fn boolean_disjoint_and_containment() {
        let a = rect(0.0, 0.0, 2.0, 2.0, 0.0);
        let far = rect(5.0, 5.0, 7.0, 7.0, 0.0);
        let union = curve_boolean_2d(&a, &far, CurveBool2DOp::Union);
        assert_eq!(union.len(), 2);
        approx(total_abs_area(&union), 8.0);
        assert!(curve_boolean_2d(&a, &far, CurveBool2DOp::Intersection).is_empty());
        approx(
            total_abs_area(&curve_boolean_2d(&a, &far, CurveBool2DOp::Difference)),
            4.0,
        );

        let big = rect(0.0, 0.0, 10.0, 10.0, 0.0);
        let inner = rect(4.0, 4.0, 6.0, 6.0, 0.0);
        let union2 = curve_boolean_2d(&big, &inner, CurveBool2DOp::Union);
        assert_eq!(union2.len(), 1);
        approx(total_abs_area(&union2), 100.0);
        approx(
            total_abs_area(&curve_boolean_2d(&big, &inner, CurveBool2DOp::Intersection)),
            4.0,
        );
        let diff = curve_boolean_2d(&big, &inner, CurveBool2DOp::Difference);
        approx(total_signed_area(&diff), 96.0);
        assert_eq!(diff.len(), 2);
    }

    #[test]
    fn boolean_concave_and_cw_inputs_and_z() {
        // L-shaped concave polygon intersected with a square band.
        let l = poly_curve(
            &[[0.0, 0.0], [6.0, 0.0], [6.0, 2.0], [2.0, 2.0], [2.0, 6.0], [0.0, 6.0]],
            3.0,
            true,
        );
        let band = rect(1.0, 1.0, 5.0, 5.0, 9.0);
        let inter = curve_boolean_2d(&l, &band, CurveBool2DOp::Intersection);
        // Band ∩ L: bottom strip 4x1 (y1..2) + left strip 1x3 (y2..5) = 4+3=7.
        approx(total_abs_area(&inter), 7.0);
        assert!(inter.iter().all(|c| c.points.iter().all(|p| (p.z - 3.0).abs() < 1e-9)));

        // CW winding input normalizes to the same union.
        let cw = Curve {
            points: rect(0.0, 0.0, 4.0, 4.0, 1.0).points.into_iter().rev().collect(),
            closed: true,
            kind: CurveKind::Polyline,
        };
        let other = rect(2.0, 0.0, 6.0, 4.0, 1.0);
        let union = curve_boolean_2d(&cw, &other, CurveBool2DOp::Union);
        approx(total_abs_area(&union), 24.0);
        assert!(union[0].points.iter().all(|p| (p.z - 1.0).abs() < 1e-9));
    }

    #[test]
    fn boolean_triangle_overlap_and_touching() {
        let tri = poly_curve(&[[0.0, 0.0], [6.0, 0.0], [0.0, 6.0]], 0.0, true);
        let sq = rect(3.0, -1.0, 7.0, 7.0, 0.0);
        let inter = curve_boolean_2d(&tri, &sq, CurveBool2DOp::Intersection);
        // Triangle x>=3,y>=0,x+y<=6 is a right triangle legs 3 -> area 4.5.
        approx(total_abs_area(&inter), 4.5);

        // Squares sharing a full edge merge under union.
        let left = rect(0.0, 0.0, 2.0, 2.0, 0.0);
        let right = rect(2.0, 0.0, 4.0, 2.0, 0.0);
        let merged = curve_boolean_2d(&left, &right, CurveBool2DOp::Union);
        assert_eq!(merged.len(), 1);
        approx(total_abs_area(&merged), 8.0);
        approx(merged[0].points.len() as f64, 4.0);

        // Identical polygons: difference and xor vanish.
        assert!(curve_boolean_2d(&left, &left, CurveBool2DOp::Difference).is_empty());
        assert!(curve_boolean_2d(&left, &left, CurveBool2DOp::Xor).is_empty());
        approx(
            total_abs_area(&curve_boolean_2d(&left, &left, CurveBool2DOp::Intersection)),
            4.0,
        );
    }

    #[test]
    fn offset_closed_square_outward_and_inward() {
        let sq = rect(0.0, 0.0, 4.0, 4.0, 2.0);
        let out_curve = curve_offset_2d_miter(&sq, 0.5, 4.0);
        assert!(out_curve.closed);
        let (x0, x1, y0, y1) = bbox_xy(&out_curve);
        approx(x0, -0.5);
        approx(x1, 4.5);
        approx(y0, -0.5);
        approx(y1, 4.5);
        approx(total_abs_area(&[out_curve.clone()]), 25.0);
        assert!(out_curve.points.iter().all(|p| p.z == 2.0));

        let in_curve = curve_offset_2d_miter(&sq, -0.5, 4.0);
        let (x0, x1, y0, y1) = bbox_xy(&in_curve);
        approx(x0, 0.5);
        approx(x1, 3.5);
        approx(y0, 0.5);
        approx(y1, 3.5);
        approx(total_abs_area(&[in_curve]), 9.0);

        // Zero distance returns the input unchanged.
        let same = curve_offset_2d_miter(&sq, 0.0, 4.0);
        assert_eq!(same.points.len(), sq.points.len());
    }

    #[test]
    fn offset_cw_square_still_expands_outward() {
        let cw = Curve {
            points: rect(0.0, 0.0, 4.0, 4.0, 0.0).points.into_iter().rev().collect(),
            closed: true,
            kind: CurveKind::Polyline,
        };
        let out_curve = curve_offset_2d_miter(&cw, 0.5, 4.0);
        let (x0, x1, _, _) = bbox_xy(&out_curve);
        approx(x0, -0.5);
        approx(x1, 4.5);
        // Input winding preserved (CW -> signed area negative).
        assert!(curve_signed_area(&out_curve) < 0.0);
    }

    #[test]
    fn offset_open_polyline_goes_left() {
        let open = poly_curve(&[[0.0, 0.0], [4.0, 0.0]], 1.0, false);
        let shifted = curve_offset_2d_miter(&open, 0.5, 4.0);
        assert!(!shifted.closed);
        approx(shifted.points[0].x, 0.0);
        approx(shifted.points[0].y, 0.5);
        approx(shifted.points[1].y, 0.5);
        approx(shifted.points[0].z, 1.0);
        let right = curve_offset_2d_miter(&open, -0.5, 4.0);
        approx(right.points[0].y, -0.5);

        // Left turn trims the miter on the inside of the elbow.
        let bent = poly_curve(&[[0.0, 0.0], [4.0, 0.0], [4.0, 4.0]], 0.0, false);
        let off = curve_offset_2d_miter(&bent, 0.5, 4.0);
        assert_eq!(off.points.len(), 3);
        approx(off.points[1].x, 3.5);
        approx(off.points[1].y, 0.5);
    }

    #[test]
    fn offset_sharp_corner_bevels_with_low_miter_limit() {
        let tri = poly_curve(&[[0.0, 0.0], [10.0, 0.0], [5.0, 1.0]], 0.0, true);
        let beveled = curve_offset_2d_miter(&tri, 0.5, 1.0);
        assert!(beveled.points.len() >= 5, "points {}", beveled.points.len());
        let (x0, x1, y0, y1) = bbox_xy(&beveled);
        // Beveling keeps the acute base corners from shooting far out.
        assert!(x0 > -1.0 && x1 < 11.0, "bbox x {x0}..{x1}");
        assert!(y0 > -1.0 && y1 < 2.0, "bbox y {y0}..{y1}");
        // With a generous limit the sharp corners miter instead.
        let mitered = curve_offset_2d_miter(&tri, 0.5, 100.0);
        assert_eq!(mitered.points.len(), 3);
    }

    #[test]
    fn section_props_rectangle_exact() {
        let p = cross_section_properties_2d(&[[0.0, 0.0], [2.0, 0.0], [2.0, 4.0], [0.0, 4.0]]);
        approx(p.area, 8.0);
        approx(p.perimeter, 12.0);
        approx(p.centroid[0], 1.0);
        approx(p.centroid[1], 2.0);
        approx(p.ixx, 2.0 * 64.0 / 12.0);
        approx(p.iyy, 4.0 * 8.0 / 12.0);
        approx(p.ixy, 0.0);
        approx(p.section_modulus_x, p.ixx / 2.0);
        approx(p.section_modulus_y, p.iyy / 1.0);
        approx(p.rx, (p.ixx / p.area).sqrt());
        approx(p.ry, (p.iyy / p.area).sqrt());
    }

    #[test]
    fn section_props_cw_and_translated_match() {
        let ccw = cross_section_properties_2d(&[[1.0, 2.0], [3.0, 2.0], [3.0, 6.0], [1.0, 6.0]]);
        let cw = cross_section_properties_2d(&[[1.0, 2.0], [1.0, 6.0], [3.0, 6.0], [3.0, 2.0]]);
        for (a, b) in [
            (ccw.area, cw.area),
            (ccw.ixx, cw.ixx),
            (ccw.iyy, cw.iyy),
            (ccw.ixy, cw.ixy),
            (ccw.rx, cw.rx),
            (ccw.section_modulus_x, cw.section_modulus_x),
        ] {
            approx(a, b);
        }
        approx(ccw.centroid[0], 2.0);
        approx(ccw.centroid[1], 4.0);
        assert!(ccw.area >= 0.0 && ccw.ixx >= 0.0 && ccw.iyy >= 0.0);
    }

    #[test]
    fn section_props_right_triangle() {
        let p = cross_section_properties_2d(&[[0.0, 0.0], [4.0, 0.0], [0.0, 3.0]]);
        approx(p.area, 6.0);
        approx(p.perimeter, 12.0);
        approx(p.centroid[0], 4.0 / 3.0);
        approx(p.centroid[1], 1.0);
        approx(p.ixx, 3.0);
        approx(p.iyy, 16.0 / 3.0);
        approx(p.ixy, -2.0);
    }

    #[test]
    fn section_props_degenerate_is_zero_area() {
        let p = cross_section_properties_2d(&[[0.0, 0.0], [1.0, 1.0], [2.0, 2.0]]);
        approx(p.area, 0.0);
        approx(p.ixx, 0.0);
        let empty = cross_section_properties_2d(&[]);
        approx(empty.area, 0.0);
        approx(empty.centroid[0], 0.0);
    }

    #[test]
    fn shadow_vertical_sun_box() {
        let mesh = crate::make_box(2.0, 2.0, 4.0, Vec3::new(0.0, 0.0, 2.0));
        let res = shadow_cast_polygons(&[mesh], Vec3::unit_z(), 0.0);
        assert_eq!(res.curves.len(), 1);
        approx(res.total_area, 4.0);
        assert!(res.curves[0].closed);
        assert!(res.curves[0].points.iter().all(|p| p.z == 0.0));
        let (x0, x1, y0, y1) = bbox_xy(&res.curves[0]);
        approx(x0, -1.0);
        approx(x1, 1.0);
        approx(y0, -1.0);
        approx(y1, 1.0);
    }

    #[test]
    fn shadow_slanted_and_fallback_sun() {
        let mesh = crate::make_box(2.0, 2.0, 4.0, Vec3::new(0.0, 0.0, 2.0));
        // Slanted sun: only top vertices (z=4 > 0) cast a shifted square.
        let res = shadow_cast_polygons(&[mesh.clone()], Vec3::new(0.5, -0.5, 1.0), 0.0);
        approx(res.total_area, 4.0);
        // Shift is (-t*d.x, -t*d.y) with t = 4/d.z on the normalized dir:
        // d=(0.408,-0.408,0.816), t=4.899 -> shift (-2, +2).
        let (x0, x1, y0, y1) = bbox_xy(&res.curves[0]);
        approx(x0, -3.0);
        approx(x1, -1.0);
        approx(y0, 1.0);
        approx(y1, 3.0);
        // Horizontal sun falls back to (0.5,-0.5,1) normalized.
        let fb = shadow_cast_polygons(&[mesh.clone()], Vec3::new(1.0, 0.0, 0.0), 0.0);
        approx(fb.total_area, 4.0);
        let (fx0, fx1, fy0, _) = bbox_xy(&fb.curves[0]);
        approx(fx0, -3.0);
        approx(fx1, -1.0);
        approx(fy0, 1.0);
    }

    #[test]
    fn shadow_ground_offset_multiple_and_empty() {
        let mesh = crate::make_box(2.0, 2.0, 4.0, Vec3::new(0.0, 0.0, 2.0));
        let res = shadow_cast_polygons(&[mesh.clone(), mesh.clone()], Vec3::unit_z(), 1.0);
        assert_eq!(res.curves.len(), 2);
        approx(res.total_area, 8.0);
        assert!(res.curves.iter().all(|c| c.points.iter().all(|p| p.z == 1.0)));
        let empty = shadow_cast_polygons(&[], Vec3::unit_z(), 0.0);
        assert!(empty.curves.is_empty());
        approx(empty.total_area, 0.0);
        // Flat mesh at ground level casts nothing (z > ground required).
        let flat = shadow_cast_polygons(&[crate::make_box(2.0, 2.0, 0.0, Vec3::zero())], Vec3::unit_z(), 0.0);
        assert!(flat.curves.is_empty());
    }

    #[test]
    fn stair_defaults_compliant_and_sized() {
        let res = code_stair_run_mesh(1.2, 0.17, 0.29, 12, 1.5);
        approx(res.blondel, 0.63);
        assert!(res.compliant);
        approx(res.total_rise, 2.04);
        approx(res.total_run, 4.98);
        let m = &res.mesh;
        assert!(m.triangle_count() > 0);
        assert_eq!(m.normals.len(), m.positions.len());
        for n in &m.normals {
            let l = Vec3::from_f32(*n).length();
            assert!((l - 1.0).abs() < 1e-4, "normal length {l}");
        }
        let bbox = m.bounding_box();
        approx(bbox.min.x, 0.0);
        approx(bbox.max.x, 4.98);
        approx(bbox.min.y, 0.0);
        approx(bbox.max.y, 1.2);
        approx(bbox.max.z, 2.04);
        let vol = mesh_volume(m);
        assert!(vol > 1.0, "positive outward volume expected, got {vol}");
        assert!(mesh_watertight_diagnostics(m).is_watertight);
    }

    #[test]
    fn stair_noncompliant_and_no_landing() {
        let res = code_stair_run_mesh(1.0, 0.25, 0.20, 5, 0.0);
        approx(res.blondel, 0.70);
        assert!(!res.compliant);
        approx(res.total_rise, 1.25);
        approx(res.total_run, 1.0);
        let bbox = res.mesh.bounding_box();
        approx(bbox.max.x, 1.0);
        approx(bbox.max.z, 1.25);
        assert!(mesh_volume(&res.mesh) > 0.0);

        // Boundary-compliant values.
        let edge = code_stair_run_mesh(1.0, 0.18, 0.28, 3, 0.5);
        approx(edge.blondel, 0.64);
        assert!(edge.compliant);
        let too_steep = code_stair_run_mesh(1.0, 0.19, 0.28, 3, 0.5);
        assert!(!too_steep.compliant);
        let too_shallow_tread = code_stair_run_mesh(1.0, 0.17, 0.27, 3, 0.5);
        assert!(!too_shallow_tread.compliant);
    }

    #[test]
    fn stair_single_step_and_zero_steps() {
        let one = code_stair_run_mesh(0.9, 0.17, 0.29, 1, 0.0);
        assert!(one.mesh.triangle_count() > 0);
        approx(one.total_rise, 0.17);
        approx(one.total_run, 0.29);
        assert!(mesh_volume(&one.mesh) > 0.0);
        assert!(mesh_watertight_diagnostics(&one.mesh).is_watertight);

        let zero = code_stair_run_mesh(1.2, 0.17, 0.29, 0, 1.5);
        approx(zero.total_rise, 0.0);
        approx(zero.total_run, 1.5);
        approx(zero.blondel, 0.63);
    }
}
