//! Pure-Rust NURBS surface-surface intersection (SSI), developable
//! unrolling into a planar NURBS surface, and NURBS contouring.
//!
//! SSI and contouring both reduce to marching squares over a sampled
//! scalar field on the first surface: for SSI the field is the signed
//! distance to the second surface, for contouring it is the signed
//! distance to a family of parallel planes. Edge crossings are refined
//! in parameter space (SSI crossings are then polished by alternating
//! closest-point projection onto both surfaces) and linked into chains
//! that are interpolated as NURBS curves lying on the surface(s).
//!
//! Unrolling lays the sampled grid out in the plane by rigidly
//! unfolding its triangulation triangle by triangle (BFS over shared
//! edges, each triangle keeping its 3D edge lengths), then rebuilds
//! the laid-out grid as a degree-1 planar NURBS surface on `z = 0`,
//! reporting the relative area distortion.

use std::collections::{HashMap, HashSet, VecDeque};

use openrhino_geom::Vec3;

use crate::curve::{ControlPoint, NurbsCurve};
use crate::surface::NurbsSurface;
use crate::{NurbsError, NurbsResult};

fn invalid(message: impl Into<String>) -> NurbsError {
    NurbsError::Invalid(message.into())
}

fn finite_vec(v: Vec3) -> bool {
    v.x.is_finite() && v.y.is_finite() && v.z.is_finite()
}

fn validate_surface(surface: &NurbsSurface, what: &str) -> NurbsResult<()> {
    if surface.control_points.is_empty() || surface.num_u == 0 || surface.num_v == 0 {
        return Err(invalid(format!("{what} surface is empty")));
    }
    let (u0, u1) = surface.domain_u();
    let (v0, v1) = surface.domain_v();
    if !(u1 > u0) || !(v1 > v0) {
        return Err(invalid(format!("{what} surface has a degenerate domain")));
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Closest point on a surface (coarse seed + Gauss-Newton refinement)
// ---------------------------------------------------------------------------

struct SeedGrid {
    samples: Vec<(f64, f64, Vec3)>,
}

impl SeedGrid {
    fn build(surface: &NurbsSurface, steps: usize) -> Self {
        let (u0, u1) = surface.domain_u();
        let (v0, v1) = surface.domain_v();
        let steps = steps.max(2);
        let mut samples = Vec::with_capacity(steps * steps);
        for i in 0..steps {
            let u = u0 + (u1 - u0) * i as f64 / (steps - 1) as f64;
            for j in 0..steps {
                let v = v0 + (v1 - v0) * j as f64 / (steps - 1) as f64;
                samples.push((u, v, surface.evaluate(u, v)));
            }
        }
        Self { samples }
    }
}

/// Closest point on `surface` to `target`: `(point, u, v)`. Seeded from
/// the nearest coarse-grid sample, then refined by Gauss-Newton on the
/// squared-distance objective using the exact surface partials.
fn closest_on_surface(surface: &NurbsSurface, seeds: &SeedGrid, target: Vec3) -> (Vec3, f64, f64) {
    let (u0, u1) = surface.domain_u();
    let (v0, v1) = surface.domain_v();
    let span_u = (u1 - u0).abs().max(1e-300);
    let span_v = (v1 - v0).abs().max(1e-300);
    let mut best = (f64::INFINITY, u0, v0);
    for &(u, v, p) in &seeds.samples {
        let d2 = p.sub(target).dot(p.sub(target));
        if d2 < best.0 {
            best = (d2, u, v);
        }
    }
    let mut u = best.1;
    let mut v = best.2;
    for _ in 0..40 {
        let (point, su, sv) = surface.derivatives(u, v);
        let r = point.sub(target);
        if r.dot(r) < 1e-24 {
            break;
        }
        let a11 = su.dot(su);
        let a12 = su.dot(sv);
        let a22 = sv.dot(sv);
        let g0 = su.dot(r);
        let g1 = sv.dot(r);
        let det = a11 * a22 - a12 * a12;
        if !det.is_finite() || det.abs() < 1e-300 {
            break;
        }
        // Solve (J^T J) delta = -J^T r.
        let du = (-g0 * a22 + g1 * a12) / det;
        let dv = (g0 * a12 - g1 * a11) / det;
        if !du.is_finite() || !dv.is_finite() {
            break;
        }
        let du = du.clamp(-0.3 * span_u, 0.3 * span_u);
        let dv = dv.clamp(-0.3 * span_v, 0.3 * span_v);
        u = (u + du).clamp(u0, u1);
        v = (v + dv).clamp(v0, v1);
        if du.abs() < 1e-13 * span_u && dv.abs() < 1e-13 * span_v {
            break;
        }
    }
    (surface.evaluate(u, v), u, v)
}

/// Signed distance from `point` to `surface`: the closest-point distance
/// signed by the surface normal at the closest point.
fn signed_distance(surface: &NurbsSurface, seeds: &SeedGrid, point: Vec3) -> f64 {
    let (closest, u, v) = closest_on_surface(surface, seeds, point);
    let delta = point.sub(closest);
    let dist = delta.length();
    if dist < 1e-300 {
        return 0.0;
    }
    let normal = surface.normal(u, v);
    if delta.dot(normal) < 0.0 {
        -dist
    } else {
        dist
    }
}

// ---------------------------------------------------------------------------
// Marching squares over a parameter-grid scalar field
// ---------------------------------------------------------------------------

fn param_at(domain: (f64, f64), index: usize, count: usize) -> f64 {
    if count <= 1 {
        (domain.0 + domain.1) * 0.5
    } else {
        domain.0 + (domain.1 - domain.0) * index as f64 / (count - 1) as f64
    }
}

/// Extracts polylines of 3D points where `field` crosses `level`.
///
/// `field[i * nv + j]` is the scalar at grid node `(i, j)` (i along u,
/// j along v, both spanning `[domain_u] x [domain_v]`). `refine` maps an
/// edge crossing - endpoints in parameter space plus their field values -
/// to a refined 3D point (which must lie on the underlying surface).
fn marching_chains<F>(
    us: &[f64],
    vs: &[f64],
    field: &[f64],
    level: f64,
    refine: &F,
) -> Vec<(Vec<Vec3>, bool)>
where
    F: Fn((f64, f64), (f64, f64), f64, f64) -> Vec3,
{
    let (nu, nv) = (us.len(), vs.len());
    if nu < 2 || nv < 2 || field.len() != nu * nv {
        return Vec::new();
    }
    let at = |i: usize, j: usize| field[i * nv + j];
    let params = |i: usize, j: usize| (us[i], vs[j]);

    // Edge ids: horizontal edges (i, i+1 at fixed j) first, then vertical.
    let h_id = |i: usize, j: usize| i * nv + j;
    let v_offset = (nu - 1) * nv;
    let v_id = |i: usize, j: usize| v_offset + i * (nv - 1) + j;

    let mut nodes: Vec<Vec3> = Vec::new();
    let mut node_of_edge: HashMap<usize, usize> = HashMap::new();
    let mut segments: Vec<(usize, usize)> = Vec::new();

    let mut crossing_node = |edge: usize,
                             a: (usize, usize),
                             b: (usize, usize),
                             nodes: &mut Vec<Vec3>| {
        if let Some(&idx) = node_of_edge.get(&edge) {
            return idx;
        }
        let (pa, pb) = (params(a.0, a.1), params(b.0, b.1));
        let point = refine(pa, pb, at(a.0, a.1), at(b.0, b.1));
        let idx = nodes.len();
        nodes.push(point);
        node_of_edge.insert(edge, idx);
        idx
    };

    for i in 0..nu - 1 {
        for j in 0..nv - 1 {
            // Corners: c0 bottom-left, c1 bottom-right, c2 top-right, c3 top-left.
            let corners = [(i, j), (i + 1, j), (i + 1, j + 1), (i, j + 1)];
            let vals: [f64; 4] = [
                at(i, j),
                at(i + 1, j),
                at(i + 1, j + 1),
                at(i, j + 1),
            ];
            let inside: [bool; 4] = vals.map(|v| v >= level);
            let edges: [(usize, (usize, usize), (usize, usize)); 4] = [
                (h_id(i, j), corners[0], corners[1]),     // bottom
                (v_id(i + 1, j), corners[1], corners[2]), // right
                (h_id(i, j + 1), corners[3], corners[2]), // top
                (v_id(i, j), corners[0], corners[3]),     // left
            ];
            let mut crossed: Vec<usize> = Vec::new();
            for (slot, &(edge, a, b)) in edges.iter().enumerate() {
                let (ia, ib) = (
                    inside[match slot {
                        0 => 0,
                        1 => 1,
                        2 => 3,
                        _ => 0,
                    }],
                    inside[match slot {
                        0 => 1,
                        1 => 2,
                        2 => 2,
                        _ => 3,
                    }],
                );
                if ia != ib {
                    let idx = crossing_node(edge, a, b, &mut nodes);
                    crossed.push(idx);
                }
            }
            match crossed.len() {
                2 => segments.push((crossed[0], crossed[1])),
                4 => {
                    let center_inside = (vals.iter().sum::<f64>() * 0.25) >= level;
                    // `crossed` is in edge order [bottom, right, top, left].
                    if center_inside == inside[0] {
                        segments.push((crossed[0], crossed[1]));
                        segments.push((crossed[2], crossed[3]));
                    } else {
                        segments.push((crossed[0], crossed[3]));
                        segments.push((crossed[1], crossed[2]));
                    }
                }
                _ => {}
            }
        }
    }

    // Link segments into chains.
    let mut adjacency: HashMap<usize, Vec<usize>> = HashMap::new();
    for &(a, b) in &segments {
        adjacency.entry(a).or_default().push(b);
        adjacency.entry(b).or_default().push(a);
    }
    let seg_key = |a: usize, b: usize| (a.min(b), a.max(b));
    let mut used: HashSet<(usize, usize)> = HashSet::new();
    let mut chains: Vec<(Vec<Vec3>, bool)> = Vec::new();

    for &(sa, sb) in &segments {
        if used.contains(&seg_key(sa, sb)) {
            continue;
        }
        used.insert(seg_key(sa, sb));
        let mut chain: Vec<usize> = vec![sa, sb];
        let mut closed = false;
        // Extend forward.
        loop {
            let cur = *chain.last().unwrap();
            let prev = chain[chain.len() - 2];
            let mut advanced = false;
            if let Some(neighbors) = adjacency.get(&cur) {
                for &next in neighbors {
                    if next == prev {
                        continue;
                    }
                    if next == chain[0] {
                        closed = true;
                        advanced = true;
                        break;
                    }
                    if used.contains(&seg_key(cur, next)) {
                        continue;
                    }
                    used.insert(seg_key(cur, next));
                    chain.push(next);
                    advanced = true;
                    break;
                }
            }
            if !advanced {
                break;
            }
            if closed {
                break;
            }
        }
        // Extend backward (unless the loop already closed).
        if !closed {
            loop {
                let cur = chain[0];
                let next_in_chain = chain[1];
                let mut advanced = false;
                if let Some(neighbors) = adjacency.get(&cur) {
                    for &cand in neighbors {
                        if cand == next_in_chain {
                            continue;
                        }
                        if cand == *chain.last().unwrap() {
                            closed = true;
                            advanced = true;
                            break;
                        }
                        if used.contains(&seg_key(cur, cand)) {
                            continue;
                        }
                        used.insert(seg_key(cur, cand));
                        chain.insert(0, cand);
                        advanced = true;
                        break;
                    }
                }
                if !advanced || closed {
                    break;
                }
            }
        }
        let points: Vec<Vec3> = chain.iter().map(|&idx| nodes[idx]).collect();
        // Drop consecutive duplicates (distance below 1e-9).
        let mut deduped: Vec<Vec3> = Vec::with_capacity(points.len());
        for p in points {
            if deduped.last().map(|q: &Vec3| q.distance(p) > 1e-9).unwrap_or(true) {
                deduped.push(p);
            }
        }
        if closed
            && deduped.len() > 2
            && deduped.first().unwrap().distance(*deduped.last().unwrap()) <= 1e-9
        {
            deduped.pop();
        }
        if deduped.len() >= 2 {
            chains.push((deduped, closed));
        }
    }
    chains
}

fn chains_to_curves(chains: Vec<(Vec<Vec3>, bool)>) -> Vec<NurbsCurve> {
    let mut curves = Vec::new();
    for (points, closed) in chains {
        if points.len() < 2 {
            continue;
        }
        let curve = if points.len() == 2 {
            NurbsCurve::line(points[0], points[1])
        } else {
            match NurbsCurve::interpolate_cubic(&points, closed) {
                Ok(c) => c,
                Err(_) => NurbsCurve::polyline(&points, closed)
                    .unwrap_or_else(|_| NurbsCurve::line(points[0], points[1])),
            }
        };
        curves.push(curve);
    }
    curves
}

// ---------------------------------------------------------------------------
// Surface-surface intersection
// ---------------------------------------------------------------------------

/// Computes the intersection curves of two NURBS surfaces.
///
/// The signed-distance field of `s2` is sampled on a grid over `s1`;
/// marching squares extracts the zero-crossing chains, edge crossings
/// are refined by bisection in `s1` parameter space followed by
/// alternating closest-point projection onto both surfaces, and the
/// chains are interpolated as NURBS curves lying on both surfaces to
/// within `tol`. Disjoint surfaces yield an empty vector.
pub fn nurbs_surface_surface_intersect(
    s1: &NurbsSurface,
    s2: &NurbsSurface,
    tol: f64,
) -> NurbsResult<Vec<NurbsCurve>> {
    validate_surface(s1, "first")?;
    validate_surface(s2, "second")?;
    if !tol.is_finite() || tol <= 0.0 {
        return Err(invalid(format!(
            "SSI tolerance must be positive and finite, got {tol}"
        )));
    }
    let cells = 64usize;
    let n = cells + 1;
    let domain_u = s1.domain_u();
    let domain_v = s1.domain_v();
    let seeds2 = SeedGrid::build(s2, 25);
    let seeds1 = SeedGrid::build(s1, 25);

    let mut field = vec![0.0f64; n * n];
    for i in 0..n {
        for j in 0..n {
            let p = s1.evaluate(param_at(domain_u, i, n), param_at(domain_v, j, n));
            field[i * n + j] = signed_distance(s2, &seeds2, p);
        }
    }

    let refine = |pa: (f64, f64), pb: (f64, f64), fa: f64, _fb: f64| -> Vec3 {
        // Bisection in parameter space along the edge (points stay on s1).
        let mut lo = 0.0f64;
        let mut hi = 1.0f64;
        let mut flo = fa;
        for _ in 0..28 {
            let mid = 0.5 * (lo + hi);
            let u = pa.0 + (pb.0 - pa.0) * mid;
            let v = pa.1 + (pb.1 - pa.1) * mid;
            let fm = signed_distance(s2, &seeds2, s1.evaluate(u, v));
            if (flo < 0.0) != (fm < 0.0) {
                hi = mid;
            } else {
                lo = mid;
                flo = fm;
            }
            if flo.abs() <= tol * 0.01 {
                break;
            }
        }
        let tm = 0.5 * (lo + hi);
        let mut point = s1.evaluate(pa.0 + (pb.0 - pa.0) * tm, pa.1 + (pb.1 - pa.1) * tm);
        // Alternating projection onto s2 then s1 polishes the point onto
        // both surfaces.
        for _ in 0..8 {
            let (on2, _, _) = closest_on_surface(s2, &seeds2, point);
            let (on1, _, _) = closest_on_surface(s1, &seeds1, on2);
            let moved = on1.distance(point);
            point = on1;
            if moved <= tol * 0.01 {
                break;
            }
        }
        point
    };

    let us: Vec<f64> = (0..n).map(|i| param_at(domain_u, i, n)).collect();
    let vs: Vec<f64> = (0..n).map(|j| param_at(domain_v, j, n)).collect();
    let chains = marching_chains(&us, &vs, &field, 0.0, &refine);
    Ok(chains_to_curves(chains))
}

// ---------------------------------------------------------------------------
// Developable unrolling
// ---------------------------------------------------------------------------

fn clamped_uniform_knots(num_ctrl: usize, intervals: usize) -> Vec<f64> {
    let intervals = intervals.max(1);
    let mut knots = vec![0.0, 0.0];
    for i in 1..intervals {
        knots.push(i as f64 / intervals as f64);
    }
    knots.push(1.0);
    knots.push(1.0);
    debug_assert_eq!(knots.len(), num_ctrl + 2);
    knots
}

/// Area of a sampled point grid (`pts[iu][iv]`) by triangulated cells.
fn grid_area(pts: &[Vec<Vec3>]) -> f64 {
    let mut area = 0.0;
    for iu in 0..pts.len().saturating_sub(1) {
        for iv in 0..pts[iu].len().saturating_sub(1) {
            let a = pts[iu][iv];
            let b = pts[iu + 1][iv];
            let c = pts[iu + 1][iv + 1];
            let d = pts[iu][iv + 1];
            area += b.sub(a).cross(c.sub(a)).length() * 0.5;
            area += c.sub(a).cross(d.sub(a)).length() * 0.5;
        }
    }
    area
}

/// Lays a sampled grid out flat by rigid triangle unfolding: BFS over
/// the triangulated grid, hinging each new triangle about its shared
/// edge in the plane so every triangle keeps its exact 3D edge lengths.
fn unfold_grid(pts: &[Vec<Vec3>], nu: usize, nv: usize) -> Vec<Vec<Vec3>> {
    let idx = |iu: usize, iv: usize| iu * nv + iv;
    let p3 = |id: usize| pts[id / nv][id % nv];
    let mut tris: Vec<(usize, usize, usize)> = Vec::new();
    for iu in 0..nu.saturating_sub(1) {
        for iv in 0..nv.saturating_sub(1) {
            let (a, b, c, d) = (idx(iu, iv), idx(iu + 1, iv), idx(iu + 1, iv + 1), idx(iu, iv + 1));
            tris.push((a, b, c));
            tris.push((a, c, d));
        }
    }
    let mut edge_tris: HashMap<(usize, usize), Vec<usize>> = HashMap::new();
    for (ti, &(a, b, c)) in tris.iter().enumerate() {
        for (x, y) in [(a, b), (b, c), (c, a)] {
            edge_tris.entry((x.min(y), x.max(y))).or_default().push(ti);
        }
    }
    // Given placed edge endpoints and the 3D distances to a third point,
    // the two possible planar positions of that point (circle-circle).
    let candidates = |pa: [f64; 2], qa: [f64; 2], dpa: f64, dqa: f64| -> [[f64; 2]; 2] {
        let ex = qa[0] - pa[0];
        let ey = qa[1] - pa[1];
        let lab = (ex * ex + ey * ey).sqrt().max(1e-300);
        let along = (dpa * dpa - dqa * dqa + lab * lab) / (2.0 * lab);
        let h = (dpa * dpa - along * along).max(0.0).sqrt();
        let mx = pa[0] + ex * (along / lab);
        let my = pa[1] + ey * (along / lab);
        let (px, py) = (-ey / lab, ex / lab);
        [[mx + px * h, my + py * h], [mx - px * h, my - py * h]]
    };
    let mut placed: Vec<Option<[f64; 2]>> = vec![None; nu * nv];
    let mut tri_done = vec![false; tris.len()];
    let seed = tris.iter().position(|&(a, b, c)| {
        p3(b).sub(p3(a)).cross(p3(c).sub(p3(a))).length() > 1e-12
    });
    if let Some(s) = seed {
        let (a, b, c) = tris[s];
        let d_ab = p3(a).distance(p3(b));
        placed[a] = Some([0.0, 0.0]);
        placed[b] = Some([d_ab, 0.0]);
        let cand = candidates([0.0, 0.0], [d_ab, 0.0], p3(a).distance(p3(c)), p3(b).distance(p3(c)));
        placed[c] = Some(cand[0]);
        tri_done[s] = true;
        let mut queue: VecDeque<usize> = VecDeque::new();
        queue.push_back(s);
        while let Some(t) = queue.pop_front() {
            let tv = tris[t];
            for (x, y) in [(tv.0, tv.1), (tv.1, tv.2), (tv.2, tv.0)] {
                let key = (x.min(y), x.max(y));
                let others = edge_tris.get(&key).cloned().unwrap_or_default();
                let opp = tv.0 + tv.1 + tv.2 - x - y;
                for t2 in others {
                    if tri_done[t2] {
                        continue;
                    }
                    let tv2 = tris[t2];
                    let r = tv2.0 + tv2.1 + tv2.2 - x - y;
                    if placed[r].is_none() {
                        if let (Some(px), Some(py), Some(oc)) = (placed[x], placed[y], placed[opp]) {
                            let cand = candidates(px, py, p3(x).distance(p3(r)), p3(y).distance(p3(r)));
                            let d0 = (cand[0][0] - oc[0]).powi(2) + (cand[0][1] - oc[1]).powi(2);
                            let d1 = (cand[1][0] - oc[0]).powi(2) + (cand[1][1] - oc[1]).powi(2);
                            placed[r] = Some(if d0 >= d1 { cand[0] } else { cand[1] });
                        }
                    }
                    tri_done[t2] = true;
                    queue.push_back(t2);
                }
            }
        }
    }
    // Fallback for any vertex the unfolding did not reach: cumulative
    // edge lengths along the first row/column.
    let mut fu = vec![0.0f64; nu];
    for iu in 1..nu {
        fu[iu] = fu[iu - 1] + pts[iu][0].distance(pts[iu - 1][0]);
    }
    let mut fv = vec![0.0f64; nv];
    for iv in 1..nv {
        fv[iv] = fv[iv - 1] + pts[0][iv].distance(pts[0][iv - 1]);
    }
    (0..nu)
        .map(|iu| {
            (0..nv)
                .map(|iv| {
                    let [x, y] = placed[idx(iu, iv)].unwrap_or([fu[iu], fv[iv]]);
                    Vec3::new(x, y, 0.0)
                })
                .collect()
        })
        .collect()
}

/// Unrolls a developable surface into the plane `z = 0`, returning the
/// flat NURBS surface and its relative area distortion
/// `|A_flat - A_original| / A_original` (areas evaluated on
/// `samples_u x samples_v` grid cells). For developable surfaces
/// (planes, cylinders, cones) the distortion is at discretisation level.
pub fn nurbs_unroll_developable(
    surface: &NurbsSurface,
    samples_u: usize,
    samples_v: usize,
) -> NurbsResult<(NurbsSurface, f64)> {
    validate_surface(surface, "unroll")?;
    if samples_u == 0 || samples_v == 0 {
        return Err(invalid("unroll requires at least one step in each direction"));
    }
    let nu = samples_u + 1;
    let nv = samples_v + 1;
    let (u0, u1) = surface.domain_u();
    let (v0, v1) = surface.domain_v();
    let pts: Vec<Vec<Vec3>> = (0..nu)
        .map(|iu| {
            (0..nv)
                .map(|iv| {
                    surface.evaluate(
                        u0 + (u1 - u0) * iu as f64 / samples_u as f64,
                        v0 + (v1 - v0) * iv as f64 / samples_v as f64,
                    )
                })
                .collect()
        })
        .collect();
    let flat_grid = unfold_grid(&pts, nu, nv);
    let mut control_points: Vec<ControlPoint> = Vec::with_capacity(nu * nv);
    for iu in 0..nu {
        for iv in 0..nv {
            control_points.push(ControlPoint::unweighted(flat_grid[iu][iv]));
        }
    }
    let flat = NurbsSurface::new(
        1,
        1,
        clamped_uniform_knots(nu, samples_u),
        clamped_uniform_knots(nv, samples_v),
        nu,
        nv,
        control_points,
    )?;

    let area_orig = grid_area(&pts);
    let area_flat = grid_area(&flat_grid);
    let distortion = if area_orig > 0.0 {
        (area_flat - area_orig).abs() / area_orig
    } else {
        0.0
    };
    Ok((flat, distortion))
}

// ---------------------------------------------------------------------------
// Contouring
// ---------------------------------------------------------------------------

/// Contour curves of `surface` at parallel planes through
/// `plane_origin` with normal `plane_normal`, spaced `spacing` apart
/// along the normal. Every returned curve lies on the surface and in
/// one of the level planes `d = k * spacing` (k integer), where
/// `d = (p - plane_origin) . n_hat`.
pub fn nurbs_contour_surface(
    surface: &NurbsSurface,
    plane_origin: Vec3,
    plane_normal: Vec3,
    spacing: f64,
) -> NurbsResult<Vec<NurbsCurve>> {
    validate_surface(surface, "contour")?;
    if !finite_vec(plane_origin) {
        return Err(invalid("contour plane origin must be finite"));
    }
    let normal = plane_normal.normalize();
    if normal == Vec3::zero() {
        return Err(invalid("contour plane normal must be non-zero"));
    }
    if !spacing.is_finite() || spacing <= 0.0 {
        return Err(invalid(format!(
            "contour spacing must be positive and finite, got {spacing}"
        )));
    }
    let n = 49usize;
    let domain_u = surface.domain_u();
    let domain_v = surface.domain_v();
    // Half-cell-offset sample grid: level planes then generically miss
    // grid nodes instead of coinciding with sampled rows/columns.
    let us: Vec<f64> = (0..n)
        .map(|i| domain_u.0 + (domain_u.1 - domain_u.0) * (i as f64 + 0.5) / n as f64)
        .collect();
    let vs: Vec<f64> = (0..n)
        .map(|j| domain_v.0 + (domain_v.1 - domain_v.0) * (j as f64 + 0.5) / n as f64)
        .collect();
    let mut field = vec![0.0f64; n * n];
    let mut d_min = f64::INFINITY;
    let mut d_max = f64::NEG_INFINITY;
    for i in 0..n {
        for j in 0..n {
            let p = surface.evaluate(us[i], vs[j]);
            let d = p.sub(plane_origin).dot(normal);
            field[i * n + j] = d;
            d_min = d_min.min(d);
            d_max = d_max.max(d);
        }
    }
    let k_min = (d_min / spacing).ceil() as i64;
    let k_max = (d_max / spacing).floor() as i64;
    let mut curves = Vec::new();
    for k in k_min..=k_max {
        let level = k as f64 * spacing;
        let refine = |pa: (f64, f64), pb: (f64, f64), fa: f64, _fb: f64| -> Vec3 {
            let mut lo = 0.0f64;
            let mut hi = 1.0f64;
            let mut flo = fa - level;
            for _ in 0..32 {
                let mid = 0.5 * (lo + hi);
                let u = pa.0 + (pb.0 - pa.0) * mid;
                let v = pa.1 + (pb.1 - pa.1) * mid;
                let fm = surface.evaluate(u, v).sub(plane_origin).dot(normal) - level;
                if (flo < 0.0) != (fm < 0.0) {
                    hi = mid;
                } else {
                    lo = mid;
                    flo = fm;
                }
            }
            let tm = 0.5 * (lo + hi);
            surface.evaluate(pa.0 + (pb.0 - pa.0) * tm, pa.1 + (pb.1 - pa.1) * tm)
        };
        let chains = marching_chains(&us, &vs, &field, level, &refine);
        curves.extend(chains_to_curves(chains));
    }
    Ok(curves)
}

#[cfg(test)]
mod tests {
    use super::*;
    use openrhino_geom::Plane;

    fn plane_at(origin: Vec3, normal: Vec3, w: f64, d: f64) -> NurbsSurface {
        NurbsSurface::plane(Plane::from_origin_normal(origin, normal), w, d)
    }

    fn cylinder_patch(radius: f64, z0: f64, z1: f64, angle_deg: f64) -> NurbsSurface {
        let profile = NurbsCurve::line(Vec3::new(radius, 0.0, z0), Vec3::new(radius, 0.0, z1));
        NurbsSurface::revolve(&profile, Vec3::zero(), Vec3::unit_z(), angle_deg)
    }

    fn sphere_patch(radius: f64, start_deg: f64, end_deg: f64, angle_deg: f64) -> NurbsSurface {
        let plane = Plane::from_origin_normal(Vec3::zero(), Vec3::unit_y());
        let profile = NurbsCurve::arc(plane, radius, start_deg, end_deg);
        NurbsSurface::revolve(&profile, Vec3::zero(), Vec3::unit_z(), angle_deg)
    }

    fn sample_curve(curve: &NurbsCurve, count: usize) -> Vec<Vec3> {
        curve.to_polyline_curve(count).points
    }

    fn assert_on_both(curves: &[NurbsCurve], check: impl Fn(Vec3)) {
        assert!(!curves.is_empty(), "expected at least one curve");
        for curve in curves {
            for p in sample_curve(curve, 41) {
                check(p);
            }
        }
    }

    #[test]
    fn plane_plane_intersection_line_on_both() {
        let s1 = plane_at(Vec3::zero(), Vec3::unit_z(), 8.0, 8.0);
        let s2 = plane_at(Vec3::zero(), Vec3::unit_x(), 8.0, 8.0);
        let curves = nurbs_surface_surface_intersect(&s1, &s2, 1e-3).unwrap();
        assert_on_both(&curves, |p| {
            assert!(p.z.abs() < 1e-3, "off plane1: {p:?}");
            assert!(p.x.abs() < 1e-3, "off plane2: {p:?}");
        });
    }

    #[test]
    fn plane_plane_parallel_disjoint_empty() {
        let s1 = plane_at(Vec3::zero(), Vec3::unit_z(), 6.0, 6.0);
        let s2 = plane_at(Vec3::new(0.0, 0.0, 5.0), Vec3::unit_z(), 6.0, 6.0);
        let curves = nurbs_surface_surface_intersect(&s1, &s2, 1e-3).unwrap();
        assert!(curves.is_empty(), "parallel planes must not intersect");
    }

    #[test]
    fn plane_cylinder_horizontal_circle_on_both() {
        let plane = plane_at(Vec3::new(0.0, 0.0, 1.0), Vec3::unit_z(), 8.0, 8.0);
        let cyl = cylinder_patch(2.0, -2.0, 4.0, 360.0);
        let curves = nurbs_surface_surface_intersect(&plane, &cyl, 1e-3).unwrap();
        assert_on_both(&curves, |p| {
            assert!((p.z - 1.0).abs() < 1e-3, "off plane: {p:?}");
            let rho = (p.x * p.x + p.y * p.y).sqrt();
            assert!((rho - 2.0).abs() < 1e-3, "off cylinder rho={rho}: {p:?}");
        });
    }

    #[test]
    fn plane_cylinder_vertical_two_generators_on_both() {
        let plane = plane_at(Vec3::zero(), Vec3::unit_x(), 8.0, 8.0);
        let cyl = cylinder_patch(2.0, -2.0, 2.0, 360.0);
        let curves = nurbs_surface_surface_intersect(&plane, &cyl, 1e-3).unwrap();
        assert!(curves.len() >= 2, "expected two generator lines, got {}", curves.len());
        assert_on_both(&curves, |p| {
            assert!(p.x.abs() < 1e-3, "off plane: {p:?}");
            let rho = (p.x * p.x + p.y * p.y).sqrt();
            assert!((rho - 2.0).abs() < 1e-3, "off cylinder rho={rho}: {p:?}");
            assert!((p.y.abs() - 2.0).abs() < 1e-3, "generator at y=+-2: {p:?}");
        });
    }

    #[test]
    fn cylinder_sphere_intersection_on_both() {
        let cyl = cylinder_patch(1.5, -3.0, 3.0, 360.0);
        let sph = sphere_patch(2.0, 10.0, 170.0, 360.0);
        let curves = nurbs_surface_surface_intersect(&cyl, &sph, 1e-3).unwrap();
        assert_on_both(&curves, |p| {
            let rho = (p.x * p.x + p.y * p.y).sqrt();
            assert!((rho - 1.5).abs() < 1e-3, "off cylinder rho={rho}: {p:?}");
            let r = p.length();
            assert!((r - 2.0).abs() < 1e-3, "off sphere r={r}: {p:?}");
        });
    }

    #[test]
    fn ssi_disjoint_surfaces_empty() {
        let plane = plane_at(Vec3::new(0.0, 0.0, 10.0), Vec3::unit_z(), 4.0, 4.0);
        let sph = sphere_patch(1.0, 10.0, 170.0, 360.0);
        let curves = nurbs_surface_surface_intersect(&plane, &sph, 1e-3).unwrap();
        assert!(curves.is_empty(), "far-apart surfaces must not intersect");
    }

    #[test]
    fn ssi_invalid_tolerance_rejected() {
        let s1 = plane_at(Vec3::zero(), Vec3::unit_z(), 4.0, 4.0);
        let s2 = plane_at(Vec3::zero(), Vec3::unit_x(), 4.0, 4.0);
        assert!(nurbs_surface_surface_intersect(&s1, &s2, 0.0).is_err());
        assert!(nurbs_surface_surface_intersect(&s1, &s2, f64::NAN).is_err());
        assert!(nurbs_surface_surface_intersect(&s1, &s2, -1.0).is_err());
    }

    #[test]
    fn ssi_empty_surface_rejected() {
        let empty = NurbsSurface {
            degree_u: 1,
            degree_v: 1,
            knots_u: vec![0.0, 0.0, 1.0, 1.0],
            knots_v: vec![0.0, 0.0, 1.0, 1.0],
            num_u: 0,
            num_v: 0,
            control_points: Vec::new(),
        };
        let plane = plane_at(Vec3::zero(), Vec3::unit_z(), 4.0, 4.0);
        assert!(nurbs_surface_surface_intersect(&empty, &plane, 1e-3).is_err());
    }

    fn sampled_area(surface: &NurbsSurface, nu: usize, nv: usize) -> f64 {
        let (u0, u1) = surface.domain_u();
        let (v0, v1) = surface.domain_v();
        let mut pts: Vec<Vec<Vec3>> = Vec::with_capacity(nu + 1);
        for i in 0..=nu {
            let mut row = Vec::with_capacity(nv + 1);
            for j in 0..=nv {
                row.push(surface.evaluate(
                    u0 + (u1 - u0) * i as f64 / nu as f64,
                    v0 + (v1 - v0) * j as f64 / nv as f64,
                ));
            }
            pts.push(row);
        }
        grid_area(&pts)
    }

    #[test]
    fn unroll_cylinder_flat_on_z0_and_area_preserved() {
        let cyl = cylinder_patch(2.0, 0.0, 3.0, 180.0);
        let (flat, distortion) = nurbs_unroll_developable(&cyl, 16, 32).unwrap();
        let (u0, u1) = flat.domain_u();
        let (v0, v1) = flat.domain_v();
        for i in 0..=8 {
            for j in 0..=8 {
                let p = flat.evaluate(
                    u0 + (u1 - u0) * i as f64 / 8.0,
                    v0 + (v1 - v0) * j as f64 / 8.0,
                );
                assert!(p.z.abs() < 1e-9, "unrolled point off z=0: {p:?}");
            }
        }
        assert!(distortion < 0.01, "cylinder distortion {distortion}");
        let a_orig = sampled_area(&cyl, 48, 96);
        let a_flat = sampled_area(&flat, 48, 96);
        let rel = (a_flat - a_orig).abs() / a_orig;
        assert!(rel < 0.01, "cylinder area rel diff {rel} ({a_orig} vs {a_flat})");
        // Half circumference (pi * r) by height.
        let analytic = std::f64::consts::PI * 2.0 * 3.0;
        assert!((a_orig - analytic).abs() / analytic < 0.01, "analytic area {a_orig} vs {analytic}");
    }

    #[test]
    fn unroll_cone_area_preserved() {
        let profile = NurbsCurve::line(Vec3::new(2.0, 0.0, 0.0), Vec3::new(1.0, 0.0, 3.0));
        let cone = NurbsSurface::revolve(&profile, Vec3::zero(), Vec3::unit_z(), 180.0);
        let (flat, distortion) = nurbs_unroll_developable(&cone, 16, 48).unwrap();
        assert!(distortion < 0.01, "cone distortion {distortion}");
        let a_orig = sampled_area(&cone, 48, 96);
        let a_flat = sampled_area(&flat, 48, 96);
        let rel = (a_flat - a_orig).abs() / a_orig;
        assert!(rel < 0.01, "cone area rel diff {rel} ({a_orig} vs {a_flat})");
        let (u0, u1) = flat.domain_u();
        let (v0, v1) = flat.domain_v();
        for i in 0..=4 {
            for j in 0..=4 {
                let p = flat.evaluate(
                    u0 + (u1 - u0) * i as f64 / 4.0,
                    v0 + (v1 - v0) * j as f64 / 4.0,
                );
                assert!(p.z.abs() < 1e-9, "unrolled cone off z=0: {p:?}");
            }
        }
    }

    #[test]
    fn unroll_plane_exact_zero_distortion() {
        let plane = plane_at(Vec3::zero(), Vec3::unit_z(), 6.0, 4.0);
        let (flat, distortion) = nurbs_unroll_developable(&plane, 8, 8).unwrap();
        assert!(distortion < 1e-9, "plane distortion {distortion}");
        let a = sampled_area(&flat, 16, 16);
        assert!((a - 24.0).abs() < 1e-6, "plane area {a}");
    }

    #[test]
    fn unroll_zero_samples_rejected() {
        let plane = plane_at(Vec3::zero(), Vec3::unit_z(), 4.0, 4.0);
        assert!(nurbs_unroll_developable(&plane, 0, 4).is_err());
        assert!(nurbs_unroll_developable(&plane, 4, 0).is_err());
    }

    #[test]
    fn contour_cylinder_parallel_rings_on_surface() {
        let cyl = cylinder_patch(2.0, -2.0, 4.0, 360.0);
        let curves = nurbs_contour_surface(&cyl, Vec3::zero(), Vec3::unit_z(), 1.0).unwrap();
        assert!(curves.len() >= 3, "expected >=3 contour rings, got {}", curves.len());
        let mut means: Vec<f64> = Vec::new();
        for curve in &curves {
            let pts = sample_curve(curve, 33);
            for p in &pts {
                let rho = (p.x * p.x + p.y * p.y).sqrt();
                assert!((rho - 2.0).abs() < 1e-3, "contour off cylinder rho={rho}: {p:?}");
                let snapped = (p.z / 1.0).round();
                assert!((p.z - snapped).abs() < 1e-3, "contour off level plane: {p:?}");
            }
            means.push(pts.iter().map(|p| p.z).sum::<f64>() / pts.len() as f64);
        }
        means.sort_by(|a, b| a.partial_cmp(b).unwrap());
        for w in means.windows(2) {
            let gap = w[1] - w[0];
            assert!((gap - 1.0).abs() < 1e-2, "contour spacing gap {gap}");
        }
    }

    #[test]
    fn contour_sphere_latitude_curves_on_surface() {
        let sph = sphere_patch(2.0, 10.0, 170.0, 360.0);
        let curves = nurbs_contour_surface(&sph, Vec3::zero(), Vec3::unit_z(), 0.5).unwrap();
        assert!(!curves.is_empty(), "expected latitude contour curves");
        for curve in &curves {
            for p in sample_curve(curve, 33) {
                assert!((p.length() - 2.0).abs() < 1e-3, "contour off sphere: {p:?}");
                let snapped = (p.z / 0.5).round() * 0.5;
                assert!((p.z - snapped).abs() < 1e-3, "contour off level plane: {p:?}");
            }
        }
    }

    #[test]
    fn contour_diagonal_plane_on_cylinder() {
        let cyl = cylinder_patch(2.0, -3.0, 3.0, 360.0);
        let normal = Vec3::new(1.0, 0.0, 1.0).normalize();
        let curves =
            nurbs_contour_surface(&cyl, Vec3::zero(), normal, 1.0).unwrap();
        assert!(!curves.is_empty(), "expected diagonal contour curves");
        for curve in &curves {
            for p in sample_curve(curve, 33) {
                let rho = (p.x * p.x + p.y * p.y).sqrt();
                assert!((rho - 2.0).abs() < 1e-3, "contour off cylinder rho={rho}: {p:?}");
                let d = p.dot(normal);
                let snapped = d.round();
                assert!((d - snapped).abs() < 1e-3, "contour off diagonal plane d={d}: {p:?}");
            }
        }
    }

    #[test]
    fn contour_invalid_spacing_rejected() {
        let plane = plane_at(Vec3::zero(), Vec3::unit_z(), 4.0, 4.0);
        assert!(nurbs_contour_surface(&plane, Vec3::zero(), Vec3::unit_z(), 0.0).is_err());
        assert!(nurbs_contour_surface(&plane, Vec3::zero(), Vec3::zero(), 1.0).is_err());
    }
}
