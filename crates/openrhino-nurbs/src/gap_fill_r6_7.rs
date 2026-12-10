//! Wave R6-7A gap-fill: Rhino 6.0 curves/points, NURBS surfaces,
//! solids and holes missing from the core kernel.
//!
//! Conventions kept from the rest of the crate: Z-up right-handed
//! coordinates, clamped knot vectors over `[0, 1]` for newly built
//! open curves, and `NurbsError::Invalid` for degenerate input
//! (non-finite points, non-positive radii/lengths, too few samples,
//! out-of-range knot indices / parameters).

use crate::basis::{basis_funs, clamped_uniform_knots, find_span};
use crate::brep::{BrepFace, BrepSolid};
use crate::curve::{ControlPoint, NurbsCurve};
use crate::surface::NurbsSurface;
use crate::{NurbsError, NurbsResult};
use openrhino_geom::{Plane, TriMesh, Vec3};

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn invalid(message: impl Into<String>) -> NurbsError {
    NurbsError::Invalid(message.into())
}

fn finite_vec(v: Vec3) -> bool {
    v.x.is_finite() && v.y.is_finite() && v.z.is_finite()
}

fn check_curve(curve: &NurbsCurve, what: &str) -> NurbsResult<()> {
    if curve.control_points.is_empty() {
        return Err(invalid(format!("{what} curve is empty")));
    }
    if curve.control_points.iter().any(|cp| !finite_vec(cp.pos)) {
        return Err(invalid(format!("{what} curve has non-finite control points")));
    }
    Ok(())
}

fn check_surface(srf: &NurbsSurface, what: &str) -> NurbsResult<()> {
    if srf.control_points.is_empty() || srf.num_u == 0 || srf.num_v == 0 {
        return Err(invalid(format!("{what} surface is empty")));
    }
    if srf.control_points.iter().any(|cp| !finite_vec(cp.pos)) {
        return Err(invalid(format!("{what} surface has non-finite control points")));
    }
    Ok(())
}

fn point_at_fraction(curve: &NurbsCurve, t: f64) -> Vec3 {
    let (a, b) = curve.domain();
    if !(b > a) {
        return curve.evaluate(a);
    }
    curve.evaluate(a + (b - a) * t.clamp(0.0, 1.0))
}

fn tangent_at_fraction(curve: &NurbsCurve, t: f64) -> Vec3 {
    let (a, b) = curve.domain();
    if !(b > a) {
        return Vec3::zero();
    }
    curve.tangent(a + (b - a) * t.clamp(0.0, 1.0))
}

fn curvature_at(curve: &NurbsCurve, u: f64) -> f64 {
    let d1 = curve.derivative(u);
    let speed = d1.length();
    if !(speed.is_finite() && speed > 1e-300) {
        return 0.0;
    }
    let d2 = curve.second_derivative(u);
    let k = d1.cross(d2).length() / (speed * speed * speed);
    if k.is_finite() {
        k
    } else {
        0.0
    }
}

fn orthonormal_basis(axis_in: Vec3) -> (Vec3, Vec3, Vec3) {
    let mut axis = axis_in.normalize();
    if axis == Vec3::zero() {
        axis = Vec3::unit_z();
    }
    let mut best = Vec3::unit_x();
    let mut best_dot = f64::INFINITY;
    for cand in [Vec3::unit_x(), Vec3::unit_y(), Vec3::unit_z()] {
        let d = cand.dot(axis).abs();
        if d < best_dot {
            best_dot = d;
            best = cand;
        }
    }
    let mut e1 = (best - axis.scale(best.dot(axis))).normalize();
    if e1 == Vec3::zero() {
        e1 = Vec3::unit_x();
    }
    let e2 = axis.cross(e1);
    (axis, e1, e2)
}

/// Solve `matrix * x = rhs` (multiple RHS columns) by Gauss-Jordan
/// elimination with partial pivoting. `None` when singular.
fn solve_system(matrix: &[Vec<f64>], rhs: &[Vec<f64>]) -> Option<Vec<Vec<f64>>> {
    let n = matrix.len();
    if n == 0 || rhs.len() != n || matrix.iter().any(|r| r.len() != n) {
        return None;
    }
    let m = rhs[0].len();
    if m == 0 || rhs.iter().any(|r| r.len() != m) {
        return None;
    }
    let width = n + m;
    let mut aug: Vec<Vec<f64>> = (0..n)
        .map(|i| {
            let mut row = matrix[i].clone();
            row.extend_from_slice(&rhs[i]);
            row
        })
        .collect();
    for col in 0..n {
        let mut pivot_row = col;
        let mut pivot_abs = aug[col][col].abs();
        for row in (col + 1)..n {
            let cand = aug[row][col].abs();
            if cand > pivot_abs {
                pivot_abs = cand;
                pivot_row = row;
            }
        }
        if !(pivot_abs > 1e-12) || !pivot_abs.is_finite() {
            return None;
        }
        if pivot_row != col {
            aug.swap(col, pivot_row);
        }
        let pivot = aug[col][col];
        for j in col..width {
            aug[col][j] /= pivot;
        }
        for row in 0..n {
            if row == col {
                continue;
            }
            let factor = aug[row][col];
            if factor != 0.0 {
                for j in col..width {
                    let v = aug[col][j] * factor;
                    aug[row][j] -= v;
                }
            }
        }
    }
    Some(aug.iter().map(|row| row[n..].to_vec()).collect())
}

fn basis_row(count: usize, degree: usize, knots: &[f64], u: f64) -> Vec<f64> {
    let mut out = vec![0.0; count];
    if count == 0 || knots.is_empty() {
        return out;
    }
    let span = find_span(count - 1, degree, u, knots);
    let values = basis_funs(span, u, degree, knots);
    let first = span.saturating_sub(degree);
    for (k, v) in values.iter().enumerate() {
        let idx = first + k;
        if idx < count {
            out[idx] = *v;
        }
    }
    out
}

fn averaged_knots(params: &[f64], degree: usize) -> Vec<f64> {
    let n = params.len();
    if n == 0 {
        return vec![0.0, 1.0];
    }
    let degree = degree.max(1);
    let mut knots = vec![0.0; n + degree + 1];
    for slot in knots.iter_mut().take(degree + 1) {
        *slot = params[0];
    }
    for slot in knots.iter_mut().skip(n) {
        *slot = params[n - 1];
    }
    if degree > 0 {
        for idx in (degree + 1)..n {
            let start = idx - degree;
            let sum: f64 = params[start..idx].iter().sum();
            knots[idx] = sum / degree as f64;
        }
    }
    knots
}

fn greville(knots: &[f64], degree: usize, count: usize) -> Vec<f64> {
    if count == 0 || knots.is_empty() {
        return Vec::new();
    }
    if degree == 0 {
        return (0..count)
            .map(|i| knots[i.min(knots.len() - 1)])
            .collect();
    }
    (0..count)
        .map(|i| {
            let mut sum = 0.0;
            for k in 1..=degree {
                sum += knots[(i + k).min(knots.len() - 1)];
            }
            sum / degree as f64
        })
        .collect()
}

fn homogeneous_at(curve: &NurbsCurve, u: f64) -> [f64; 4] {
    let count = curve.control_points.len();
    if count == 0 {
        return [0.0, 0.0, 0.0, 1.0];
    }
    let row = basis_row(count, curve.degree, &curve.knots, u);
    let mut acc = [0.0f64; 4];
    for (i, v) in row.iter().enumerate() {
        let cp = &curve.control_points[i];
        acc[0] += v * cp.weight * cp.pos.x;
        acc[1] += v * cp.weight * cp.pos.y;
        acc[2] += v * cp.weight * cp.pos.z;
        acc[3] += v * cp.weight;
    }
    acc
}

fn cp_from_homogeneous(h: [f64; 4]) -> ControlPoint {
    if h[3].is_finite() && h[3].abs() > 1e-300 {
        ControlPoint::new(
            Vec3::new(h[0] / h[3], h[1] / h[3], h[2] / h[3]),
            h[3],
        )
    } else {
        ControlPoint::unweighted(Vec3::new(h[0], h[1], h[2]))
    }
}

/// Interpolating curve through sampled points (cubic when possible).
fn sampled_curve(pts: &[Vec3], closed: bool) -> NurbsResult<NurbsCurve> {
    if pts.len() < 2 {
        return Err(invalid("a curve needs at least two points"));
    }
    if pts.iter().any(|p| !finite_vec(*p)) {
        return Err(invalid("curve points must be finite"));
    }
    if pts.len() == 2 && !closed {
        return Ok(NurbsCurve::line(pts[0], pts[1]));
    }
    if let Ok(c) = NurbsCurve::interpolate_cubic(pts, closed) {
        return Ok(c);
    }
    let degree = 3usize.min(pts.len() - 1).max(1);
    NurbsCurve::from_control_points(pts, degree, closed)
}

fn interpolate_general(pts: &[Vec3], degree_in: usize, closed: bool) -> NurbsResult<NurbsCurve> {
    if degree_in == 0 {
        return Err(invalid("interpolation degree must be at least 1"));
    }
    if pts.len() < 2 {
        return Err(invalid("interpolation needs at least two points"));
    }
    if pts.iter().any(|p| !finite_vec(*p)) {
        return Err(invalid("interpolation points must be finite"));
    }
    // Drop a duplicated closing point for closed curves.
    let mut distinct: Vec<Vec3> = pts.to_vec();
    if closed && distinct.len() > 1 {
        let last = distinct.len() - 1;
        if distinct[0].distance(distinct[last]) < 1e-9 {
            distinct.pop();
        }
    }
    if distinct.len() == 1 {
        return NurbsCurve::from_control_points(&distinct, 1, closed);
    }
    if distinct.len() == 2 {
        return NurbsCurve::polyline(&distinct, closed);
    }
    let n = distinct.len();
    let p = degree_in.min(n - 1).max(1);
    if closed {
        return interpolate_closed_general(&distinct, p);
    }
    // Open: chord-length parameters, averaged knots, global solve.
    let mut params = vec![0.0; n];
    let mut increments: Vec<f64> = distinct.windows(2).map(|w| w[0].distance(w[1])).collect();
    if increments.iter().any(|d| *d <= 0.0) {
        increments = vec![1.0; n - 1];
    }
    let total: f64 = increments.iter().sum();
    if !(total > 0.0) {
        return Err(invalid("interpolation points must span a positive length"));
    }
    let mut acc = 0.0;
    for i in 1..n {
        acc += increments[i - 1];
        params[i] = acc / total;
    }
    let knots = averaged_knots(&params, p);
    let matrix: Vec<Vec<f64>> = params
        .iter()
        .map(|&u| basis_row(n, p, &knots, u))
        .collect();
    let rhs: Vec<Vec<f64>> = distinct.iter().map(|q| vec![q.x, q.y, q.z]).collect();
    match solve_system(&matrix, &rhs) {
        Some(rows) => {
            let cps: Vec<ControlPoint> = rows
                .iter()
                .map(|r| ControlPoint::unweighted(Vec3::new(r[0], r[1], r[2])))
                .collect();
            NurbsCurve::new(p, knots, cps, false)
        }
        None => NurbsCurve::from_control_points(&distinct, p, false),
    }
}

fn interpolate_closed_general(distinct: &[Vec3], p: usize) -> NurbsResult<NurbsCurve> {
    let m = distinct.len();
    let num_q = m + p;
    let knots: Vec<f64> = (0..=(m + 2 * p))
        .map(|j| (j as f64 - p as f64) / m as f64)
        .collect();
    let mut matrix = vec![vec![0.0; m]; m];
    for i in 0..m {
        let u = i as f64 / m as f64;
        let row = basis_row(num_q, p, &knots, u);
        for (q_idx, v) in row.iter().enumerate() {
            if *v == 0.0 {
                continue;
            }
            let c_idx = (q_idx as i64 - 1).rem_euclid(m as i64) as usize;
            matrix[i][c_idx] += *v;
        }
    }
    let rhs: Vec<Vec<f64>> = distinct.iter().map(|q| vec![q.x, q.y, q.z]).collect();
    match solve_system(&matrix, &rhs) {
        Some(rows) => {
            let cps: Vec<ControlPoint> = (0..num_q)
                .map(|j| {
                    let idx = (j as i64 - 1).rem_euclid(m as i64) as usize;
                    ControlPoint::unweighted(Vec3::new(rows[idx][0], rows[idx][1], rows[idx][2]))
                })
                .collect();
            NurbsCurve::new(p, knots, cps, true)
        }
        None => NurbsCurve::polyline(distinct, true),
    }
}

fn make_surface(
    num_u: usize,
    num_v: usize,
    degree_u: usize,
    degree_v: usize,
    control_points: Vec<ControlPoint>,
) -> NurbsResult<NurbsSurface> {
    NurbsSurface::new(
        degree_u.max(1).min(num_u.saturating_sub(1).max(1)),
        degree_v.max(1).min(num_v.saturating_sub(1).max(1)),
        clamped_uniform_knots(num_u, degree_u.max(1).min(num_u.saturating_sub(1).max(1))),
        clamped_uniform_knots(num_v, degree_v.max(1).min(num_v.saturating_sub(1).max(1))),
        num_u,
        num_v,
        control_points,
    )
}

/// Boundary curve of `srf`: 0 = u_min (along v), 1 = u_max (along v),
/// 2 = v_min (along u), 3 = v_max (along u).
fn boundary_curve(srf: &NurbsSurface, edge: usize) -> NurbsCurve {
    let idx = |iu: usize, iv: usize| iu * srf.num_v + iv;
    let (cps, degree, knots) = match edge {
        0 => (
            (0..srf.num_v).map(|iv| srf.control_points[idx(0, iv)]).collect::<Vec<_>>(),
            srf.degree_v,
            srf.knots_v.clone(),
        ),
        1 => (
            (0..srf.num_v)
                .map(|iv| srf.control_points[idx(srf.num_u - 1, iv)])
                .collect::<Vec<_>>(),
            srf.degree_v,
            srf.knots_v.clone(),
        ),
        2 => (
            (0..srf.num_u).map(|iu| srf.control_points[idx(iu, 0)]).collect::<Vec<_>>(),
            srf.degree_u,
            srf.knots_u.clone(),
        ),
        _ => (
            (0..srf.num_u)
                .map(|iu| srf.control_points[idx(iu, srf.num_v - 1)])
                .collect::<Vec<_>>(),
            srf.degree_u,
            srf.knots_u.clone(),
        ),
    };
    NurbsCurve {
        degree,
        knots,
        control_points: cps,
        closed: false,
    }
}

fn surface_midpoint(srf: &NurbsSurface) -> Vec3 {
    let (u0, u1) = srf.domain_u();
    let (v0, v1) = srf.domain_v();
    srf.evaluate((u0 + u1) * 0.5, (v0 + v1) * 0.5)
}

fn orient_outward(srf: NurbsSurface, outward_ref: Vec3) -> NurbsSurface {
    if outward_ref.length() < 1e-300 {
        return srf;
    }
    let (u0, u1) = srf.domain_u();
    let (v0, v1) = srf.domain_v();
    let n = srf.normal((u0 + u1) * 0.5, (v0 + v1) * 0.5);
    if n.dot(outward_ref) < 0.0 {
        srf.flip_normal()
    } else {
        srf
    }
}

/// Planar fan cap from `centre` to a (closed) profile curve.
fn fan_surface(profile: &NurbsCurve, centre: Vec3) -> NurbsResult<NurbsSurface> {
    if profile.control_points.is_empty() {
        return Err(invalid("fan profile curve is empty"));
    }
    let mut cps = Vec::with_capacity(profile.control_points.len() * 2);
    for cp in &profile.control_points {
        cps.push(ControlPoint::unweighted(centre));
        cps.push(*cp);
    }
    NurbsSurface::new(
        profile.degree,
        1,
        profile.knots.clone(),
        vec![0.0, 0.0, 1.0, 1.0],
        profile.control_points.len(),
        2,
        cps,
    )
}

fn circle_curve_at(centre: Vec3, e1: Vec3, e2: Vec3, radius: f64) -> NurbsResult<NurbsCurve> {
    let plane = Plane {
        origin: centre,
        x_axis: e1,
        y_axis: e2,
        normal: e1.cross(e2),
    };
    NurbsCurve::circle_on_plane(plane, radius)
}

fn directed_edge_curve(curve: &NurbsCurve, reversed: bool) -> NurbsCurve {
    if reversed {
        curve.reverse()
    } else {
        curve.clone()
    }
}

// ---------------------------------------------------------------------------
// 1. Curves & points
// ---------------------------------------------------------------------------

/// Catenary (`Catenary`) between `p1` and `p2` with the given arc
/// `length` (must be at least the chord length). The sag direction is
/// the component of `-Z` perpendicular to the chord (falling back to
/// `-Y` for a vertical chord). `samples` points are interpolated.
pub fn nurbs_catenary(p1: Vec3, p2: Vec3, length: f64, samples: usize) -> NurbsResult<NurbsCurve> {
    if !finite_vec(p1) || !finite_vec(p2) {
        return Err(invalid("catenary endpoints must be finite"));
    }
    if !length.is_finite() || length <= 0.0 {
        return Err(invalid("catenary length must be positive and finite"));
    }
    if samples < 2 {
        return Err(invalid("catenary needs at least two samples"));
    }
    let chord_vec = p2 - p1;
    let chord = chord_vec.length();
    if !(chord > 1e-12) {
        return Err(invalid("catenary endpoints must be distinct"));
    }
    if length < chord * (1.0 - 1e-9) {
        return Err(invalid("catenary length must be at least the chord length"));
    }
    let h = chord_vec.scale(1.0 / chord);
    let mut pts: Vec<Vec3> = Vec::with_capacity(samples);
    if length <= chord * (1.0 + 1e-9) {
        for i in 0..samples {
            let t = i as f64 / (samples - 1) as f64;
            pts.push(p1.lerp(p2, t));
        }
        return sampled_curve(&pts, false);
    }
    // Solve  L = 2 a sinh(chord / (2a))  for a > 0 by bisection.
    let arc_len = |a: f64| 2.0 * a * (chord / (2.0 * a)).sinh();
    let mut lo = chord * 1e-7;
    let mut hi = chord;
    let mut guard = 0;
    while arc_len(hi) > length && guard < 200 {
        hi *= 2.0;
        guard += 1;
        if !hi.is_finite() {
            break;
        }
    }
    for _ in 0..120 {
        let mid = (lo + hi) * 0.5;
        if arc_len(mid) > length {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    let a = (lo + hi) * 0.5;
    let mut sag_dir = Vec3::new(0.0, 0.0, -1.0) - h.scale(h.dot(Vec3::new(0.0, 0.0, -1.0)));
    if sag_dir.length() < 1e-9 {
        sag_dir = Vec3::new(0.0, -1.0, 0.0) - h.scale(h.dot(Vec3::new(0.0, -1.0, 0.0)));
    }
    sag_dir = sag_dir.normalize();
    if sag_dir == Vec3::zero() {
        sag_dir = Vec3::unit_y().scale(-1.0);
    }
    let half = chord * 0.5;
    for i in 0..samples {
        let t = i as f64 / (samples - 1) as f64;
        let x = -half + chord * t;
        let sag = a * ((half / a).cosh() - (x / a).cosh());
        pts.push(p1.add(h.scale(chord * t)).add(sag_dir.scale(sag)));
    }
    sampled_curve(&pts, false)
}

/// Parabola (`Parabola` / `Parabola3Pt`) with the given `vertex` and
/// `focus`, sampled for parameter values in `[-extent, extent]`
/// across the axis: `vertex + s*e + axis * s^2 / (4f)`, with `f` the
/// focal length and `e` perpendicular to the axis. The vertex is
/// always included as a sample when `samples` is even.
pub fn nurbs_parabola(vertex: Vec3, focus: Vec3, extent: f64, samples: usize) -> NurbsResult<NurbsCurve> {
    if !finite_vec(vertex) || !finite_vec(focus) {
        return Err(invalid("parabola vertex and focus must be finite"));
    }
    if !extent.is_finite() || extent <= 0.0 {
        return Err(invalid("parabola extent must be positive and finite"));
    }
    if samples < 2 {
        return Err(invalid("parabola needs at least two samples"));
    }
    let axis_vec = focus - vertex;
    let f = axis_vec.length();
    if !(f > 1e-12) {
        return Err(invalid("parabola focus must differ from its vertex"));
    }
    let axis = axis_vec.scale(1.0 / f);
    let (_, perp, _) = orthonormal_basis(axis);
    let mut ts: Vec<f64> = (0..samples)
        .map(|i| -1.0 + 2.0 * i as f64 / (samples - 1) as f64)
        .collect();
    if samples % 2 == 0 {
        ts.push(0.0);
        ts.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    }
    let pts: Vec<Vec3> = ts
        .iter()
        .map(|&t| {
            let s = extent * t;
            vertex.add(perp.scale(s)).add(axis.scale(s * s / (4.0 * f)))
        })
        .collect();
    sampled_curve(&pts, false)
}

/// Hyperbola (`Hyperbola`), right branch, centred at `center` with
/// semi-axes `a` (along +X) and `b` (along +Y):
/// `(a cosh t, b sinh t)` for `t` in `[-extent, extent]`. The vertex
/// `(a, 0)` is included as a sample when `samples` is even.
pub fn nurbs_hyperbola(center: Vec3, a: f64, b: f64, extent: f64, samples: usize) -> NurbsResult<NurbsCurve> {
    if !finite_vec(center) {
        return Err(invalid("hyperbola centre must be finite"));
    }
    if !a.is_finite() || a <= 0.0 || !b.is_finite() || b <= 0.0 {
        return Err(invalid("hyperbola semi-axes must be positive and finite"));
    }
    if !extent.is_finite() || extent <= 0.0 {
        return Err(invalid("hyperbola extent must be positive and finite"));
    }
    if samples < 2 {
        return Err(invalid("hyperbola needs at least two samples"));
    }
    let mut ts: Vec<f64> = (0..samples)
        .map(|i| -extent + 2.0 * extent * i as f64 / (samples - 1) as f64)
        .collect();
    if samples % 2 == 0 {
        ts.push(0.0);
        ts.sort_by(|x, y| x.partial_cmp(y).unwrap_or(std::cmp::Ordering::Equal));
    }
    let pts: Vec<Vec3> = ts
        .iter()
        .map(|&t| {
            center
                .add(Vec3::unit_x().scale(a * t.cosh()))
                .add(Vec3::unit_y().scale(b * t.sinh()))
        })
        .collect();
    sampled_curve(&pts, false)
}

/// Curve through points (`CurveThroughPt` / `CurveThroughPolyline`):
/// a B-spline of the requested `degree` (clamped to the point count)
/// passing through every point of `pts`. Open curves use chord-length
/// parameters; closed curves use periodic interpolation.
pub fn nurbs_curve_through_pt(pts: &[Vec3], degree: usize, closed: bool) -> NurbsResult<NurbsCurve> {
    interpolate_general(pts, degree, closed)
}

/// Chooses the orientation of `c2` whose nearer endpoint faces the
/// end of `c1`; returns the oriented curve plus its start point and
/// start tangent (direction of travel into `c2`).
fn oriented_second(c1: &NurbsCurve, c2: &NurbsCurve) -> (NurbsCurve, Vec3, Vec3) {
    let a = c2.start_point();
    let b = c2.end_point();
    let from = c1.end_point();
    if from.distance(b) < from.distance(a) {
        let rev = c2.reverse();
        let t = rev.tangent(rev.domain().0);
        (rev, b, t)
    } else {
        let t = c2.tangent(c2.domain().0);
        (c2.clone(), a, t)
    }
}

fn end_tangent(curve: &NurbsCurve) -> Vec3 {
    curve.tangent(curve.domain().1)
}

/// Arc blend (`ArcBlend`): a rational-quadratic arc from the end of
/// `c1` to the nearer end of `c2`, tangent to both curves (the two
/// end tangent lines meet at the arc's control point). Falls back to
/// a cubic Hermite blend when the tangent lines are parallel or meet
/// behind the endpoints.
pub fn nurbs_arc_blend(c1: &NurbsCurve, c2: &NurbsCurve) -> NurbsResult<NurbsCurve> {
    check_curve(c1, "arc-blend first")?;
    check_curve(c2, "arc-blend second")?;
    let a = c1.end_point();
    let (c2o, b, t_b_raw) = oriented_second(c1, c2);
    let _ = &c2o;
    let chord = b - a;
    let dist = chord.length();
    if dist < 1e-12 {
        return Ok(NurbsCurve::line(a, b));
    }
    let chord_dir = chord.scale(1.0 / dist);
    let mut t_a = end_tangent(c1);
    if t_a.length() < 1e-12 {
        t_a = chord_dir;
    }
    let mut t_b = t_b_raw;
    if t_b.length() < 1e-12 {
        t_b = chord_dir;
    }
    // Closest points of the two tangent lines (unit directions).
    let w0 = a - b;
    let ba = t_a.dot(t_b);
    let d = t_a.dot(w0);
    let e = t_b.dot(w0);
    let denom = 1.0 - ba * ba;
    if denom.abs() > 1e-9 {
        let sc = (ba * e - d) / denom;
        let tc = (e - ba * d) / denom;
        if sc > 1e-12 && tc > 1e-12 {
            let p = a.add(t_a.scale(sc)).add(b.add(t_b.scale(tc))).scale(0.5);
            let va = a - p;
            let vb = b - p;
            let la = va.length();
            let lb = vb.length();
            if la > 1e-12 && lb > 1e-12 {
                let cos_phi = (va.dot(vb) / (la * lb)).clamp(-1.0, 1.0);
                let phi = cos_phi.acos();
                let w = ((phi * 0.5).sin()).clamp(0.02, 1.0);
                let cps = vec![
                    ControlPoint::new(a, 1.0),
                    ControlPoint::new(p, w),
                    ControlPoint::new(b, 1.0),
                ];
                if let Ok(c) = NurbsCurve::new(2, vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0], cps, false) {
                    return Ok(c);
                }
            }
        }
    }
    // Cubic Hermite fallback (endpoint tangents exact in direction).
    let p1 = a.add(t_a.scale(dist / 3.0));
    let p2 = b.sub(t_b.scale(dist / 3.0));
    NurbsCurve::from_control_points(&[a, p1, p2, b], 3, false)
}

/// Connect (`Connect`): a cubic Hermite curve joining the end of
/// `c1` to the nearer end of `c2`, tangent to both curves there.
pub fn nurbs_connect_curves(c1: &NurbsCurve, c2: &NurbsCurve) -> NurbsResult<NurbsCurve> {
    check_curve(c1, "connect first")?;
    check_curve(c2, "connect second")?;
    let a = c1.end_point();
    let (_c2o, b, t_b_raw) = oriented_second(c1, c2);
    let chord = b - a;
    let dist = chord.length();
    if dist < 1e-12 {
        return Ok(NurbsCurve::line(a, b));
    }
    let chord_dir = chord.scale(1.0 / dist);
    let mut t_a = end_tangent(c1);
    if t_a.length() < 1e-12 {
        t_a = chord_dir;
    }
    let mut t_b = t_b_raw;
    if t_b.length() < 1e-12 {
        t_b = chord_dir;
    }
    let p1 = a.add(t_a.scale(dist / 3.0));
    let p2 = b.sub(t_b.scale(dist / 3.0));
    NurbsCurve::from_control_points(&[a, p1, p2, b], 3, false)
}

/// Fair (`Fair`): Laplacian smoothing of the control points.
/// Endpoints of an open curve stay fixed; `strength` is clamped to
/// `[0, 1]` and each iteration moves a point toward the midpoint of
/// its neighbours by that fraction.
pub fn nurbs_fair_curve(curve: &NurbsCurve, iterations: usize, strength: f64) -> NurbsResult<NurbsCurve> {
    check_curve(curve, "fair")?;
    if !strength.is_finite() || strength < 0.0 {
        return Err(invalid("fair strength must be finite and non-negative"));
    }
    let strength = strength.min(1.0);
    let mut pos: Vec<Vec3> = curve.control_points.iter().map(|cp| cp.pos).collect();
    let n = pos.len();
    if n < 3 || iterations == 0 || strength == 0.0 {
        return Ok(curve.clone());
    }
    for _ in 0..iterations {
        let old = pos.clone();
        if curve.closed {
            for i in 0..n {
                let prev = old[(i + n - 1) % n];
                let next = old[(i + 1) % n];
                let mid = prev.add(next).scale(0.5);
                pos[i] = old[i].lerp(mid, strength);
            }
        } else {
            for i in 1..n - 1 {
                let mid = old[i - 1].add(old[i + 1]).scale(0.5);
                pos[i] = old[i].lerp(mid, strength);
            }
        }
    }
    let cps: Vec<ControlPoint> = pos
        .iter()
        .zip(curve.control_points.iter())
        .map(|(&p, cp)| ControlPoint::new(p, cp.weight))
        .collect();
    NurbsCurve::new(curve.degree, curve.knots.clone(), cps, curve.closed)
        .or_else(|_| Ok(curve.clone()))
}

/// Fit curve (`FitCrv`): refit `curve` with `target_cps` control
/// points by resampling it uniformly and interpolating the samples.
pub fn nurbs_fit_curve(curve: &NurbsCurve, target_cps: usize) -> NurbsResult<NurbsCurve> {
    check_curve(curve, "fit")?;
    if target_cps < 2 {
        return Err(invalid("fit target control point count must be at least 2"));
    }
    if target_cps == 2 {
        return Ok(NurbsCurve::line(curve.start_point(), curve.end_point()));
    }
    let pts: Vec<Vec3> = if curve.closed {
        (0..target_cps).map(|i| point_at_fraction(curve, i as f64 / target_cps as f64)).collect()
    } else {
        (0..target_cps)
            .map(|i| point_at_fraction(curve, i as f64 / (target_cps - 1) as f64))
            .collect()
    };
    sampled_curve(&pts, curve.closed)
}

/// Insert control point (`InsertControlPoint`): Boehm knot insertion
/// at `u` (delegates to [`NurbsCurve::insert_knot`], so `u` must lie
/// strictly inside the domain with multiplicity below the degree).
pub fn nurbs_insert_knot(curve: &NurbsCurve, u: f64) -> NurbsResult<NurbsCurve> {
    check_curve(curve, "insert-knot")?;
    curve.insert_knot(u)
}

/// Remove knot (`RemoveKnot`): removes the knot at index `knot_idx`
/// in `curve.knots` (an interior knot, not part of a clamped end)
/// together with one control point. The new control net interpolates
/// the original curve, in homogeneous coordinates, at the Greville
/// points of the reduced knot vector, so the shape is preserved as
/// closely as that net allows.
pub fn nurbs_remove_knot(curve: &NurbsCurve, knot_idx: usize) -> NurbsResult<NurbsCurve> {
    check_curve(curve, "remove-knot")?;
    let degree = curve.degree;
    if degree == 0 {
        return Err(invalid("cannot remove a knot from a degree-0 curve"));
    }
    if knot_idx >= curve.knots.len() {
        return Err(invalid(format!(
            "knot index {knot_idx} out of range ({})",
            curve.knots.len()
        )));
    }
    if knot_idx < degree + 1 || knot_idx + degree + 1 >= curve.knots.len() {
        return Err(invalid("cannot remove a clamped end knot"));
    }
    if curve.control_points.len() <= degree + 1 {
        return Err(invalid("removing this knot would leave too few control points"));
    }
    let mut new_knots = curve.knots.clone();
    new_knots.remove(knot_idx);
    let new_count = new_knots.len().saturating_sub(degree + 1);
    if new_count == 0 || new_count + 1 != curve.control_points.len() {
        return Err(invalid("knot removal would change the control point count unexpectedly"));
    }
    let grev = greville(&new_knots, degree, new_count);
    let matrix: Vec<Vec<f64>> = grev
        .iter()
        .map(|&g| basis_row(new_count, degree, &new_knots, g))
        .collect();
    // Homogeneous solve first (preserves rational shape).
    let rhs_h: Vec<Vec<f64>> = grev.iter().map(|&g| homogeneous_at(curve, g).to_vec()).collect();
    if let Some(rows) = solve_system(&matrix, &rhs_h) {
        let cps: Vec<ControlPoint> = rows
            .iter()
            .map(|r| cp_from_homogeneous([r[0], r[1], r[2], r[3]]))
            .collect();
        if cps.iter().all(|cp| cp.weight.is_finite() && cp.weight > 1e-12 && finite_vec(cp.pos)) {
            if let Ok(c) = NurbsCurve::new(degree, new_knots.clone(), cps, curve.closed) {
                return Ok(c);
            }
        }
    }
    // Position-only solve as a fallback.
    let rhs_p: Vec<Vec<f64>> = grev
        .iter()
        .map(|&g| {
            let p = curve.evaluate(g);
            vec![p.x, p.y, p.z]
        })
        .collect();
    match solve_system(&matrix, &rhs_p) {
        Some(rows) => {
            let cps: Vec<ControlPoint> = rows
                .iter()
                .map(|r| ControlPoint::unweighted(Vec3::new(r[0], r[1], r[2])))
                .collect();
            NurbsCurve::new(degree, new_knots, cps, curve.closed)
        }
        None => Err(invalid("knot removal system is singular")),
    }
}

/// Curve seam (`CrvSeam`): move the seam of a closed curve to
/// parameter `u` (the result starts at the original point at `u` and
/// wraps around). For an open curve, returns the piece after `u`
/// (the whole curve when `u` is at an end).
pub fn nurbs_crv_seam(curve: &NurbsCurve, u: f64) -> NurbsResult<NurbsCurve> {
    check_curve(curve, "seam")?;
    if !u.is_finite() {
        return Err(invalid("seam parameter must be finite"));
    }
    let (start, end) = curve.domain();
    if !(end > start) {
        return Ok(curve.clone());
    }
    if u < start - 1e-9 || u > end + 1e-9 {
        return Err(invalid(format!(
            "seam parameter {u} outside domain ({start}, {end})"
        )));
    }
    let u = u.clamp(start, end);
    if !curve.closed {
        if u <= start + 1e-12 || u >= end - 1e-12 {
            return Ok(curve.clone());
        }
        return Ok(curve.split(u)?.1);
    }
    if (u - start).abs() < 1e-12 {
        return Ok(curve.clone());
    }
    let span = end - start;
    let samples = (curve.control_points.len() * 4).clamp(24, 128);
    let pts: Vec<Vec3> = (0..samples)
        .map(|i| {
            let uu = u + span * i as f64 / samples as f64;
            let wrapped = start + (uu - start).rem_euclid(span);
            curve.evaluate(wrapped.min(end))
        })
        .collect();
    sampled_curve(&pts, true)
}

// -- CurveBoolean -----------------------------------------------------------

fn sampled_loop(curve: &NurbsCurve, samples: usize) -> Vec<Vec3> {
    if curve.closed {
        (0..samples).map(|i| point_at_fraction(curve, i as f64 / samples as f64)).collect()
    } else {
        (0..samples)
            .map(|i| point_at_fraction(curve, i as f64 / (samples - 1).max(1) as f64))
            .collect()
    }
}

fn segment_intersection_xy(p1: Vec3, p2: Vec3, p3: Vec3, p4: Vec3) -> Option<Vec3> {
    let d1 = (p2.x - p1.x, p2.y - p1.y);
    let d2 = (p4.x - p3.x, p4.y - p3.y);
    let denom = d1.0 * d2.1 - d1.1 * d2.0;
    if denom.abs() < 1e-300 {
        return None;
    }
    let dx = p3.x - p1.x;
    let dy = p3.y - p1.y;
    let t = (dx * d2.1 - dy * d2.0) / denom;
    let s = (dx * d1.1 - dy * d1.0) / denom;
    if (0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&s) {
        Some(p1.lerp(p2, t))
    } else {
        None
    }
}

fn point_on_or_in_polygon(pt: Vec3, poly: &[Vec3], scale: f64) -> bool {
    let n = poly.len();
    if n < 3 {
        return false;
    }
    let tol = 1e-9 * scale.max(1.0);
    // On an edge counts as inside.
    for i in 0..n {
        let a = poly[i];
        let b = poly[(i + 1) % n];
        let ab = b - a;
        let ap = pt - a;
        let len2 = ab.dot(ab);
        let t = if len2 > 0.0 { (ap.dot(ab) / len2).clamp(0.0, 1.0) } else { 0.0 };
        if a.add(ab.scale(t)).distance(pt) <= tol {
            return true;
        }
    }
    let mut inside = false;
    for i in 0..n {
        let a = poly[i];
        let b = poly[(i + 1) % n];
        if (a.y > pt.y) != (b.y > pt.y) {
            let x = a.x + (pt.y - a.y) * (b.x - a.x) / (b.y - a.y);
            if pt.x < x {
                inside = !inside;
            }
        }
    }
    inside
}

fn piece_curve(curve: &NurbsCurve, u0: f64, u1: f64) -> Option<NurbsCurve> {
    if !(u1 > u0) {
        return None;
    }
    let count = 9usize;
    let pts: Vec<Vec3> = (0..count)
        .map(|i| curve.evaluate(u0 + (u1 - u0) * i as f64 / (count - 1) as f64))
        .collect();
    if pts[0].distance(*pts.last().unwrap()) < 1e-12 {
        return None;
    }
    NurbsCurve::from_control_points(&pts, 3usize.min(count - 1), false).ok()
}

/// 2D curve boolean (`CurveBoolean`): 0 = union, 1 = difference
/// (a \\ b), 2 = intersection, evaluated in the XY projection.
/// Disjoint inputs short-circuit (union/difference return the input
/// curves, intersection returns an empty list); overlapping closed
/// curves are split at their intersections and the inside/outside
/// pieces are selected by point-in-polygon tests on the midpoints.
pub fn nurbs_curve_boolean_2d(a: &NurbsCurve, b: &NurbsCurve, op: u8) -> NurbsResult<Vec<NurbsCurve>> {
    check_curve(a, "boolean first")?;
    check_curve(b, "boolean second")?;
    if op > 2 {
        return Err(invalid(format!("curve boolean op {op} out of range (0..=2)")));
    }
    const SAMPLES: usize = 64;
    let pts_a = sampled_loop(a, SAMPLES);
    let pts_b = sampled_loop(b, SAMPLES);
    let mut scale = 1.0f64;
    for p in pts_a.iter().chain(pts_b.iter()) {
        scale = scale.max(p.x.abs()).max(p.y.abs());
    }
    let segs = |pts: &[Vec3], closed: bool| -> Vec<(Vec3, Vec3)> {
        let mut out = Vec::new();
        if pts.len() < 2 {
            return out;
        }
        let count = if closed { pts.len() } else { pts.len() - 1 };
        for i in 0..count {
            out.push((pts[i], pts[(i + 1) % pts.len()]));
        }
        out
    };
    let segs_a = segs(&pts_a, a.closed);
    let segs_b = segs(&pts_b, b.closed);
    let mut hits: Vec<Vec3> = Vec::new();
    for &(p1, p2) in &segs_a {
        for &(p3, p4) in &segs_b {
            if let Some(pt) = segment_intersection_xy(p1, p2, p3, p4) {
                if hits.iter().all(|h| h.distance(pt) > 1e-7 * scale) {
                    hits.push(pt);
                }
            }
        }
    }
    if hits.is_empty() {
        return Ok(match op {
            0 => vec![a.clone(), b.clone()],
            1 => vec![a.clone()],
            _ => Vec::new(),
        });
    }
    let split_params = |curve: &NurbsCurve| -> Vec<f64> {
        let (s, e) = curve.domain();
        let tol = 1e-9 * (e - s).abs().max(1.0);
        let mut params: Vec<f64> = vec![s, e];
        for h in &hits {
            let (u, _, _) = curve.closest_param(*h);
            if u > s && u < e {
                params.push(u);
            }
        }
        params.sort_by(|x, y| x.partial_cmp(y).unwrap_or(std::cmp::Ordering::Equal));
        params.retain(|&u| {
            // keep first of each near-duplicate run (scan from the end keeps order simple)
            true
        });
        let mut deduped: Vec<f64> = Vec::new();
        for u in params {
            match deduped.last() {
                Some(&last) if (u - last).abs() <= tol => {}
                _ => deduped.push(u),
            }
        }
        deduped
    };
    let params_a = split_params(a);
    let params_b = split_params(b);
    let mut out: Vec<NurbsCurve> = Vec::new();
    let mut consider = |curve: &NurbsCurve, params: &[f64], other_poly: &[Vec3], is_a: bool, out: &mut Vec<NurbsCurve>| {
        for w in params.windows(2) {
            let (u0, u1) = (w[0], w[1]);
            let Some(piece) = piece_curve(curve, u0, u1) else { continue };
            let mid = curve.evaluate((u0 + u1) * 0.5);
            let inside_other = point_on_or_in_polygon(mid, other_poly, scale);
            let keep = match (op, is_a) {
                (0, _) => !inside_other,
                (1, true) => !inside_other,
                (1, false) => false,
                _ => inside_other,
            };
            if keep {
                out.push(piece);
            }
        }
    };
    consider(a, &params_a, &pts_b, true, &mut out);
    consider(b, &params_b, &pts_a, false, &mut out);
    Ok(out)
}

/// Extract points (`ExtractPt`): the control point positions.
pub fn nurbs_extract_pt(curve: &NurbsCurve) -> Vec<Vec3> {
    curve.control_points.iter().map(|cp| cp.pos).collect()
}

/// Duplicate border (`DupBorder`): the outer-loop edges of every face,
/// in face order, directed as stored.
pub fn nurbs_dup_border(solid: &BrepSolid) -> Vec<NurbsCurve> {
    let mut out = Vec::new();
    for face in &solid.faces {
        if let Some(loop0) = face.loops.first() {
            for edge in &loop0.edges {
                out.push(directed_edge_curve(&edge.curve, edge.reversed));
            }
        } else {
            for e in 0..4 {
                out.push(boundary_curve(&face.surface, e));
            }
        }
    }
    out
}

/// Duplicate edge (`DupEdge`): all loop edges of face `face_idx`
/// (empty when the index is out of range).
pub fn nurbs_dup_edge(solid: &BrepSolid, face_idx: usize) -> Vec<NurbsCurve> {
    let Some(face) = solid.faces.get(face_idx) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    if face.loops.is_empty() {
        for e in 0..4 {
            out.push(boundary_curve(&face.surface, e));
        }
        return out;
    }
    for lp in &face.loops {
        for edge in &lp.edges {
            out.push(directed_edge_curve(&edge.curve, edge.reversed));
        }
    }
    out
}

/// Ribbon offset (`Ribbon` / `RibbonOffset`): the ruled surface from
/// `curve` to `curve` shifted by `normal` (normalized) times `width`.
pub fn nurbs_ribbon_offset(curve: &NurbsCurve, width: f64, normal: Vec3) -> NurbsResult<NurbsSurface> {
    check_curve(curve, "ribbon")?;
    if !finite_vec(normal) || normal.length() < 1e-300 {
        return Err(invalid("ribbon normal must be a finite non-zero vector"));
    }
    if !width.is_finite() || width == 0.0 {
        return Err(invalid("ribbon width must be finite and non-zero"));
    }
    let offset = normal.normalize().scale(width);
    Ok(NurbsSurface::extrude(curve, offset))
}

/// GCon continuity (`GCon`): `(G0 gap, G1 angle in degrees, G2
/// curvature delta)` between the closest pair of endpoints of the
/// two curves (tangents oriented along the c1 → c2 connection).
pub fn nurbs_gcon(c1: &NurbsCurve, c2: &NurbsCurve) -> (f64, f64, f64) {
    if c1.control_points.is_empty() || c2.control_points.is_empty() {
        return (0.0, 0.0, 0.0);
    }
    let ends1: [(bool, Vec3, f64); 2] = [
        (true, c1.start_point(), c1.domain().0),
        (false, c1.end_point(), c1.domain().1),
    ];
    let ends2: [(bool, Vec3, f64); 2] = [
        (true, c2.start_point(), c2.domain().0),
        (false, c2.end_point(), c2.domain().1),
    ];
    let mut best: Option<(f64, usize, usize)> = None;
    for (i, (_, p1, _)) in ends1.iter().enumerate() {
        for (j, (_, p2, _)) in ends2.iter().enumerate() {
            let d = p1.distance(*p2);
            if best.map_or(true, |(bd, _, _)| d < bd) {
                best = Some((d, i, j));
            }
        }
    }
    let Some((gap, i, j)) = best else {
        return (0.0, 0.0, 0.0);
    };
    let (a_is_start, _, ua) = ends1[i];
    let (b_is_start, _, ub) = ends2[j];
    let mut t1 = if a_is_start {
        c1.tangent(ua).scale(-1.0)
    } else {
        c1.tangent(ua)
    };
    let mut t2 = if b_is_start {
        c2.tangent(ub)
    } else {
        c2.tangent(ub).scale(-1.0)
    };
    let _ = (&mut t1, &mut t2);
    let angle = if t1.length() > 1e-300 && t2.length() > 1e-300 {
        let dot = (t1.normalize().dot(t2.normalize())).clamp(-1.0, 1.0);
        dot.acos().to_degrees()
    } else {
        0.0
    };
    let k1 = curvature_at(c1, ua);
    let k2 = curvature_at(c2, ub);
    (gap, angle, (k1 - k2).abs())
}

// ---------------------------------------------------------------------------
// 2. Surfaces & solids / holes
// ---------------------------------------------------------------------------

/// Surface point grid (`SrfPtGrid` / `SrfControlPtGrid`): the
/// tensor-product B-spline surface interpolating the `u_count x
/// v_count` row-major point grid `pts` (index `iu * v_count + iv`).
pub fn nurbs_srf_pt_grid(u_count: usize, v_count: usize, pts: &[Vec3]) -> NurbsResult<NurbsSurface> {
    if u_count < 2 || v_count < 2 {
        return Err(invalid("point grid needs at least 2x2 points"));
    }
    if pts.len() != u_count * v_count {
        return Err(invalid(format!(
            "point grid expects {} points for {u_count}x{v_count}, got {}",
            u_count * v_count,
            pts.len()
        )));
    }
    if pts.iter().any(|p| !finite_vec(*p)) {
        return Err(invalid("point grid points must be finite"));
    }
    let params_u: Vec<f64> = (0..u_count).map(|i| i as f64 / (u_count - 1) as f64).collect();
    let params_v: Vec<f64> = (0..v_count).map(|i| i as f64 / (v_count - 1) as f64).collect();
    let deg_u = 3usize.min(u_count - 1).max(1);
    let deg_v = 3usize.min(v_count - 1).max(1);
    let knots_u = averaged_knots(&params_u, deg_u);
    let knots_v = averaged_knots(&params_v, deg_v);
    let mat_u: Vec<Vec<f64>> = params_u.iter().map(|&u| basis_row(u_count, deg_u, &knots_u, u)).collect();
    let mat_v: Vec<Vec<f64>> = params_v.iter().map(|&v| basis_row(v_count, deg_v, &knots_v, v)).collect();
    let rhs_u: Vec<Vec<f64>> = (0..u_count)
        .map(|iu| {
            let mut row = Vec::with_capacity(v_count * 3);
            for iv in 0..v_count {
                let p = pts[iu * v_count + iv];
                row.extend_from_slice(&[p.x, p.y, p.z]);
            }
            row
        })
        .collect();
    let fallback = |pts: &[Vec3]| -> NurbsResult<NurbsSurface> {
        let cps: Vec<ControlPoint> = pts.iter().map(|&p| ControlPoint::unweighted(p)).collect();
        make_surface(u_count, v_count, deg_u, deg_v, cps)
    };
    let Some(x_rows) = solve_system(&mat_u, &rhs_u) else {
        return fallback(pts);
    };
    let mut cps: Vec<ControlPoint> = Vec::with_capacity(u_count * v_count);
    for iu in 0..u_count {
        let rhs_v: Vec<Vec<f64>> = (0..v_count)
            .map(|iv| vec![x_rows[iu][iv * 3], x_rows[iu][iv * 3 + 1], x_rows[iu][iv * 3 + 2]])
            .collect();
        match solve_system(&mat_v, &rhs_v) {
            Some(rows) => {
                for row in &rows {
                    cps.push(ControlPoint::unweighted(Vec3::new(row[0], row[1], row[2])));
                }
            }
            None => return fallback(pts),
        }
    }
    NurbsSurface::new(deg_u, deg_v, knots_u, knots_v, u_count, v_count, cps)
}

/// Developable loft (`DevLoft`): the ruled/lofted surface through the
/// two sections. `samples` is the requested resolution along the
/// sections (validated; the exact loft passes through both sections).
pub fn nurbs_dev_loft(c1: &NurbsCurve, c2: &NurbsCurve, samples: usize) -> NurbsResult<NurbsSurface> {
    check_curve(c1, "dev-loft first")?;
    check_curve(c2, "dev-loft second")?;
    if samples < 2 {
        return Err(invalid("dev-loft needs at least two samples"));
    }
    Ok(NurbsSurface::loft(&[c1.clone(), c2.clone()]))
}

/// Drape (`Drape`): a grid surface over the target mesh bounding box,
/// dropped from the plane at `z_top` onto the highest mesh triangle
/// under each grid point (nearest mesh vertex height when no triangle
/// covers the point). The grid has `nx` by `ny` points.
pub fn nurbs_drape_surface(target: &TriMesh, nx: usize, ny: usize, z_top: f64) -> NurbsResult<NurbsSurface> {
    if nx < 2 || ny < 2 {
        return Err(invalid("drape grid needs at least 2x2 points"));
    }
    if !z_top.is_finite() {
        return Err(invalid("drape top height must be finite"));
    }
    if target.positions.is_empty() {
        return Err(invalid("drape target mesh is empty"));
    }
    let verts: Vec<Vec3> = target.positions.iter().map(|p| Vec3::from_f32(*p)).collect();
    let mut min = verts[0];
    let mut max = verts[0];
    for v in &verts {
        min.x = min.x.min(v.x);
        min.y = min.y.min(v.y);
        min.z = min.z.min(v.z);
        max.x = max.x.max(v.x);
        max.y = max.y.max(v.y);
        max.z = max.z.max(v.z);
    }
    let tris: Vec<[Vec3; 3]> = target
        .indices
        .chunks_exact(3)
        .filter_map(|t| {
            let (a, b, c) = (t[0] as usize, t[1] as usize, t[2] as usize);
            if a < verts.len() && b < verts.len() && c < verts.len() {
                Some([verts[a], verts[b], verts[c]])
            } else {
                None
            }
        })
        .collect();
    let mut pts: Vec<Vec3> = Vec::with_capacity(nx * ny);
    for iu in 0..nx {
        let x = if nx == 1 { min.x } else { min.x + (max.x - min.x) * iu as f64 / (nx - 1) as f64 };
        for iv in 0..ny {
            let y = if ny == 1 { min.y } else { min.y + (max.y - min.y) * iv as f64 / (ny - 1) as f64 };
            let mut best_z: Option<f64> = None;
            for tri in &tris {
                let (a, b, c) = (tri[0], tri[1], tri[2]);
                let denom = (b.y - c.y) * (a.x - c.x) + (c.x - b.x) * (a.y - c.y);
                if denom.abs() < 1e-300 {
                    continue;
                }
                let w1 = ((b.y - c.y) * (x - c.x) + (c.x - b.x) * (y - c.y)) / denom;
                let w2 = ((c.y - a.y) * (x - c.x) + (a.x - c.x) * (y - c.y)) / denom;
                let w3 = 1.0 - w1 - w2;
                if w1 >= -1e-9 && w2 >= -1e-9 && w3 >= -1e-9 {
                    let z = w1 * a.z + w2 * b.z + w3 * c.z;
                    if z <= z_top + 1e-9 && best_z.map_or(true, |bz| z > bz) {
                        best_z = Some(z);
                    }
                }
            }
            let z = match best_z {
                Some(z) => z,
                None => {
                    // Nearest vertex in XY.
                    let mut best_d = f64::INFINITY;
                    let mut bz = min.z;
                    for v in &verts {
                        let d = (v.x - x) * (v.x - x) + (v.y - y) * (v.y - y);
                        if d < best_d {
                            best_d = d;
                            bz = v.z;
                        }
                    }
                    bz
                }
            };
            pts.push(Vec3::new(x, y, z));
        }
    }
    nurbs_srf_pt_grid(nx, ny, &pts)
}

/// Paraboloid (`Paraboloid`): closed solid of revolution whose curved
/// face is the paraboloid `z = height * (1 - (r/radius)^2)` from the
/// base rim at `origin` to the apex at `origin + (0, 0, height)`,
/// closed by a planar disk at the base.
pub fn nurbs_paraboloid(origin: Vec3, radius: f64, height: f64) -> NurbsResult<BrepSolid> {
    if !finite_vec(origin) {
        return Err(invalid("paraboloid origin must be finite"));
    }
    if !radius.is_finite() || radius <= 0.0 {
        return Err(invalid("paraboloid radius must be positive and finite"));
    }
    if !height.is_finite() || height <= 0.0 {
        return Err(invalid("paraboloid height must be positive and finite"));
    }
    let profile = NurbsCurve::new(
        2,
        vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
        vec![
            ControlPoint::unweighted(origin.add(Vec3::new(radius, 0.0, 0.0))),
            ControlPoint::unweighted(origin.add(Vec3::new(radius * 0.5, 0.0, height))),
            ControlPoint::unweighted(origin.add(Vec3::new(0.0, 0.0, height))),
        ],
        false,
    )?;
    let lateral = NurbsSurface::revolve(&profile, origin, Vec3::unit_z(), 360.0).flip_normal();
    let circle = circle_curve_at(origin, Vec3::unit_x(), Vec3::unit_y(), radius)?;
    let cap = fan_surface(&circle, origin)?;
    Ok(BrepSolid {
        name: "Paraboloid".to_string(),
        faces: vec![BrepFace::new(lateral), BrepFace::new(cap)],
        closed: true,
    })
}

/// Truncated pyramid (`TruncatedPyramid`): a regular `sides`-gon
/// frustum centred on the Z axis through `origin`, with bottom radius
/// `r_bottom` at `origin.z` and top radius `r_top` at
/// `origin.z + height`, closed by planar caps.
pub fn nurbs_truncated_pyramid(
    origin: Vec3,
    sides: usize,
    r_bottom: f64,
    r_top: f64,
    height: f64,
) -> NurbsResult<BrepSolid> {
    if !finite_vec(origin) {
        return Err(invalid("pyramid origin must be finite"));
    }
    if sides < 3 {
        return Err(invalid("truncated pyramid needs at least three sides"));
    }
    if !r_bottom.is_finite() || r_bottom <= 0.0 {
        return Err(invalid("pyramid bottom radius must be positive and finite"));
    }
    if !r_top.is_finite() || r_top < 0.0 {
        return Err(invalid("pyramid top radius must be non-negative and finite"));
    }
    if !height.is_finite() || height <= 0.0 {
        return Err(invalid("pyramid height must be positive and finite"));
    }
    let ring = |r: f64, z: f64| -> Vec<Vec3> {
        (0..sides)
            .map(|i| {
                let a = 2.0 * std::f64::consts::PI * i as f64 / sides as f64;
                origin.add(Vec3::new(r * a.cos(), r * a.sin(), z))
            })
            .collect()
    };
    let bottom_pts = ring(r_bottom, 0.0);
    let top_pts = ring(r_top, height);
    let mut faces: Vec<BrepFace> = Vec::new();
    for i in 0..sides {
        let j = (i + 1) % sides;
        let cps = vec![
            ControlPoint::unweighted(bottom_pts[i]),
            ControlPoint::unweighted(top_pts[i]),
            ControlPoint::unweighted(bottom_pts[j]),
            ControlPoint::unweighted(top_pts[j]),
        ];
        let srf = NurbsSurface::new(
            1,
            1,
            vec![0.0, 0.0, 1.0, 1.0],
            vec![0.0, 0.0, 1.0, 1.0],
            2,
            2,
            cps,
        )?;
        faces.push(BrepFace::new(srf));
    }
    let profile_curve = |pts: &[Vec3]| -> NurbsResult<NurbsCurve> {
        let mut cps: Vec<ControlPoint> = pts.iter().map(|&p| ControlPoint::unweighted(p)).collect();
        cps.push(cps[0]);
        NurbsCurve::new(1, clamped_uniform_knots(cps.len(), 1), cps, false)
    };
    let bottom = fan_surface(&profile_curve(&bottom_pts)?, origin)?;
    faces.push(BrepFace::new(bottom));
    let top_centre = origin.add(Vec3::new(0.0, 0.0, height));
    let top = fan_surface(&profile_curve(&top_pts)?, top_centre)?.flip_normal();
    faces.push(BrepFace::new(top));
    Ok(BrepSolid {
        name: "TruncatedPyramid".to_string(),
        faces,
        closed: true,
    })
}

/// Extrude surface (`ExtrudeSrf` family): the closed solid between
/// `srf` and its translate by `dir`, closed by the four boundary
/// walls extruded along `dir`. Faces are oriented outwards.
pub fn nurbs_extrude_srf(srf: &NurbsSurface, dir: Vec3) -> NurbsResult<BrepSolid> {
    check_surface(srf, "extrude")?;
    if !finite_vec(dir) || dir.length() < 1e-12 {
        return Err(invalid("extrusion direction must be a finite non-zero vector"));
    }
    let centre = surface_midpoint(srf).add(dir.scale(0.5));
    let bottom = orient_outward(srf.clone(), surface_midpoint(srf).sub(centre));
    let top_srf = srf.translate(dir);
    let top = orient_outward(top_srf.clone(), surface_midpoint(&top_srf).sub(centre));
    let mut faces = vec![BrepFace::new(bottom), BrepFace::new(top)];
    for e in 0..4 {
        let wall = NurbsSurface::extrude(&boundary_curve(srf, e), dir);
        let outward = surface_midpoint(&wall).sub(centre);
        faces.push(BrepFace::new(orient_outward(wall, outward)));
    }
    Ok(BrepSolid {
        name: "ExtrudedSurface".to_string(),
        faces,
        closed: true,
    })
}

/// Extrude curve along curve (`ExtrudeCrvAlongCrv`): sweep `profile`
/// along `path` (parallel-transport frames via
/// [`NurbsSurface::sweep1`]).
pub fn nurbs_extrude_crv_along_crv(profile: &NurbsCurve, path: &NurbsCurve) -> NurbsResult<NurbsSurface> {
    check_curve(profile, "sweep profile")?;
    check_curve(path, "sweep path")?;
    Ok(NurbsSurface::sweep1(path, profile))
}

/// Edge of `srf` closest to `target_point`: returns (edge, midpoint).
fn closest_edge(srf: &NurbsSurface, target_point: Vec3) -> (usize, Vec3) {
    let mut best_edge = 0usize;
    let mut best_pt = Vec3::zero();
    let mut best_d = f64::INFINITY;
    for e in 0..4 {
        let c = boundary_curve(srf, e);
        let mid = point_at_fraction(&c, 0.5);
        let d = mid.distance(target_point);
        if d < best_d {
            best_d = d;
            best_edge = e;
            best_pt = mid;
        }
    }
    (best_edge, best_pt)
}

/// Connect surfaces (`ConnectSrf`): the lofted surface between the
/// closest boundary edges of `s1` and `s2`.
pub fn nurbs_connect_srf(s1: &NurbsSurface, s2: &NurbsSurface) -> NurbsResult<NurbsSurface> {
    check_surface(s1, "connect first")?;
    check_surface(s2, "connect second")?;
    // Closest edge pair by midpoint distance.
    let mut best: Option<(usize, usize, f64)> = None;
    for e1 in 0..4 {
        let m1 = point_at_fraction(&boundary_curve(s1, e1), 0.5);
        for e2 in 0..4 {
            let m2 = point_at_fraction(&boundary_curve(s2, e2), 0.5);
            let d = m1.distance(m2);
            if best.map_or(true, |(_, _, bd)| d < bd) {
                best = Some((e1, e2, d));
            }
        }
    }
    let (e1, e2, _) = best.unwrap();
    let b1 = boundary_curve(s1, e1);
    let mut b2 = boundary_curve(s2, e2);
    if b2.end_point().distance(b1.start_point()) < b2.start_point().distance(b1.start_point()) {
        b2 = b2.reverse();
    }
    Ok(NurbsSurface::loft(&[b1, b2]))
}

/// Point on `srf` at fraction `a` along `edge` and fraction `b`
/// across the surface from that edge (b = 0 on the edge).
fn point_from_edge(srf: &NurbsSurface, edge: usize, a: f64, b: f64) -> Vec3 {
    let (u0, u1) = srf.domain_u();
    let (v0, v1) = srf.domain_v();
    let (u, v) = match edge {
        0 => (u0 + (u1 - u0) * b, v0 + (v1 - v0) * a),
        1 => (u0 + (u1 - u0) * (1.0 - b), v0 + (v1 - v0) * a),
        2 => (u0 + (u1 - u0) * a, v0 + (v1 - v0) * b),
        _ => (u0 + (u1 - u0) * a, v0 + (v1 - v0) * (1.0 - b)),
    };
    srf.evaluate(u, v)
}

fn along_count(srf: &NurbsSurface, edge: usize) -> usize {
    if edge < 2 {
        srf.num_v
    } else {
        srf.num_u
    }
}

fn across_count(srf: &NurbsSurface, edge: usize) -> usize {
    if edge < 2 {
        srf.num_u
    } else {
        srf.num_v
    }
}

/// Merge surfaces (`MergeSrf`): join `s1` and `s2` along their
/// closest edges into a single surface spanning both patches
/// (sampled concatenation re-interpolated as one tensor-product
/// surface; exact for planes sharing an edge).
pub fn nurbs_merge_srf(s1: &NurbsSurface, s2: &NurbsSurface) -> NurbsResult<NurbsSurface> {
    check_surface(s1, "merge first")?;
    check_surface(s2, "merge second")?;
    let mut best: Option<(usize, usize, f64)> = None;
    for e1 in 0..4 {
        let m1 = point_at_fraction(&boundary_curve(s1, e1), 0.5);
        for e2 in 0..4 {
            let m2 = point_at_fraction(&boundary_curve(s2, e2), 0.5);
            let d = m1.distance(m2);
            if best.map_or(true, |(_, _, bd)| d < bd) {
                best = Some((e1, e2, d));
            }
        }
    }
    let (e1, e2, _) = best.unwrap();
    let na = along_count(s1, e1).max(along_count(s2, e2)).max(2);
    let nb1 = across_count(s1, e1).max(2);
    let nb2 = across_count(s2, e2).max(2);
    // Align the along-edge direction of s2 with s1.
    let s1_start = point_from_edge(s1, e1, 0.0, 0.0);
    let s2_a0 = point_from_edge(s2, e2, 0.0, 0.0);
    let s2_a1 = point_from_edge(s2, e2, 1.0, 0.0);
    let flip_a2 = s2_a1.distance(s1_start) < s2_a0.distance(s1_start);
    let total_v = nb1 + nb2 - 1;
    let mut pts: Vec<Vec3> = Vec::with_capacity(na * total_v);
    for ia in 0..na {
        let a = ia as f64 / (na - 1) as f64;
        let a2 = if flip_a2 { 1.0 - a } else { a };
        for j in 0..nb1 {
            let b = 1.0 - j as f64 / (nb1 - 1) as f64;
            pts.push(point_from_edge(s1, e1, a, b));
        }
        for k in 1..nb2 {
            let b = k as f64 / (nb2 - 1) as f64;
            pts.push(point_from_edge(s2, e2, a2, b));
        }
    }
    nurbs_srf_pt_grid(na, total_v, &pts)
}

/// Match surface (`MatchSrf`): a surface with the same control-net
/// dimensions as `srf` that interpolates `target` at the
/// corresponding grid parameters (so its corners/edges follow the
/// target surface).
pub fn nurbs_match_srf(srf: &NurbsSurface, target: &NurbsSurface) -> NurbsResult<NurbsSurface> {
    check_surface(srf, "matched")?;
    check_surface(target, "match target")?;
    let (tu0, tu1) = target.domain_u();
    let (tv0, tv1) = target.domain_v();
    let mut pts: Vec<Vec3> = Vec::with_capacity(srf.num_u * srf.num_v);
    for iu in 0..srf.num_u {
        let fu = if srf.num_u == 1 { 0.5 } else { iu as f64 / (srf.num_u - 1) as f64 };
        for iv in 0..srf.num_v {
            let fv = if srf.num_v == 1 { 0.5 } else { iv as f64 / (srf.num_v - 1) as f64 };
            pts.push(target.evaluate(tu0 + (tu1 - tu0) * fu, tv0 + (tv1 - tv0) * fv));
        }
    }
    nurbs_srf_pt_grid(srf.num_u.max(2), srf.num_v.max(2), &pts)
}

/// Round hole (`RoundHole` and variants): appends the cylindrical
/// hole wall of the given `radius` and `depth` along `axis` from
/// `center`, plus its flat bottom cap, to a copy of `solid`.
pub fn nurbs_round_hole(
    solid: &BrepSolid,
    center: Vec3,
    axis: Vec3,
    radius: f64,
    depth: f64,
) -> NurbsResult<BrepSolid> {
    if !finite_vec(center) || !finite_vec(axis) {
        return Err(invalid("hole centre and axis must be finite"));
    }
    if axis.length() < 1e-12 {
        return Err(invalid("hole axis must be non-zero"));
    }
    if !radius.is_finite() || radius <= 0.0 {
        return Err(invalid("hole radius must be positive and finite"));
    }
    if !depth.is_finite() || depth <= 0.0 {
        return Err(invalid("hole depth must be positive and finite"));
    }
    if solid.faces.is_empty() {
        return Err(invalid("cannot cut a hole into an empty solid"));
    }
    let (ax, e1, e2) = orthonormal_basis(axis);
    let start = center.add(e1.scale(radius));
    let profile = NurbsCurve::line(start, start.add(ax.scale(depth)));
    let wall = NurbsSurface::revolve(&profile, center, ax, 360.0);
    let bottom_centre = center.add(ax.scale(depth));
    let circle = circle_curve_at(bottom_centre, e1, e2, radius)?;
    let cap = fan_surface(&circle, bottom_centre)?;
    let mut faces = solid.faces.clone();
    faces.push(BrepFace::new(wall));
    faces.push(BrepFace::new(cap));
    Ok(BrepSolid {
        name: format!("{}WithRoundHole", solid.name),
        faces,
        closed: solid.closed,
    })
}

fn ray_triangle(origin: Vec3, dir: Vec3, a: Vec3, b: Vec3, c: Vec3) -> Option<f64> {
    let e1 = b - a;
    let e2 = c - a;
    let p = dir.cross(e2);
    let det = e1.dot(p);
    if det.abs() < 1e-300 {
        return None;
    }
    let inv = 1.0 / det;
    let tv = origin - a;
    let u = tv.dot(p) * inv;
    if !(0.0..=1.0).contains(&u) {
        return None;
    }
    let q = tv.cross(e1);
    let v = dir.dot(q) * inv;
    if v < 0.0 || u + v > 1.0 {
        return None;
    }
    let t = e2.dot(q) * inv;
    if t.is_finite() && t > 0.0 {
        Some(t)
    } else {
        None
    }
}

/// Thickness analysis (`ThicknessAnalysis`): for sample points on the
/// faces, casts a ray along the inward surface normal through the
/// tessellation of the solid and records the distance to the first
/// exit hit. Returns `(min, max, average)` (all zero when no ray
/// hits anything). Roughly `samples` points are taken per face.
pub fn nurbs_thickness_analysis(solid: &BrepSolid, samples: usize) -> (f64, f64, f64) {
    if samples == 0 || solid.faces.is_empty() {
        return (0.0, 0.0, 0.0);
    }
    let n = (samples as f64).sqrt().ceil() as usize;
    let n = n.clamp(2, 20);
    // Global tessellation for ray exits.
    let mut tris: Vec<[Vec3; 3]> = Vec::new();
    let mut min = Vec3::new(f64::INFINITY, f64::INFINITY, f64::INFINITY);
    let mut max = Vec3::new(f64::NEG_INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    for face in &solid.faces {
        let mesh: TriMesh = face.tessellate(n, n, "thickness");
        let verts: Vec<Vec3> = mesh.positions.iter().map(|p| Vec3::from_f32(*p)).collect();
        for v in &verts {
            min.x = min.x.min(v.x);
            min.y = min.y.min(v.y);
            min.z = min.z.min(v.z);
            max.x = max.x.max(v.x);
            max.y = max.y.max(v.y);
            max.z = max.z.max(v.z);
        }
        for t in mesh.indices.chunks_exact(3) {
            let (a, b, c) = (t[0] as usize, t[1] as usize, t[2] as usize);
            if a < verts.len() && b < verts.len() && c < verts.len() {
                tris.push([verts[a], verts[b], verts[c]]);
            }
        }
    }
    if tris.is_empty() {
        return (0.0, 0.0, 0.0);
    }
    let diag = (max - min).length();
    let eps = if diag.is_finite() && diag > 0.0 { diag * 1e-6 } else { 1e-9 };
    let mut lo = f64::INFINITY;
    let mut hi = f64::NEG_INFINITY;
    let mut sum = 0.0;
    let mut count = 0usize;
    for face in &solid.faces {
        let srf = &face.surface;
        let (u0, u1) = srf.domain_u();
        let (v0, v1) = srf.domain_v();
        if !(u1 > u0 && v1 > v0) {
            continue;
        }
        for iu in 0..n {
            for iv in 0..n {
                let fu = (iu as f64 + 0.5) / n as f64;
                let fv = (iv as f64 + 0.5) / n as f64;
                let u = u0 + (u1 - u0) * fu;
                let v = v0 + (v1 - v0) * fv;
                let p = srf.evaluate(u, v);
                let mut normal = srf.normal(u, v);
                if face.reversed {
                    normal = normal.scale(-1.0);
                }
                if normal.length() < 1e-300 || !finite_vec(p) {
                    continue;
                }
                let dir = normal.scale(-1.0).normalize();
                let origin = p.add(dir.scale(eps));
                let mut best: Option<f64> = None;
                for tri in &tris {
                    if let Some(t) = ray_triangle(origin, dir, tri[0], tri[1], tri[2]) {
                        if t > eps && best.map_or(true, |bt| t < bt) {
                            best = Some(t);
                        }
                    }
                }
                if let Some(t) = best {
                    if t.is_finite() {
                        lo = lo.min(t);
                        hi = hi.max(t);
                        sum += t;
                        count += 1;
                    }
                }
            }
        }
    }
    if count == 0 {
        (0.0, 0.0, 0.0)
    } else {
        (lo, hi, sum / count as f64)
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn approx(actual: f64, expected: f64, tol: f64) {
        assert!(
            (actual - expected).abs() < tol,
            "expected {actual} ~= {expected} (tol {tol})"
        );
    }

    fn vec_approx(actual: Vec3, expected: Vec3, tol: f64) {
        let d = actual.distance(expected);
        assert!(d < tol, "expected {actual:?} ~= {expected:?} (diff {d}, tol {tol})");
    }

    fn line(a: Vec3, b: Vec3) -> NurbsCurve {
        NurbsCurve::line(a, b)
    }

    #[test]
    fn catenary_endpoints_length_and_sag() {
        let p1 = Vec3::new(0.0, 0.0, 0.0);
        let p2 = Vec3::new(2.0, 0.0, 0.0);
        let c = nurbs_catenary(p1, p2, 3.0, 21).unwrap();
        vec_approx(c.start_point(), p1, 1e-9);
        vec_approx(c.end_point(), p2, 1e-9);
        let mid = point_at_fraction(&c, 0.5);
        assert!(mid.z < -0.05, "catenary should sag below the chord, mid = {mid:?}");
        let len = c.approximate_length(200);
        assert!((len - 3.0).abs() < 0.15, "arc length {len} should be near 3");
        // Straight limit and error cases.
        let straight = nurbs_catenary(p1, p2, 2.0, 11).unwrap();
        vec_approx(point_at_fraction(&straight, 0.5), Vec3::new(1.0, 0.0, 0.0), 1e-9);
        assert!(nurbs_catenary(p1, p2, 1.0, 11).is_err());
        assert!(nurbs_catenary(p1, p2, 3.0, 1).is_err());
        assert!(nurbs_catenary(p1, p1, 3.0, 11).is_err());
    }

    #[test]
    fn parabola_vertex_and_endpoints() {
        let vertex = Vec3::new(0.0, 0.0, 0.0);
        let focus = Vec3::new(0.0, 0.0, 1.0);
        let c = nurbs_parabola(vertex, focus, 2.0, 21).unwrap();
        // Both ends sit at height extent^2/(4f) = 1 above the vertex,
        // offset `extent` sideways from the axis.
        approx(c.start_point().z, 1.0, 0.05);
        approx(c.end_point().z, 1.0, 0.05);
        vec_approx(point_at_fraction(&c, 0.5), vertex, 0.05);
        assert!(c.approximate_length(100) > 4.0);
        assert!(nurbs_parabola(vertex, vertex, 2.0, 11).is_err());
        assert!(nurbs_parabola(vertex, focus, 0.0, 11).is_err());
    }

    #[test]
    fn hyperbola_branch_vertex() {
        let c = nurbs_hyperbola(Vec3::zero(), 2.0, 1.0, 1.0, 21).unwrap();
        vec_approx(c.start_point(), Vec3::new(2.0 * 1.0f64.cosh(), -1.0f64.sinh(), 0.0), 1e-6);
        vec_approx(point_at_fraction(&c, 0.5), Vec3::new(2.0, 0.0, 0.0), 0.05);
        // Every point satisfies (x/a)^2 - (y/b)^2 = 1 approximately.
        for i in 0..=10 {
            let p = point_at_fraction(&c, i as f64 / 10.0);
            let val = (p.x / 2.0).powi(2) - (p.y).powi(2);
            approx(val, 1.0, 0.05);
        }
        assert!(nurbs_hyperbola(Vec3::zero(), 0.0, 1.0, 1.0, 11).is_err());
        assert!(nurbs_hyperbola(Vec3::zero(), 2.0, 1.0, -1.0, 11).is_err());
    }

    #[test]
    fn curve_through_pt_interpolates() {
        let pts = vec![
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(1.0, 1.0, 0.0),
            Vec3::new(2.0, 0.0, 0.0),
            Vec3::new(3.0, 1.0, 0.0),
        ];
        let c = nurbs_curve_through_pt(&pts, 3, false).unwrap();
        vec_approx(c.start_point(), pts[0], 1e-9);
        vec_approx(c.end_point(), pts[3], 1e-9);
        let (_, _, d) = c.closest_param(pts[1]);
        assert!(d < 1e-6, "curve should pass through pts[1], dist {d}");
        let (_, _, d2) = c.closest_param(pts[2]);
        assert!(d2 < 1e-6, "curve should pass through pts[2], dist {d2}");
        // Degree is honoured when the point count allows it.
        let pts6: Vec<Vec3> = (0..6).map(|i| Vec3::new(i as f64, (i % 2) as f64, 0.0)).collect();
        let c2 = nurbs_curve_through_pt(&pts6, 2, false).unwrap();
        assert_eq!(c2.degree, 2);
        let closed = nurbs_curve_through_pt(&pts, 3, true).unwrap();
        assert!(closed.closed);
        vec_approx(closed.start_point(), pts[0], 1e-6);
        assert!(nurbs_curve_through_pt(&pts[..1], 3, false).is_err());
        assert!(nurbs_curve_through_pt(&pts, 0, false).is_err());
    }

    #[test]
    fn arc_blend_connects_tangentially() {
        let c1 = line(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.0, 0.0));
        let c2 = line(Vec3::new(2.0, 1.0, 0.0), Vec3::new(2.0, 3.0, 0.0));
        let blend = nurbs_arc_blend(&c1, &c2).unwrap();
        vec_approx(blend.start_point(), Vec3::new(1.0, 0.0, 0.0), 1e-9);
        vec_approx(blend.end_point(), Vec3::new(2.0, 1.0, 0.0), 1e-9);
        let t0 = blend.tangent(blend.domain().0);
        assert!(t0.dot(Vec3::unit_x()) > 0.9, "start tangent should follow c1, {t0:?}");
        let t1 = blend.tangent(blend.domain().1);
        assert!(t1.dot(Vec3::unit_y()) > 0.5, "end tangent should follow c2 direction, {t1:?}");
        assert!(nurbs_arc_blend(&line(Vec3::zero(), Vec3::zero()), &c2).is_ok());
        let empty = NurbsCurve {
            degree: 1,
            knots: vec![0.0, 0.0, 1.0, 1.0],
            control_points: Vec::new(),
            closed: false,
        };
        assert!(nurbs_arc_blend(&empty, &c2).is_err());
    }

    #[test]
    fn connect_curves_endpoints() {
        let c1 = line(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.0, 0.0));
        let c2 = line(Vec3::new(3.0, 0.0, 0.0), Vec3::new(4.0, 1.0, 0.0));
        let conn = nurbs_connect_curves(&c1, &c2).unwrap();
        vec_approx(conn.start_point(), Vec3::new(1.0, 0.0, 0.0), 1e-9);
        vec_approx(conn.end_point(), Vec3::new(3.0, 0.0, 0.0), 1e-9);
        // Reversed c2 still connects to its nearer end.
        let c2r = c2.reverse();
        let conn2 = nurbs_connect_curves(&c1, &c2r).unwrap();
        vec_approx(conn2.end_point(), Vec3::new(3.0, 0.0, 0.0), 1e-9);
    }

    #[test]
    fn fair_curve_smooths_spike() {
        let pts = vec![
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(1.0, 0.0, 0.0),
            Vec3::new(2.0, 3.0, 0.0),
            Vec3::new(3.0, 0.0, 0.0),
            Vec3::new(4.0, 0.0, 0.0),
        ];
        let c = NurbsCurve::from_control_points(&pts, 3, false).unwrap();
        let before = point_at_fraction(&c, 0.5).y;
        let faired = nurbs_fair_curve(&c, 10, 0.5).unwrap();
        vec_approx(faired.start_point(), pts[0], 1e-9);
        vec_approx(faired.end_point(), pts[4], 1e-9);
        let after = point_at_fraction(&faired, 0.5).y;
        assert!(after < before, "fairing should lower the spike: {before} -> {after}");
        let same = nurbs_fair_curve(&c, 0, 0.5).unwrap();
        vec_approx(point_at_fraction(&same, 0.5), point_at_fraction(&c, 0.5), 1e-12);
        assert!(nurbs_fair_curve(&c, 1, -0.5).is_err());
    }

    #[test]
    fn fit_curve_control_point_count() {
        let pts = vec![
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(1.0, 2.0, 0.0),
            Vec3::new(3.0, 2.0, 0.0),
            Vec3::new(4.0, 0.0, 0.0),
        ];
        let c = NurbsCurve::from_control_points(&pts, 3, false).unwrap();
        let fitted = nurbs_fit_curve(&c, 9).unwrap();
        assert_eq!(fitted.control_points.len(), 9);
        vec_approx(fitted.start_point(), c.start_point(), 1e-9);
        vec_approx(fitted.end_point(), c.end_point(), 1e-9);
        let fitted2 = nurbs_fit_curve(&c, 2).unwrap();
        assert_eq!(fitted2.control_points.len(), 2);
        assert!(nurbs_fit_curve(&c, 1).is_err());
    }

    #[test]
    fn insert_and_remove_knot() {
        let pts: Vec<Vec3> = (0..7).map(|i| Vec3::new(i as f64, (i % 2) as f64, 0.0)).collect();
        let c = NurbsCurve::from_control_points(&pts, 3, false).unwrap();
        let before = c.evaluate(0.3);
        let ins = nurbs_insert_knot(&c, 0.5).unwrap();
        assert_eq!(ins.control_points.len(), c.control_points.len() + 1);
        vec_approx(ins.evaluate(0.3), before, 1e-9);
        assert!(nurbs_insert_knot(&c, 0.0).is_err());
        assert!(nurbs_insert_knot(&c, 2.0).is_err());
        // Remove an interior knot (knots are 0x4, 1/3, 2/3, 1x4).
        let removed = nurbs_remove_knot(&c, 4).unwrap();
        assert_eq!(removed.control_points.len(), c.control_points.len() - 1);
        vec_approx(removed.start_point(), c.start_point(), 1e-9);
        vec_approx(removed.end_point(), c.end_point(), 1e-9);
        assert!(nurbs_remove_knot(&c, 0).is_err());
        assert!(nurbs_remove_knot(&c, 999).is_err());
    }

    #[test]
    fn crv_seam_moves_start() {
        let circle = NurbsCurve::circle_on_plane(Plane::xy(), 2.0).unwrap();
        let at_quarter = circle.evaluate(0.25);
        let seam = nurbs_crv_seam(&circle, 0.25).unwrap();
        assert!(seam.closed);
        vec_approx(seam.start_point(), at_quarter, 1e-6);
        let len_ratio = seam.approximate_length(200) / circle.approximate_length(200);
        assert!((len_ratio - 1.0).abs() < 0.05, "seam curve length ratio {len_ratio}");
        assert!(nurbs_crv_seam(&circle, 5.0).is_err());
        // Open curve: seam at an end is the identity.
        let open = line(Vec3::zero(), Vec3::unit_x());
        vec_approx(nurbs_crv_seam(&open, 0.0).unwrap().start_point(), Vec3::zero(), 1e-12);
        let second = nurbs_crv_seam(&open, 0.5).unwrap();
        vec_approx(second.start_point(), Vec3::new(0.5, 0.0, 0.0), 1e-9);
    }

    #[test]
    fn curve_boolean_disjoint_and_overlapping() {
        let a = NurbsCurve::circle_on_plane(Plane::xy(), 1.0).unwrap();
        let b = NurbsCurve::circle_on_plane(
            Plane {
                origin: Vec3::new(5.0, 0.0, 0.0),
                x_axis: Vec3::unit_x(),
                y_axis: Vec3::unit_y(),
                normal: Vec3::unit_z(),
            },
            1.0,
        )
        .unwrap();
        assert_eq!(nurbs_curve_boolean_2d(&a, &b, 0).unwrap().len(), 2);
        assert_eq!(nurbs_curve_boolean_2d(&a, &b, 1).unwrap().len(), 1);
        assert!(nurbs_curve_boolean_2d(&a, &b, 2).unwrap().is_empty());
        assert!(nurbs_curve_boolean_2d(&a, &b, 3).is_err());
        let b2 = b.translate(Vec3::new(-4.0, 0.0, 0.0)); // centres 1 apart, overlapping
        let union = nurbs_curve_boolean_2d(&a, &b2, 0).unwrap();
        assert!(!union.is_empty());
        let inter = nurbs_curve_boolean_2d(&a, &b2, 2).unwrap();
        assert!(!inter.is_empty());
        let diff = nurbs_curve_boolean_2d(&a, &b2, 1).unwrap();
        assert!(!diff.is_empty());
    }

    #[test]
    fn extract_pt_and_dup() {
        let pts = vec![Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 1.0, 0.0), Vec3::new(2.0, 0.0, 0.0)];
        let c = NurbsCurve::polyline(&pts, false).unwrap();
        assert_eq!(nurbs_extract_pt(&c), pts);
        let solid = BrepSolid::box_solid(Vec3::zero(), 2.0, 2.0, 2.0);
        let border = nurbs_dup_border(&solid);
        assert!(!border.is_empty());
        let face0 = nurbs_dup_edge(&solid, 0);
        assert!(!face0.is_empty());
        assert!(nurbs_dup_edge(&solid, 999).is_empty());
    }

    #[test]
    fn ribbon_offset_width() {
        let c = line(Vec3::new(0.0, 0.0, 0.0), Vec3::new(2.0, 0.0, 0.0));
        let srf = nurbs_ribbon_offset(&c, 1.5, Vec3::unit_z()).unwrap();
        let (u0, u1) = srf.domain_u();
        let (v0, v1) = srf.domain_v();
        vec_approx(srf.evaluate(u0, v0), Vec3::new(0.0, 0.0, 0.0), 1e-9);
        vec_approx(srf.evaluate(u1, v0), Vec3::new(2.0, 0.0, 0.0), 1e-9);
        vec_approx(srf.evaluate(u0, v1), Vec3::new(0.0, 0.0, 1.5), 1e-9);
        vec_approx(srf.evaluate(u1, v1), Vec3::new(2.0, 0.0, 1.5), 1e-9);
        assert!(nurbs_ribbon_offset(&c, 1.0, Vec3::zero()).is_err());
        assert!(nurbs_ribbon_offset(&c, 0.0, Vec3::unit_z()).is_err());
    }

    #[test]
    fn gcon_reports_gap_angle_curvature() {
        let c1 = line(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.0, 0.0));
        let c2 = line(Vec3::new(1.0, 2.0, 0.0), Vec3::new(1.0, 4.0, 0.0));
        let (gap, angle, dcurv) = nurbs_gcon(&c1, &c2);
        approx(gap, 2.0, 1e-9);
        approx(angle, 90.0, 1e-6);
        approx(dcurv, 0.0, 1e-12);
        // Collinear continuation is G1.
        let c3 = line(Vec3::new(2.0, 0.0, 0.0), Vec3::new(3.0, 0.0, 0.0));
        let (gap2, angle2, _) = nurbs_gcon(&c1, &c3);
        approx(gap2, 1.0, 1e-9);
        assert!(angle2 < 1e-6);
    }

    #[test]
    fn srf_pt_grid_interpolates() {
        // 3x3 grid, centre raised.
        let mut pts = Vec::new();
        for iu in 0..3 {
            for iv in 0..3 {
                let z = if iu == 1 && iv == 1 { 1.0 } else { 0.0 };
                pts.push(Vec3::new(iu as f64, iv as f64, z));
            }
        }
        let srf = nurbs_srf_pt_grid(3, 3, &pts).unwrap();
        assert_eq!(srf.num_u, 3);
        assert_eq!(srf.num_v, 3);
        let (u0, u1) = srf.domain_u();
        let (v0, v1) = srf.domain_v();
        vec_approx(srf.evaluate(u0, v0), pts[0], 1e-9);
        vec_approx(srf.evaluate(u1, v1), *pts.last().unwrap(), 1e-9);
        vec_approx(srf.evaluate((u0 + u1) * 0.5, (v0 + v1) * 0.5), Vec3::new(1.0, 1.0, 1.0), 1e-9);
        assert!(nurbs_srf_pt_grid(2, 2, &pts[..3]).is_err());
        assert!(nurbs_srf_pt_grid(1, 3, &pts).is_err());
    }

    #[test]
    fn dev_loft_passes_through_sections() {
        let c1 = line(Vec3::new(0.0, 0.0, 0.0), Vec3::new(2.0, 0.0, 0.0));
        let c2 = line(Vec3::new(0.0, 2.0, 1.0), Vec3::new(2.0, 2.0, 1.0));
        let srf = nurbs_dev_loft(&c1, &c2, 16).unwrap();
        let (u0, u1) = srf.domain_u();
        let (v0, v1) = srf.domain_v();
        vec_approx(srf.evaluate(u0, v0), c1.start_point(), 1e-6);
        vec_approx(srf.evaluate(u1, v0), c1.end_point(), 1e-6);
        vec_approx(srf.evaluate(u0, v1), c2.start_point(), 1e-6);
        vec_approx(srf.evaluate((u0 + u1) * 0.5, (v0 + v1) * 0.5), Vec3::new(1.0, 1.0, 0.5), 1e-6);
        assert!(nurbs_dev_loft(&c1, &c2, 0).is_err());
    }

    #[test]
    fn drape_follows_mesh_top() {
        let mut mesh = TriMesh::new("flat");
        mesh.add_vertex(Vec3::new(0.0, 0.0, 1.0));
        mesh.add_vertex(Vec3::new(2.0, 0.0, 1.0));
        mesh.add_vertex(Vec3::new(2.0, 2.0, 1.0));
        mesh.add_vertex(Vec3::new(0.0, 2.0, 1.0));
        mesh.add_triangle_indices(0, 1, 2);
        mesh.add_triangle_indices(0, 2, 3);
        let srf = nurbs_drape_surface(&mesh, 5, 5, 5.0).unwrap();
        let (u0, u1) = srf.domain_u();
        let (v0, v1) = srf.domain_v();
        approx(srf.evaluate((u0 + u1) * 0.5, (v0 + v1) * 0.5).z, 1.0, 1e-6);
        approx(srf.evaluate(u0, v0).z, 1.0, 1e-6);
        assert!(nurbs_drape_surface(&mesh, 1, 5, 5.0).is_err());
        let empty = TriMesh::new("empty");
        assert!(nurbs_drape_surface(&empty, 5, 5, 5.0).is_err());
    }

    #[test]
    fn paraboloid_is_closed_solid() {
        let solid = nurbs_paraboloid(Vec3::new(0.0, 0.0, 0.0), 2.0, 3.0).unwrap();
        assert!(solid.closed);
        assert_eq!(solid.faces.len(), 2);
        // Apex of the curved face reaches z = height; rim reaches radius.
        let mut max_z = f64::NEG_INFINITY;
        let mut max_r = 0.0f64;
        for face in &solid.faces {
            let (u0, u1) = face.surface.domain_u();
            let (v0, v1) = face.surface.domain_v();
            for i in 0..=8 {
                for j in 0..=8 {
                    let p = face.surface.evaluate(
                        u0 + (u1 - u0) * i as f64 / 8.0,
                        v0 + (v1 - v0) * j as f64 / 8.0,
                    );
                    max_z = max_z.max(p.z);
                    max_r = max_r.max((p.x * p.x + p.y * p.y).sqrt());
                }
            }
        }
        approx(max_z, 3.0, 1e-6);
        approx(max_r, 2.0, 1e-6);
        assert!(nurbs_paraboloid(Vec3::zero(), 0.0, 1.0).is_err());
        assert!(nurbs_paraboloid(Vec3::zero(), 1.0, -1.0).is_err());
    }

    #[test]
    fn truncated_pyramid_faces() {
        let solid = nurbs_truncated_pyramid(Vec3::zero(), 4, 2.0, 1.0, 2.0).unwrap();
        assert!(solid.closed);
        assert_eq!(solid.faces.len(), 6); // 4 sides + 2 caps
        let mut max_z = f64::NEG_INFINITY;
        for face in &solid.faces {
            let (u0, u1) = face.surface.domain_u();
            let (v0, v1) = face.surface.domain_v();
            for i in 0..=4 {
                for j in 0..=4 {
                    let p = face.surface.evaluate(
                        u0 + (u1 - u0) * i as f64 / 4.0,
                        v0 + (v1 - v0) * j as f64 / 4.0,
                    );
                    max_z = max_z.max(p.z);
                }
            }
        }
        approx(max_z, 2.0, 1e-9);
        assert!(nurbs_truncated_pyramid(Vec3::zero(), 2, 1.0, 1.0, 1.0).is_err());
        assert!(nurbs_truncated_pyramid(Vec3::zero(), 4, 0.0, 1.0, 1.0).is_err());
    }

    #[test]
    fn extrude_srf_makes_closed_solid() {
        let srf = NurbsSurface::plane(Plane::xy(), 2.0, 2.0);
        let solid = nurbs_extrude_srf(&srf, Vec3::new(0.0, 0.0, 1.0)).unwrap();
        assert!(solid.closed);
        assert_eq!(solid.faces.len(), 6);
        assert!(nurbs_extrude_srf(&srf, Vec3::zero()).is_err());
    }

    #[test]
    fn extrude_crv_along_crv_sweeps() {
        let profile = line(Vec3::zero(), Vec3::new(0.0, 1.0, 0.0));
        let path = line(Vec3::zero(), Vec3::new(3.0, 0.0, 0.0));
        let srf = nurbs_extrude_crv_along_crv(&profile, &path).unwrap();
        let (u0, u1) = srf.domain_u();
        let (v0, v1) = srf.domain_v();
        let p00 = srf.evaluate(u0, v0);
        let p01 = srf.evaluate(u0, v1);
        assert!(finite_vec(p00) && finite_vec(p01));
        // Profile end is carried along the path.
        let mut ymax = f64::NEG_INFINITY;
        let mut xmax = f64::NEG_INFINITY;
        for i in 0..=8 {
            for j in 0..=8 {
                let p = srf.evaluate(
                    u0 + (u1 - u0) * i as f64 / 8.0,
                    v0 + (v1 - v0) * j as f64 / 8.0,
                );
                ymax = ymax.max(p.y);
                xmax = xmax.max(p.x);
            }
        }
        assert!(ymax > 0.9, "swept surface should reach profile extent, ymax {ymax}");
        assert!(xmax > 2.9, "swept surface should reach path end, xmax {xmax}");
    }

    #[test]
    fn connect_and_merge_srf() {
        let s1 = NurbsSurface::plane(Plane::xy(), 2.0, 2.0);
        let plane2 = Plane {
            origin: Vec3::new(3.0, 0.0, 0.0),
            x_axis: Vec3::unit_x(),
            y_axis: Vec3::unit_y(),
            normal: Vec3::unit_z(),
        };
        let s2 = NurbsSurface::plane(plane2, 2.0, 2.0);
        let conn = nurbs_connect_srf(&s1, &s2).unwrap();
        let (u0, u1) = conn.domain_u();
        let (v0, v1) = conn.domain_v();
        vec_approx(conn.evaluate(u0, v0), s1.evaluate(u1, v0), 1e-6);
        // Adjacent planes (sharing the x=1 edge) merge exactly.
        let plane3 = Plane {
            origin: Vec3::new(2.0, 0.0, 0.0),
            x_axis: Vec3::unit_x(),
            y_axis: Vec3::unit_y(),
            normal: Vec3::unit_z(),
        };
        let s3 = NurbsSurface::plane(plane3, 2.0, 2.0);
        let merged = nurbs_merge_srf(&s1, &s3).unwrap();
        let (mu0, mu1) = merged.domain_u();
        let (mv0, mv1) = merged.domain_v();
        let lo = merged.evaluate(mu0, mv0);
        let hi = merged.evaluate(mu1, mv1);
        approx(lo.x.min(hi.x), -1.0, 1e-6);
        approx(lo.x.max(hi.x), 3.0, 1e-6);
        let mid = merged.evaluate((mu0 + mu1) * 0.5, (mv0 + mv1) * 0.5);
        approx(mid.x, 1.0, 1e-6);
        approx(mid.y, 0.0, 1e-6);
    }

    #[test]
    fn match_srf_follows_target() {
        let srf = NurbsSurface::plane(Plane::xy(), 2.0, 2.0);
        let target = NurbsSurface::plane(
            Plane {
                origin: Vec3::new(5.0, 0.0, 3.0),
                x_axis: Vec3::unit_x(),
                y_axis: Vec3::unit_y(),
                normal: Vec3::unit_z(),
            },
            4.0,
            4.0,
        );
        let matched = nurbs_match_srf(&srf, &target).unwrap();
        let (u0, u1) = matched.domain_u();
        let (v0, v1) = matched.domain_v();
        vec_approx(
            matched.evaluate((u0 + u1) * 0.5, (v0 + v1) * 0.5),
            Vec3::new(5.0, 0.0, 3.0),
            1e-9,
        );
        let (tu0, tu1) = target.domain_u();
        let (tv0, tv1) = target.domain_v();
        vec_approx(matched.evaluate(u0, v0), target.evaluate(tu0, tv0), 1e-9);
    }

    #[test]
    fn round_hole_adds_faces() {
        let solid = BrepSolid::box_solid(Vec3::zero(), 4.0, 4.0, 2.0);
        let before = solid.faces.len();
        let holed = nurbs_round_hole(&solid, Vec3::new(0.0, 0.0, 1.0), Vec3::unit_z(), 0.5, 1.0).unwrap();
        assert_eq!(holed.faces.len(), before + 2);
        // The cylindrical wall points sit at the hole radius from the axis.
        let wall = &holed.faces[before].surface;
        let (u0, u1) = wall.domain_u();
        let (v0, v1) = wall.domain_v();
        let p = wall.evaluate((u0 + u1) * 0.5, (v0 + v1) * 0.5);
        approx((p.x * p.x + p.y * p.y).sqrt(), 0.5, 1e-6);
        assert!(nurbs_round_hole(&solid, Vec3::zero(), Vec3::zero(), 0.5, 1.0).is_err());
        assert!(nurbs_round_hole(&solid, Vec3::zero(), Vec3::unit_z(), 0.0, 1.0).is_err());
        assert!(nurbs_round_hole(&solid, Vec3::zero(), Vec3::unit_z(), 0.5, 0.0).is_err());
    }

    #[test]
    fn thickness_of_box() {
        let solid = BrepSolid::box_solid(Vec3::zero(), 2.0, 2.0, 2.0);
        let (min, max, avg) = nurbs_thickness_analysis(&solid, 64);
        approx(min, 2.0, 0.05);
        approx(max, 2.0, 0.05);
        approx(avg, 2.0, 0.05);
        let empty = BrepSolid {
            name: "Empty".to_string(),
            faces: Vec::new(),
            closed: false,
        };
        assert_eq!(nurbs_thickness_analysis(&empty, 16), (0.0, 0.0, 0.0));
        assert_eq!(nurbs_thickness_analysis(&solid, 0), (0.0, 0.0, 0.0));
    }
}
