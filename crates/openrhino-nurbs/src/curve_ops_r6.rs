//! Rhino 6.0 core NURBS curve operations: ellipse / spiral / conic
//! construction, chamfering, extending, splitting and trimming,
//! end matching (G0/G1/G2), degree change, equal-count /
//! equal-length division, tweening, XY curve-curve intersection,
//! closing, flipping and tolerance simplification.
//!
//! Geometrically exact constructions (ellipse, conic, degree
//! elevation, splitting, trimming, flipping and the matched end
//! derivatives) are exact in the rational B-spline representation.
//! Operations that are inherently approximative in Rhino as well
//! (spiral sampling, degree lowering, tweening and simplification)
//! work by arc-length resampling followed by global interpolation
//! and state their tolerances in their documentation.

use crate::basis::{basis_funs, find_span};
use crate::curve::{ControlPoint, NurbsCurve};
use crate::{NurbsError, NurbsResult};
use openrhino_geom::{Plane, Vec3};

fn invalid(message: impl Into<String>) -> NurbsError {
    NurbsError::Invalid(message.into())
}

fn finite_vec(v: Vec3) -> bool {
    v.x.is_finite() && v.y.is_finite() && v.z.is_finite()
}

fn finite_plane(plane: &Plane) -> bool {
    finite_vec(plane.origin)
        && finite_vec(plane.x_axis)
        && finite_vec(plane.y_axis)
        && finite_vec(plane.normal)
        && plane.x_axis.length().is_finite()
        && plane.x_axis.length() > 1e-12
        && plane.y_axis.length().is_finite()
        && plane.y_axis.length() > 1e-12
}

fn check_curve(curve: &NurbsCurve) -> NurbsResult<()> {
    curve.validate()?;
    if curve.control_points.is_empty() {
        return Err(invalid("curve has no control points"));
    }
    if !(curve.domain().1 > curve.domain().0) {
        return Err(invalid("curve domain must have positive length"));
    }
    Ok(())
}

fn homogeneous(cp: &ControlPoint) -> [f64; 4] {
    [
        cp.weight * cp.pos.x,
        cp.weight * cp.pos.y,
        cp.weight * cp.pos.z,
        cp.weight,
    ]
}

fn from_homogeneous(h: [f64; 4]) -> NurbsResult<ControlPoint> {
    if !h.iter().all(|v| v.is_finite()) || h[3] <= 0.0 {
        return Err(invalid("homogeneous control point has a non-positive weight"));
    }
    Ok(ControlPoint::new(
        Vec3::new(h[0] / h[3], h[1] / h[3], h[2] / h[3]),
        h[3],
    ))
}

/// Distinct knot values of `curve`, in increasing order.
fn distinct_knots(curve: &NurbsCurve) -> Vec<f64> {
    let mut values = curve.knots.clone();
    values.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    values.dedup_by(|a, b| *a == *b);
    values
}

fn knot_multiplicity(knots: &[f64], u: f64) -> usize {
    knots.iter().filter(|&&value| value == u).count()
}

/// Dense arc-length table: uniform parameter samples, their
/// cumulative chord lengths and the total (approximate) length.
fn arc_length_table(curve: &NurbsCurve) -> (Vec<f64>, Vec<f64>, f64) {
    const DENSE: usize = 1024;
    let (lo, hi) = curve.domain();
    let mut params = Vec::with_capacity(DENSE + 1);
    let mut cumulative = Vec::with_capacity(DENSE + 1);
    let mut total = 0.0;
    let mut previous: Option<Vec3> = None;
    for i in 0..=DENSE {
        let u = lo + (hi - lo) * i as f64 / DENSE as f64;
        let point = curve.evaluate(u);
        if let Some(prev) = previous {
            total += prev.distance(point);
        }
        previous = Some(point);
        params.push(u);
        cumulative.push(total);
    }
    (params, cumulative, total)
}

/// Parameter at arc length `s` (clamped to `[0, total]`) in a table
/// built by [`arc_length_table`], linearly interpolated in `u`.
fn param_at_length_in_table(params: &[f64], cumulative: &[f64], s: f64) -> f64 {
    if cumulative.is_empty() || params.is_empty() {
        return 0.0;
    }
    let total = *cumulative.last().unwrap();
    if !(total > 0.0) || !s.is_finite() || s <= 0.0 {
        return params[0];
    }
    if s >= total {
        return *params.last().unwrap();
    }
    let mut lo = 0usize;
    let mut hi = cumulative.len() - 1;
    while lo + 1 < hi {
        let mid = (lo + hi) / 2;
        if cumulative[mid] <= s {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    let seg = cumulative[hi] - cumulative[lo];
    let t = if seg > 0.0 {
        ((s - cumulative[lo]) / seg).clamp(0.0, 1.0)
    } else {
        0.0
    };
    params[lo] + (params[hi] - params[lo]) * t
}

/// Approximate arc length of `curve` from a dense sampling.
fn curve_length(curve: &NurbsCurve) -> f64 {
    arc_length_table(curve).2
}

/// Parameter whose arc length from the domain start is `s`.
fn param_at_length(curve: &NurbsCurve, s: f64) -> f64 {
    let (params, cumulative, _total) = arc_length_table(curve);
    param_at_length_in_table(&params, &cumulative, s)
}

/// `count` points at uniform arc length. With `distinct_closed`
/// the points are the distinct points around the loop (for a
/// closed curve the last does not repeat the first); otherwise
/// both ends are included.
fn resample_by_arclength(curve: &NurbsCurve, count: usize, distinct_closed: bool) -> Vec<Vec3> {
    if count == 0 {
        return Vec::new();
    }
    let (params, cumulative, total) = arc_length_table(curve);
    if !(total > 0.0) {
        return vec![curve.evaluate(curve.domain().0); count];
    }
    (0..count)
        .map(|i| {
            let s = if distinct_closed {
                total * i as f64 / count as f64
            } else if count == 1 {
                0.0
            } else {
                total * i as f64 / (count - 1) as f64
            };
            let u = param_at_length_in_table(&params, &cumulative, s);
            curve.evaluate(u)
        })
        .collect()
}

/// Solve `matrix * x = rhs` (right-hand sides packed as points) by
/// Gauss-Jordan elimination with partial pivoting.
fn solve_points(matrix: Vec<Vec<f64>>, rhs: &[Vec3]) -> NurbsResult<Vec<Vec3>> {
    let n = rhs.len();
    if n == 0 || matrix.len() != n || matrix.iter().any(|row| row.len() != n) {
        return Err(invalid("interpolation system is not square"));
    }
    let mut aug: Vec<Vec<f64>> = matrix
        .into_iter()
        .zip(rhs)
        .map(|(row, b)| {
            let mut r = row;
            r.push(b.x);
            r.push(b.y);
            r.push(b.z);
            r
        })
        .collect();
    for col in 0..n {
        let mut pivot = col;
        let mut best = aug[col][col].abs();
        for r in (col + 1)..n {
            let candidate = aug[r][col].abs();
            if candidate > best {
                best = candidate;
                pivot = r;
            }
        }
        if best < 1e-14 {
            return Err(invalid("interpolation system is singular"));
        }
        if pivot != col {
            aug.swap(pivot, col);
        }
        let pivot_value = aug[col][col];
        for r in 0..n {
            if r == col {
                continue;
            }
            let factor = aug[r][col] / pivot_value;
            if factor == 0.0 {
                continue;
            }
            for c in col..(n + 3) {
                let value = aug[col][c] * factor;
                aug[r][c] -= value;
            }
        }
    }
    Ok((0..n)
        .map(|i| {
            Vec3::new(
                aug[i][n] / aug[i][i],
                aug[i][n + 1] / aug[i][i],
                aug[i][n + 2] / aug[i][i],
            )
        })
        .collect())
}

/// Global interpolation of `points` at `degree` (`1..=7`, clamped
/// to `points.len() - 1`): chord-length parameters, Piegl knot
/// averaging, clamped knots over `[0, 1]`.
fn interpolate_open_deg(points: &[Vec3], degree: usize) -> NurbsResult<NurbsCurve> {
    let n = points.len();
    if n < 2 {
        return Err(invalid("interpolation requires at least two points"));
    }
    if points.iter().any(|p| !finite_vec(*p)) {
        return Err(invalid("interpolation points must be finite"));
    }
    // Drop consecutive duplicates (keeping the ends distinct).
    let mut pts: Vec<Vec3> = Vec::with_capacity(n);
    for &p in points {
        if pts.last().map_or(true, |last: &Vec3| last.distance(p) > 1e-12) {
            pts.push(p);
        }
    }
    if pts.len() < 2 {
        return Err(invalid("interpolation points must span a positive length"));
    }
    let n = pts.len();
    let p = degree.clamp(1, 7).min(n - 1);
    let mut increments: Vec<f64> = pts.windows(2).map(|w| w[0].distance(w[1])).collect();
    if increments.iter().any(|d| !d.is_finite() || *d <= 0.0) {
        increments = vec![1.0; n - 1];
    }
    let total: f64 = increments.iter().sum();
    if !total.is_finite() || total <= 0.0 {
        return Err(invalid("interpolation points must span a positive length"));
    }
    let mut params = vec![0.0; n];
    let mut acc = 0.0;
    for i in 1..n {
        acc += increments[i - 1];
        params[i] = acc / total;
    }
    let mut knots = vec![0.0; n + p + 1];
    for slot in knots.iter_mut().skip(n) {
        *slot = 1.0;
    }
    if n > p + 1 {
        for j in 1..=(n - p - 1) {
            let avg: f64 = params[j..(j + p)].iter().sum::<f64>() / p as f64;
            knots[p + j] = avg;
        }
    }
    let mut matrix = vec![vec![0.0; n]; n];
    for i in 0..n {
        if i == 0 {
            matrix[i][0] = 1.0;
        } else if i == n - 1 {
            matrix[i][n - 1] = 1.0;
        } else {
            let span = find_span(n - 1, p, params[i], &knots);
            let basis = basis_funs(span, params[i], p, &knots);
            for (k, value) in basis.iter().enumerate() {
                let col = (span + k).saturating_sub(p);
                if col < n {
                    matrix[i][col] = *value;
                }
            }
        }
    }
    let solved = solve_points(matrix, &pts)?;
    let cps: Vec<ControlPoint> = solved.iter().map(|&pos| ControlPoint::unweighted(pos)).collect();
    NurbsCurve::new(p, knots, cps, false)
}

/// Periodic global interpolation of the distinct loop points at
/// `degree` (`1..=7`, clamped): uniform parameters `i / m`,
/// uniform periodic knots over `[0, 1]` and cyclically extended
/// control points.
fn interpolate_closed_deg(points: &[Vec3], degree: usize) -> NurbsResult<NurbsCurve> {
    let m = points.len();
    if m < 2 {
        return Err(invalid("closed interpolation requires at least two points"));
    }
    if points.iter().any(|p| !finite_vec(*p)) {
        return Err(invalid("interpolation points must be finite"));
    }
    if m == 2 {
        return NurbsCurve::polyline(points, true);
    }
    let p = degree.clamp(1, 7).min(m - 1);
    let num_q = m + p;
    let knots: Vec<f64> = (0..=(m + 2 * p))
        .map(|j| (j as f64 - p as f64) / m as f64)
        .collect();
    let mut matrix = vec![vec![0.0; m]; m];
    for i in 0..m {
        let u = i as f64 / m as f64;
        let span = find_span(num_q - 1, p, u, &knots);
        let basis = basis_funs(span, u, p, &knots);
        for (k, value) in basis.iter().enumerate() {
            let q_idx = (span + k) as i64 - p as i64;
            let c_idx = (q_idx - 1).rem_euclid(m as i64) as usize;
            matrix[i][c_idx] += *value;
        }
    }
    let solved = solve_points(matrix, points)?;
    let cps: Vec<ControlPoint> = (0..num_q)
        .map(|j| {
            let idx = (j as i64 - 1).rem_euclid(m as i64) as usize;
            ControlPoint::unweighted(solved[idx])
        })
        .collect();
    NurbsCurve::new(p, knots, cps, true)
}

/// Rebuild `curve` through `count` arc-length samples at `degree`.
fn rebuild_by_count(curve: &NurbsCurve, count: usize, degree: usize) -> NurbsResult<NurbsCurve> {
    if curve.closed {
        let points = resample_by_arclength(curve, count, true);
        interpolate_closed_deg(&points, degree)
    } else {
        let points = resample_by_arclength(curve, count, false);
        interpolate_open_deg(&points, degree)
    }
}

/// Insert knots so every interior knot has multiplicity `degree`
/// (Bezier extraction). Requires clamped ends and `degree >= 1`
/// so the spans partition into groups of `degree + 1` control
/// points sharing their endpoints.
fn bezier_extract(curve: &NurbsCurve) -> NurbsResult<NurbsCurve> {
    check_curve(curve)?;
    let p = curve.degree;
    if p == 0 {
        return Err(invalid("Bezier extraction requires degree at least 1"));
    }
    let (start, end) = curve.domain();
    let knots = &curve.knots;
    let head_clamped = knots.len() > p && knots[..=p].iter().all(|&v| v == start);
    let tail_start = knots.len().saturating_sub(p + 1);
    let tail_clamped = knots.len() > p && knots[tail_start..].iter().all(|&v| v == end);
    if !head_clamped || !tail_clamped {
        return Err(invalid(
            "Bezier extraction requires clamped curve ends",
        ));
    }
    let interior: Vec<f64> = distinct_knots(curve)
        .into_iter()
        .filter(|&v| v > start && v < end)
        .collect();
    let mut current = curve.clone();
    for v in &interior {
        while knot_multiplicity(&current.knots, *v) < p {
            current = current.insert_knot(*v)?;
        }
    }
    let spans = interior.len() + 1;
    if current.control_points.len() != spans * p + 1 {
        return Err(invalid(
            "Bezier extraction did not produce whole Bezier spans",
        ));
    }
    Ok(current)
}

/// Elevate one homogeneous Bezier span to `target_degree` by
/// repeated Bernstein degree elevation (exact).
fn elevate_span(span: &[[f64; 4]], target_degree: usize) -> Vec<[f64; 4]> {
    let mut current: Vec<[f64; 4]> = span.to_vec();
    while current.len() - 1 < target_degree {
        let p = current.len() - 1;
        let mut next = vec![[0.0; 4]; p + 2];
        next[0] = current[0];
        next[p + 1] = current[p];
        for i in 1..=p {
            let alpha = i as f64 / (p + 1) as f64;
            for c in 0..4 {
                next[i][c] = alpha * current[i - 1][c] + (1.0 - alpha) * current[i][c];
            }
        }
        current = next;
    }
    current
}

/// Exact degree elevation of a clamped curve via its Bezier spans.
fn elevate_exact(curve: &NurbsCurve, new_degree: usize) -> NurbsResult<NurbsCurve> {
    if new_degree == curve.degree {
        return Ok(curve.clone());
    }
    if new_degree < curve.degree {
        return Err(invalid("exact elevation cannot lower the degree"));
    }
    let extracted = bezier_extract(curve)?;
    let p = extracted.degree;
    let (start, end) = extracted.domain();
    let interior: Vec<f64> = distinct_knots(&extracted)
        .into_iter()
        .filter(|&v| v > start && v < end)
        .collect();
    let spans = interior.len() + 1;
    let mut homogeneous_cps: Vec<[f64; 4]> = Vec::new();
    for s in 0..spans {
        let span_cps: Vec<[f64; 4]> = extracted.control_points[s * p..=(s * p + p)]
            .iter()
            .map(homogeneous)
            .collect();
        let elevated = elevate_span(&span_cps, new_degree);
        if s == 0 {
            homogeneous_cps.extend_from_slice(&elevated);
        } else {
            // The first point of each span is the shared joint.
            homogeneous_cps.extend_from_slice(&elevated[1..]);
        }
    }
    let mut knots: Vec<f64> = vec![start; new_degree + 1];
    for v in &interior {
        knots.extend(std::iter::repeat_n(*v, new_degree));
    }
    knots.extend(std::iter::repeat_n(end, new_degree + 1));
    let mut cps = Vec::with_capacity(homogeneous_cps.len());
    for h in &homogeneous_cps {
        cps.push(from_homogeneous(*h)?);
    }
    NurbsCurve::new(new_degree, knots, cps, curve.closed)
}

/// Join two clamped curves whose joint endpoints coincide into a
/// single curve of the higher degree (exact; both curves are
/// elevated to the common degree first). The joint knot has
/// multiplicity `degree` in the result.
fn join_curves(a: &NurbsCurve, b: &NurbsCurve) -> NurbsResult<NurbsCurve> {
    let p = a.degree.max(b.degree);
    if p == 0 {
        return Err(invalid("cannot join degree-0 curves"));
    }
    let ea = elevate_exact(a, p)?;
    let eb = elevate_exact(b, p)?;
    let a_end = ea.domain().1;
    let b_start = eb.domain().0;
    let head_clamped = eb.knots.len() > p && eb.knots[..=p].iter().all(|&v| v == b_start);
    let tail_clamped =
        ea.knots.len() > p && ea.knots[ea.knots.len() - p - 1..].iter().all(|&v| v == a_end);
    if !head_clamped || !tail_clamped {
        return Err(invalid("joining requires clamped ends at the joint"));
    }
    let a_last = ea.control_points.last().unwrap().pos;
    let b_first = eb.control_points.first().unwrap().pos;
    if a_last.distance(b_first) > 1e-6 {
        return Err(invalid("curves do not meet at the joint"));
    }
    let shift = a_end - b_start;
    let mut knots: Vec<f64> = ea.knots[..ea.knots.len() - p].to_vec();
    if p > 1 {
        knots.extend(std::iter::repeat_n(a_end, p - 1));
    }
    knots.extend(eb.knots[p + 1..].iter().map(|v| v + shift));
    let mut cps = ea.control_points.clone();
    cps.extend_from_slice(&eb.control_points[1..]);
    NurbsCurve::new(p, knots, cps, false)
}

/// Full ellipse in `plane` with semi-axes `radius_u` (along
/// `plane.x_axis`) and `radius_v` (along `plane.y_axis`): an exact
/// rational quadratic curve (`degree == 2`, 9 control points,
/// weights `[1, sqrt(2)/2, 1, ...]`, closed) of which every point
/// satisfies `(u / radius_u)^2 + (v / radius_v)^2 == 1` in plane
/// coordinates. The curve starts at `plane.origin +
/// radius_u * plane.x_axis`.
pub fn nurbs_ellipse(plane: Plane, radius_u: f64, radius_v: f64) -> NurbsResult<NurbsCurve> {
    if !finite_plane(&plane) {
        return Err(invalid("ellipse plane must be finite with non-zero axes"));
    }
    if !radius_u.is_finite() || radius_u <= 0.0 {
        return Err(invalid(format!(
            "ellipse radius_u must be positive and finite, got {radius_u}"
        )));
    }
    if !radius_v.is_finite() || radius_v <= 0.0 {
        return Err(invalid(format!(
            "ellipse radius_v must be positive and finite, got {radius_v}"
        )));
    }
    let circle = NurbsCurve::circle_on_plane(plane, 1.0)?;
    // Scale the unit circle's control points per axis in plane
    // coordinates: a control point at plane coordinates (x, y)
    // moves to (radius_u * x, radius_v * y).
    let half = std::f64::consts::FRAC_1_SQRT_2;
    let local = [
        (radius_u, 0.0),
        (radius_u, radius_v),
        (0.0, radius_v),
        (-radius_u, radius_v),
        (-radius_u, 0.0),
        (-radius_u, -radius_v),
        (0.0, -radius_v),
        (radius_u, -radius_v),
        (radius_u, 0.0),
    ];
    let weights = [1.0, half, 1.0, half, 1.0, half, 1.0, half, 1.0];
    let cps: Vec<ControlPoint> = local
        .iter()
        .zip(weights)
        .map(|(&(x, y), w)| ControlPoint::new(plane.point_at(x, y), w))
        .collect();
    let _ = circle;
    NurbsCurve::new(2, circle.knots.clone(), cps, true)
}

/// Planar Archimedean spiral in `plane`: the radius grows
/// linearly from `start_radius` to `end_radius` as the angle runs
/// from `start_angle_deg` through `turns` full revolutions
/// (counter-clockwise in the plane frame). The spiral is a cubic
/// interpolating curve through 24 samples per turn (at least 9
/// points); its endpoints are exact, intermediate points match
/// the analytic spiral to interpolation accuracy.
pub fn nurbs_spiral(
    plane: Plane,
    start_radius: f64,
    end_radius: f64,
    turns: f64,
    start_angle_deg: f64,
) -> NurbsResult<NurbsCurve> {
    if !finite_plane(&plane) {
        return Err(invalid("spiral plane must be finite with non-zero axes"));
    }
    if !start_radius.is_finite() || start_radius < 0.0 {
        return Err(invalid(format!(
            "spiral start_radius must be finite and non-negative, got {start_radius}"
        )));
    }
    if !end_radius.is_finite() || end_radius < 0.0 {
        return Err(invalid(format!(
            "spiral end_radius must be finite and non-negative, got {end_radius}"
        )));
    }
    if start_radius == 0.0 && end_radius == 0.0 {
        return Err(invalid("spiral radii must not both be zero"));
    }
    if !turns.is_finite() || turns <= 0.0 || turns > 10.0 {
        return Err(invalid(format!(
            "spiral turns must be finite and in (0, 10], got {turns}"
        )));
    }
    if !start_angle_deg.is_finite() {
        return Err(invalid("spiral start angle must be finite"));
    }
    let segments = ((turns * 24.0).ceil() as usize).max(8);
    let points: Vec<Vec3> = (0..=segments)
        .map(|i| {
            let t = i as f64 / segments as f64;
            let angle = (start_angle_deg + 360.0 * turns * t).to_radians();
            let radius = start_radius + (end_radius - start_radius) * t;
            plane.point_at(radius * angle.cos(), radius * angle.sin())
        })
        .collect();
    interpolate_open_deg(&points, 3)
}

/// Conic arc (rational quadratic Bezier) from `start` to `end`
/// passing through the shoulder point `shoulder` at `u = 0.5`,
/// with middle weight `shoulder_weight`. The middle control
/// point is the tangent intersection recovered from the shoulder:
/// `P1 = ((0.5 + 0.5 w) S - 0.25 P0 - 0.25 P2) / (0.5 w)`.
/// `w < 1` gives an elliptical (circular for a circular arc)
/// section, `w == 1` a parabola and `w > 1` a hyperbola branch.
/// The endpoints and the shoulder point are reproduced exactly.
pub fn nurbs_conic(
    start: Vec3,
    shoulder: Vec3,
    end: Vec3,
    shoulder_weight: f64,
) -> NurbsResult<NurbsCurve> {
    if !finite_vec(start) || !finite_vec(shoulder) || !finite_vec(end) {
        return Err(invalid("conic points must be finite"));
    }
    if start.distance(end) < 1e-12 {
        return Err(invalid("conic start and end must be distinct"));
    }
    if !shoulder_weight.is_finite() || shoulder_weight <= 0.0 || shoulder_weight > 10.0 {
        return Err(invalid(format!(
            "conic shoulder weight must be finite and in (0, 10], got {shoulder_weight}"
        )));
    }
    let w = shoulder_weight;
    let mid = shoulder
        .scale(0.5 + 0.5 * w)
        - start.scale(0.25)
        - end.scale(0.25);
    let p1 = mid.scale(1.0 / (0.5 * w));
    if !finite_vec(p1) {
        return Err(invalid("conic middle control point must be finite"));
    }
    NurbsCurve::new(
        2,
        vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
        vec![
            ControlPoint::new(start, 1.0),
            ControlPoint::new(p1, w),
            ControlPoint::new(end, 1.0),
        ],
        false,
    )
}

/// Chamfer the corner where the end of `c1` meets the start of
/// `c2`: `c1` is trimmed back `distance1` along its arc length
/// from its end and `c2` is trimmed by `distance2` from its
/// start, and the trimmed ends are joined by a straight chamfer
/// segment. Returns `[trimmed_c1, chamfer_segment, trimmed_c2]`
/// (the segment is omitted when both distances are zero or the
/// trimmed ends coincide).
pub fn nurbs_chamfer_curves(
    c1: &NurbsCurve,
    c2: &NurbsCurve,
    distance1: f64,
    distance2: f64,
) -> NurbsResult<Vec<NurbsCurve>> {
    check_curve(c1)?;
    check_curve(c2)?;
    if !distance1.is_finite() || distance1 < 0.0 {
        return Err(invalid(format!(
            "chamfer distance1 must be finite and non-negative, got {distance1}"
        )));
    }
    if !distance2.is_finite() || distance2 < 0.0 {
        return Err(invalid(format!(
            "chamfer distance2 must be finite and non-negative, got {distance2}"
        )));
    }
    let len1 = curve_length(c1);
    let len2 = curve_length(c2);
    if distance1 >= len1 {
        return Err(invalid("chamfer distance1 must be shorter than c1"));
    }
    if distance2 >= len2 {
        return Err(invalid("chamfer distance2 must be shorter than c2"));
    }
    let (a0, a1) = c1.domain();
    let (b0, b1) = c2.domain();
    let u_cut1 = if distance1 == 0.0 {
        a1
    } else {
        param_at_length(c1, len1 - distance1)
    };
    let u_cut2 = if distance2 == 0.0 {
        b0
    } else {
        param_at_length(c2, distance2)
    };
    let trimmed1 = c1.subcurve(a0, u_cut1)?;
    let trimmed2 = c2.subcurve(u_cut2, b1)?;
    let mut out = vec![trimmed1];
    let p1 = out[0].end_point();
    let p2 = trimmed2.start_point();
    if p1.distance(p2) > 1e-12 {
        out.push(NurbsCurve::line(p1, p2));
    }
    out.push(trimmed2);
    Ok(out)
}

/// Extend `curve` by `length` (arc length, straight along the end
/// tangent) at its end (`at_end == true`) or its start. For
/// clamped curves the original is preserved exactly and a cubic
/// tangent segment is joined to it; otherwise the extended curve
/// is rebuilt by interpolation through arc-length samples plus
/// the new endpoint.
pub fn nurbs_extend_curve(curve: &NurbsCurve, at_end: bool, length: f64) -> NurbsResult<NurbsCurve> {
    check_curve(curve)?;
    if curve.closed {
        return Err(invalid("cannot extend a closed curve"));
    }
    if !length.is_finite() || length <= 0.0 {
        return Err(invalid(format!(
            "extension length must be positive and finite, got {length}"
        )));
    }
    let (lo, hi) = curve.domain();
    if at_end {
        let end = curve.evaluate(hi);
        let deriv = curve.derivative(hi);
        if deriv.length() < 1e-14 {
            return Err(invalid("curve end tangent vanishes"));
        }
        let dir = deriv.normalize();
        let ext_end = end + dir.scale(length);
        let segment = NurbsCurve::new(
            3,
            vec![0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0],
            vec![
                ControlPoint::unweighted(end),
                ControlPoint::unweighted(end + dir.scale(length / 3.0)),
                ControlPoint::unweighted(ext_end - dir.scale(length / 3.0)),
                ControlPoint::unweighted(ext_end),
            ],
            false,
        )?;
        if let Ok(joined) = join_curves(curve, &segment) {
            return Ok(joined);
        }
        let mut points = resample_by_arclength(curve, 17, false);
        points.push(ext_end);
        interpolate_open_deg(&points, curve.degree.max(1))
    } else {
        let start = curve.evaluate(lo);
        let deriv = curve.derivative(lo);
        if deriv.length() < 1e-14 {
            return Err(invalid("curve start tangent vanishes"));
        }
        let dir = deriv.normalize();
        let ext_start = start - dir.scale(length);
        let segment = NurbsCurve::new(
            3,
            vec![0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0],
            vec![
                ControlPoint::unweighted(ext_start),
                ControlPoint::unweighted(ext_start + dir.scale(length / 3.0)),
                ControlPoint::unweighted(start - dir.scale(length / 3.0)),
                ControlPoint::unweighted(start),
            ],
            false,
        )?;
        if let Ok(joined) = join_curves(&segment, curve) {
            return Ok(joined);
        }
        let mut points = vec![ext_start];
        points.extend(resample_by_arclength(curve, 17, false));
        interpolate_open_deg(&points, curve.degree.max(1))
    }
}

/// Split `curve` at parameter `u` (strictly inside its domain)
/// into the left and right sub-curves, which keep the original
/// absolute parameters and reproduce the original exactly.
pub fn nurbs_split_curve_at(curve: &NurbsCurve, u: f64) -> NurbsResult<(NurbsCurve, NurbsCurve)> {
    check_curve(curve)?;
    if !u.is_finite() {
        return Err(invalid("split parameter must be finite"));
    }
    let (lo, hi) = curve.domain();
    if !(u > lo && u < hi) {
        return Err(invalid(format!(
            "split parameter {u} must lie strictly inside the domain ({lo}, {hi})"
        )));
    }
    curve.split(u)
}

/// Trim `curve` to the sub-curve over `[u0, u1]` within its
/// domain (keeping absolute parameters). Requires finite
/// `u0 < u1` inside the domain; the ends may coincide with the
/// domain ends.
pub fn nurbs_trim_curve_domain(curve: &NurbsCurve, u0: f64, u1: f64) -> NurbsResult<NurbsCurve> {
    check_curve(curve)?;
    if !u0.is_finite() || !u1.is_finite() || !(u0 < u1) {
        return Err(invalid("trim requires finite u0 < u1"));
    }
    let (lo, hi) = curve.domain();
    if u0 < lo || u1 > hi {
        return Err(invalid(format!(
            "trim ({u0}, {u1}) outside domain ({lo}, {hi})"
        )));
    }
    curve.subcurve(u0, u1)
}

/// Continuity requested from [`nurbs_match_curves`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CurveMatchContinuity {
    /// Position only (G0).
    G0,
    /// Position and first derivative (G1).
    G1,
    /// Position, first and second derivatives (G2).
    G2,
}

/// Alias for [`CurveMatchContinuity`].
pub type MatchContinuity = CurveMatchContinuity;

fn match_end(
    source: &NurbsCurve,
    target: &NurbsCurve,
    continuity: CurveMatchContinuity,
) -> NurbsResult<NurbsCurve> {
    check_curve(source)?;
    check_curve(target)?;
    if source.closed {
        return Err(invalid("matching requires an open source curve"));
    }
    if source.degree == 0 {
        return Err(invalid("cannot match a degree-0 curve"));
    }
    let join_point = target.evaluate(target.domain().0);
    if !finite_vec(join_point) {
        return Err(invalid("match target start must be finite"));
    }
    let p_needed = match continuity {
        CurveMatchContinuity::G0 => source.degree.max(1),
        CurveMatchContinuity::G1 => source.degree.max(3),
        CurveMatchContinuity::G2 => source.degree.max(5),
    };
    let elevated = if p_needed == source.degree {
        source.clone()
    } else {
        elevate_exact(source, p_needed)?
    };
    let mut matched = bezier_extract(&elevated)?;
    let p = matched.degree;
    // Length of the last Bezier span in the global parameter.
    let values = distinct_knots(&matched);
    let span_start = if values.len() >= 2 {
        values[values.len() - 2]
    } else {
        matched.domain().0
    };
    let span_len = matched.domain().1 - span_start;
    if !(span_len > 0.0) {
        return Err(invalid("last span has zero parameter length"));
    }
    let last = matched.control_points.len() - 1;
    matched.control_points[last].pos = join_point;
    if continuity == CurveMatchContinuity::G0 {
        return Ok(matched);
    }
    let d1 = target.derivative(target.domain().0);
    if d1.length() < 1e-14 {
        return Err(invalid("match target start tangent vanishes"));
    }
    let d1_local = d1.scale(span_len);
    let second_last = matched.control_points[last - 1].pos;
    let new_second_last = join_point - d1_local.scale(1.0 / p as f64);
    matched.control_points[last - 1].pos = new_second_last;
    let _ = second_last;
    if continuity == CurveMatchContinuity::G2 {
        let d2 = target.second_derivative(target.domain().0);
        let d2_local = d2.scale(span_len * span_len);
        let denom = (p * (p - 1)) as f64;
        matched.control_points[last - 2].pos =
            d2_local.scale(1.0 / denom) - join_point + new_second_last.scale(2.0);
    }
    Ok(matched)
}

/// Match `source` to `target`: modify (a copy of) `source` so its
/// end meets the start of `target` with the requested
/// continuity -- G0 position, G1 additionally the first
/// derivative exactly, G2 additionally the second derivative
/// exactly (in the curves' own parameters). With
/// `match_at_start == true` the start of `source` is matched to
/// the end of `target` instead (by reversing both curves).
///
/// The untouched spans of `source` are preserved exactly; only
/// the control points of the last Bezier span needed for the
/// continuity move. Requires an open, clamped source curve (as
/// produced by the constructors in `curve.rs`) and falls back to
/// an error otherwise.
pub fn nurbs_match_curves(
    source: &NurbsCurve,
    target: &NurbsCurve,
    continuity: CurveMatchContinuity,
    match_at_start: bool,
) -> NurbsResult<NurbsCurve> {
    if match_at_start {
        let matched = match_end(&source.reverse(), &target.reverse(), continuity)?;
        Ok(matched.reverse())
    } else {
        match_end(source, target, continuity)
    }
}

/// Change the degree of `curve` to `new_degree` (`1..=7`).
/// Elevation (`new_degree > degree`) is exact for clamped curves
/// (Bezier-span elevation in homogeneous coordinates); for
/// unclamped curves it falls back to arc-length resampling plus
/// interpolation. Lowering the degree is inherently
/// approximative: the curve is resampled by arc length and
/// re-interpolated at the new degree with the same control-point
/// count (at least `new_degree + 1`).
pub fn nurbs_change_degree(curve: &NurbsCurve, new_degree: usize) -> NurbsResult<NurbsCurve> {
    check_curve(curve)?;
    if !(1..=7).contains(&new_degree) {
        return Err(invalid(format!(
            "new degree must be in 1..=7, got {new_degree}"
        )));
    }
    if new_degree == curve.degree {
        return Ok(curve.clone());
    }
    if new_degree > curve.degree {
        if let Ok(elevated) = elevate_exact(curve, new_degree) {
            return Ok(elevated);
        }
        // Unclamped (e.g. periodic) curve: approximative fallback.
        let spans = distinct_knots(curve)
            .iter()
            .filter(|&&v| v > curve.domain().0 && v < curve.domain().1)
            .count()
            + 1;
        let count = spans * new_degree + 1;
        return rebuild_by_count(curve, count.max(new_degree + 1), new_degree);
    }
    let count = curve.control_points.len().max(new_degree + 1);
    rebuild_by_count(curve, count, new_degree)
}

/// Divide `curve` into `count` equal arc-length segments,
/// returning the `count + 1` division points (both ends
/// included; for a closed curve the last repeats the first).
/// Points are spaced by arc length, not by parameter.
pub fn nurbs_divide_by_count(curve: &NurbsCurve, count: usize) -> NurbsResult<Vec<Vec3>> {
    check_curve(curve)?;
    if count == 0 {
        return Err(invalid("divide count must be at least 1"));
    }
    Ok(resample_by_arclength(curve, count + 1, false))
}

/// Divide `curve` into points spaced `segment_length` apart by
/// arc length, starting at the curve start and ending at its
/// end (the final segment may be shorter).
pub fn nurbs_divide_by_length(curve: &NurbsCurve, segment_length: f64) -> NurbsResult<Vec<Vec3>> {
    check_curve(curve)?;
    if !segment_length.is_finite() || segment_length <= 0.0 {
        return Err(invalid(format!(
            "segment length must be positive and finite, got {segment_length}"
        )));
    }
    let (params, cumulative, total) = arc_length_table(curve);
    if !(total > 0.0) {
        return Ok(vec![curve.evaluate(curve.domain().0)]);
    }
    let mut lengths: Vec<f64> = Vec::new();
    let mut s = 0.0;
    while s < total {
        lengths.push(s);
        s += segment_length;
        if slot_overflow(s, total) {
            break;
        }
    }
    if lengths.last().map_or(true, |&last| total - last > 1e-9 * (1.0 + total)) {
        lengths.push(total);
    }
    Ok(lengths
        .iter()
        .map(|&s| {
            let u = param_at_length_in_table(&params, &cumulative, s);
            curve.evaluate(u)
        })
        .collect())
}

fn slot_overflow(s: f64, total: f64) -> bool {
    s >= total
}

/// Tween curves between `c0` and `c1`: returns `count - 1`
/// intermediate curves (excluding the originals) at
/// `t = i / count` for `i = 1..count`, by blending arc-length
/// samples of the two curves (aligned by normalized arc length)
/// and interpolating each blend. Closed curves stay closed.
pub fn nurbs_tween_curves(
    c0: &NurbsCurve,
    c1: &NurbsCurve,
    count: usize,
) -> NurbsResult<Vec<NurbsCurve>> {
    check_curve(c0)?;
    check_curve(c1)?;
    if count < 2 {
        return Err(invalid(format!(
            "tween count must be at least 2, got {count}"
        )));
    }
    if c0.closed != c1.closed {
        return Err(invalid("tween curves must both be open or both closed"));
    }
    const SAMPLES: usize = 33;
    let distinct_closed = c0.closed;
    let pts0 = resample_by_arclength(c0, SAMPLES, distinct_closed);
    let pts1 = resample_by_arclength(c1, SAMPLES, distinct_closed);
    let mut out = Vec::with_capacity(count - 1);
    for i in 1..count {
        let t = i as f64 / count as f64;
        let blended: Vec<Vec3> = pts0
            .iter()
            .zip(pts1.iter())
            .map(|(&a, &b)| a.lerp(b, t))
            .collect();
        let curve = if distinct_closed {
            interpolate_closed_deg(&blended, 3)
        } else {
            interpolate_open_deg(&blended, 3)
        }?;
        out.push(curve);
    }
    Ok(out)
}

/// One XY-projected intersection of two curves: the midpoint of
/// the two curves' points at the intersection parameters and
/// the parameters on each curve.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CurveCurveIntersection {
    /// Midpoint of the two curve points (their XY projections
    /// coincide; Z is the average of the two Z values).
    pub point: Vec3,
    /// Parameter on the first curve.
    pub param_a: f64,
    /// Parameter on the second curve.
    pub param_b: f64,
}

/// Intersect two curves in their XY projection (Rhino
/// *CurveCurveIntersect* in the XY view): pairs of parameters
/// whose points share the same `(x, y)` (Z is ignored for the
/// intersection test) are found by dense segment-segment
/// crossing in XY and refined by 2D Newton iteration. Returns
/// the transversal intersections, deduplicated; overlapping
/// collinear stretches are not reported.
pub fn nurbs_curve_curve_intersect_xy(
    a: &NurbsCurve,
    b: &NurbsCurve,
) -> NurbsResult<Vec<CurveCurveIntersection>> {
    check_curve(a)?;
    check_curve(b)?;
    const SEGMENTS: usize = 256;
    let (a_lo, a_hi) = a.domain();
    let (b_lo, b_hi) = b.domain();
    let sample = |curve: &NurbsCurve, lo: f64, hi: f64, i: usize| {
        curve.evaluate(lo + (hi - lo) * i as f64 / SEGMENTS as f64)
    };
    let mut out: Vec<CurveCurveIntersection> = Vec::new();
    for i in 0..SEGMENTS {
        let p0 = sample(a, a_lo, a_hi, i);
        let p1 = sample(a, a_lo, a_hi, i + 1);
        let ua0 = a_lo + (a_hi - a_lo) * i as f64 / SEGMENTS as f64;
        let ua1 = a_lo + (a_hi - a_lo) * (i + 1) as f64 / SEGMENTS as f64;
        for j in 0..SEGMENTS {
            let q0 = sample(b, b_lo, b_hi, j);
            let q1 = sample(b, b_lo, b_hi, j + 1);
            let Some((t, u)) = segment_crossing_xy(p0, p1, q0, q1) else {
                continue;
            };
            let ub0 = b_lo + (b_hi - b_lo) * j as f64 / SEGMENTS as f64;
            let ub1 = b_lo + (b_hi - b_lo) * (j + 1) as f64 / SEGMENTS as f64;
            let mut ua = ua0 + (ua1 - ua0) * t;
            let mut ub = ub0 + (ub1 - ub0) * u;
            refine_intersection_xy(a, b, &mut ua, &mut ub);
            let pa = a.evaluate(ua);
            let pb = b.evaluate(ub);
            let residual = (pa.x - pb.x).hypot(pa.y - pb.y);
            if !residual.is_finite() || residual > 1e-6 {
                continue;
            }
            let point = (pa + pb).scale(0.5);
            let duplicate = out.iter().any(|hit: &CurveCurveIntersection| {
                (hit.param_a - ua).abs() < 1e-7 && (hit.param_b - ub).abs() < 1e-7
                    || hit.point.distance(point) < 1e-7
            });
            if !duplicate {
                out.push(CurveCurveIntersection {
                    point,
                    param_a: ua,
                    param_b: ub,
                });
            }
        }
    }
    Ok(out)
}

/// Segment-segment crossing in XY; returns the parameters along
/// each segment when the segments cross (excluding parallel /
/// collinear configurations).
fn segment_crossing_xy(p: Vec3, p2: Vec3, q: Vec3, q2: Vec3) -> Option<(f64, f64)> {
    let r = Vec3::new(p2.x - p.x, p2.y - p.y, 0.0);
    let s = Vec3::new(q2.x - q.x, q2.y - q.y, 0.0);
    let denom = r.x * s.y - r.y * s.x;
    if !denom.is_finite() || denom.abs() < 1e-300 {
        return None;
    }
    let qp = Vec3::new(q.x - p.x, q.y - p.y, 0.0);
    let t = (qp.x * s.y - qp.y * s.x) / denom;
    let u = (qp.x * r.y - qp.y * r.x) / denom;
    if t >= -1e-9 && t <= 1.0 + 1e-9 && u >= -1e-9 && u <= 1.0 + 1e-9 {
        Some((t.clamp(0.0, 1.0), u.clamp(0.0, 1.0)))
    } else {
        None
    }
}

/// Newton refinement of `a(ua).xy == b(ub).xy` in place.
fn refine_intersection_xy(a: &NurbsCurve, b: &NurbsCurve, ua: &mut f64, ub: &mut f64) {
    let (a_lo, a_hi) = a.domain();
    let (b_lo, b_hi) = b.domain();
    for _ in 0..32 {
        let pa = a.evaluate(*ua);
        let pb = b.evaluate(*ub);
        let err = Vec3::new(pa.x - pb.x, pa.y - pb.y, 0.0);
        if err.length() < 1e-13 {
            break;
        }
        let da = a.derivative(*ua);
        let db = b.derivative(*ub);
        // Jacobian columns: da.xy and -db.xy.
        let det = da.x * (-db.y) - (-db.x) * da.y;
        if !det.is_finite() || det.abs() < 1e-14 {
            break;
        }
        let rhs = -err;
        let du = ((-db.y) * rhs.x - (-db.x) * rhs.y) / det;
        let dv = (-da.y * rhs.x + da.x * rhs.y) / det;
        if !du.is_finite() || !dv.is_finite() {
            break;
        }
        let next_a = (*ua + du).clamp(a_lo, a_hi);
        let next_b = (*ub + dv).clamp(b_lo, b_hi);
        let converged = (next_a - *ua).abs() <= 1e-13 * (a_hi - a_lo).max(1e-300)
            && (next_b - *ub).abs() <= 1e-13 * (b_hi - b_lo).max(1e-300);
        *ua = next_a;
        *ub = next_b;
        if converged {
            break;
        }
    }
}

/// Close an open curve by appending a straight segment from its
/// end back to its start and marking the result closed. For
/// clamped curves the original part is preserved exactly. An
/// already-closed curve (or one whose ends already coincide,
/// which is simply flagged closed) is returned unchanged apart
/// from the flag.
pub fn nurbs_close_curve(curve: &NurbsCurve) -> NurbsResult<NurbsCurve> {
    check_curve(curve)?;
    if curve.control_points.len() < 2 {
        return Err(invalid("closing requires at least two control points"));
    }
    let start = curve.start_point();
    let end = curve.end_point();
    if curve.closed {
        return Ok(curve.clone());
    }
    if start.distance(end) <= 1e-9 {
        let mut closed = curve.clone();
        closed.closed = true;
        return Ok(closed);
    }
    if curve.degree == 0 {
        return Err(invalid("cannot close a degree-0 curve"));
    }
    let closing = NurbsCurve::line(end, start);
    if let Ok(mut joined) = join_curves(curve, &closing) {
        joined.closed = true;
        return Ok(joined);
    }
    // Fallback for unclamped curves: closed interpolation
    // through arc-length samples around the original loop.
    let mut points = resample_by_arclength(curve, 17, false);
    points.push(start);
    let mut closed = interpolate_closed_deg(&points, curve.degree.max(1))?;
    closed.closed = true;
    Ok(closed)
}

/// Flip `curve` end-to-end (reversed control polygon and
/// mirrored knots): the result satisfies
/// `flipped(u) == curve(start + end - u)` and starts where the
/// original ends.
pub fn nurbs_flip_curve(curve: &NurbsCurve) -> NurbsResult<NurbsCurve> {
    check_curve(curve)?;
    Ok(curve.reverse())
}

/// Maximum distance from dense samples of `rebuilt` to `original`
/// (via the original's closest-point projection).
fn max_deviation(original: &NurbsCurve, rebuilt: &NurbsCurve) -> f64 {
    const SAMPLES: usize = 33;
    let (lo, hi) = rebuilt.domain();
    let mut worst = 0.0;
    for i in 0..SAMPLES {
        let u = lo + (hi - lo) * i as f64 / (SAMPLES - 1) as f64;
        let point = rebuilt.evaluate(u);
        let dist = original.closest_param(point).2;
        if dist.is_finite() && dist > worst {
            worst = dist;
        }
    }
    worst
}

/// Simplify `curve` to the curve with the fewest interpolation
/// points whose maximum deviation from the original (dense
/// samples projected by closest point) stays within
/// `tolerance`, rebuilt by arc-length resampling at the
/// original degree (clamped to the candidate point count). If no
/// rebuild with fewer points meets the tolerance, the original
/// curve is returned unchanged. Curves with at most two control
/// points are returned unchanged.
pub fn nurbs_simplify_curve(curve: &NurbsCurve, tolerance: f64) -> NurbsResult<NurbsCurve> {
    check_curve(curve)?;
    if !tolerance.is_finite() || tolerance <= 0.0 {
        return Err(invalid(format!(
            "simplify tolerance must be positive and finite, got {tolerance}"
        )));
    }
    let original_count = curve.control_points.len();
    if original_count <= 2 || curve.degree == 0 {
        return Ok(curve.clone());
    }
    for candidate in 2..original_count {
        let degree = curve.degree.min(candidate - 1).max(1);
        if let Ok(rebuilt) = rebuild_by_count(curve, candidate, degree) {
            if max_deviation(curve, &rebuilt) <= tolerance {
                return Ok(rebuilt);
            }
        }
    }
    Ok(curve.clone())
}

#[cfg(test)]
mod tests {
    use super::*;
    use openrhino_geom::Plane;

    fn approx(actual: f64, expected: f64, tol: f64) {
        assert!(
            (actual - expected).abs() < tol,
            "expected {actual} ~= {expected} (tol {tol})"
        );
    }

    fn vec_approx(actual: Vec3, expected: Vec3, tol: f64) {
        let diff = actual.distance(expected);
        assert!(
            diff < tol,
            "expected {actual:?} ~= {expected:?} (diff {diff}, tol {tol})"
        );
    }

    fn cubic() -> NurbsCurve {
        NurbsCurve::from_control_points(
            &[
                Vec3::new(0.0, 0.0, 0.0),
                Vec3::new(0.0, 1.0, 0.0),
                Vec3::new(1.0, 1.0, 0.0),
                Vec3::new(1.0, 0.0, 0.0),
            ],
            3,
            false,
        )
        .unwrap()
    }

    fn plane_coords(plane: &Plane, p: Vec3) -> (f64, f64) {
        let rel = p - plane.origin;
        (rel.dot(plane.x_axis), rel.dot(plane.y_axis))
    }

    #[test]
    fn ellipse_points_satisfy_equation() {
        let plane = Plane::from_origin_normal(Vec3::new(1.0, 2.0, 3.0), Vec3::unit_z());
        let ellipse = nurbs_ellipse(plane, 3.0, 1.5).unwrap();
        assert!(ellipse.closed);
        assert_eq!(ellipse.degree, 2);
        assert_eq!(ellipse.control_points.len(), 9);
        // Start of the ellipse frame derivation may be rotated by
        // from_origin_normal; recover axes from the plane itself.
        for step in 0..=40 {
            let p = ellipse.evaluate(step as f64 / 40.0);
            let (u, v) = plane_coords(&plane, p);
            let lhs = (u / 3.0).powi(2) + (v / 1.5).powi(2);
            approx(lhs, 1.0, 1e-9);
        }
        vec_approx(
            ellipse.evaluate(0.0),
            plane.point_at(3.0, 0.0),
            1e-12,
        );
        vec_approx(
            ellipse.evaluate(0.25),
            plane.point_at(0.0, 1.5),
            1e-12,
        );
        vec_approx(ellipse.evaluate(1.0), ellipse.evaluate(0.0), 1e-12);
        assert!(nurbs_ellipse(plane, 0.0, 1.0).is_err());
        assert!(nurbs_ellipse(plane, 1.0, -1.0).is_err());
        assert!(nurbs_ellipse(plane, f64::NAN, 1.0).is_err());
    }

    #[test]
    fn spiral_endpoints_and_radius_growth() {
        let plane = Plane::xy();
        let spiral = nurbs_spiral(plane, 0.5, 2.5, 1.5, 0.0).unwrap();
        assert!(!spiral.closed);
        assert_eq!(spiral.degree, 3);
        let (lo, hi) = spiral.domain();
        vec_approx(spiral.evaluate(lo), Vec3::new(0.5, 0.0, 0.0), 1e-9);
        // 1.5 turns from 0 degrees ends at 540 degrees == 180 deg.
        vec_approx(spiral.evaluate(hi), Vec3::new(-2.5, 0.0, 0.0), 1e-9);
        // Mid-arc radius is near the mean radius.
        let mid = spiral.evaluate(0.5 * (lo + hi));
        let r_mid = mid.length();
        assert!(
            (r_mid - 1.5).abs() < 0.35,
            "mid radius {r_mid} expected near 1.5"
        );
        assert!(spiral.approximate_length(200) > 5.0);
        assert!(nurbs_spiral(plane, 1.0, 2.0, 0.0, 0.0).is_err());
        assert!(nurbs_spiral(plane, 0.0, 0.0, 1.0, 0.0).is_err());
        assert!(nurbs_spiral(plane, -1.0, 2.0, 1.0, 0.0).is_err());
    }

    #[test]
    fn conic_circular_arc_through_shoulder_is_exact() {
        let s = std::f64::consts::FRAC_1_SQRT_2;
        let arc = nurbs_conic(
            Vec3::new(1.0, 0.0, 0.0),
            Vec3::new(s, s, 0.0),
            Vec3::new(0.0, 1.0, 0.0),
            s,
        )
        .unwrap();
        assert_eq!(arc.degree, 2);
        vec_approx(arc.evaluate(0.0), Vec3::new(1.0, 0.0, 0.0), 1e-12);
        vec_approx(arc.evaluate(1.0), Vec3::new(0.0, 1.0, 0.0), 1e-12);
        vec_approx(arc.evaluate(0.5), Vec3::new(s, s, 0.0), 1e-12);
        vec_approx(arc.control_points[1].pos, Vec3::new(1.0, 1.0, 0.0), 1e-12);
        approx(arc.control_points[1].weight, s, 1e-12);
        for step in 0..=40 {
            let p = arc.evaluate(step as f64 / 40.0);
            approx(p.length(), 1.0, 1e-9);
        }
        // Parabola case w == 1: y = x^2 in disguise.
        let par = nurbs_conic(
            Vec3::new(-1.0, 1.0, 0.0),
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(1.0, 1.0, 0.0),
            1.0,
        )
        .unwrap();
        vec_approx(par.evaluate(0.5), Vec3::zero(), 1e-12);
        for step in 0..=20 {
            let p = par.evaluate(step as f64 / 20.0);
            approx(p.y, p.x * p.x, 1e-9);
        }
        assert!(nurbs_conic(Vec3::zero(), Vec3::unit_x(), Vec3::zero(), 0.5).is_err());
        assert!(nurbs_conic(Vec3::zero(), Vec3::unit_x(), Vec3::unit_y(), 0.0).is_err());
    }

    #[test]
    fn chamfer_trims_both_curves_and_connects() {
        let c1 = NurbsCurve::line(Vec3::new(0.0, 0.0, 0.0), Vec3::new(10.0, 0.0, 0.0));
        let c2 = NurbsCurve::line(Vec3::new(10.0, 0.0, 0.0), Vec3::new(10.0, 10.0, 0.0));
        let parts = nurbs_chamfer_curves(&c1, &c2, 2.0, 3.0).unwrap();
        assert_eq!(parts.len(), 3);
        vec_approx(parts[0].start_point(), Vec3::new(0.0, 0.0, 0.0), 1e-9);
        vec_approx(parts[0].end_point(), Vec3::new(8.0, 0.0, 0.0), 1e-9);
        vec_approx(parts[1].start_point(), Vec3::new(8.0, 0.0, 0.0), 1e-12);
        vec_approx(parts[1].end_point(), Vec3::new(10.0, 3.0, 0.0), 1e-9);
        approx(parts[1].approximate_length(2), 13f64.sqrt(), 1e-9);
        vec_approx(parts[2].start_point(), Vec3::new(10.0, 3.0, 0.0), 1e-9);
        vec_approx(parts[2].end_point(), Vec3::new(10.0, 10.0, 0.0), 1e-9);
        assert!(nurbs_chamfer_curves(&c1, &c2, 10.0, 1.0).is_err());
        assert!(nurbs_chamfer_curves(&c1, &c2, -1.0, 1.0).is_err());
    }

    #[test]
    fn extend_end_and_start_by_length() {
        let line = NurbsCurve::line(Vec3::new(0.0, 0.0, 0.0), Vec3::new(10.0, 0.0, 0.0));
        let extended = nurbs_extend_curve(&line, true, 5.0).unwrap();
        vec_approx(extended.start_point(), Vec3::zero(), 1e-9);
        vec_approx(extended.end_point(), Vec3::new(15.0, 0.0, 0.0), 1e-9);
        approx(extended.approximate_length(65), 15.0, 1e-6);
        let backwards = nurbs_extend_curve(&line, false, 4.0).unwrap();
        vec_approx(backwards.start_point(), Vec3::new(-4.0, 0.0, 0.0), 1e-9);
        vec_approx(backwards.end_point(), Vec3::new(10.0, 0.0, 0.0), 1e-9);
        // Original portion is preserved for a curved clamped curve.
        // The joined domain is [0, 2], so u = 1 is the original end
        // point; the extension runs straight along the end tangent
        // (0, -1) for 2 units, ending at (1, -2).
        let curve = cubic();
        let ext = nurbs_extend_curve(&curve, true, 2.0).unwrap();
        vec_approx(ext.evaluate(0.0), curve.evaluate(0.0), 1e-9);
        vec_approx(ext.evaluate(1.0), curve.evaluate(1.0), 1e-9);
        vec_approx(ext.end_point(), Vec3::new(1.0, -2.0, 0.0), 1e-9);
        // Extending the start runs opposite the start tangent (0, 1).
        let ext_start = nurbs_extend_curve(&curve, false, 2.0).unwrap();
        vec_approx(ext_start.start_point(), Vec3::new(0.0, -2.0, 0.0), 1e-9);
        vec_approx(ext_start.end_point(), curve.evaluate(1.0), 1e-9);
        assert!(nurbs_extend_curve(&line, true, 0.0).is_err());
        assert!(nurbs_extend_curve(&line, true, f64::NAN).is_err());
    }

    #[test]
    fn split_at_midpoint_reproduces_original() {
        let curve = cubic();
        let (left, right) = nurbs_split_curve_at(&curve, 0.5).unwrap();
        vec_approx(left.start_point(), curve.evaluate(0.0), 1e-12);
        vec_approx(left.end_point(), curve.evaluate(0.5), 1e-12);
        vec_approx(right.start_point(), curve.evaluate(0.5), 1e-12);
        vec_approx(right.end_point(), curve.evaluate(1.0), 1e-12);
        for step in 0..=10 {
            let t = step as f64 / 10.0;
            vec_approx(left.evaluate(0.5 * t), curve.evaluate(0.5 * t), 1e-12);
            vec_approx(
                right.evaluate(0.5 + 0.5 * t),
                curve.evaluate(0.5 + 0.5 * t),
                1e-12,
            );
        }
        assert!(nurbs_split_curve_at(&curve, 0.0).is_err());
        assert!(nurbs_split_curve_at(&curve, 1.0).is_err());
        assert!(nurbs_split_curve_at(&curve, f64::NAN).is_err());
    }

    #[test]
    fn trim_domain_returns_subcurve() {
        let curve = cubic();
        let trimmed = nurbs_trim_curve_domain(&curve, 0.25, 0.75).unwrap();
        vec_approx(trimmed.start_point(), curve.evaluate(0.25), 1e-12);
        vec_approx(trimmed.end_point(), curve.evaluate(0.75), 1e-12);
        vec_approx(trimmed.evaluate(0.5), curve.evaluate(0.5), 1e-12);
        let whole = nurbs_trim_curve_domain(&curve, 0.0, 1.0).unwrap();
        vec_approx(whole.start_point(), curve.evaluate(0.0), 1e-12);
        vec_approx(whole.end_point(), curve.evaluate(1.0), 1e-12);
        assert!(nurbs_trim_curve_domain(&curve, 0.75, 0.25).is_err());
        assert!(nurbs_trim_curve_domain(&curve, -0.1, 0.5).is_err());
        assert!(nurbs_trim_curve_domain(&curve, 0.5, 1.1).is_err());
    }

    #[test]
    fn match_g0_moves_end_to_target_start() {
        let source = NurbsCurve::line(Vec3::new(0.0, 0.0, 0.0), Vec3::new(10.0, 0.0, 0.0));
        let target = NurbsCurve::line(Vec3::new(10.0, 4.0, 0.0), Vec3::new(20.0, 4.0, 0.0));
        let matched = nurbs_match_curves(&source, &target, CurveMatchContinuity::G0, false).unwrap();
        vec_approx(matched.start_point(), Vec3::new(0.0, 0.0, 0.0), 1e-12);
        vec_approx(matched.end_point(), Vec3::new(10.0, 4.0, 0.0), 1e-12);
    }

    #[test]
    fn match_g1_matches_first_derivative_exactly() {
        let source = cubic();
        let target = NurbsCurve::line(Vec3::new(5.0, 5.0, 0.0), Vec3::new(5.0, 15.0, 0.0));
        let matched = nurbs_match_curves(&source, &target, CurveMatchContinuity::G1, false).unwrap();
        vec_approx(matched.end_point(), Vec3::new(5.0, 5.0, 0.0), 1e-12);
        // Source start is untouched.
        vec_approx(matched.start_point(), source.start_point(), 1e-12);
        let d_end = matched.derivative(matched.domain().1);
        let d_target = target.derivative(target.domain().0);
        vec_approx(d_end, d_target, 1e-9);
    }

    #[test]
    fn match_g2_and_match_at_start() {
        let source = cubic();
        let target = NurbsCurve::from_control_points(
            &[
                Vec3::new(3.0, 2.0, 0.0),
                Vec3::new(3.0, 4.0, 0.0),
                Vec3::new(5.0, 5.0, 0.0),
                Vec3::new(7.0, 5.0, 0.0),
            ],
            3,
            false,
        )
        .unwrap();
        let matched = nurbs_match_curves(&source, &target, CurveMatchContinuity::G2, false).unwrap();
        vec_approx(matched.end_point(), target.start_point(), 1e-12);
        vec_approx(
            matched.derivative(matched.domain().1),
            target.derivative(target.domain().0),
            1e-8,
        );
        vec_approx(
            matched.second_derivative(matched.domain().1),
            target.second_derivative(target.domain().0),
            1e-7,
        );
        // Matching at the start: source start goes to target end.
        let at_start =
            nurbs_match_curves(&source, &target, CurveMatchContinuity::G1, true).unwrap();
        vec_approx(at_start.start_point(), target.end_point(), 1e-12);
        vec_approx(
            at_start.derivative(at_start.domain().0),
            target.derivative(target.domain().1),
            1e-8,
        );
        vec_approx(at_start.end_point(), source.end_point(), 1e-12);
    }

    #[test]
    fn change_degree_elevation_is_exact() {
        let curve = cubic();
        let elevated = nurbs_change_degree(&curve, 5).unwrap();
        assert_eq!(elevated.degree, 5);
        for step in 0..=20 {
            let t = step as f64 / 20.0;
            vec_approx(elevated.evaluate(t), curve.evaluate(t), 1e-10);
        }
        // Lowering onto a straight (degree-1 representable) shape.
        let straight_cubic = NurbsCurve::from_control_points(
            &[
                Vec3::new(0.0, 0.0, 0.0),
                Vec3::new(1.0, 0.0, 0.0),
                Vec3::new(2.0, 0.0, 0.0),
                Vec3::new(3.0, 0.0, 0.0),
            ],
            3,
            false,
        )
        .unwrap();
        let lowered = nurbs_change_degree(&straight_cubic, 1).unwrap();
        assert_eq!(lowered.degree, 1);
        vec_approx(lowered.start_point(), Vec3::zero(), 1e-9);
        vec_approx(lowered.end_point(), Vec3::new(3.0, 0.0, 0.0), 1e-9);
        for step in 0..=10 {
            let p = lowered.evaluate(step as f64 / 10.0);
            approx(p.y, 0.0, 1e-9);
            approx(p.distance(Vec3::new(p.x, 0.0, 0.0)), 0.0, 1e-12);
        }
        let same = nurbs_change_degree(&curve, 3).unwrap();
        vec_approx(same.evaluate(0.5), curve.evaluate(0.5), 1e-12);
        assert!(nurbs_change_degree(&curve, 0).is_err());
        assert!(nurbs_change_degree(&curve, 8).is_err());
    }

    #[test]
    fn divide_by_count_equal_arc_lengths() {
        let line = NurbsCurve::line(Vec3::new(0.0, 0.0, 0.0), Vec3::new(10.0, 0.0, 0.0));
        let points = nurbs_divide_by_count(&line, 4).unwrap();
        assert_eq!(points.len(), 5);
        for (i, &p) in points.iter().enumerate() {
            vec_approx(p, Vec3::new(2.5 * i as f64, 0.0, 0.0), 1e-9);
        }
        let arc = NurbsCurve::arc_on_plane(Plane::xy(), 2.0, 0.0, 90.0).unwrap();
        let pts = nurbs_divide_by_count(&arc, 4).unwrap();
        assert_eq!(pts.len(), 5);
        for w in pts.windows(2) {
            let chord = w[0].distance(w[1]);
            assert!(
                (chord - pts[0].distance(pts[1])).abs() < 1e-3,
                "unequal chords {chord}"
            );
        }
        vec_approx(pts[0], Vec3::new(2.0, 0.0, 0.0), 1e-9);
        vec_approx(*pts.last().unwrap(), Vec3::new(0.0, 2.0, 0.0), 1e-9);
        assert!(nurbs_divide_by_count(&line, 0).is_err());
    }

    #[test]
    fn divide_by_length_spacing_and_remainder() {
        let line = NurbsCurve::line(Vec3::new(0.0, 0.0, 0.0), Vec3::new(10.0, 0.0, 0.0));
        let points = nurbs_divide_by_length(&line, 3.0).unwrap();
        assert_eq!(points.len(), 5);
        for (i, &p) in points.iter().enumerate() {
            let expected = (3.0 * i as f64).min(10.0);
            vec_approx(p, Vec3::new(expected, 0.0, 0.0), 1e-9);
        }
        let exact = nurbs_divide_by_length(&line, 2.5).unwrap();
        assert_eq!(exact.len(), 5);
        vec_approx(*exact.last().unwrap(), Vec3::new(10.0, 0.0, 0.0), 1e-12);
        let coarse = nurbs_divide_by_length(&line, 25.0).unwrap();
        assert_eq!(coarse.len(), 2);
        assert!(nurbs_divide_by_length(&line, 0.0).is_err());
        assert!(nurbs_divide_by_length(&line, -1.0).is_err());
    }

    #[test]
    fn tween_midpoint_between_lines() {
        let c0 = NurbsCurve::line(Vec3::new(0.0, 0.0, 0.0), Vec3::new(10.0, 0.0, 0.0));
        let c1 = NurbsCurve::line(Vec3::new(0.0, 10.0, 0.0), Vec3::new(10.0, 10.0, 0.0));
        let tweens = nurbs_tween_curves(&c0, &c1, 2).unwrap();
        assert_eq!(tweens.len(), 1);
        vec_approx(tweens[0].start_point(), Vec3::new(0.0, 5.0, 0.0), 1e-9);
        vec_approx(tweens[0].end_point(), Vec3::new(10.0, 5.0, 0.0), 1e-9);
        vec_approx(tweens[0].evaluate(0.5), Vec3::new(5.0, 5.0, 0.0), 1e-9);
        let four = nurbs_tween_curves(&c0, &c1, 4).unwrap();
        assert_eq!(four.len(), 3);
        approx(four[0].evaluate(0.5).y, 2.5, 1e-9);
        approx(four[2].evaluate(0.5).y, 7.5, 1e-9);
        assert!(nurbs_tween_curves(&c0, &c1, 1).is_err());
        let closed = nurbs_ellipse(Plane::xy(), 1.0, 1.0).unwrap();
        assert!(nurbs_tween_curves(&c0, &closed, 2).is_err());
    }

    #[test]
    fn intersect_xy_crossing_lines_and_circle() {
        let a = NurbsCurve::line(Vec3::new(0.0, 0.0, 1.0), Vec3::new(10.0, 0.0, 5.0));
        let b = NurbsCurve::line(Vec3::new(5.0, -5.0, 9.0), Vec3::new(5.0, 5.0, 9.0));
        let hits = nurbs_curve_curve_intersect_xy(&a, &b).unwrap();
        assert_eq!(hits.len(), 1);
        vec_approx(hits[0].point, Vec3::new(5.0, 0.0, 6.0), 1e-9);
        approx(hits[0].param_a, 0.5, 1e-7);
        approx(hits[0].param_b, 0.5, 1e-7);
        let circle = NurbsCurve::circle_on_plane(Plane::xy(), 2.0).unwrap();
        let chord = NurbsCurve::line(Vec3::new(-3.0, 0.0, 0.0), Vec3::new(3.0, 0.0, 0.0));
        let hits = nurbs_curve_curve_intersect_xy(&circle, &chord).unwrap();
        assert_eq!(hits.len(), 2);
        let mut xs: Vec<f64> = hits.iter().map(|h| h.point.x).collect();
        xs.sort_by(|x, y| x.partial_cmp(y).unwrap());
        approx(xs[0], -2.0, 1e-6);
        approx(xs[1], 2.0, 1e-6);
        let parallel = NurbsCurve::line(Vec3::new(0.0, 1.0, 0.0), Vec3::new(10.0, 1.0, 0.0));
        assert!(nurbs_curve_curve_intersect_xy(&a, &parallel)
            .unwrap()
            .is_empty());
    }

    #[test]
    fn close_curve_appends_segment_and_flags_closed() {
        let open = NurbsCurve::from_control_points(
            &[
                Vec3::new(0.0, 0.0, 0.0),
                Vec3::new(2.0, 0.0, 0.0),
                Vec3::new(2.0, 2.0, 0.0),
            ],
            2,
            false,
        )
        .unwrap();
        let closed = nurbs_close_curve(&open).unwrap();
        assert!(closed.closed);
        vec_approx(closed.start_point(), open.start_point(), 1e-12);
        vec_approx(closed.end_point(), open.start_point(), 1e-12);
        assert!(
            closed.approximate_length(200) > open.approximate_length(200),
            "closing segment must add length"
        );
        // Already closed stays as-is (flag and endpoints).
        let looped = nurbs_close_curve(&closed).unwrap();
        assert!(looped.closed);
        vec_approx(looped.start_point(), closed.start_point(), 1e-12);
        vec_approx(looped.end_point(), closed.end_point(), 1e-12);
    }

    #[test]
    fn flip_curve_reverses_direction() {
        let curve = cubic();
        let flipped = nurbs_flip_curve(&curve).unwrap();
        vec_approx(flipped.start_point(), curve.end_point(), 1e-12);
        vec_approx(flipped.end_point(), curve.start_point(), 1e-12);
        for step in 0..=10 {
            let t = step as f64 / 10.0;
            vec_approx(flipped.evaluate(t), curve.evaluate(1.0 - t), 1e-12);
        }
        let twice = nurbs_flip_curve(&flipped).unwrap();
        vec_approx(twice.evaluate(0.3), curve.evaluate(0.3), 1e-12);
        vec_approx(twice.start_point(), curve.start_point(), 1e-12);
    }

    #[test]
    fn simplify_reduces_collinear_points() {
        let collinear = NurbsCurve::from_control_points(
            &[
                Vec3::new(0.0, 0.0, 0.0),
                Vec3::new(1.0, 0.0, 0.0),
                Vec3::new(2.0, 0.0, 0.0),
                Vec3::new(3.0, 0.0, 0.0),
                Vec3::new(4.0, 0.0, 0.0),
                Vec3::new(5.0, 0.0, 0.0),
            ],
            1,
            false,
        )
        .unwrap();
        // from_control_points with degree 1 keeps all points.
        let simplified = nurbs_simplify_curve(&collinear, 1e-9).unwrap();
        assert_eq!(simplified.control_points.len(), 2);
        vec_approx(simplified.start_point(), Vec3::zero(), 1e-9);
        vec_approx(simplified.end_point(), Vec3::new(5.0, 0.0, 0.0), 1e-9);
        // A tight tolerance on a genuinely curved curve keeps it.
        let curve = cubic();
        let kept = nurbs_simplify_curve(&curve, 1e-12).unwrap();
        assert!(kept.control_points.len() >= curve.control_points.len() - 1);
        vec_approx(kept.start_point(), curve.start_point(), 1e-9);
        vec_approx(kept.end_point(), curve.end_point(), 1e-9);
        assert!(nurbs_simplify_curve(&curve, 0.0).is_err());
        assert!(nurbs_simplify_curve(&curve, f64::NAN).is_err());
    }
}
