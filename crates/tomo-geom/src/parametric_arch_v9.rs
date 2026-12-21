//! Parametric computational-architecture algorithms (Q-15A).
//!
//! Thirteen pure, deterministic helpers used by the Blueprint
//! `curve.voronoi_2d` / `solid.*` / `math.*` nodes: bounded Voronoi
//! diagrams, Delaunay triangulation, 3D convex hulls, diagrid frames,
//! waffle ribs, attractor fields, geodesic domes, hex grids, spiral
//! stairs, voxel remeshing, solar incidence, mesh shortest paths and
//! marching-squares isolines. Every function sanitises its inputs
//! (non-finite values, zero sizes, empty inputs) instead of panicking,
//! and returns empty geometry / curves for degenerate cases.

use std::collections::{BinaryHeap, HashMap, HashSet};
use std::cmp::Reverse;

use crate::curve::{Curve, CurveKind};
use crate::math::Vec3;
use crate::mesh::TriMesh;

const EPS: f64 = 1e-9;

fn fin(v: f64, fallback: f64) -> f64 {
    if v.is_finite() {
        v
    } else {
        fallback
    }
}

fn poly_curve(points: Vec<Vec3>, closed: bool) -> Curve {
    Curve {
        points,
        closed,
        kind: CurveKind::Polyline,
    }
}

fn mesh_pos(mesh: &TriMesh, index: usize) -> Option<Vec3> {
    mesh.positions
        .get(index)
        .map(|p| Vec3::from_f32(*p))
        .filter(|p| p.x.is_finite() && p.y.is_finite() && p.z.is_finite())
}

/// Adds an axis-aligned box (`min`..`max`) as six quad faces, outward wound.
fn add_box(mesh: &mut TriMesh, min: Vec3, max: Vec3) {
    let (x0, y0, z0) = (min.x, min.y, min.z);
    let (x1, y1, z1) = (max.x, max.y, max.z);
    let c = |x: f64, y: f64, z: f64| Vec3::new(x, y, z);
    // +Z top, -Z bottom, +Y, -Y, +X, -X (all outward).
    mesh.add_quad(c(x0, y0, z1), c(x1, y0, z1), c(x1, y1, z1), c(x0, y1, z1));
    mesh.add_quad(c(x0, y1, z0), c(x1, y1, z0), c(x1, y0, z0), c(x0, y0, z0));
    mesh.add_quad(c(x0, y1, z0), c(x0, y1, z1), c(x1, y1, z1), c(x1, y1, z0));
    mesh.add_quad(c(x0, y0, z0), c(x1, y0, z0), c(x1, y0, z1), c(x0, y0, z1));
    mesh.add_quad(c(x1, y0, z0), c(x1, y0, z1), c(x1, y1, z1), c(x1, y1, z0));
    mesh.add_quad(c(x0, y0, z0), c(x0, y1, z0), c(x0, y1, z1), c(x0, y0, z1));
}

/// Adds a capped tube of `radius` between `a` and `b` to `mesh`.
fn add_tube(mesh: &mut TriMesh, a: Vec3, b: Vec3, radius: f64, segments: usize) {
    let axis = b - a;
    if axis.length() < EPS || radius <= 0.0 {
        return;
    }
    let segs = segments.clamp(3, 16);
    let helper = if axis.normalize().dot(Vec3::unit_z()).abs() < 0.9 {
        Vec3::unit_z()
    } else {
        Vec3::unit_x()
    };
    let u = axis.cross(helper).normalize();
    let v = axis.cross(u).normalize();
    let ring = |centre: Vec3| -> Vec<Vec3> {
        (0..segs)
            .map(|i| {
                let t = 2.0 * std::f64::consts::PI * i as f64 / segs as f64;
                centre + (u.scale(t.cos()) + v.scale(t.sin())).scale(radius)
            })
            .collect()
    };
    let ra = ring(a);
    let rb = ring(b);
    for i in 0..segs {
        let j = (i + 1) % segs;
        mesh.add_quad(ra[i], rb[i], rb[j], ra[j]);
        mesh.add_triangle(a, ra[j], ra[i]);
        mesh.add_triangle(b, rb[i], rb[j]);
    }
}

// ---------------------------------------------------------------------------
// 1. Voronoi (bounded, half-plane clipping)
// ---------------------------------------------------------------------------

/// Bounded 2D Voronoi diagram: one closed polygonal cell (in the XY plane at
/// z = 0) per site, clipped to the rectangle `bounds_min`..`bounds_max`.
/// Sites outside the bounds still own the part of their cell inside the
/// rectangle; empty cells are omitted. Duplicate sites share one cell.
pub fn voronoi_cells_2d(
    sites: &[[f64; 2]],
    bounds_min: [f64; 2],
    bounds_max: [f64; 2],
) -> Vec<Curve> {
    let (x0, x1) = ordered(fin(bounds_min[0], 0.0), fin(bounds_max[0], 0.0));
    let (y0, y1) = ordered(fin(bounds_min[1], 0.0), fin(bounds_max[1], 0.0));
    if (x1 - x0).abs() < EPS || (y1 - y0).abs() < EPS {
        return Vec::new();
    }
    // Deduplicate (near-)identical sites, keeping the first occurrence.
    let mut unique: Vec<[f64; 2]> = Vec::new();
    for site in sites {
        let s = [fin(site[0], f64::NAN), fin(site[1], f64::NAN)];
        if !s[0].is_finite() || !s[1].is_finite() {
            continue;
        }
        if !unique
            .iter()
            .any(|u| (u[0] - s[0]).abs() < 1e-9 && (u[1] - s[1]).abs() < 1e-9)
        {
            unique.push(s);
        }
    }
    let mut cells = Vec::new();
    for (i, site) in unique.iter().enumerate() {
        // Start from the bounding rectangle (counter-clockwise).
        let mut poly: Vec<[f64; 2]> = vec![
            [x0, y0],
            [x1, y0],
            [x1, y1],
            [x0, y1],
        ];
        for (j, other) in unique.iter().enumerate() {
            if i == j || poly.is_empty() {
                continue;
            }
            // Keep the half-plane closer to `site` than to `other`:
            // (p - mid) . (other - site) <= 0, mid = (site + other) / 2.
            let mid = [(site[0] + other[0]) * 0.5, (site[1] + other[1]) * 0.5];
            let dir = [other[0] - site[0], other[1] - site[1]];
            let mut clipped: Vec<[f64; 2]> = Vec::new();
            let n = poly.len();
            for k in 0..n {
                let cur = poly[k];
                let prev = poly[(k + n - 1) % n];
                let d_cur = (cur[0] - mid[0]) * dir[0] + (cur[1] - mid[1]) * dir[1];
                let d_prev = (prev[0] - mid[0]) * dir[0] + (prev[1] - mid[1]) * dir[1];
                let cur_in = d_cur <= 1e-12;
                let prev_in = d_prev <= 1e-12;
                if cur_in != prev_in {
                    let t = if d_cur == d_prev {
                        0.5
                    } else {
                        (d_prev / (d_prev - d_cur)).clamp(0.0, 1.0)
                    };
                    clipped.push([
                        prev[0] + (cur[0] - prev[0]) * t,
                        prev[1] + (cur[1] - prev[1]) * t,
                    ]);
                }
                if cur_in {
                    clipped.push(cur);
                }
            }
            poly = clipped;
        }
        if poly.len() >= 3 {
            let area2 = polygon_area2(&poly);
            if area2.abs() > 1e-12 {
                let mut pts: Vec<Vec3> = poly
                    .iter()
                    .map(|p| Vec3::new(p[0], p[1], 0.0))
                    .collect();
                if area2 < 0.0 {
                    pts.reverse();
                }
                cells.push(poly_curve(pts, true));
            }
        }
    }
    cells
}

fn ordered(a: f64, b: f64) -> (f64, f64) {
    if a <= b {
        (a, b)
    } else {
        (b, a)
    }
}

fn polygon_area2(poly: &[[f64; 2]]) -> f64 {
    let mut sum = 0.0;
    for i in 0..poly.len() {
        let a = poly[i];
        let b = poly[(i + 1) % poly.len()];
        sum += a[0] * b[1] - b[0] * a[1];
    }
    sum
}

// ---------------------------------------------------------------------------
// 2. Delaunay triangulation (Bowyer-Watson)
// ---------------------------------------------------------------------------

fn circumcircle_contains(a: [f64; 2], b: [f64; 2], c: [f64; 2], p: [f64; 2]) -> bool {
    let d = 2.0
        * (a[0] * (b[1] - c[1]) + b[0] * (c[1] - a[1]) + c[0] * (a[1] - b[1]));
    if d.abs() < 1e-14 {
        return false;
    }
    let a2 = a[0] * a[0] + a[1] * a[1];
    let b2 = b[0] * b[0] + b[1] * b[1];
    let c2 = c[0] * c[0] + c[1] * c[1];
    let ux = (a2 * (b[1] - c[1]) + b2 * (c[1] - a[1]) + c2 * (a[1] - b[1])) / d;
    let uy = (a2 * (c[0] - b[0]) + b2 * (a[0] - c[0]) + c2 * (b[0] - a[0])) / d;
    let r2 = (a[0] - ux).powi(2) + (a[1] - uy).powi(2);
    let dist2 = (p[0] - ux).powi(2) + (p[1] - uy).powi(2);
    dist2 < r2 - 1e-12 * (r2 + 1.0)
}

/// Delaunay triangulation of the XY projections of `points`, returned as a
/// flat `TriMesh` (z coordinates preserved). Fewer than three distinct
/// points yield an empty mesh.
pub fn delaunay_triangulation_2d(points: &[Vec3]) -> TriMesh {
    let mut mesh = TriMesh::new("Delaunay");
    // Keep finite points, dropping exact duplicates.
    let mut pts: Vec<Vec3> = Vec::new();
    for p in points {
        if !(p.x.is_finite() && p.y.is_finite() && p.z.is_finite()) {
            continue;
        }
        if !pts.iter().any(|q| q.distance(*p) < 1e-12) {
            pts.push(*p);
        }
    }
    if pts.len() < 3 {
        return mesh;
    }
    let p2: Vec<[f64; 2]> = pts.iter().map(|p| [p.x, p.y]).collect();
    let (mut minx, mut maxx, mut miny, mut maxy) = (f64::MAX, f64::MIN, f64::MAX, f64::MIN);
    for q in &p2 {
        minx = minx.min(q[0]);
        maxx = maxx.max(q[0]);
        miny = miny.min(q[1]);
        maxy = maxy.max(q[1]);
    }
    let span = ((maxx - minx).max(maxy - miny)).max(1.0) * 20.0 + 10.0;
    let cx = (minx + maxx) * 0.5;
    let cy = (miny + maxy) * 0.5;
    // Super-triangle indices n, n+1, n+2 appended to the point list.
    let n = p2.len();
    let mut all: Vec<[f64; 2]> = p2.clone();
    all.push([cx - span, cy - span]);
    all.push([cx, cy + span]);
    all.push([cx + span, cy - span]);

    let mut triangles: Vec<[usize; 3]> = vec![[n, n + 1, n + 2]];
    for pi in 0..n {
        let p = all[pi];
        let mut bad: Vec<usize> = Vec::new();
        for (ti, tri) in triangles.iter().enumerate() {
            if circumcircle_contains(all[tri[0]], all[tri[1]], all[tri[2]], p) {
                bad.push(ti);
            }
        }
        if bad.is_empty() {
            continue;
        }
        // Boundary edges of the bad region appear exactly once.
        let mut edges: Vec<(usize, usize)> = Vec::new();
        for &ti in &bad {
            let tri = triangles[ti];
            for e in [(tri[0], tri[1]), (tri[1], tri[2]), (tri[2], tri[0])] {
                if edges.contains(&(e.1, e.0)) {
                    edges.retain(|&x| x != (e.1, e.0));
                } else {
                    edges.push(e);
                }
            }
        }
        let bad_set: HashSet<usize> = bad.iter().copied().collect();
        triangles = triangles
            .into_iter()
            .enumerate()
            .filter(|(i, _)| !bad_set.contains(i))
            .map(|(_, t)| t)
            .collect();
        for e in edges {
            triangles.push([e.0, e.1, pi]);
        }
    }
    let mut ids: HashMap<usize, u32> = HashMap::new();
    for tri in triangles {
        if tri.iter().any(|&i| i >= n) {
            continue;
        }
        let (a, b, c) = (all[tri[0]], all[tri[1]], all[tri[2]]);
        let cross = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
        if cross.abs() < 1e-14 {
            continue;
        }
        let tri = if cross < 0.0 {
            [tri[0], tri[2], tri[1]]
        } else {
            tri
        };
        let mut idx = [0u32; 3];
        for (slot, &vi) in tri.iter().enumerate() {
            let id = *ids.entry(vi).or_insert_with(|| mesh.add_vertex(pts[vi]));
            idx[slot] = id;
        }
        mesh.add_triangle_indices(idx[0], idx[1], idx[2]);
    }
    if mesh.triangle_count() > 0 {
        mesh.compute_smooth_normals();
    }
    mesh
}

// ---------------------------------------------------------------------------
// 3. 3D convex hull (brute-force facets grouped by plane)
// ---------------------------------------------------------------------------

fn plane_basis(n: Vec3) -> (Vec3, Vec3) {
    let helper = if n.dot(Vec3::unit_z()).abs() < 0.9 {
        Vec3::unit_z()
    } else {
        Vec3::unit_x()
    };
    let u = helper.cross(n).normalize();
    let v = n.cross(u);
    (u, v)
}

/// Convex hull of `points` as a closed `TriMesh`. Interior points are
/// dropped; coplanar hull faces (e.g. a cube face) become a single
/// fan-triangulated polygon so the enclosed volume is exact.
pub fn convex_hull_3d(points: &[Vec3]) -> TriMesh {
    let mut mesh = TriMesh::new("ConvexHull3D");
    let mut pts: Vec<Vec3> = Vec::new();
    for p in points {
        if !(p.x.is_finite() && p.y.is_finite() && p.z.is_finite()) {
            continue;
        }
        if !pts.iter().any(|q| q.distance(*p) < 1e-9) {
            pts.push(*p);
        }
    }
    if pts.len() < 4 {
        return mesh;
    }
    let centroid = pts.iter().fold(Vec3::zero(), |acc, p| acc + *p).scale(1.0 / pts.len() as f64);
    let scale = pts
        .iter()
        .map(|p| p.distance(centroid))
        .fold(0.0_f64, f64::max)
        .max(1.0);
    let tol = 1e-9 * scale * scale;

    // Group supporting planes: (outward unit normal, offset d = n.p, points).
    let mut planes: Vec<(Vec3, f64, Vec<Vec3>)> = Vec::new();
    for i in 0..pts.len() {
        for j in (i + 1)..pts.len() {
            for k in (j + 1)..pts.len() {
                let (a, b, c) = (pts[i], pts[j], pts[k]);
                let raw = (b - a).cross(c - a);
                if raw.length() < tol {
                    continue;
                }
                let mut outward = raw;
                let mut all_inside = true;
                for p in &pts {
                    if raw.dot(*p - a) > tol {
                        all_inside = false;
                        break;
                    }
                }
                if !all_inside {
                    // Maybe the opposite winding is the supporting one.
                    let mut flipped = true;
                    for p in &pts {
                        if raw.dot(*p - a) < -tol {
                            flipped = false;
                            break;
                        }
                    }
                    if !flipped {
                        continue;
                    }
                    outward = -raw;
                } else if raw.dot(centroid - a) > 0.0 {
                    outward = -raw;
                }
                let n = outward.normalize();
                let d = n.dot(a);
                let found = planes.iter_mut().find(|(pn, pd, _)| {
                    pn.dot(n) > 1.0 - 1e-9 && (*pd - d).abs() < 1e-7 * scale
                });
                match found {
                    Some((_, _, gp)) => {
                        for p in [a, b, c] {
                            if !gp.iter().any(|q| q.distance(p) < 1e-9) {
                                gp.push(p);
                            }
                        }
                    }
                    None => planes.push((n, d, vec![a, b, c])),
                }
            }
        }
    }

    let mut vertex_ids: HashMap<(i64, i64, i64), u32> = HashMap::new();
    let mut vertex_of = |mesh: &mut TriMesh, p: Vec3| -> u32 {
        let key = (
            (p.x * 1e7).round() as i64,
            (p.y * 1e7).round() as i64,
            (p.z * 1e7).round() as i64,
        );
        *vertex_ids.entry(key).or_insert_with(|| mesh.add_vertex(p))
    };
    for (n, _, gp) in &planes {
        if gp.len() < 3 {
            continue;
        }
        let (u, v) = plane_basis(*n);
        let mut coords: Vec<(f64, f64, usize)> =
            gp.iter().enumerate().map(|(idx, p)| (p.dot(u), p.dot(v), idx)).collect();
        coords.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
        // Andrew's monotone chain over the plane points.
        let cross2 = |o: (f64, f64), a: (f64, f64), b: (f64, f64)| {
            (a.0 - o.0) * (b.1 - o.1) - (a.1 - o.1) * (b.0 - o.0)
        };
        let mut lower: Vec<(f64, f64, usize)> = Vec::new();
        for &pt in &coords {
            while lower.len() >= 2
                && cross2(
                    (lower[lower.len() - 2].0, lower[lower.len() - 2].1),
                    (lower[lower.len() - 1].0, lower[lower.len() - 1].1),
                    (pt.0, pt.1),
                ) <= 1e-12
            {
                lower.pop();
            }
            lower.push(pt);
        }
        let mut upper: Vec<(f64, f64, usize)> = Vec::new();
        for &pt in coords.iter().rev() {
            while upper.len() >= 2
                && cross2(
                    (upper[upper.len() - 2].0, upper[upper.len() - 2].1),
                    (upper[upper.len() - 1].0, upper[upper.len() - 1].1),
                    (pt.0, pt.1),
                ) <= 1e-12
            {
                upper.pop();
            }
            upper.push(pt);
        }
        lower.pop();
        upper.pop();
        let hull: Vec<usize> = lower
            .iter()
            .chain(upper.iter())
            .map(|pt| pt.2)
            .collect();
        if hull.len() < 3 {
            continue;
        }
        let ids: Vec<u32> = hull.iter().map(|&idx| vertex_of(&mut mesh, gp[idx])).collect();
        for w in 1..(ids.len() - 1) {
            mesh.add_triangle_indices(ids[0], ids[w], ids[w + 1]);
        }
    }
    if mesh.triangle_count() > 0 {
        mesh.compute_smooth_normals();
    }
    mesh
}

// ---------------------------------------------------------------------------
// 4. Diagrid frame
// ---------------------------------------------------------------------------

/// Diagrid tower frame: a tapered cylindrical lattice from z = 0 to
/// z = `height`, radius interpolating `radius_bottom` -> `radius_top`.
/// Each cell gets both diagonals plus ring and vertical members of
/// `member_radius` (capped tubes).
pub fn diagrid_frame_mesh(
    radius_bottom: f64,
    radius_top: f64,
    height: f64,
    u_divisions: usize,
    v_divisions: usize,
    member_radius: f64,
) -> TriMesh {
    let mut mesh = TriMesh::new("DiagridFrame");
    let rb = fin(radius_bottom, 1.0).abs();
    let rt = fin(radius_top, rb).abs();
    let h = fin(height, 0.0).abs();
    let u = u_divisions.clamp(3, 128);
    let v = v_divisions.clamp(1, 128);
    let r = fin(member_radius, 0.1).abs();
    if rb < EPS && rt < EPS {
        return mesh;
    }
    let node = |i: usize, j: usize| -> Vec3 {
        let t = j as f64 / v as f64;
        let rad = rb + (rt - rb) * t;
        let theta = 2.0 * std::f64::consts::PI * (i % u) as f64 / u as f64;
        Vec3::new(rad * theta.cos(), rad * theta.sin(), h * t)
    };
    for j in 0..v {
        for i in 0..u {
            let a = node(i, j);
            let b = node(i + 1, j);
            let c = node(i + 1, j + 1);
            let d = node(i, j + 1);
            add_tube(&mut mesh, a, c, r, 6); // diagonal /
            add_tube(&mut mesh, b, d, r, 6); // diagonal \
            add_tube(&mut mesh, a, b, r, 6); // ring
            add_tube(&mut mesh, a, d, r, 6); // vertical
            if j == v - 1 {
                add_tube(&mut mesh, d, node(i + 1, v), r, 6); // top ring
            }
        }
    }
    if v == 0 {
        unreachable!()
    }
    if mesh.triangle_count() > 0 {
        mesh.compute_flat_normals();
    }
    mesh
}

// ---------------------------------------------------------------------------
// 5. Waffle ribs
// ---------------------------------------------------------------------------

/// Waffle (egg-crate) rib grid inside the bounding box of `mesh`: `nx`
/// longitudinal rib walls triangulated across the full depth at cell
/// boundaries along X, `ny` transverse walls along Y, each of the given
/// `thickness` (clamped to 90% of its cell size) and spanning the full
/// bounding-box height. Ribs sit on the cell lines 0..=nx / 0..=ny so the
/// overall bounding box matches the source mesh.
pub fn waffle_ribs_from_mesh(mesh: &TriMesh, nx: usize, ny: usize, thickness: f64) -> TriMesh {
    let mut out = TriMesh::new("WaffleRibs");
    if mesh.positions.is_empty() || nx == 0 || ny == 0 {
        return out;
    }
    let bb = mesh.bounding_box();
    if !bb.is_valid() {
        return out;
    }
    let dx = (bb.max.x - bb.min.x) / nx as f64;
    let dy = (bb.max.y - bb.min.y) / ny as f64;
    let t = fin(thickness, 0.1).abs();
    let tx = (if dx > 0.0 { (0.9 * dx).min(t) } else { 0.0 }).max(1e-4);
    let ty = (if dy > 0.0 { (0.9 * dy).min(t) } else { 0.0 }).max(1e-4);
    for i in 0..=nx {
        let cx = bb.min.x + dx * i as f64;
        // Edge ribs sit flush with the bounding box instead of
        // overhanging it by half their thickness.
        let (x_lo, x_hi) = if dx > 0.0 {
            ((cx - tx * 0.5).max(bb.min.x), (cx + tx * 0.5).min(bb.max.x))
        } else {
            (cx - tx * 0.5, cx + tx * 0.5)
        };
        add_box(
            &mut out,
            Vec3::new(x_lo, bb.min.y, bb.min.z),
            Vec3::new(x_hi, bb.max.y, bb.max.z),
        );
    }
    for j in 0..=ny {
        let cy = bb.min.y + dy * j as f64;
        let (y_lo, y_hi) = if dy > 0.0 {
            ((cy - ty * 0.5).max(bb.min.y), (cy + ty * 0.5).min(bb.max.y))
        } else {
            (cy - ty * 0.5, cy + ty * 0.5)
        };
        add_box(
            &mut out,
            Vec3::new(bb.min.x, y_lo, bb.min.z),
            Vec3::new(bb.max.x, y_hi, bb.max.z),
        );
    }
    out.compute_flat_normals();
    out
}

// ---------------------------------------------------------------------------
// 6. Attractor field
// ---------------------------------------------------------------------------

/// Smooth attractor weights for `points`: the nearest attractor distance
/// drives a smoothstep falloff from `radius`, remapped linearly into
/// `min_val..=max_val`. Points at an attractor get `max_val`, points at
/// or beyond `radius` get `min_val`, and with no attractors every point
/// gets `min_val`.
pub fn attractor_field_weights(
    points: &[Vec3],
    attractors: &[Vec3],
    radius: f64,
    min_val: f64,
    max_val: f64,
) -> Vec<f64> {
    let lo = fin(min_val, 0.0);
    let hi = fin(max_val, lo);
    let rad = fin(radius, 0.0);
    let finite_attractors: Vec<Vec3> = attractors
        .iter()
        .copied()
        .filter(|p| p.x.is_finite() && p.y.is_finite() && p.z.is_finite())
        .collect();
    points
        .iter()
        .map(|p| {
            if finite_attractors.is_empty() || !p.x.is_finite() || !p.y.is_finite() || !p.z.is_finite()
            {
                return lo;
            }
            let d = finite_attractors
                .iter()
                .map(|a| p.distance(*a))
                .fold(f64::INFINITY, f64::min);
            if !d.is_finite() {
                return lo;
            }
            let influence = if rad > EPS {
                let t = (1.0 - d / rad).clamp(0.0, 1.0);
                t * t * (3.0 - 2.0 * t)
            } else if d <= EPS {
                1.0
            } else {
                0.0
            };
            lo + (hi - lo) * influence
        })
        .collect()
}

// ---------------------------------------------------------------------------
// 7. Geodesic dome
// ---------------------------------------------------------------------------

/// Geodesic dome: an icosahedron of `radius` about `center`, each face
/// subdivided into `frequency`^2 small triangles projected to the sphere.
pub fn geodesic_dome_mesh(center: Vec3, radius: f64, frequency: usize) -> TriMesh {
    let mut mesh = TriMesh::new("GeodesicDome");
    let r = fin(radius, 0.0).abs();
    if r < EPS {
        return mesh;
    }
    let freq = frequency.clamp(1, 32);
    let phi = (1.0 + 5f64.sqrt()) * 0.5;
    let raw = [
        (-1.0, phi, 0.0),
        (1.0, phi, 0.0),
        (-1.0, -phi, 0.0),
        (1.0, -phi, 0.0),
        (0.0, -1.0, phi),
        (0.0, 1.0, phi),
        (0.0, -1.0, -phi),
        (0.0, 1.0, -phi),
        (phi, 0.0, -1.0),
        (phi, 0.0, 1.0),
        (-phi, 0.0, -1.0),
        (-phi, 0.0, 1.0),
    ];
    let verts: Vec<Vec3> = raw
        .iter()
        .map(|v| Vec3::new(v.0, v.1, v.2).normalize())
        .collect();
    let faces: [[usize; 3]; 20] = [
        [0, 11, 5],
        [0, 5, 1],
        [0, 1, 7],
        [0, 7, 10],
        [0, 10, 11],
        [1, 5, 9],
        [5, 11, 4],
        [11, 10, 2],
        [10, 7, 6],
        [7, 1, 8],
        [3, 9, 4],
        [3, 4, 2],
        [3, 2, 6],
        [3, 6, 8],
        [3, 8, 9],
        [4, 9, 5],
        [2, 4, 11],
        [6, 2, 10],
        [8, 6, 7],
        [9, 8, 1],
    ];
    let mut ids: HashMap<(i64, i64, i64), u32> = HashMap::new();
    let mut vertex_id = |mesh: &mut TriMesh, p: Vec3| -> u32 {
        let key = (
            (p.x * 1e6).round() as i64,
            (p.y * 1e6).round() as i64,
            (p.z * 1e6).round() as i64,
        );
        *ids.entry(key).or_insert_with(|| mesh.add_vertex(p))
    };
    let projected = |p: Vec3| center + p.normalize().scale(r);
    for face in faces {
        let (a, b, c) = (verts[face[0]], verts[face[1]], verts[face[2]]);
        let grid = |i: usize, j: usize| -> Vec3 {
            // i along a->b, j along a->c, in units of 1/freq.
            let u = i as f64 / freq as f64;
            let v = j as f64 / freq as f64;
            projected(a + (b - a).scale(u) + (c - a).scale(v))
        };
        for j in 0..freq {
            for i in 0..(freq - j) {
                let p00 = grid(i, j);
                let p10 = grid(i + 1, j);
                let p01 = grid(i, j + 1);
                let vis = [
                    vertex_id(&mut mesh, p00),
                    vertex_id(&mut mesh, p10),
                    vertex_id(&mut mesh, p01),
                ];
                mesh.add_triangle_indices(vis[0], vis[1], vis[2]);
                if i + j + 1 < freq {
                    let p11 = grid(i + 1, j + 1);
                    let id11 = vertex_id(&mut mesh, p11);
                    mesh.add_triangle_indices(vis[1], id11, vis[2]);
                }
            }
        }
    }
    mesh.compute_smooth_normals();
    mesh
}

// ---------------------------------------------------------------------------
// 8. Hex grid
// ---------------------------------------------------------------------------

/// Pointy-top hexagonal tiling: `cols` x `rows` closed hexagon outlines of
/// circumradius `radius` starting at `origin` (alternating columns offset
/// by half a row pitch).
pub fn hex_grid_curves(origin: Vec3, cols: usize, rows: usize, radius: f64) -> Vec<Curve> {
    let r = fin(radius, 0.0).abs();
    if r < EPS || cols == 0 || rows == 0 {
        return Vec::new();
    }
    let width = 3f64.sqrt() * r;
    let row_pitch = 1.5 * r;
    let mut curves = Vec::with_capacity(cols * rows);
    for col in 0..cols {
        for row in 0..rows {
            let cx = origin.x + col as f64 * width;
            let cy = origin.y + row as f64 * row_pitch + if col % 2 == 1 { 0.75 * r } else { 0.0 };
            let centre = Vec3::new(cx, cy, origin.z);
            let points: Vec<Vec3> = (0..6)
                .map(|i| {
                    let a = std::f64::consts::FRAC_PI_2 - (std::f64::consts::PI / 3.0) * i as f64;
                    centre + Vec3::new(r * a.cos(), r * a.sin(), 0.0)
                })
                .collect();
            curves.push(poly_curve(points, true));
        }
    }
    curves
}

// ---------------------------------------------------------------------------
// 9. Spiral stair
// ---------------------------------------------------------------------------

fn add_sector_prism(
    mesh: &mut TriMesh,
    centre: Vec3,
    inner: f64,
    outer: f64,
    a0: f64,
    a1: f64,
    z_bottom: f64,
    z_top: f64,
) {
    let span = a1 - a0;
    let subs = (span.abs() / (std::f64::consts::PI / 12.0)).ceil() as usize;
    // At least three arc segments per tread, so finer step counts
    // (smaller tread span) still produce proportionally more triangles.
    let subs = subs.clamp(3, 32);
    let pt = |rad: f64, ang: f64, z: f64| {
        centre + Vec3::new(rad * ang.cos(), rad * ang.sin(), z - centre.z)
    };
    for s in 0..subs {
        let t0 = a0 + span * s as f64 / subs as f64;
        let t1 = a0 + span * (s + 1) as f64 / subs as f64;
        let it0 = pt(inner, t0, z_top);
        let ot0 = pt(outer, t0, z_top);
        let ot1 = pt(outer, t1, z_top);
        let it1 = pt(inner, t1, z_top);
        // Top (outward +Z; reverses gracefully when span < 0 via winding of caller angles).
        if span >= 0.0 {
            mesh.add_quad(it0, ot0, ot1, it1);
        } else {
            mesh.add_quad(it0, it1, ot1, ot0);
        }
        let ib0 = pt(inner, t0, z_bottom);
        let ob0 = pt(outer, t0, z_bottom);
        let ob1 = pt(outer, t1, z_bottom);
        let ib1 = pt(inner, t1, z_bottom);
        // Bottom, outer wall, inner wall.
        if span >= 0.0 {
            mesh.add_quad(ib0, ib1, ob1, ob0);
            mesh.add_quad(ob0, ob1, ot1, ot0);
            mesh.add_quad(ib1, ib0, it0, it1);
        } else {
            mesh.add_quad(ib0, ob0, ob1, ib1);
            mesh.add_quad(ob0, ot0, ot1, ob1);
            mesh.add_quad(ib0, ib1, it1, it0);
        }
        if s == 0 {
            // Leading radial end cap.
            if span >= 0.0 {
                mesh.add_quad(ib0, ob0, ot0, it0);
            } else {
                mesh.add_quad(ib0, it0, ot0, ob0);
            }
        }
        if s == subs - 1 {
            if span >= 0.0 {
                mesh.add_quad(ob1, ib1, it1, ot1);
            } else {
                mesh.add_quad(ob1, ot1, it1, ib1);
            }
        }
    }
}

/// Spiral stair: `steps` annular tread prisms winding `turns` revolutions
/// about the vertical axis through `center`, rising from `center.z` to
/// `center.z + height`. The top tread's top surface is exactly at
/// `center.z + height`.
pub fn spiral_stair_mesh(
    center: Vec3,
    inner_radius: f64,
    outer_radius: f64,
    height: f64,
    turns: f64,
    steps: usize,
) -> TriMesh {
    let mut mesh = TriMesh::new("SpiralStair");
    let inner = fin(inner_radius, 0.0).abs();
    let outer = fin(outer_radius, inner + 1.0).abs().max(inner + EPS);
    let h = fin(height, 0.0);
    let total_turns = fin(turns, 0.0);
    let n = steps.clamp(1, 4096);
    if outer - inner < EPS {
        return mesh;
    }
    let step_angle = 2.0 * std::f64::consts::PI * total_turns / n as f64;
    let tread_span = step_angle * 0.92;
    let thickness = if n == 1 {
        h.abs() * 0.35
    } else {
        (h / n as f64).abs() * 0.45
    }
    .max(1e-3);
    for i in 0..n {
        let frac = if n == 1 { 0.0 } else { i as f64 / (n - 1) as f64 };
        let z_top = center.z + h * frac;
        let a0 = step_angle * i as f64;
        add_sector_prism(
            &mut mesh,
            center,
            inner,
            outer,
            a0,
            a0 + tread_span,
            z_top - thickness,
            z_top,
        );
    }
    mesh.compute_flat_normals();
    mesh
}

// ---------------------------------------------------------------------------
// 10. Voxel remesh (surface voxels)
// ---------------------------------------------------------------------------

/// Voxel remesh: every voxel cell of size `voxel_size` (aligned to the
/// mesh bounding-box minimum) intersected by the source surface becomes a
/// solid cube. Smaller voxels give a finer shell of cubes and more
/// triangles; larger voxels coarsen it.
pub fn mesh_voxel_remesh(mesh: &TriMesh, voxel_size: f64) -> TriMesh {
    let mut out = TriMesh::new("VoxelRemesh");
    if mesh.positions.is_empty() {
        return out;
    }
    let bb = mesh.bounding_box();
    if !bb.is_valid() {
        return out;
    }
    let diag = (bb.max - bb.min).length().max(1e-6);
    let mut voxel = fin(voxel_size, 0.0);
    if voxel <= EPS {
        voxel = diag / 16.0;
    }
    // Keep the grid bounded for very small requested voxels.
    let min_voxel = diag / 192.0;
    if voxel < min_voxel {
        voxel = min_voxel;
    }
    let origin = bb.min;
    let cell_of = |p: Vec3| -> (i32, i32, i32) {
        (
            ((p.x - origin.x) / voxel).floor() as i32,
            ((p.y - origin.y) / voxel).floor() as i32,
            ((p.z - origin.z) / voxel).floor() as i32,
        )
    };
    let mut cells: HashSet<(i32, i32, i32)> = HashSet::new();
    for tri in mesh.indices.chunks_exact(3) {
        let (Some(a), Some(b), Some(c)) = (
            mesh_pos(mesh, tri[0] as usize),
            mesh_pos(mesh, tri[1] as usize),
            mesh_pos(mesh, tri[2] as usize),
        ) else {
            continue;
        };
        cells.insert(cell_of(a));
        cells.insert(cell_of(b));
        cells.insert(cell_of(c));
        let max_edge = (a.distance(b)).max(a.distance(c)).max(b.distance(c));
        let steps = ((max_edge / (voxel * 0.5)).ceil() as i64).clamp(1, 48) as usize;
        for i in 0..=steps {
            for j in 0..=(steps - i) {
                let u = i as f64 / steps as f64;
                let v = j as f64 / steps as f64;
                let p = a + (b - a).scale(u) + (c - a).scale(v);
                cells.insert(cell_of(p));
            }
        }
    }
    let mut sorted: Vec<(i32, i32, i32)> = cells.into_iter().collect();
    sorted.sort();
    for (ix, iy, iz) in sorted {
        let min = origin
            + Vec3::new(ix as f64 * voxel, iy as f64 * voxel, iz as f64 * voxel);
        add_box(&mut out, min, min + Vec3::new(voxel, voxel, voxel));
    }
    if out.triangle_count() > 0 {
        out.compute_flat_normals();
    }
    out
}

// ---------------------------------------------------------------------------
// 11. Solar incidence
// ---------------------------------------------------------------------------

/// Per-triangle solar incidence: `max(0, face_normal . sun_dir)` with both
/// vectors normalised (0 when `sun_dir` is zero or the face is degenerate).
/// The result has one entry per triangle, in triangle order.
pub fn solar_incidence_analysis(mesh: &TriMesh, sun_dir: Vec3) -> Vec<f64> {
    let sun = sun_dir.normalize();
    mesh.indices
        .chunks_exact(3)
        .map(|tri| {
            if sun == Vec3::zero() {
                return 0.0;
            }
            let (Some(a), Some(b), Some(c)) = (
                mesh_pos(mesh, tri[0] as usize),
                mesh_pos(mesh, tri[1] as usize),
                mesh_pos(mesh, tri[2] as usize),
            ) else {
                return 0.0;
            };
            let n = (b - a).cross(c - a).normalize();
            if n == Vec3::zero() {
                0.0
            } else {
                n.dot(sun).clamp(0.0, 1.0)
            }
        })
        .collect()
}

// ---------------------------------------------------------------------------
// 12. Shortest path on mesh (Dijkstra over coincident-merged vertices)
// ---------------------------------------------------------------------------

/// Shortest path along mesh edges from vertex `start_vertex` to
/// `end_vertex` (indices into `mesh.positions`), returned as a polyline
/// curve through the path vertices. Only identical finite f32 positions
/// (with signed zeros normalized) are merged, so triangle-soup meshes
/// with shared corners still connect without bridging nearby geometry.
/// Malformed triangles, nonfinite vertices and unreachable or out-of-range
/// endpoints yield an empty curve. Equal numerical distances are resolved
/// by first source-vertex order, never a spatial tolerance.
pub fn shortest_path_on_mesh(mesh: &TriMesh, start_vertex: usize, end_vertex: usize) -> Curve {
    let empty = poly_curve(Vec::new(), false);
    if mesh.positions.is_empty()
        || start_vertex >= mesh.positions.len()
        || end_vertex >= mesh.positions.len()
        || mesh.indices.len() % 3 != 0
        || mesh.indices.iter().any(|&i| (i as usize) >= mesh.positions.len())
        || mesh.positions.iter().flatten().any(|x| !x.is_finite())
    {
        return empty;
    }
    // Canonical IDs follow the first original vertex in each exact
    // position class; hash-table iteration never determines path order.
    let mut canonical: Vec<usize> = Vec::with_capacity(mesh.positions.len());
    let mut canon_pts: Vec<Vec3> = Vec::new();
    let mut by_key: HashMap<[u32; 3], usize> = HashMap::new();
    for raw in &mesh.positions {
        let p = raw.map(|x| if x == 0.0 { 0.0 } else { x });
        let key = p.map(f32::to_bits);
        let p = Vec3::from_f32(p);
        let id = *by_key.entry(key).or_insert_with(|| {
            canon_pts.push(p);
            canon_pts.len() - 1
        });
        canonical.push(id);
    }
    let start = canonical[start_vertex];
    let goal = canonical[end_vertex];
    if start == goal {
        return poly_curve(vec![canon_pts[start]], false);
    }
    let mut adjacency: Vec<Vec<(usize, f64)>> = vec![Vec::new(); canon_pts.len()];
    let mut seen_edges: HashSet<(usize, usize)> = HashSet::new();
    for tri in mesh.indices.chunks_exact(3) {
        let ids = [
            canonical[tri[0] as usize],
            canonical[tri[1] as usize],
            canonical[tri[2] as usize],
        ];
        for (u, v) in [(ids[0], ids[1]), (ids[1], ids[2]), (ids[2], ids[0])] {
            if u == v {
                continue;
            }
            let key = if u < v { (u, v) } else { (v, u) };
            if seen_edges.insert(key) {
                let w = canon_pts[u].distance(canon_pts[v]);
                adjacency[u].push((v, w));
                adjacency[v].push((u, w));
            }
        }
    }
    let mut dist = vec![f64::INFINITY; canon_pts.len()];
    let mut prev: Vec<Option<usize>> = vec![None; canon_pts.len()];
    dist[start] = 0.0;
    // Distances ride in an `OrderedDist` wrapper so `f64` values can live
    // in a `BinaryHeap` (ordered by distance, smallest first via `Reverse`).
    let mut heap: BinaryHeap<Reverse<(OrderedDist, usize)>> = BinaryHeap::new();
    heap.push(Reverse((OrderedDist(0.0), start)));
    while let Some(Reverse((OrderedDist(d), u))) = heap.pop() {
        if d > dist[u] {
            continue;
        }
        if u == goal {
            break;
        }
        for &(v, w) in &adjacency[u] {
            let nd = d + w;
            // Equal distances retain the first predecessor reached by the
            // source-index ordered heap. No tolerance suppresses a shorter
            // valid route at small coordinate scales.
            if nd < dist[v] {
                dist[v] = nd;
                prev[v] = Some(u);
                heap.push(Reverse((OrderedDist(nd), v)));
            }
        }
    }
    if !dist[goal].is_finite() {
        return empty;
    }
    let mut path = Vec::new();
    let mut cur = Some(goal);
    while let Some(id) = cur {
        path.push(canon_pts[id]);
        if id == start {
            break;
        }
        cur = prev[id];
    }
    path.reverse();
    if path.first() != Some(&canon_pts[start]) {
        return empty;
    }
    poly_curve(path, false)
}

/// Ordered-distance wrapper so `f64` distances can live in a `BinaryHeap`.
#[derive(Debug, Clone, Copy, PartialEq)]
struct OrderedDist(f64);

impl Eq for OrderedDist {}

impl PartialOrd for OrderedDist {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for OrderedDist {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.0
            .partial_cmp(&other.0)
            .unwrap_or(std::cmp::Ordering::Equal)
    }
}

// ---------------------------------------------------------------------------
// 13. Marching squares isolines
// ---------------------------------------------------------------------------

fn lerp2(a: [f64; 2], b: [f64; 2], va: f64, vb: f64, level: f64) -> [f64; 2] {
    let denom = vb - va;
    let t = if denom.abs() < 1e-15 {
        0.5
    } else {
        ((level - va) / denom).clamp(0.0, 1.0)
    };
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
}

/// Marching-squares isolines of the row-major scalar field `values`
/// (`cols` x `rows`, row 0 at `bounds_min[1]`) at `level`, mapped into the
/// rectangle `bounds_min`..`bounds_max` (z = 0). Each contour segment is a
/// two-point open curve; ambiguous saddles are resolved by the cell centre
/// average.
pub fn marching_squares_isolines(
    values: &[f64],
    cols: usize,
    rows: usize,
    bounds_min: [f64; 2],
    bounds_max: [f64; 2],
    level: f64,
) -> Vec<Curve> {
    let mut out = Vec::new();
    if cols < 2 || rows < 2 || values.len() < 4 {
        return out;
    }
    let level = fin(level, 0.0);
    let (x0, x1) = ordered(fin(bounds_min[0], 0.0), fin(bounds_max[0], 0.0));
    let (y0, y1) = ordered(fin(bounds_min[1], 0.0), fin(bounds_max[1], 0.0));
    let at = |idx: usize| -> f64 { fin(values[idx], level - 1.0) };
    // Edge points: 0=bottom, 1=right, 2=top, 3=left.
    for row in 0..(rows - 1) {
        for col in 0..(cols - 1) {
            let i00 = row * cols + col;
            let i10 = i00 + 1;
            let i01 = i00 + cols;
            let i11 = i01 + 1;
            if i11 >= values.len() {
                continue;
            }
            let (v00, v10, v11, v01) = (at(i00), at(i10), at(i11), at(i01));
            let px = |c: usize| x0 + (x1 - x0) * c as f64 / (cols - 1) as f64;
            let py = |r: usize| y0 + (y1 - y0) * r as f64 / (rows - 1) as f64;
            let bl = [px(col), py(row)];
            let br = [px(col + 1), py(row)];
            let tr = [px(col + 1), py(row + 1)];
            let tl = [px(col), py(row + 1)];
            let edge = |e: usize| -> [f64; 2] {
                match e {
                    0 => lerp2(bl, br, v00, v10, level),
                    1 => lerp2(br, tr, v10, v11, level),
                    2 => lerp2(tl, tr, v01, v11, level),
                    _ => lerp2(bl, tl, v00, v01, level),
                }
            };
            let mut case = 0usize;
            if v00 > level {
                case |= 1;
            }
            if v10 > level {
                case |= 2;
            }
            if v11 > level {
                case |= 4;
            }
            if v01 > level {
                case |= 8;
            }
            let seg = |out: &mut Vec<Curve>, a: usize, b: usize| {
                let (pa, pb) = (edge(a), edge(b));
                out.push(poly_curve(
                    vec![
                        Vec3::new(pa[0], pa[1], 0.0),
                        Vec3::new(pb[0], pb[1], 0.0),
                    ],
                    false,
                ));
            };
            match case {
                0 | 15 => {}
                1 | 14 => seg(&mut out, 3, 0),
                2 | 13 => seg(&mut out, 0, 1),
                3 | 12 => seg(&mut out, 3, 1),
                4 | 11 => seg(&mut out, 1, 2),
                6 | 9 => seg(&mut out, 0, 2),
                7 | 8 => seg(&mut out, 3, 2),
                5 => {
                    // BL + TR above: saddle decided by the centre average.
                    if (v00 + v10 + v11 + v01) * 0.25 > level {
                        seg(&mut out, 3, 2);
                        seg(&mut out, 0, 1);
                    } else {
                        seg(&mut out, 3, 0);
                        seg(&mut out, 1, 2);
                    }
                }
                10 => {
                    // BR + TL above.
                    if (v00 + v10 + v11 + v01) * 0.25 > level {
                        seg(&mut out, 3, 0);
                        seg(&mut out, 1, 2);
                    } else {
                        seg(&mut out, 0, 1);
                        seg(&mut out, 3, 2);
                    }
                }
                _ => {}
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::curve::CurveKind;
    use crate::solid::make_box;
    use crate::solid::mesh_volume_and_area;
    use crate::solid::make_sphere;

    fn assert_valid(mesh: &TriMesh) {
        assert!(mesh.triangle_count() > 0, "expected triangles in {}", mesh.name);
        assert_eq!(mesh.indices.len() % 3, 0);
        assert!(
            mesh.indices.iter().all(|&i| (i as usize) < mesh.positions.len()),
            "index out of range in {}",
            mesh.name
        );
        assert_eq!(mesh.normals.len(), mesh.positions.len(), "normals in {}", mesh.name);
        for n in &mesh.normals {
            let len = Vec3::from_f32(*n).length();
            assert!((len - 1.0).abs() < 1e-4, "unit normal expected, got {len}");
        }
    }

    fn curve_area(curve: &Curve) -> f64 {
        let mut s = 0.0;
        let n = curve.points.len();
        if n < 3 {
            return 0.0;
        }
        for i in 0..n {
            let a = curve.points[i];
            let b = curve.points[(i + 1) % n];
            s += a.x * b.y - b.x * a.y;
        }
        s.abs() * 0.5
    }

    // ---- Voronoi -----------------------------------------------------------

    #[test]
    fn voronoi_single_site_fills_bounds() {
        let cells = voronoi_cells_2d(&[[5.0, 5.0]], [0.0, 0.0], [10.0, 10.0]);
        assert_eq!(cells.len(), 1);
        assert!(cells[0].closed);
        assert!((curve_area(&cells[0]) - 100.0).abs() < 1e-6);
    }

    #[test]
    fn voronoi_two_sites_split_in_half() {
        let cells = voronoi_cells_2d(&[[2.5, 5.0], [7.5, 5.0]], [0.0, 0.0], [10.0, 10.0]);
        assert_eq!(cells.len(), 2);
        let total: f64 = cells.iter().map(curve_area).sum();
        assert!((total - 100.0).abs() < 1e-6, "cells tile the bounds: {total}");
        for cell in &cells {
            assert!((curve_area(cell) - 50.0).abs() < 1e-6);
        }
    }

    #[test]
    fn voronoi_four_sites_quadrants() {
        let cells = voronoi_cells_2d(
            &[[2.5, 2.5], [7.5, 2.5], [7.5, 7.5], [2.5, 7.5]],
            [0.0, 0.0],
            [10.0, 10.0],
        );
        assert_eq!(cells.len(), 4);
        for cell in &cells {
            assert!((curve_area(cell) - 25.0).abs() < 1e-6);
        }
    }

    #[test]
    fn voronoi_empty_and_degenerate_bounds() {
        assert!(voronoi_cells_2d(&[], [0.0, 0.0], [10.0, 10.0]).is_empty());
        assert!(voronoi_cells_2d(&[[1.0, 1.0]], [0.0, 0.0], [0.0, 10.0]).is_empty());
        assert!(voronoi_cells_2d(&[[f64::NAN, 0.0]], [0.0, 0.0], [10.0, 10.0]).is_empty());
    }

    #[test]
    fn voronoi_duplicate_sites_share_one_cell() {
        let cells = voronoi_cells_2d(
            &[[5.0, 5.0], [5.0, 5.0], [5.0, 5.0]],
            [0.0, 0.0],
            [10.0, 10.0],
        );
        assert_eq!(cells.len(), 1);
        assert!((curve_area(&cells[0]) - 100.0).abs() < 1e-6);
    }

    #[test]
    fn voronoi_cells_stay_inside_bounds() {
        let cells = voronoi_cells_2d(
            &[[1.0, 1.0], [9.0, 2.0], [5.0, 9.0], [3.0, 4.0]],
            [0.0, 0.0],
            [10.0, 10.0],
        );
        assert_eq!(cells.len(), 4);
        for cell in &cells {
            for p in &cell.points {
                assert!(p.x >= -1e-9 && p.x <= 10.0 + 1e-9 && p.y >= -1e-9 && p.y <= 10.0 + 1e-9);
                assert_eq!(p.z, 0.0);
            }
        }
    }

    // ---- Delaunay ----------------------------------------------------------

    #[test]
    fn delaunay_single_triangle() {
        let mesh = delaunay_triangulation_2d(&[
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(4.0, 0.0, 1.0),
            Vec3::new(0.0, 3.0, 2.0),
        ]);
        assert_valid(&mesh);
        assert_eq!(mesh.triangle_count(), 1);
        let (_, area) = mesh_volume_and_area(&mesh);
        // 3D area of the (0,0,0)-(4,0,1)-(0,3,2) triangle (z preserved):
        // |(4,0,1) x (0,3,2)| / 2 = |(-3,-8,12)| / 2 = sqrt(217) / 2.
        let expected_area = 217f64.sqrt() * 0.5;
        assert!((area - expected_area).abs() < 1e-4, "area {area}");
    }

    #[test]
    fn delaunay_square_two_triangles_cover_square() {
        let mesh = delaunay_triangulation_2d(&[
            Vec3::zero(),
            Vec3::new(4.0, 0.0, 0.0),
            Vec3::new(4.0, 4.0, 0.0),
            Vec3::new(0.0, 4.0, 0.0),
        ]);
        assert_valid(&mesh);
        assert_eq!(mesh.triangle_count(), 2);
        let (_, area) = mesh_volume_and_area(&mesh);
        assert!((area - 16.0).abs() < 1e-4, "area {area}");
    }

    #[test]
    fn delaunay_grid_covers_domain() {
        let mut pts = Vec::new();
        for i in 0..4 {
            for j in 0..4 {
                pts.push(Vec3::new(i as f64 * 3.0, j as f64 * 3.0, 0.0));
            }
        }
        let mesh = delaunay_triangulation_2d(&pts);
        assert_valid(&mesh);
        let (_, area) = mesh_volume_and_area(&mesh);
        assert!((area - 81.0).abs() < 1e-3, "grid area {area}");
        assert_eq!(mesh.vertex_count(), 16);
    }

    #[test]
    fn delaunay_too_few_points_empty() {
        assert_eq!(delaunay_triangulation_2d(&[]).triangle_count(), 0);
        assert_eq!(
            delaunay_triangulation_2d(&[Vec3::zero(), Vec3::unit_x()]).triangle_count(),
            0
        );
    }

    #[test]
    fn delaunay_preserves_z_and_ignores_nonfinite() {
        let mesh = delaunay_triangulation_2d(&[
            Vec3::new(0.0, 0.0, 7.0),
            Vec3::new(4.0, 0.0, -2.0),
            Vec3::new(0.0, 4.0, 3.0),
            Vec3::new(f64::INFINITY, 0.0, 0.0),
        ]);
        assert_eq!(mesh.triangle_count(), 1);
        assert!(mesh.positions.iter().any(|p| p[2] == 7.0));
    }

    // ---- Convex hull -------------------------------------------------------

    fn cube_corners(half: f64) -> Vec<Vec3> {
        let mut v = Vec::new();
        for x in [-half, half] {
            for y in [-half, half] {
                for z in [-half, half] {
                    v.push(Vec3::new(x, y, z));
                }
            }
        }
        v
    }

    #[test]
    fn convex_hull_cube_volume_exact() {
        let mesh = convex_hull_3d(&cube_corners(1.0));
        assert_valid(&mesh);
        let (volume, _) = mesh_volume_and_area(&mesh);
        assert!((volume - 8.0).abs() < 1e-4, "cube volume {volume}");
    }

    #[test]
    fn convex_hull_tetrahedron_volume() {
        let pts = vec![
            Vec3::zero(),
            Vec3::new(3.0, 0.0, 0.0),
            Vec3::new(0.0, 3.0, 0.0),
            Vec3::new(0.0, 0.0, 3.0),
        ];
        let mesh = convex_hull_3d(&pts);
        assert_valid(&mesh);
        let (volume, _) = mesh_volume_and_area(&mesh);
        assert!((volume - 4.5).abs() < 1e-4, "tetra volume {volume}");
    }

    #[test]
    fn convex_hull_ignores_interior_and_edge_points() {
        let mut pts = cube_corners(2.0);
        pts.push(Vec3::zero());
        pts.push(Vec3::new(2.0, 0.0, 0.0));
        pts.push(Vec3::new(0.0, 0.0, 2.0));
        let mesh = convex_hull_3d(&pts);
        let (volume, _) = mesh_volume_and_area(&mesh);
        assert!((volume - 64.0).abs() < 1e-3, "volume {volume}");
    }

    #[test]
    fn convex_hull_too_few_points_empty() {
        assert_eq!(convex_hull_3d(&[]).triangle_count(), 0);
        assert_eq!(
            convex_hull_3d(&[Vec3::zero(), Vec3::unit_x(), Vec3::unit_y()]).triangle_count(),
            0
        );
    }

    #[test]
    fn convex_hull_octahedron_volume() {
        let pts = vec![
            Vec3::new(2.0, 0.0, 0.0),
            Vec3::new(-2.0, 0.0, 0.0),
            Vec3::new(0.0, 2.0, 0.0),
            Vec3::new(0.0, -2.0, 0.0),
            Vec3::new(0.0, 0.0, 2.0),
            Vec3::new(0.0, 0.0, -2.0),
        ];
        let mesh = convex_hull_3d(&pts);
        assert_valid(&mesh);
        let (volume, _) = mesh_volume_and_area(&mesh);
        assert!((volume - 32.0 / 3.0).abs() < 1e-3, "octa volume {volume}");
    }

    // ---- Diagrid -----------------------------------------------------------

    #[test]
    fn diagrid_builds_and_spans_height() {
        let mesh = diagrid_frame_mesh(8.0, 5.0, 20.0, 12, 6, 0.18);
        assert_valid(&mesh);
        let bb = mesh.bounding_box();
        assert!((bb.max.z - 20.0).abs() < 0.5, "top z {}", bb.max.z);
        assert!(bb.min.z.abs() < 0.5, "base z {}", bb.min.z);
        assert!(bb.max.x > 7.0, "bottom radius reached: {}", bb.max.x);
    }

    #[test]
    fn diagrid_more_divisions_more_triangles() {
        let coarse = diagrid_frame_mesh(6.0, 6.0, 12.0, 6, 3, 0.2);
        let fine = diagrid_frame_mesh(6.0, 6.0, 12.0, 12, 6, 0.2);
        assert!(fine.triangle_count() > coarse.triangle_count() * 2);
    }

    #[test]
    fn diagrid_zero_radius_empty() {
        assert_eq!(diagrid_frame_mesh(0.0, 0.0, 10.0, 8, 4, 0.2).triangle_count(), 0);
    }

    #[test]
    fn diagrid_clamps_tiny_divisions() {
        let mesh = diagrid_frame_mesh(3.0, 3.0, 4.0, 0, 0, 0.2);
        assert!(mesh.triangle_count() > 0);
    }

    // ---- Waffle ribs -------------------------------------------------------

    #[test]
    fn waffle_ribs_match_source_bounds() {
        let src = make_box(10.0, 8.0, 4.0, Vec3::zero());
        let ribs = waffle_ribs_from_mesh(&src, 4, 3, 0.2);
        assert_valid(&ribs);
        let bb = ribs.bounding_box();
        let sb = src.bounding_box();
        assert!((bb.min.x - sb.min.x).abs() < 1e-4);
        assert!((bb.max.x - sb.max.x).abs() < 1e-4);
        assert!((bb.min.y - sb.min.y).abs() < 1e-4);
        assert!((bb.max.z - sb.max.z).abs() < 1e-4);
    }

    #[test]
    fn waffle_ribs_more_cells_more_triangles() {
        let src = make_box(10.0, 10.0, 3.0, Vec3::zero());
        let a = waffle_ribs_from_mesh(&src, 2, 2, 0.2);
        let b = waffle_ribs_from_mesh(&src, 6, 6, 0.2);
        assert!(b.triangle_count() > a.triangle_count());
    }

    #[test]
    fn waffle_ribs_empty_source_empty() {
        assert_eq!(
            waffle_ribs_from_mesh(&TriMesh::new(""), 4, 4, 0.2).triangle_count(),
            0
        );
        assert_eq!(
            waffle_ribs_from_mesh(&make_box(2.0, 2.0, 2.0, Vec3::zero()), 0, 4, 0.2)
                .triangle_count(),
            0
        );
    }

    #[test]
    fn waffle_ribs_thickness_clamped_to_cell() {
        let src = make_box(4.0, 4.0, 2.0, Vec3::zero());
        let ribs = waffle_ribs_from_mesh(&src, 4, 4, 50.0);
        assert_valid(&ribs);
        let bb = ribs.bounding_box();
        assert!((bb.max.x - bb.min.x - 4.0).abs() < 1e-4, "oversized thickness clamped");
    }

    // ---- Attractor field ---------------------------------------------------

    #[test]
    fn attractor_at_point_gets_max() {
        let w = attractor_field_weights(
            &[Vec3::zero()],
            &[Vec3::zero()],
            5.0,
            0.0,
            1.0,
        );
        assert_eq!(w.len(), 1);
        assert!((w[0] - 1.0).abs() < 1e-9);
    }

    #[test]
    fn attractor_far_point_gets_min() {
        let w = attractor_field_weights(
            &[Vec3::new(100.0, 0.0, 0.0)],
            &[Vec3::zero()],
            5.0,
            0.25,
            0.75,
        );
        assert!((w[0] - 0.25).abs() < 1e-9);
    }

    #[test]
    fn attractor_no_attractors_all_min() {
        let w = attractor_field_weights(&[Vec3::zero(), Vec3::unit_x()], &[], 5.0, 0.3, 0.9);
        assert_eq!(w, vec![0.3, 0.3]);
    }

    #[test]
    fn attractor_interpolates_smoothly_and_nearest_wins() {
        let pts = vec![Vec3::new(1.0, 0.0, 0.0), Vec3::new(2.5, 0.0, 0.0)];
        let w = attractor_field_weights(&pts, &[Vec3::zero(), Vec3::new(3.0, 0.0, 0.0)], 5.0, 0.0, 2.0);
        // Nearest-attractor distances are 1.0 (point 0) and 0.5 (point 1,
        // to the second attractor), so point 1 weighs more.
        assert!(w[1] > w[0], "closer to an attractor weighs more: {w:?}");
        assert!(w[1] > 1.0, "second point is near the second attractor: {w:?}");
        assert!(w.iter().all(|v| v.is_finite()));
    }

    #[test]
    fn attractor_zero_radius_binary() {
        let w = attractor_field_weights(
            &[Vec3::zero(), Vec3::unit_x()],
            &[Vec3::zero()],
            0.0,
            0.0,
            1.0,
        );
        assert_eq!(w, vec![1.0, 0.0]);
    }

    #[test]
    fn attractor_empty_points_empty_result() {
        assert!(attractor_field_weights(&[], &[Vec3::zero()], 5.0, 0.0, 1.0).is_empty());
    }

    // ---- Geodesic dome -----------------------------------------------------

    #[test]
    fn geodesic_dome_frequency_one_is_icosahedron() {
        let mesh = geodesic_dome_mesh(Vec3::zero(), 5.0, 1);
        assert_valid(&mesh);
        assert_eq!(mesh.triangle_count(), 20);
        for p in &mesh.positions {
            let v = Vec3::from_f32(*p);
            assert!((v.length() - 5.0).abs() < 1e-4, "vertex on sphere: {}", v.length());
        }
    }

    #[test]
    fn geodesic_dome_higher_frequency_more_triangles() {
        let a = geodesic_dome_mesh(Vec3::zero(), 4.0, 2);
        let b = geodesic_dome_mesh(Vec3::zero(), 4.0, 4);
        assert_eq!(a.triangle_count(), 80);
        assert_eq!(b.triangle_count(), 320);
    }

    #[test]
    fn geodesic_dome_centred_and_sized() {
        let mesh = geodesic_dome_mesh(Vec3::new(1.0, 2.0, 3.0), 2.0, 3);
        assert_valid(&mesh);
        let bb = mesh.bounding_box();
        assert!((bb.max.x - 3.0).abs() < 0.05 && (bb.min.x + 1.0).abs() < 0.05);
        assert!((bb.max.z - 5.0).abs() < 0.05);
        let (volume, _) = mesh_volume_and_area(&mesh);
        assert!(volume > 30.0, "dome volume {volume}");
    }

    #[test]
    fn geodesic_dome_zero_frequency_clamps() {
        assert_eq!(geodesic_dome_mesh(Vec3::zero(), 1.0, 0).triangle_count(), 20);
        assert_eq!(geodesic_dome_mesh(Vec3::zero(), 0.0, 3).triangle_count(), 0);
    }

    // ---- Hex grid ----------------------------------------------------------

    #[test]
    fn hex_grid_counts_and_closed() {
        let curves = hex_grid_curves(Vec3::zero(), 3, 2, 1.0);
        assert_eq!(curves.len(), 6);
        for c in &curves {
            assert!(c.closed);
            assert_eq!(c.points.len(), 6);
            assert_eq!(c.kind, CurveKind::Polyline);
        }
    }

    #[test]
    fn hex_grid_vertex_radius_and_spacing() {
        let curves = hex_grid_curves(Vec3::new(10.0, 20.0, 5.0), 2, 1, 2.0);
        let c = &curves[0];
        let centre = c.centroid();
        for p in &c.points {
            assert!((p.distance(centre) - 2.0).abs() < 1e-9, "hex vertex radius");
            assert_eq!(p.z, 5.0);
        }
        let second_centre = curves[1].centroid();
        let expected_dx = 3f64.sqrt() * 2.0;
        assert!((second_centre.x - centre.x - expected_dx).abs() < 1e-9);
    }

    #[test]
    fn hex_grid_empty_cases() {
        assert!(hex_grid_curves(Vec3::zero(), 0, 3, 1.0).is_empty());
        assert!(hex_grid_curves(Vec3::zero(), 3, 0, 1.0).is_empty());
        assert!(hex_grid_curves(Vec3::zero(), 3, 3, 0.0).is_empty());
    }

    // ---- Spiral stair --------------------------------------------------------

    #[test]
    fn spiral_stair_builds_and_rises() {
        let mesh = spiral_stair_mesh(Vec3::zero(), 1.5, 4.0, 6.0, 1.5, 24);
        assert_valid(&mesh);
        let bb = mesh.bounding_box();
        assert!((bb.max.z - 6.0).abs() < 1e-4, "top tread at height: {}", bb.max.z);
        assert!(bb.max.x > 3.5 && bb.max.y > 3.5, "outer radius reached: {bb:?}");
    }

    #[test]
    fn spiral_stair_more_steps_more_triangles() {
        let a = spiral_stair_mesh(Vec3::zero(), 1.0, 3.0, 4.0, 1.0, 8);
        let b = spiral_stair_mesh(Vec3::zero(), 1.0, 3.0, 4.0, 1.0, 32);
        assert!(b.triangle_count() > a.triangle_count() * 2);
    }

    #[test]
    fn spiral_stair_inner_hole_respected() {
        let mesh = spiral_stair_mesh(Vec3::zero(), 2.0, 4.0, 5.0, 1.0, 16);
        assert_valid(&mesh);
        for p in &mesh.positions {
            let v = Vec3::from_f32(*p);
            let radial = (v.x * v.x + v.y * v.y).sqrt();
            assert!(radial >= 2.0 - 1e-3, "no geometry inside inner radius: {radial}");
        }
    }

    #[test]
    fn spiral_stair_zero_steps_clamps_to_one_tread() {
        let mesh = spiral_stair_mesh(Vec3::zero(), 1.0, 3.0, 4.0, 1.0, 0);
        assert!(mesh.triangle_count() > 0);
    }

    // ---- Voxel remesh --------------------------------------------------------

    #[test]
    fn voxel_remesh_builds_shell() {
        let src = make_box(4.0, 4.0, 4.0, Vec3::zero());
        let out = mesh_voxel_remesh(&src, 1.0);
        assert_valid(&out);
        let bb = out.bounding_box();
        assert!((bb.max.x - bb.min.x - 4.0).abs() < 1.01, "voxel shell spans box: {bb:?}");
    }

    #[test]
    fn voxel_remesh_finer_is_more_triangles() {
        let src = make_sphere(3.0, 16, 10, Vec3::zero());
        let coarse = mesh_voxel_remesh(&src, 1.5);
        let fine = mesh_voxel_remesh(&src, 0.5);
        assert_valid(&coarse);
        assert_valid(&fine);
        assert!(fine.triangle_count() > coarse.triangle_count(), "finer voxel => more cubes");
    }

    #[test]
    fn voxel_remesh_empty_mesh_empty() {
        assert_eq!(mesh_voxel_remesh(&TriMesh::new(""), 1.0).triangle_count(), 0);
    }

    #[test]
    fn voxel_remesh_nonpositive_size_falls_back() {
        let src = make_box(2.0, 2.0, 2.0, Vec3::zero());
        assert!(mesh_voxel_remesh(&src, 0.0).triangle_count() > 0);
        assert!(mesh_voxel_remesh(&src, -1.0).triangle_count() > 0);
    }

    // ---- Solar incidence -----------------------------------------------------

    #[test]
    fn solar_incidence_top_face_facing_sun() {
        let mesh = make_box(2.0, 2.0, 2.0, Vec3::zero());
        let w = solar_incidence_analysis(&mesh, Vec3::new(0.0, 0.0, 1.0));
        assert_eq!(w.len(), mesh.triangle_count());
        let top: Vec<f64> = w.iter().copied().filter(|v| *v > 0.99).collect();
        assert_eq!(top.len(), 2, "two top triangles face +Z fully");
        assert!(w.iter().all(|v| (0.0..=1.0).contains(v)));
    }

    #[test]
    fn solar_incidence_side_faces_partial() {
        let mesh = make_box(2.0, 2.0, 2.0, Vec3::zero());
        let w = solar_incidence_analysis(&mesh, Vec3::new(1.0, 0.0, 1.0));
        let expected = (0.5f64).sqrt();
        assert!(w.iter().any(|v| (v - expected).abs() < 1e-4), "45-degree faces: {w:?}");
    }

    #[test]
    fn solar_incidence_zero_sun_all_zero() {
        let mesh = make_box(2.0, 2.0, 2.0, Vec3::zero());
        let w = solar_incidence_analysis(&mesh, Vec3::zero());
        assert!(w.iter().all(|v| *v == 0.0));
        assert!(solar_incidence_analysis(&TriMesh::new(""), Vec3::unit_z()).is_empty());
    }

    #[test]
    fn solar_incidence_sphere_average_positive() {
        let mesh = make_sphere(2.0, 20, 12, Vec3::zero());
        let w = solar_incidence_analysis(&mesh, Vec3::unit_z());
        assert_eq!(w.len(), mesh.triangle_count());
        let mean: f64 = w.iter().sum::<f64>() / w.len() as f64;
        assert!(mean > 0.2 && mean < 0.8, "sphere mean incidence {mean}");
    }

    // ---- Shortest path --------------------------------------------------------

    #[test]
    fn shortest_path_straight_edge() {
        let mesh = geodesic_dome_mesh(Vec3::zero(), 3.0, 2);
        let path = shortest_path_on_mesh(&mesh, 0, 1);
        assert!(path.points.len() >= 2);
        assert_eq!(path.points[0], Vec3::from_f32(mesh.positions[0]));
        assert_eq!(*path.points.last().unwrap(), Vec3::from_f32(mesh.positions[1]));
        assert!(!path.closed);
    }

    #[test]
    fn shortest_path_same_vertex_single_point() {
        let mesh = make_box(2.0, 2.0, 2.0, Vec3::zero());
        let path = shortest_path_on_mesh(&mesh, 3, 3);
        assert_eq!(path.points.len(), 1);
    }

    #[test]
    fn shortest_path_out_of_range_empty() {
        let mesh = make_box(2.0, 2.0, 2.0, Vec3::zero());
        assert!(shortest_path_on_mesh(&mesh, 0, 999).points.is_empty());
        assert!(shortest_path_on_mesh(&mesh, 999, 0).points.is_empty());
        assert!(shortest_path_on_mesh(&TriMesh::new(""), 0, 1).points.is_empty());
    }

    #[test]
    fn shortest_path_is_a_valid_edge_chain() {
        let mesh = make_sphere(3.0, 12, 8, Vec3::zero());
        let path = shortest_path_on_mesh(&mesh, 0, 20);
        assert!(path.points.len() >= 2);
        for w in path.points.windows(2) {
            assert!(w[0].distance(w[1]) > 0.0);
            assert!(w[0].distance(w[1]) < 3.0, "consecutive path vertices share an edge");
        }
    }

    #[test]
    fn shortest_path_box_connects_coincident_vertices() {
        // make_box duplicates corners per face; merging must still connect.
        let mesh = make_box(2.0, 2.0, 2.0, Vec3::zero());
        let path = shortest_path_on_mesh(&mesh, 0, 23);
        assert!(path.points.len() >= 2, "opposite box corners connect");
    }

    #[test]
    fn shortest_path_rejects_malformed_direct_input_before_fast_paths() {
        let mut mesh = make_box(2.0, 2.0, 2.0, Vec3::zero());
        mesh.indices[0] = u32::MAX;
        assert!(shortest_path_on_mesh(&mesh, 0, 1).points.is_empty());
        assert!(shortest_path_on_mesh(&mesh, 0, 0).points.is_empty());
        let mut mesh = make_box(2.0, 2.0, 2.0, Vec3::zero());
        mesh.indices.pop();
        assert!(shortest_path_on_mesh(&mesh, 0, 1).points.is_empty());
        let mut mesh = make_box(2.0, 2.0, 2.0, Vec3::zero());
        for x in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            mesh.positions[0][0] = x;
            assert!(shortest_path_on_mesh(&mesh, 1, 2).points.is_empty());
        }
    }

    #[test]
    fn shortest_path_never_welds_nearby_distinct_triangles() {
        let mut mesh = TriMesh::new("two disjoint nearby triangles");
        mesh.positions = vec![
            [0.,0.,0.], [1.,0.,0.], [0.,1.,0.],
            [0.,0.,0.000001], [1.,0.,0.000001], [0.,1.,0.000001],
        ];
        mesh.indices = vec![0,1,2,3,4,5];
        assert!(shortest_path_on_mesh(&mesh, 0, 3).points.is_empty());
        assert!(shortest_path_on_mesh(&mesh, 1, 4).points.is_empty());
        // Exact duplicate coordinates, including differing signs of zero,
        // legitimately share a source position.
        mesh.positions[3] = [-0.,0.,-0.];
        let c = shortest_path_on_mesh(&mesh, 1, 4);
        assert_eq!(c.points, vec![
            Vec3::from_f32(mesh.positions[1]), Vec3::zero(),
            Vec3::from_f32(mesh.positions[4]),
        ]);
    }

    #[test]
    fn shortest_path_tiny_edges_and_source_order_ties_remain_distinct() {
        let mut mesh = TriMesh::new("two equal routes");
        mesh.positions = vec![[0.,0.,0.],[1.,1.,0.],[1.,-1.,0.],[2.,0.,0.]];
        mesh.indices = vec![0,2,1,1,2,3];
        let expected = vec![Vec3::zero(),Vec3::new(1.,1.,0.),Vec3::new(2.,0.,0.)];
        assert_eq!(shortest_path_on_mesh(&mesh,0,3).points,expected);
        mesh.indices = vec![1,2,3,0,2,1];
        assert_eq!(shortest_path_on_mesh(&mesh,0,3).points,expected);
        // With distinct tiny f32 positions the path cannot collapse to
        // the single vertex previously produced by 1e-5 grid welding.
        for p in &mut mesh.positions {
            for x in p { *x *= 1e-15; }
        }
        let c = shortest_path_on_mesh(&mesh,0,3);
        assert_eq!(c.points.len(),3);
        assert_eq!(c.points[1],Vec3::from_f32(mesh.positions[1]));
        assert!(c.points.windows(2).all(|w|w[0].distance(w[1])>0.));
    }

    #[test]
    fn shortest_path_large_finite_positions_do_not_saturate_grid_keys() {
        let mut mesh = TriMesh::new("large finite triangle");
        mesh.positions = vec![[f32::MAX,0.,0.],[f32::MAX,f32::MAX,0.],[f32::MAX,0.,f32::MAX]];
        mesh.indices = vec![0,1,2];
        let c = shortest_path_on_mesh(&mesh,0,1);
        assert_eq!(c.points,vec![Vec3::from_f32(mesh.positions[0]),Vec3::from_f32(mesh.positions[1])]);
        assert!(c.points[0].distance(c.points[1]).is_finite());
    }

    // ---- Marching squares -----------------------------------------------------

    fn radial_field(cols: usize, rows: usize) -> Vec<f64> {
        // values peak at the centre of the grid.
        let mut v = Vec::new();
        for r in 0..rows {
            for c in 0..cols {
                let dx = c as f64 - (cols - 1) as f64 * 0.5;
                let dy = r as f64 - (rows - 1) as f64 * 0.5;
                v.push((-((dx * dx + dy * dy) / 8.0)).exp());
            }
        }
        v
    }

    #[test]
    fn isolines_radial_field_has_loop_segments() {
        let values = radial_field(15, 15);
        let lines = marching_squares_isolines(&values, 15, 15, [0.0, 0.0], [14.0, 14.0], 0.5);
        assert!(lines.len() >= 8, "loop segments: {}", lines.len());
        for line in &lines {
            assert_eq!(line.points.len(), 2);
            for p in &line.points {
                assert!(p.x >= 0.0 && p.x <= 14.0 && p.y >= 0.0 && p.y <= 14.0);
            }
        }
    }

    #[test]
    fn isolines_plane_field_straight_line() {
        // values = x fraction: the 0.5 isoline is the vertical line x = 5.
        let mut values = Vec::new();
        for _ in 0..5 {
            for c in 0..11 {
                values.push(c as f64 / 10.0);
            }
        }
        let lines = marching_squares_isolines(&values, 11, 5, [0.0, 0.0], [10.0, 10.0], 0.5);
        assert!(!lines.is_empty());
        for line in &lines {
            for p in &line.points {
                assert!((p.x - 5.0).abs() < 1e-6, "on the x=5 isoline: {p:?}");
            }
        }
    }

    #[test]
    fn isolines_constant_field_empty() {
        let values = vec![0.25; 25];
        assert!(marching_squares_isolines(&values, 5, 5, [0.0, 0.0], [4.0, 4.0], 0.5).is_empty());
        let high = vec![0.9; 25];
        assert!(marching_squares_isolines(&high, 5, 5, [0.0, 0.0], [4.0, 4.0], 0.5).is_empty());
    }

    #[test]
    fn isolines_degenerate_inputs_empty() {
        assert!(marching_squares_isolines(&[], 0, 0, [0.0, 0.0], [1.0, 1.0], 0.5).is_empty());
        assert!(marching_squares_isolines(&[1.0, 2.0], 2, 2, [0.0, 0.0], [1.0, 1.0], 0.5).is_empty());
        assert!(marching_squares_isolines(&[1.0; 4], 1, 4, [0.0, 0.0], [1.0, 1.0], 0.5).is_empty());
    }

    #[test]
    fn isolines_bounds_mapping() {
        // Single bump: isoline points must lie inside the mapped rectangle.
        let values = radial_field(9, 9);
        let lines = marching_squares_isolines(&values, 9, 9, [-10.0, 20.0], [30.0, 60.0], 0.4);
        assert!(!lines.is_empty());
        for line in &lines {
            for p in &line.points {
                assert!(p.x >= -10.0 && p.x <= 30.0 && p.y >= 20.0 && p.y <= 60.0);
                assert_eq!(p.z, 0.0);
            }
        }
    }
}
