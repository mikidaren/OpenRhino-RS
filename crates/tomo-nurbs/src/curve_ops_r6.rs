//! Rhino 6.0 core NURBS curve operations (wave R6-1b).
//!
//! Semantics chosen where the Rhino commands leave room (each is
//! also documented on the function):
//! - parameters (`t`, `t0`, `t1`) are absolute knot parameters,
//!   exactly as accepted by [`NurbsCurve::evaluate`];
//! - `nurbs_divide_by_count` takes a segment count and returns
//!   `count + 1` points including both ends;
//! - `nurbs_divide_by_length` emits full segments of `seg_len`
//!   plus a final shorter remainder segment ending at the curve end;
//! - `nurbs_tween_curves` takes the *total* number of curves to
//!   return (both originals included, so `count == 2` returns them
//!   back unchanged);
//! - `nurbs_conic`'s `rho` is the shoulder ratio
//!   `rho = w / (1 + w)`, i.e. the middle (apex) weight is
//!   `w = rho / (1 - rho)`; `rho = 0.5` is the parabola with unit
//!   weight;
//! - `nurbs_chamfer_curves` returns the straight chamfer segment
//!   joining the two cut points (the "fillet" arc is the tangent
//!   counterpart provided elsewhere in `ops`).

use crate::basis::{basis_funs, find_span};
use crate::curve::{ControlPoint, NurbsCurve};
use crate::{NurbsError, NurbsResult};
use tomo_geom::{Plane, Vec3};

#[path = "curve_explode.rs"]
mod explode;
pub use explode::nurbs_explode_c0;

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
}

/// Knot multiplicity of `u` in `knots` (exact float equality, the
/// same convention as the curve kernel).
fn knot_multiplicity(knots: &[f64], u: f64) -> usize {
    knots.iter().filter(|&&value| value == u).count()
}

/// True when the first/last `degree + 1` knots clamp exactly onto
/// the domain ends (the shape every open constructor here builds).
fn is_clamped(curve: &NurbsCurve) -> bool {
    let p = curve.degree;
    if p == 0 || curve.control_points.is_empty() || curve.knots.len() < 2 * (p + 1) {
        return false;
    }
    let (t0, t1) = curve.domain();
    if !(t1 > t0) {
        return false;
    }
    curve.knots.iter().take(p + 1).all(|v| (v - t0).abs() < 1e-12)
        && curve
            .knots
            .iter()
            .rev()
            .take(p + 1)
            .all(|v| (v - t1).abs() < 1e-12)
}

/// Unit tangent at a domain end; falls back to a short chord when
/// the analytic derivative vanishes (repeated end control points).
fn end_tangent_unit(curve: &NurbsCurve, at_start: bool) -> NurbsResult<Vec3> {
    let (t0, t1) = curve.domain();
    let t = if at_start { t0 } else { t1 };
    let d = curve.derivative(t);
    if d.length() > 1e-14 && d.length().is_finite() {
        return Ok(d.normalize());
    }
    let eps = (t1 - t0) * 1e-6;
    let chord = if at_start {
        curve.evaluate(t0 + eps) - curve.evaluate(t0)
    } else {
        curve.evaluate(t1) - curve.evaluate(t1 - eps)
    };
    if chord.length() > 1e-300 && chord.length().is_finite() {
        Ok(chord.normalize())
    } else {
        Err(invalid("curve end tangent is undefined (zero derivative)"))
    }
}

/// Dense arc-length table: uniformly sampled parameters, points
/// and cumulative chord lengths.
struct ArcTable {
    params: Vec<f64>,
    points: Vec<Vec3>,
    cum: Vec<f64>,
    total: f64,
}

fn build_arc_table(curve: &NurbsCurve, segments: usize) -> ArcTable {
    let segments = segments.max(16);
    let (t0, t1) = curve.domain();
    let mut params = Vec::with_capacity(segments + 1);
    let mut points = Vec::with_capacity(segments + 1);
    let mut cum = Vec::with_capacity(segments + 1);
    let mut total = 0.0;
    let mut previous: Option<Vec3> = None;
    for i in 0..=segments {
        let t = t0 + (t1 - t0) * i as f64 / segments as f64;
        let point = curve.evaluate(t);
        if let Some(prev) = previous {
            total += prev.distance(point);
        }
        previous = Some(point);
        params.push(t);
        points.push(point);
        cum.push(total);
    }
    ArcTable {
        params,
        points,
        cum,
        total,
    }
}

/// Parameter whose arc length from the start equals `s`
/// (refined by bisection on the dense table segment).
fn param_at_length(curve: &NurbsCurve, table: &ArcTable, s: f64) -> f64 {
    if table.params.is_empty() {
        return 0.0;
    }
    if table.total <= 0.0 || s <= 0.0 {
        return table.params[0];
    }
    if s >= table.total {
        return *table.params.last().unwrap();
    }
    let idx = table.cum.partition_point(|&c| c <= s);
    // Segment with cum[i] <= s < cum[i+1]; when s equals cum[k]
    // exactly, idx == k + 1 and the segment must start at k.
    let i = idx.saturating_sub(1).min(table.params.len() - 2);
    let seg_len = table.cum[i + 1] - table.cum[i];
    if seg_len <= 1e-300 {
        return table.params[i];
    }
    let target_local = s - table.cum[i];
    let origin = table.points[i];
    let (mut lo, mut hi) = (table.params[i], table.params[i + 1]);
    for _ in 0..48 {
        let mid = 0.5 * (lo + hi);
        if curve.evaluate(mid).distance(origin) < target_local {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    0.5 * (lo + hi)
}

fn length_at_param(table: &ArcTable, t: f64) -> f64 {
    if table.params.is_empty() {
        return 0.0;
    }
    if t <= table.params[0] {
        return 0.0;
    }
    if t >= *table.params.last().unwrap() {
        return table.total;
    }
    let i = table
        .params
        .partition_point(|&p| p <= t)
        .saturating_sub(1)
        .min(table.params.len() - 2);
    let span = table.params[i + 1] - table.params[i];
    let frac = if span > 0.0 {
        ((t - table.params[i]) / span).clamp(0.0, 1.0)
    } else {
        0.0
    };
    table.cum[i] + frac * (table.cum[i + 1] - table.cum[i])
}

fn point_at_length(curve: &NurbsCurve, table: &ArcTable, s: f64) -> Vec3 {
    curve.evaluate(param_at_length(curve, table, s))
}

/// `count` points resampled uniformly by arc length. For a closed
/// curve `count` distinct points are returned (no duplicated seam
/// point); otherwise both end points are included.
fn resample_arclength(curve: &NurbsCurve, count: usize, closed_distinct: bool) -> Vec<Vec3> {
    if count == 0 {
        return Vec::new();
    }
    let table = build_arc_table(curve, 1024);
    if !table.total.is_finite() || table.total <= 1e-300 {
        return vec![table.points[0]; count];
    }
    (0..count)
        .map(|i| {
            let s = if closed_distinct {
                table.total * i as f64 / count as f64
            } else if count == 1 {
                0.0
            } else {
                table.total * i as f64 / (count - 1) as f64
            };
            point_at_length(curve, &table, s)
        })
        .collect()
}

/// `count` points sampled uniformly in the parameter (both ends
/// included when `count >= 2`).
fn sample_uniform(curve: &NurbsCurve, count: usize) -> Vec<Vec3> {
    let (t0, t1) = curve.domain();
    if count == 0 {
        return Vec::new();
    }
    if count == 1 {
        return vec![curve.evaluate(t0)];
    }
    (0..count)
        .map(|i| curve.evaluate(t0 + (t1 - t0) * i as f64 / (count - 1) as f64))
        .collect()
}

/// Solve `matrix * x = rhs` (several right-hand sides packed as
/// points) by Gaussian elimination with partial pivoting.
fn solve_linear_system(matrix: Vec<Vec<f64>>, rhs: &[Vec3]) -> NurbsResult<Vec<Vec3>> {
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

/// Global B-spline interpolation through `points` at `degree`
/// (chord-length parameters, Piegl knot averaging; degree 1
/// short-circuits to the polyline through the points).
fn global_interpolate_open(points: &[Vec3], degree: usize) -> NurbsResult<NurbsCurve> {
    let mut pts: Vec<Vec3> = Vec::with_capacity(points.len());
    for &p in points {
        if !finite_vec(p) {
            return Err(invalid("interpolation points must be finite"));
        }
        if pts.last().map_or(true, |last: &Vec3| last.distance(p) > 1e-12) {
            pts.push(p);
        }
    }
    if pts.len() < 2 {
        return Err(invalid("interpolation requires at least two distinct points"));
    }
    if pts.len() == 2 {
        return Ok(NurbsCurve::line(pts[0], pts[1]));
    }
    let degree = degree.min(pts.len() - 1).max(1);
    if degree == 1 {
        return NurbsCurve::polyline(&pts, false);
    }
    let n = pts.len();
    let mut params = vec![0.0; n];
    let mut acc = 0.0;
    for i in 1..n {
        acc += pts[i - 1].distance(pts[i]);
        params[i] = acc;
    }
    if acc <= 0.0 {
        return Err(invalid("interpolation points must span a positive length"));
    }
    for value in params.iter_mut() {
        *value /= acc;
    }
    let mut knots = vec![0.0; n + degree + 1];
    for slot in knots.iter_mut().skip(n) {
        *slot = 1.0;
    }
    if n > degree + 1 {
        for j in 1..=(n - degree - 1) {
            knots[degree + j] =
                params[j..(j + degree)].iter().sum::<f64>() / degree as f64;
        }
    }
    let mut matrix = vec![vec![0.0; n]; n];
    for i in 0..n {
        if i == 0 {
            matrix[i][0] = 1.0;
        } else if i == n - 1 {
            matrix[i][n - 1] = 1.0;
        } else {
            let span = find_span(n - 1, degree, params[i], &knots);
            let basis = basis_funs(span, params[i], degree, &knots);
            for (k, value) in basis.iter().enumerate() {
                let col = (span + k).saturating_sub(degree);
                if col < n {
                    matrix[i][col] = *value;
                }
            }
        }
    }
    let solved = solve_linear_system(matrix, &pts)?;
    let cps: Vec<ControlPoint> = solved.iter().map(|&pos| ControlPoint::unweighted(pos)).collect();
    NurbsCurve::new(degree, knots, cps, false)
}

// ---------------------------------------------------------------------------
// 1. Ellipse
// ---------------------------------------------------------------------------

/// Exact rational ellipse in `plane` with semi-axes `rx` (along
/// `plane.x_axis`) and `ry` (along `plane.y_axis`): a closed
/// degree-2 curve with 9 control points and weights
/// `[1, sqrt(2)/2, 1, ...]` (four 90-degree spans), domain `[0, 1]`.
/// Every evaluated point satisfies `(u/rx)^2 + (v/ry)^2 == 1` in
/// plane coordinates.
pub fn nurbs_ellipse(plane: Plane, rx: f64, ry: f64) -> NurbsResult<NurbsCurve> {
    if !finite_plane(&plane) {
        return Err(invalid("ellipse plane frame must be finite"));
    }
    if plane.x_axis.length() < 1e-12 || plane.y_axis.length() < 1e-12 {
        return Err(invalid("ellipse plane axes must be non-zero"));
    }
    if !rx.is_finite() || rx <= 0.0 || !ry.is_finite() || ry <= 0.0 {
        return Err(invalid(format!(
            "ellipse semi-axes must be positive and finite, got rx={rx}, ry={ry}"
        )));
    }
    let w = std::f64::consts::FRAC_1_SQRT_2;
    let local = [
        (rx, 0.0),
        (rx, ry),
        (0.0, ry),
        (-rx, ry),
        (-rx, 0.0),
        (-rx, -ry),
        (0.0, -ry),
        (rx, -ry),
        (rx, 0.0),
    ];
    let weights = [1.0, w, 1.0, w, 1.0, w, 1.0, w, 1.0];
    let cps: Vec<ControlPoint> = local
        .iter()
        .zip(weights)
        .map(|(&(x, y), weight)| ControlPoint::new(plane.point_at(x, y), weight))
        .collect();
    let knots = vec![
        0.0, 0.0, 0.0, 0.25, 0.25, 0.5, 0.5, 0.75, 0.75, 1.0, 1.0, 1.0,
    ];
    NurbsCurve::new(2, knots, cps, true)
}

// ---------------------------------------------------------------------------
// 2. Spiral
// ---------------------------------------------------------------------------

/// Helix/spiral from `origin` along `axis`: the radius grows
/// linearly from `r0` to `r1` while the point winds `turns` times
/// (sign = winding direction) around `axis` and advances `height`
/// along it. Built as a clamped cubic B-spline through control
/// points sampled at 32 points per turn (at least 17 points), so
/// the start point is `origin + r0 * u` and the end point sits at
/// angle `2*pi*turns`, radius `r1` and axial offset `height`,
/// where `u` is the canonical unit vector perpendicular to `axis`
/// (global +X projected perpendicular to the axis, or +Y when the
/// axis is near +X).
pub fn nurbs_spiral(
    origin: Vec3,
    axis: Vec3,
    r0: f64,
    r1: f64,
    turns: f64,
    height: f64,
) -> NurbsResult<NurbsCurve> {
    if !finite_vec(origin) || !finite_vec(axis) {
        return Err(invalid("spiral origin and axis must be finite"));
    }
    let axis_len = axis.length();
    if !axis_len.is_finite() || axis_len < 1e-12 {
        return Err(invalid("spiral axis must be a non-zero finite vector"));
    }
    if !r0.is_finite() || !r1.is_finite() || r0 < 0.0 || r1 < 0.0 {
        return Err(invalid(format!(
            "spiral radii must be finite and non-negative, got r0={r0}, r1={r1}"
        )));
    }
    if !turns.is_finite() || turns.abs() > 1000.0 {
        return Err(invalid(format!("spiral turns must be finite with |turns| <= 1000, got {turns}")));
    }
    if !height.is_finite() {
        return Err(invalid("spiral height must be finite"));
    }
    let ax = axis.scale(1.0 / axis_len);
    // Canonical perpendicular: the component of global +X
    // perpendicular to `ax` (global +Y when `ax` is near +X), so a
    // Z-axis spiral starts at `origin + r0 * +X` and winds
    // counter-clockwise seen from the axis tip.
    let reference = if ax.x.abs() < 0.9 {
        Vec3::unit_x()
    } else {
        Vec3::unit_y()
    };
    let u = (reference - ax.scale(reference.dot(ax))).normalize();
    let v = ax.cross(u);
    let count = ((turns.abs() * 32.0).ceil() as usize).clamp(16, 1024) + 1;
    let mut pts: Vec<Vec3> = Vec::with_capacity(count);
    for i in 0..count {
        let t = i as f64 / (count - 1) as f64;
        let angle = 2.0 * std::f64::consts::PI * turns * t;
        let radius = r0 + (r1 - r0) * t;
        let point = origin
            + u.scale(radius * angle.cos())
            + v.scale(radius * angle.sin())
            + ax.scale(height * t);
        if pts.last().map_or(true, |last: &Vec3| last.distance(point) > 1e-12) {
            pts.push(point);
        }
    }
    if pts.len() < 2 {
        return Ok(NurbsCurve::line(origin, origin));
    }
    if pts.len() == 2 {
        return Ok(NurbsCurve::line(pts[0], pts[1]));
    }
    // Samples as control points of a clamped cubic B-spline, so the
    // curve parameter tracks the winding fraction uniformly (a
    // chord-length interpolation would skew radius/height against
    // the parameter when the radius grows).
    NurbsCurve::from_control_points(&pts, 3, false)
}

// ---------------------------------------------------------------------------
// 3. Conic section
// ---------------------------------------------------------------------------

/// Rational quadratic conic through `start` and `end` whose
/// tangent lines meet at `apex` (the middle control point).
/// `rho` is the shoulder ratio `w / (1 + w)` of the middle weight
/// `w = rho / (1 - rho)`: `rho = 0.5` gives the parabola (`w = 1`),
/// smaller values give ellipse arcs (less bulge toward `apex`),
/// larger values hyperbola arcs (more bulge). `rho` must lie in
/// the open interval `(0, 1)`. The curve is degree 2 over `[0, 1]`
/// and passes through the shoulder point
/// `(start + 2*w*apex + end) / (2 + 2*w)` at `t = 0.5`.
pub fn nurbs_conic(start: Vec3, apex: Vec3, end: Vec3, rho: f64) -> NurbsResult<NurbsCurve> {
    if !finite_vec(start) || !finite_vec(apex) || !finite_vec(end) {
        return Err(invalid("conic points must be finite"));
    }
    if !rho.is_finite() || rho <= 0.0 || rho >= 1.0 {
        return Err(invalid(format!(
            "conic rho must lie in the open interval (0, 1), got {rho}"
        )));
    }
    if start.distance(end) < 1e-12 {
        return Err(invalid("conic start and end points must be distinct"));
    }
    if apex.distance(start) < 1e-12 || apex.distance(end) < 1e-12 {
        return Err(invalid("conic apex must be distinct from start and end"));
    }
    let w = rho / (1.0 - rho);
    NurbsCurve::new(
        2,
        vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
        vec![
            ControlPoint::new(start, 1.0),
            ControlPoint::new(apex, w),
            ControlPoint::new(end, 1.0),
        ],
        false,
    )
}

// ---------------------------------------------------------------------------
// 4. Chamfer between two curves
// ---------------------------------------------------------------------------

/// Straight chamfer segment between `c1` and `c2`.
///
/// The corner is the closest approach of the two curves (refined
/// by Gauss-Newton on the curve parameters). Points `A` on `c1`
/// and `B` on `c2` are cut at arc-length distances `d1` / `d2`
/// from the corner, toward the nearer end of each curve (the
/// other side is used when the nearer side is too short), and
/// the degree-1 curve `A -> B` is returned. Errors when a
/// distance is non-positive/non-finite or exceeds the available
/// curve length on both sides of the corner.
pub fn nurbs_chamfer_curves(
    c1: &NurbsCurve,
    c2: &NurbsCurve,
    d1: f64,
    d2: f64,
) -> NurbsResult<NurbsCurve> {
    c1.validate()?;
    c2.validate()?;
    if !d1.is_finite() || d1 <= 0.0 || !d2.is_finite() || d2 <= 0.0 {
        return Err(invalid(format!(
            "chamfer distances must be positive and finite, got d1={d1}, d2={d2}"
        )));
    }
    let table1 = build_arc_table(c1, 512);
    let table2 = build_arc_table(c2, 512);
    // Closest sampled pair, then Gauss-Newton refinement.
    let (mut best_t1, mut best_t2) = (table1.params[0], table2.params[0]);
    let mut best_dist = f64::INFINITY;
    for (i, &p) in table1.points.iter().enumerate() {
        for (j, &q) in table2.points.iter().enumerate() {
            let dist = p.distance(q);
            if dist < best_dist {
                best_dist = dist;
                best_t1 = table1.params[i];
                best_t2 = table2.params[j];
            }
        }
    }
    let dom1 = c1.domain();
    let dom2 = c2.domain();
    let (mut tu, mut tv) = (best_t1, best_t2);
    for _ in 0..100 {
        let p = c1.evaluate(tu);
        let q = c2.evaluate(tv);
        let r = p - q;
        let du = c1.derivative(tu);
        let dv = c2.derivative(tv);
        // J = [du, -dv]; solve (J^T J) step = -J^T r.
        let a = du.dot(du);
        let b = -du.dot(dv);
        let c = dv.dot(dv);
        let rhs_u = -du.dot(r);
        let rhs_v = dv.dot(r);
        let det = a * c - b * b;
        if !det.is_finite() || det.abs() < 1e-300 {
            break;
        }
        let step_u = (rhs_u * c - b * rhs_v) / det;
        let step_v = (a * rhs_v - b * rhs_u) / det;
        if !step_u.is_finite() || !step_v.is_finite() {
            break;
        }
        let next_u = (tu + step_u).clamp(dom1.0, dom1.1);
        let next_v = (tv + step_v).clamp(dom2.0, dom2.1);
        let moved = (next_u - tu).abs() + (next_v - tv).abs();
        tu = next_u;
        tv = next_v;
        if moved <= 1e-14 * ((dom1.1 - dom1.0) + (dom2.1 - dom2.0) + 1.0) {
            break;
        }
    }
    // Cut point at arc distance `d` from the corner along one side.
    let cut_point = |curve: &NurbsCurve,
                     table: &ArcTable,
                     t_corner: f64,
                     d: f64,
                     label: &str|
     -> NurbsResult<Vec3> {
        let s_corner = length_at_param(table, t_corner);
        let before = s_corner;
        let after = table.total - s_corner;
        let eps = 1e-9 * (1.0 + table.total);
        // Prefer the side toward the nearer end (forward when the
        // remaining tail is shorter); fall back to the other side
        // when the preferred side is too short.
        let forward = s_corner + d;
        let backward = s_corner - d;
        let prefer_forward = after < before;
        let (primary, primary_avail, secondary, secondary_avail) = if prefer_forward {
            (forward, after, backward, before)
        } else {
            (backward, before, forward, after)
        };
        if d <= primary_avail + eps {
            Ok(point_at_length(curve, table, primary.clamp(0.0, table.total)))
        } else if d <= secondary_avail + eps {
            Ok(point_at_length(curve, table, secondary.clamp(0.0, table.total)))
        } else {
            Err(invalid(format!(
                "chamfer distance {d} exceeds available length on {label} (corner leaves {before} before and {after} after)"
            )))
        }
    };
    let a = cut_point(c1, &table1, tu, d1, "the first curve")?;
    let b = cut_point(c2, &table2, tv, d2, "the second curve")?;
    if a.distance(b) < 1e-12 {
        return Err(invalid("chamfer cut points coincide; chamfer segment is degenerate"));
    }
    Ok(NurbsCurve::line(a, b))
}

// ---------------------------------------------------------------------------
// 5. Extend curve
// ---------------------------------------------------------------------------

/// Extend an open curve at its start/end along the end tangents
/// by `start_len` / `end_len` (arc lengths; zero leaves that end
/// untouched). For clamped curves (all open constructors here)
/// a straight Bezier segment is concatenated exactly, leaving
/// the original span bit-identical; other curves fall back to a
/// resampled interpolation that includes the straight extensions.
pub fn nurbs_extend_curve(
    curve: &NurbsCurve,
    start_len: f64,
    end_len: f64,
) -> NurbsResult<NurbsCurve> {
    curve.validate()?;
    if !start_len.is_finite() || start_len < 0.0 || !end_len.is_finite() || end_len < 0.0 {
        return Err(invalid(format!(
            "extension lengths must be finite and non-negative, got start_len={start_len}, end_len={end_len}"
        )));
    }
    if start_len == 0.0 && end_len == 0.0 {
        return Ok(curve.clone());
    }
    if curve.closed {
        return Err(invalid("cannot extend a closed curve"));
    }
    if curve.degree == 0 {
        return Err(invalid("cannot extend a degree-0 curve"));
    }
    if is_clamped(curve) {
        let mut result = curve.clone();
        if start_len > 0.0 {
            result = extend_start_exact(&result, start_len)?;
        }
        if end_len > 0.0 {
            result = extend_end_exact(&result, end_len)?;
        }
        return Ok(result);
    }
    extend_by_sampling(curve, start_len, end_len)
}

/// Concatenate a straight degree-`p` Bezier segment before a
/// clamped curve. `delta` (parameter width of the new segment)
/// keeps the speed `|C'|` continuous at the junction.
fn extend_start_exact(curve: &NurbsCurve, len: f64) -> NurbsResult<NurbsCurve> {
    let p = curve.degree;
    let (t0, _t1) = curve.domain();
    let unit = end_tangent_unit(curve, true)?;
    let start = curve.evaluate(t0);
    let extended = start - unit.scale(len);
    let speed = curve.derivative(t0).length();
    let width = curve.domain().1 - t0;
    let delta = if speed > 1e-14 && speed.is_finite() {
        len / speed
    } else {
        width.max(1e-9)
    };
    if !delta.is_finite() || delta <= 0.0 {
        return Err(invalid("cannot extend curve: degenerate end speed"));
    }
    let cp0 = curve.control_points[0];
    let mut cps: Vec<ControlPoint> = Vec::with_capacity(curve.control_points.len() + p);
    for i in 0..p {
        let frac = i as f64 / p as f64;
        cps.push(ControlPoint::new(extended.lerp(cp0.pos, frac), cp0.weight));
    }
    cps.extend_from_slice(&curve.control_points);
    let mut knots: Vec<f64> = vec![t0 - delta; p + 1];
    knots.extend(std::iter::repeat(t0).take(p));
    knots.extend_from_slice(&curve.knots[p + 1..]);
    NurbsCurve::new(p, knots, cps, false)
}

fn extend_end_exact(curve: &NurbsCurve, len: f64) -> NurbsResult<NurbsCurve> {
    let p = curve.degree;
    let (_t0, t1) = curve.domain();
    let unit = end_tangent_unit(curve, false)?;
    let end = curve.evaluate(t1);
    let extended = end + unit.scale(len);
    let speed = curve.derivative(t1).length();
    let width = t1 - curve.domain().0;
    let delta = if speed > 1e-14 && speed.is_finite() {
        len / speed
    } else {
        width.max(1e-9)
    };
    if !delta.is_finite() || delta <= 0.0 {
        return Err(invalid("cannot extend curve: degenerate end speed"));
    }
    let n = curve.control_points.len();
    let last_cp = curve.control_points[n - 1];
    let mut cps: Vec<ControlPoint> = curve.control_points.clone();
    for i in 1..=p {
        let frac = i as f64 / p as f64;
        cps.push(ControlPoint::new(last_cp.pos.lerp(extended, frac), last_cp.weight));
    }
    let mut knots: Vec<f64> = curve.knots[..n].to_vec();
    knots.extend(std::iter::repeat(t1).take(p));
    knots.extend(std::iter::repeat(t1 + delta).take(p + 1));
    NurbsCurve::new(p, knots, cps, false)
}

fn extend_by_sampling(
    curve: &NurbsCurve,
    start_len: f64,
    end_len: f64,
) -> NurbsResult<NurbsCurve> {
    let (t0, t1) = curve.domain();
    let start = curve.evaluate(t0);
    let end = curve.evaluate(t1);
    let mut pts: Vec<Vec3> = Vec::new();
    if start_len > 0.0 {
        let unit = end_tangent_unit(curve, true)?;
        let extended = start - unit.scale(start_len);
        for i in 0..8 {
            pts.push(extended.lerp(start, i as f64 / 8.0));
        }
    }
    pts.extend(sample_uniform(curve, 65));
    if end_len > 0.0 {
        let unit = end_tangent_unit(curve, false)?;
        let extended = end + unit.scale(end_len);
        for i in 1..=8 {
            pts.push(end.lerp(extended, i as f64 / 8.0));
        }
    }
    if curve.degree == 1 {
        NurbsCurve::polyline(&pts, false)
    } else {
        NurbsCurve::interpolate_cubic(&pts, false)
            .or_else(|_| NurbsCurve::polyline(&pts, false))
    }
}

// ---------------------------------------------------------------------------
// 6. Split / 7. Trim
// ---------------------------------------------------------------------------

/// Split `curve` at the absolute parameter `t` (strictly inside
/// the domain) into the left `[t_start, t]` and right `[t, t_end]`
/// sub-curves, which reproduce the original exactly on their
/// sub-domains. Delegates to [`NurbsCurve::split`].
pub fn nurbs_split_curve_at(
    curve: &NurbsCurve,
    t: f64,
) -> NurbsResult<(NurbsCurve, NurbsCurve)> {
    curve.validate()?;
    if !t.is_finite() {
        return Err(invalid("split parameter must be finite"));
    }
    let (t0, t1) = curve.domain();
    if !(t > t0 && t < t1) {
        return Err(invalid(format!(
            "split parameter {t} must lie strictly inside the domain ({t0}, {t1})"
        )));
    }
    curve.split(t)
}

/// Sub-curve over the absolute parameter range `[t0, t1]` inside
/// the domain (original parameters are retained). Delegates to
/// [`NurbsCurve::subcurve`].
pub fn nurbs_trim_curve_domain(
    curve: &NurbsCurve,
    t0: f64,
    t1: f64,
) -> NurbsResult<NurbsCurve> {
    curve.validate()?;
    if !t0.is_finite() || !t1.is_finite() || !(t0 < t1) {
        return Err(invalid(format!(
            "trim requires finite t0 < t1, got ({t0}, {t1})"
        )));
    }
    let (d0, d1) = curve.domain();
    if t0 < d0 || t1 > d1 {
        return Err(invalid(format!(
            "trim range ({t0}, {t1}) outside domain ({d0}, {d1})"
        )));
    }
    curve.subcurve(t0, t1)
}

// ---------------------------------------------------------------------------
// 8. Match curves
// ---------------------------------------------------------------------------

/// Modify `c2` so its start matches the end of `c1` to the given
/// continuity: `0` = position (C0), `1` = tangent direction (G1),
/// `2` = tangent direction and second derivative (G2/C2-like).
/// Returns the modified copy of `c2` (the rest of `c2` is left
/// untouched for clamped curves, where only the first three
/// control points move; non-clamped curves are rebuilt by
/// blending resampled points onto the target Taylor jet).
pub fn nurbs_match_curves(
    c1: &NurbsCurve,
    c2: &NurbsCurve,
    continuity: u8,
) -> NurbsResult<NurbsCurve> {
    if continuity > 2 {
        return Err(invalid(format!(
            "continuity must be 0 (position), 1 (tangent) or 2 (curvature), got {continuity}"
        )));
    }
    c1.validate()?;
    c2.validate()?;
    if c2.control_points.is_empty() {
        return Err(invalid("cannot match an empty curve"));
    }
    let (s0, _s1) = c2.domain();
    let clamped_start =
        c2.control_points[0].pos.distance(c2.evaluate(s0)) < 1e-7;
    if clamped_start && !c2.closed {
        if let Ok(matched) = match_by_control_points(c1, c2, continuity) {
            // Verify before trusting the manipulation.
            let (_, e1) = c1.domain();
            let (s0m, _) = matched.domain();
            let pos_ok = matched.evaluate(s0m).distance(c1.evaluate(e1)) < 1e-6;
            let tan_ok = if continuity >= 1 {
                let want = c1.derivative(e1);
                let got = matched.derivative(s0m);
                want.length() < 1e-14
                    || got.length() < 1e-14
                    || got.normalize().dot(want.normalize()) > 0.999
            } else {
                true
            };
            if pos_ok && tan_ok {
                return Ok(matched);
            }
        }
    }
    match_by_sampling(c1, c2, continuity)
}

fn match_by_control_points(
    c1: &NurbsCurve,
    c2: &NurbsCurve,
    continuity: u8,
) -> NurbsResult<NurbsCurve> {
    let mut result = c2.clone();
    let (_, e1) = c1.domain();
    let (s0, _) = c2.domain();
    let target = c1.evaluate(e1);
    let old0 = result.control_points[0].pos;
    result.control_points[0].pos = target;
    if continuity == 0 {
        result.validate()?;
        return Ok(result);
    }
    if result.control_points.len() < 2 || result.degree == 0 {
        return Err(invalid("curve has no start tangent to match"));
    }
    let tangent_vec = c1.derivative(e1);
    let unit = if tangent_vec.length() > 1e-14 && tangent_vec.length().is_finite() {
        tangent_vec.normalize()
    } else {
        end_tangent_unit(c1, false)?
    };
    let mut spacing = result.control_points[1].pos.distance(old0);
    if spacing < 1e-12 {
        spacing = c2.approximate_length(65) / result.control_points.len().max(1) as f64;
    }
    if spacing < 1e-12 || !spacing.is_finite() {
        return Err(invalid("second curve has a degenerate first control span"));
    }
    result.control_points[1].pos = target + unit.scale(spacing);
    if continuity >= 2 {
        let desired_second = c1.second_derivative(e1);
        if result.degree >= 2 && result.control_points.len() >= 3 {
            // C''(s0) is affine in P2 with a scalar coefficient
            // `alpha` (same for x/y/z): probe it numerically and
            // solve for the exact P2 (two passes settle any
            // rational-knot coupling).
            for _ in 0..2 {
                let current = result.second_derivative(s0);
                let mut probe = result.clone();
                probe.control_points[2].pos = probe.control_points[2].pos + Vec3::unit_x();
                let alpha = (probe.second_derivative(s0) - current).x;
                if !alpha.is_finite() || alpha.abs() < 1e-14 {
                    return Err(invalid("curve curvature is insensitive to its third control point"));
                }
                let delta = (desired_second - current).scale(1.0 / alpha);
                result.control_points[2].pos = result.control_points[2].pos + delta;
            }
        } else if desired_second.length() > 1e-9 {
            return Err(invalid(
                "curve degree is too low to match curvature independently",
            ));
        }
    }
    result.validate()?;
    Ok(result)
}

fn match_by_sampling(
    c1: &NurbsCurve,
    c2: &NurbsCurve,
    continuity: u8,
) -> NurbsResult<NurbsCurve> {
    let (_, e1) = c1.domain();
    let (s0, s1) = c2.domain();
    let target = c1.evaluate(e1);
    let d1 = c1.derivative(e1);
    let d2 = c1.second_derivative(e1);
    const M: usize = 65;
    let original: Vec<Vec3> = if c2.closed {
        (0..M)
            .map(|i| c2.evaluate(s0 + (s1 - s0) * i as f64 / M as f64))
            .collect()
    } else {
        sample_uniform(c2, M)
    };
    let window = (M / 4).max(4);
    let mut adjusted: Vec<Vec3> = Vec::with_capacity(M);
    for i in 0..M {
        let du = (s1 - s0) * i as f64 / (M - 1) as f64;
        let jet = if continuity == 0 {
            target
        } else if continuity == 1 {
            target + d1.scale(du)
        } else {
            target + d1.scale(du) + d2.scale(0.5 * du * du)
        };
        let w = if i >= window {
            0.0
        } else {
            let f = i as f64 / window as f64;
            (1.0 - f) * (1.0 - f) * (1.0 + 2.0 * f)
        };
        adjusted.push(original[i].lerp(jet, w));
    }
    if c2.degree == 1 && !c2.closed {
        NurbsCurve::polyline(&adjusted, false)
    } else {
        NurbsCurve::interpolate_cubic(&adjusted, c2.closed)
            .or_else(|_| NurbsCurve::from_control_points(&adjusted, c2.degree.max(1), c2.closed))
    }
}

// ---------------------------------------------------------------------------
// 9. Change degree
// ---------------------------------------------------------------------------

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
        return Err(invalid("degree elevation produced a non-positive weight"));
    }
    Ok(ControlPoint::new(
        Vec3::new(h[0] / h[3], h[1] / h[3], h[2] / h[3]),
        h[3],
    ))
}

/// Exact one-segment Bezier degree elevation in homogeneous
/// coordinates, repeated from `from_p` up to `to_q`.
fn elevate_bezier(
    segment: &[ControlPoint],
    from_p: usize,
    to_q: usize,
) -> NurbsResult<Vec<ControlPoint>> {
    let mut current: Vec<[f64; 4]> = segment.iter().map(homogeneous).collect();
    let mut p = from_p;
    while p < to_q {
        let mut next = vec![[0.0; 4]; current.len() + 1];
        next[0] = current[0];
        next[current.len()] = current[current.len() - 1];
        for i in 1..current.len() {
            let alpha = i as f64 / (p + 1) as f64;
            for c in 0..4 {
                next[i][c] = alpha * current[i - 1][c] + (1.0 - alpha) * current[i][c];
            }
        }
        current = next;
        p += 1;
    }
    current.iter().map(|&h| from_homogeneous(h)).collect()
}

/// Concatenate an ordered chain of continuous, clamped splines at common
/// endpoints. Elevation preserves each locus; a common weight scale on each
/// piece permits a shared C0 pole without moving the seam or adding a span.
pub fn nurbs_join_clamped_c0(pieces: Vec<NurbsCurve>, closed: bool) -> NurbsResult<NurbsCurve> {
    let degree = pieces.iter().map(|c| c.degree).max().ok_or_else(|| invalid("empty spline chain"))?;
    let mut controls: Vec<ControlPoint> = Vec::new();
    let mut knots = vec![0.; degree + 1];
    let end = pieces.len() as f64;
    for (i, source) in pieces.into_iter().enumerate() {
        source.validate()?;
        let (a, b) = source.domain();
        let p = source.degree;
        let n = source.control_points.len();
        if p == 0 || !source.knots[..=p].iter().all(|&k| k == a)
            || !source.knots[n..].iter().all(|&k| k == b)
            || source.knots[p+1..n].windows(p+1).any(|w| w[0] == w[p])
        {
            return Err(invalid("exact concatenation requires continuous, clamped spline pieces"));
        }
        let c = if p == degree {
            source
        } else {
            // Never enter the interpolation path of change_degree. Keep the
            // inherited endpoint poles exact through the homogeneous conversion.
            let mut raised = nurbs_change_degree(&source, degree)?;
            raised.control_points[0] = source.control_points[0];
            *raised.control_points.last_mut().unwrap() = *source.control_points.last().unwrap();
            raised
        };
        if let Some(last) = controls.last() {
            let first = c.control_points[0];
            if last.pos != first.pos {
                return Err(invalid("exact Join cannot move endpoints or fill a gap"));
            }
            let gauge = last.weight / first.weight;
            controls.extend(c.control_points.iter().skip(1).map(|p| ControlPoint::new(p.pos, p.weight * gauge)));
        } else {
            controls.extend_from_slice(&c.control_points);
        }
        let t = i as f64;
        let (mut old, mut new) = (a, t);
        for &u in &c.knots[degree+1..c.control_points.len()] {
            let v = t + (u-a)/(b-a);
            if (u > old && v <= new) || v >= t + 1. {
                return Err(invalid("joined knot interval cannot preserve distinct spans"));
            }
            knots.push(v);
            (old, new) = (u, v);
        }
        knots.extend(std::iter::repeat_n(t + 1., degree));
    }
    if closed && controls[0].pos != controls.last().unwrap().pos {
        return Err(invalid("closed Join requires a common final endpoint"));
    }
    knots.push(end);
    NurbsCurve::new(degree, knots, controls, closed)
}

/// Change the degree of `curve` to `target_degree`.
///
/// Elevation (`target > degree`) of clamped curves is exact:
/// interior knots are raised to full multiplicity, each Bezier
/// segment is degree-elevated in homogeneous coordinates, and
/// the segments are reassembled. Lowering (and non-clamped
/// elevation) rebuilds by global interpolation through
/// arc-length-uniform samples of the original, which preserves
/// the end points exactly and the shape to sampling accuracy.
pub fn nurbs_change_degree(
    curve: &NurbsCurve,
    target_degree: usize,
) -> NurbsResult<NurbsCurve> {
    curve.validate()?;
    if target_degree == 0 {
        return Err(invalid("target degree must be at least 1"));
    }
    if target_degree > 64 {
        return Err(invalid(format!(
            "target degree {target_degree} is unreasonably large (max 64)"
        )));
    }
    if target_degree == curve.degree {
        return Ok(curve.clone());
    }
    let (t0, t1) = curve.domain();
    if target_degree > curve.degree && curve.degree >= 1 && is_clamped(curve) {
        let p = curve.degree;
        let q = target_degree;
        let mut breaks: Vec<f64> = Vec::new();
        for &k in &curve.knots {
            if k > t0 && k < t1 && !breaks.contains(&k) {
                breaks.push(k);
            }
        }
        if breaks.len() * q > 100_000 {
            return Err(invalid("degree change would produce an excessive control polygon"));
        }
        let mut inserted = curve.clone();
        for &u in &breaks {
            while knot_multiplicity(&inserted.knots, u) < p {
                inserted = inserted.insert_knot(u)?;
            }
        }
        let mut cps: Vec<ControlPoint> = Vec::new();
        for s in 0..=breaks.len() {
            let start = s * p;
            let segment = &inserted.control_points[start..start + p + 1];
            let elevated = elevate_bezier(segment, p, q)?;
            if s == 0 {
                cps.extend(elevated);
            } else {
                cps.extend_from_slice(&elevated[1..]);
            }
        }
        let mut knots: Vec<f64> = vec![t0; q + 1];
        for &u in &breaks {
            knots.extend(std::iter::repeat(u).take(q));
        }
        knots.extend(std::iter::repeat(t1).take(q + 1));
        return NurbsCurve::new(q, knots, cps, curve.closed);
    }
    // Approximation path (lowering, degree-0 source, non-clamped).
    let count = (curve.control_points.len() * 4).clamp(target_degree + 3, 129);
    let points = if curve.closed {
        let mut pts = resample_arclength(curve, count, true);
        if pts.len() >= 2
            && pts[0].distance(*pts.last().unwrap()) < 1e-12
        {
            pts.pop();
        }
        pts
    } else {
        sample_uniform(curve, count)
    };
    if points.len() < 2 {
        return Err(invalid("curve has no extent to re-degreed"));
    }
    if curve.closed {
        NurbsCurve::from_control_points(&points, target_degree, true)
    } else {
        global_interpolate_open(&points, target_degree)
    }
}

// ---------------------------------------------------------------------------
// 10/11. Divide by count / length
// ---------------------------------------------------------------------------

/// Divide `curve` into `count` equal arc-length segments,
/// returning `count + 1` `(parameter, point)` pairs including
/// both ends.
pub fn nurbs_divide_by_count(
    curve: &NurbsCurve,
    count: usize,
) -> NurbsResult<Vec<(f64, Vec3)>> {
    curve.validate()?;
    if count == 0 {
        return Err(invalid("divide count must be at least 1"));
    }
    if count > 100_000 {
        return Err(invalid(format!("divide count {count} is unreasonably large")));
    }
    let table = build_arc_table(curve, 2048);
    let (t0, t1) = curve.domain();
    if table.total <= 1e-300 {
        return Ok((0..=count)
            .map(|i| {
                let t = t0 + (t1 - t0) * i as f64 / count as f64;
                (t, curve.evaluate(t))
            })
            .collect());
    }
    Ok((0..=count)
        .map(|i| {
            let t = param_at_length(curve, &table, table.total * i as f64 / count as f64);
            (t, curve.evaluate(t))
        })
        .collect())
}

/// Divide `curve` into arc-length segments of approximately
/// `seg_len`: points are emitted at `0, seg_len, 2*seg_len, ...`
/// with the final segment running from the last full step to the
/// curve end (shorter than `seg_len`, or exactly `seg_len` when
/// the length is an exact multiple). Returns `(parameter, point)`
/// pairs including both ends.
pub fn nurbs_divide_by_length(
    curve: &NurbsCurve,
    seg_len: f64,
) -> NurbsResult<Vec<(f64, Vec3)>> {
    curve.validate()?;
    if !seg_len.is_finite() || seg_len <= 0.0 {
        return Err(invalid(format!(
            "segment length must be positive and finite, got {seg_len}"
        )));
    }
    let table = build_arc_table(curve, 2048);
    let (t0, t1) = curve.domain();
    if table.total <= 1e-300 {
        return Ok(vec![(t0, curve.evaluate(t0)), (t1, curve.evaluate(t1))]);
    }
    let eps = 1e-12 * table.total.max(1.0);
    let mut distances: Vec<f64> = Vec::new();
    let mut d = 0.0;
    while d < table.total - eps {
        distances.push(d);
        d += seg_len;
        if distances.len() > 100_000 {
            return Err(invalid("segment length produces an unreasonable number of divisions"));
        }
    }
    distances.push(table.total);
    Ok(distances
        .iter()
        .map(|&s| {
            let t = param_at_length(curve, &table, s);
            (t, curve.evaluate(t))
        })
        .collect())
}

// ---------------------------------------------------------------------------
// 12. Tween curves
// ---------------------------------------------------------------------------

/// Tween (blend) between `c0` and `c1`, returning `count` curves
/// evenly spaced by arc-length correspondence from `c0` itself
/// (`count == 1` returns just `c0`; `count == 2` returns both
/// originals). Correspondence follows normalized arc length; if
/// reversing `c1` matches `c0` more closely, the reversed
/// correspondence is used for the intermediates. Intermediate
/// curves are cubic interpolations through blended samples.
pub fn nurbs_tween_curves(
    c0: &NurbsCurve,
    c1: &NurbsCurve,
    count: usize,
) -> NurbsResult<Vec<NurbsCurve>> {
    c0.validate()?;
    c1.validate()?;
    if count == 0 {
        return Err(invalid("tween count must be at least 1"));
    }
    if count > 1000 {
        return Err(invalid(format!("tween count {count} is unreasonably large")));
    }
    if count == 1 {
        return Ok(vec![c0.clone()]);
    }
    if count == 2 {
        return Ok(vec![c0.clone(), c1.clone()]);
    }
    let samples = (c0.control_points.len().max(c1.control_points.len()) * 6).clamp(33, 193);
    let pts0 = resample_arclength(c0, samples, c0.closed);
    let mut pts1 = resample_arclength(c1, samples, c1.closed);
    if !c0.closed && !c1.closed {
        let forward: f64 = pts0
            .iter()
            .zip(&pts1)
            .map(|(a, b)| a.distance(*b))
            .sum();
        let reversed: f64 = pts0
            .iter()
            .zip(pts1.iter().rev())
            .map(|(a, b)| a.distance(*b))
            .sum();
        if reversed < forward {
            pts1.reverse();
        }
    }
    let mut result: Vec<NurbsCurve> = Vec::with_capacity(count);
    for i in 0..count {
        if i == 0 {
            result.push(c0.clone());
            continue;
        }
        if i == count - 1 {
            result.push(c1.clone());
            continue;
        }
        let f = i as f64 / (count - 1) as f64;
        let blended: Vec<Vec3> = pts0
            .iter()
            .zip(&pts1)
            .map(|(a, b)| a.lerp(*b, f))
            .collect();
        let curve = if c0.closed && c1.closed {
            NurbsCurve::interpolate_cubic(&blended, true)
                .or_else(|_| NurbsCurve::from_control_points(&blended, 3, true))?
        } else {
            NurbsCurve::interpolate_cubic(&blended, false)
                .or_else(|_| NurbsCurve::from_control_points(&blended, 3, false))?
        };
        result.push(curve);
    }
    Ok(result)
}

// ---------------------------------------------------------------------------
// 13. XY curve/curve intersection
// ---------------------------------------------------------------------------

fn cross2(ax: f64, ay: f64, bx: f64, by: f64) -> f64 {
    ax * by - ay * bx
}

/// Intersections of the XY projections of `c0` and `c1`, returned
/// as `(t_on_c0, t_on_c1, point_on_c0)` sorted by `t_on_c0`.
/// Found by segment/segment tests on 1024-sample polylines and
/// refined by Gauss-Newton in the projection; a pair is accepted
/// when its XY distance is at most `tol` (a floor of `1e-9` is
/// applied). Returns an empty vector for non-finite or negative
/// tolerances or degenerate input curves.
pub fn nurbs_curve_curve_intersect_xy(
    c0: &NurbsCurve,
    c1: &NurbsCurve,
    tol: f64,
) -> Vec<(f64, f64, Vec3)> {
    if !tol.is_finite() || tol < 0.0 || c0.validate().is_err() || c1.validate().is_err() {
        return Vec::new();
    }
    let tol = tol.max(1e-9);
    const SEGMENTS: usize = 1024;
    let (a0, a1) = c0.domain();
    let (b0, b1) = c1.domain();
    let params0: Vec<f64> = (0..=SEGMENTS)
        .map(|i| a0 + (a1 - a0) * i as f64 / SEGMENTS as f64)
        .collect();
    let params1: Vec<f64> = (0..=SEGMENTS)
        .map(|i| b0 + (b1 - b0) * i as f64 / SEGMENTS as f64)
        .collect();
    let pts0: Vec<Vec3> = params0.iter().map(|&t| c0.evaluate(t)).collect();
    let pts1v: Vec<Vec3> = params1.iter().map(|&t| c1.evaluate(t)).collect();

    let mut candidates: Vec<(f64, f64)> = Vec::new();
    for i in 0..SEGMENTS {
        let p = pts0[i];
        let r = pts0[i + 1] - p;
        let (pminx, pmaxx) = (p.x.min(p.x + r.x) - tol, p.x.max(p.x + r.x) + tol);
        let (pminy, pmaxy) = (p.y.min(p.y + r.y) - tol, p.y.max(p.y + r.y) + tol);
        for j in 0..SEGMENTS {
            let q = pts1v[j];
            let s = pts1v[j + 1] - q;
            if q.x.max(q.x + s.x) < pminx
                || q.x.min(q.x + s.x) > pmaxx
                || q.y.max(q.y + s.y) < pminy
                || q.y.min(q.y + s.y) > pmaxy
            {
                continue;
            }
            let denom = cross2(r.x, r.y, s.x, s.y);
            let scale = r.length() * s.length();
            if !denom.is_finite() || scale <= 0.0 || denom.abs() <= 1e-14 * scale {
                continue;
            }
            let qp = q - p;
            let a = cross2(qp.x, qp.y, s.x, s.y) / denom;
            let b = cross2(qp.x, qp.y, r.x, r.y) / denom;
            if !(-1e-9..=1.0 + 1e-9).contains(&a) || !(-1e-9..=1.0 + 1e-9).contains(&b) {
                continue;
            }
            let mut tu = params0[i] + a.clamp(0.0, 1.0) * (params0[i + 1] - params0[i]);
            let mut tv = params1[j] + b.clamp(0.0, 1.0) * (params1[j + 1] - params1[j]);
            // Gauss-Newton refinement in the XY projection.
            for _ in 0..50 {
                let pc = c0.evaluate(tu);
                let qc = c1.evaluate(tv);
                let rx = pc.x - qc.x;
                let ry = pc.y - qc.y;
                if rx * rx + ry * ry <= 1e-24 {
                    break;
                }
                let d0 = c0.derivative(tu);
                let d1 = c1.derivative(tv);
                // J = [d0xy, -d1xy]
                let (ux, uy) = (d0.x, d0.y);
                let (vx, vy) = (-d1.x, -d1.y);
                let m00 = ux * ux + uy * uy;
                let m01 = ux * vx + uy * vy;
                let m11 = vx * vx + vy * vy;
                let det = m00 * m11 - m01 * m01;
                if !det.is_finite() || det.abs() < 1e-300 {
                    break;
                }
                let rhs0 = -(ux * rx + uy * ry);
                let rhs1 = -(vx * rx + vy * ry);
                let step_u = (rhs0 * m11 - m01 * rhs1) / det;
                let step_v = (m00 * rhs1 - rhs0 * m01) / det;
                if !step_u.is_finite() || !step_v.is_finite() {
                    break;
                }
                let ntu = (tu + step_u).clamp(a0, a1);
                let ntv = (tv + step_v).clamp(b0, b1);
                let moved = (ntu - tu).abs() + (ntv - tv).abs();
                tu = ntu;
                tv = ntv;
                if moved <= 1e-15 {
                    break;
                }
            }
            let pc = c0.evaluate(tu);
            let qc = c1.evaluate(tv);
            let dist_xy = ((pc.x - qc.x).powi(2) + (pc.y - qc.y).powi(2)).sqrt();
            if dist_xy <= tol {
                candidates.push((tu, tv));
            }
        }
    }
    candidates.sort_by(|x, y| x.0.partial_cmp(&y.0).unwrap_or(std::cmp::Ordering::Equal));
    let width0 = (a1 - a0).abs().max(1e-300);
    let width1 = (b1 - b0).abs().max(1e-300);
    let mut result: Vec<(f64, f64, Vec3)> = Vec::new();
    for (tu, tv) in candidates {
        let duplicate = result.iter().any(|&(pu, pv, _)| {
            (tu - pu).abs() / width0 < 1e-6 && (tv - pv).abs() / width1 < 1e-6
        });
        if !duplicate {
            result.push((tu, tv, c0.evaluate(tu)));
        }
    }
    result
}

// ---------------------------------------------------------------------------
// 14. Close curve
// ---------------------------------------------------------------------------

/// Close an open curve into a loop: degree-1 curves keep their
/// exact polyline edges (the closing segment joins last to
/// first control point); higher-degree curves are rebuilt as a
/// closed cubic through dense samples plus straight closing
/// points back to the start. Already-closed curves whose ends
/// meet are returned unchanged.
pub fn nurbs_close_curve(curve: &NurbsCurve) -> NurbsResult<NurbsCurve> {
    curve.validate()?;
    let (t0, t1) = curve.domain();
    let start = curve.evaluate(t0);
    let end = curve.evaluate(t1);
    let ends_meet = start.distance(end) < 1e-9;
    if curve.closed && ends_meet {
        return Ok(curve.clone());
    }
    if curve.degree == 1 {
        let pts: Vec<Vec3> = curve.control_points.iter().map(|cp| cp.pos).collect();
        if pts.len() < 2 {
            return Err(invalid("cannot close a degenerate curve"));
        }
        return NurbsCurve::from_control_points(&pts, 1, true);
    }
    let mut pts = sample_uniform(curve, 65);
    if !ends_meet {
        for i in 1..8 {
            pts.push(end.lerp(start, i as f64 / 8.0));
        }
    }
    // Drop consecutive duplicates (degenerate samples).
    let mut distinct: Vec<Vec3> = Vec::with_capacity(pts.len());
    for p in pts {
        if distinct.last().map_or(true, |last: &Vec3| last.distance(p) > 1e-12) {
            distinct.push(p);
        }
    }
    if distinct.len() < 3 {
        return NurbsCurve::from_control_points(&distinct, 1, true);
    }
    NurbsCurve::interpolate_cubic(&distinct, true)
        .or_else(|_| NurbsCurve::from_control_points(&distinct, 3, true))
}

// ---------------------------------------------------------------------------
// 15. Flip / simplify
// ---------------------------------------------------------------------------

/// Reverse the curve direction (reversed control polygon and
/// mirrored knots); the geometric locus is unchanged.
pub fn nurbs_flip_curve(curve: &NurbsCurve) -> NurbsCurve {
    curve.reverse()
}

fn point_segment_distance(p: Vec3, a: Vec3, b: Vec3) -> f64 {
    let ab = b - a;
    let denom = ab.dot(ab);
    let t = if denom > 0.0 {
        ((p - a).dot(ab) / denom).clamp(0.0, 1.0)
    } else {
        0.0
    };
    p.distance(a.lerp(b, t))
}

/// Ramer-Douglas-Peucker kept indices for an open point chain.
fn rdp_indices(points: &[Vec3], epsilon: f64) -> Vec<usize> {
    if points.len() <= 2 {
        return (0..points.len()).collect();
    }
    let mut keep = vec![false; points.len()];
    keep[0] = true;
    keep[points.len() - 1] = true;
    let mut stack: Vec<(usize, usize)> = vec![(0, points.len() - 1)];
    while let Some((lo, hi)) = stack.pop() {
        if hi <= lo + 1 {
            continue;
        }
        let mut worst = lo;
        let mut worst_dist = -1.0;
        for i in (lo + 1)..hi {
            let d = point_segment_distance(points[i], points[lo], points[hi]);
            if d > worst_dist {
                worst_dist = d;
                worst = i;
            }
        }
        if worst_dist > epsilon && worst != lo && worst != hi {
            keep[worst] = true;
            stack.push((lo, worst));
            stack.push((worst, hi));
        }
    }
    (0..points.len()).filter(|&i| keep[i]).collect()
}

/// Simplify `curve` to within geometric tolerance `tol`:
/// dense samples are reduced by Ramer-Douglas-Peucker and a
/// cubic interpolating curve is rebuilt through the survivors,
/// accepted only when the rebuilt curve stays within `tol` of
/// every dense sample of the original (retrying at tighter
/// epsilon; the original is returned if no simplification
/// verifies). End points are preserved exactly. `tol == 0`
/// returns a clone.
pub fn nurbs_simplify_curve(curve: &NurbsCurve, tol: f64) -> NurbsResult<NurbsCurve> {
    curve.validate()?;
    if !tol.is_finite() || tol < 0.0 {
        return Err(invalid(format!(
            "simplify tolerance must be finite and non-negative, got {tol}"
        )));
    }
    if tol == 0.0 || curve.control_points.len() <= 2 {
        return Ok(curve.clone());
    }
    const M: usize = 257;
    let (t0, t1) = curve.domain();
    let samples: Vec<Vec3> = if curve.closed {
        (0..M)
            .map(|i| curve.evaluate(t0 + (t1 - t0) * i as f64 / M as f64))
            .collect()
    } else {
        sample_uniform(curve, M)
    };
    let key_points = |epsilon: f64| -> Vec<Vec3> {
        if curve.closed {
            // Split the ring at the sample farthest from sample 0
            // and simplify both chains.
            let mut far = 0usize;
            let mut far_dist = -1.0;
            for (i, p) in samples.iter().enumerate() {
                let d = samples[0].distance(*p);
                if d > far_dist {
                    far_dist = d;
                    far = i;
                }
            }
            let chain1 = &samples[0..=far];
            let mut chain2: Vec<Vec3> = samples[far..].to_vec();
            chain2.push(samples[0]);
            let mut keys: Vec<Vec3> = rdp_indices(chain1, epsilon)
                .iter()
                .map(|&i| chain1[i])
                .collect();
            let keys2: Vec<Vec3> = rdp_indices(&chain2, epsilon)
                .iter()
                .map(|&i| chain2[i])
                .collect();
            // keys2[0] duplicates the splitter; its last is the
            // seam duplicate of keys[0] and is dropped.
            for p in keys2.into_iter().skip(1) {
                if keys.first().map_or(true, |first| first.distance(p) > 1e-12)
                    || p.distance(keys[0]) > 1e-12
                {
                    keys.push(p);
                }
            }
            if keys.len() > 1 && keys[0].distance(*keys.last().unwrap()) < 1e-12 {
                keys.pop();
            }
            keys
        } else {
            rdp_indices(&samples, epsilon)
                .iter()
                .map(|&i| samples[i])
                .collect()
        }
    };
    for factor in [0.5, 0.25, 0.1] {
        let keys = key_points(tol * factor);
        if keys.len() < 2 || (!curve.closed && keys.len() < 2) {
            continue;
        }
        let simplified = if curve.closed {
            if keys.len() < 3 {
                NurbsCurve::from_control_points(&keys, 1, true)
            } else {
                NurbsCurve::interpolate_cubic(&keys, true)
                    .or_else(|_| NurbsCurve::from_control_points(&keys, 3, true))
            }
        } else if keys.len() == 2 {
            Ok(NurbsCurve::line(keys[0], keys[1]))
        } else {
            NurbsCurve::interpolate_cubic(&keys, false)
                .or_else(|_| NurbsCurve::polyline(&keys, false))
        };
        let simplified = match simplified {
            Ok(s) => s,
            Err(_) => continue,
        };
        let max_dev = samples
            .iter()
            .map(|&p| simplified.closest_param(p).2)
            .fold(0.0_f64, f64::max);
        if max_dev <= tol {
            return Ok(simplified);
        }
    }
    Ok(curve.clone())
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
        let diff = actual.distance(expected);
        assert!(
            diff < tol,
            "expected {actual:?} ~= {expected:?} (diff {diff}, tol {tol})"
        );
    }

    fn cubic(pts: [Vec3; 4]) -> NurbsCurve {
        NurbsCurve::from_control_points(&pts, 3, false).unwrap()
    }

    fn standard_cubic() -> NurbsCurve {
        cubic([
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(0.0, 1.0, 0.0),
            Vec3::new(1.0, 1.0, 0.0),
            Vec3::new(1.0, 0.0, 0.0),
        ])
    }

    #[test]
    fn ellipse_exact_axes_and_closed() {
        let e = nurbs_ellipse(Plane::xy(), 2.0, 3.0).unwrap();
        assert_eq!(e.degree, 2);
        assert!(e.closed);
        assert_eq!(e.control_points.len(), 9);
        vec_approx(e.evaluate(0.0), Vec3::new(2.0, 0.0, 0.0), 1e-12);
        vec_approx(e.evaluate(0.25), Vec3::new(0.0, 3.0, 0.0), 1e-12);
        vec_approx(e.evaluate(0.5), Vec3::new(-2.0, 0.0, 0.0), 1e-12);
        vec_approx(e.evaluate(0.75), Vec3::new(0.0, -3.0, 0.0), 1e-12);
        vec_approx(e.evaluate(1.0), Vec3::new(2.0, 0.0, 0.0), 1e-12);
        let (t0, t1) = e.domain();
        for i in 0..=40 {
            let p = e.evaluate(t0 + (t1 - t0) * i as f64 / 40.0);
            approx((p.x / 2.0).powi(2) + (p.y / 3.0).powi(2), 1.0, 1e-9);
        }
        // Offset plane.
        let shifted = Plane {
            origin: Vec3::new(10.0, 0.0, 5.0),
            ..Plane::xy()
        };
        let e2 = nurbs_ellipse(shifted, 1.0, 1.0).unwrap();
        vec_approx(e2.evaluate(0.0), Vec3::new(11.0, 0.0, 5.0), 1e-12);
    }

    #[test]
    fn ellipse_rejects_bad_input() {
        assert!(nurbs_ellipse(Plane::xy(), 0.0, 1.0).is_err());
        assert!(nurbs_ellipse(Plane::xy(), 1.0, -2.0).is_err());
        assert!(nurbs_ellipse(Plane::xy(), f64::NAN, 1.0).is_err());
    }

    #[test]
    fn spiral_endpoints_radius_and_height() {
        let s = nurbs_spiral(
            Vec3::zero(),
            Vec3::unit_z(),
            1.0,
            2.0,
            2.0,
            3.0,
        )
        .unwrap();
        let (t0, t1) = s.domain();
        let start = s.evaluate(t0);
        let end = s.evaluate(t1);
        approx((start.x * start.x + start.y * start.y).sqrt(), 1.0, 1e-9);
        approx(start.z, 0.0, 1e-12);
        approx((end.x * end.x + end.y * end.y).sqrt(), 2.0, 1e-6);
        approx(end.z, 3.0, 1e-9);
        // Halfway: two full turns have passed at t = 0.5's sample
        // grid alignment; radius and height are mid values.
        let mid = s.evaluate(t0 + 0.5 * (t1 - t0));
        approx((mid.x * mid.x + mid.y * mid.y).sqrt(), 1.5, 0.05);
        approx(mid.z, 1.5, 0.05);
    }

    #[test]
    fn spiral_rejects_bad_input() {
        assert!(nurbs_spiral(Vec3::zero(), Vec3::zero(), 1.0, 1.0, 1.0, 1.0).is_err());
        assert!(nurbs_spiral(Vec3::zero(), Vec3::unit_z(), -1.0, 1.0, 1.0, 1.0).is_err());
        assert!(nurbs_spiral(Vec3::zero(), Vec3::unit_z(), 1.0, 1.0, f64::NAN, 1.0).is_err());
        // Zero turns with growing radius is a straight radial line.
        let straight = nurbs_spiral(Vec3::zero(), Vec3::unit_z(), 0.0, 4.0, 0.0, 0.0).unwrap();
        let (t0, t1) = straight.domain();
        vec_approx(straight.evaluate(t0), Vec3::zero(), 1e-9);
        assert!(straight.evaluate(t1).length() > 3.9);
    }

    #[test]
    fn conic_parabola_shoulder_and_endpoints() {
        let start = Vec3::new(0.0, 0.0, 0.0);
        let apex = Vec3::new(1.0, 1.0, 0.0);
        let end = Vec3::new(2.0, 0.0, 0.0);
        let c = nurbs_conic(start, apex, end, 0.5).unwrap();
        assert_eq!(c.degree, 2);
        vec_approx(c.evaluate(0.0), start, 1e-12);
        vec_approx(c.evaluate(1.0), end, 1e-12);
        // rho = 0.5 -> w = 1 -> ordinary quadratic Bezier midpoint.
        vec_approx(
            c.evaluate(0.5),
            start.scale(0.25) + apex.scale(0.5) + end.scale(0.25),
            1e-12,
        );
        // Smaller rho bulges less toward the apex than the parabola.
        let flatter = nurbs_conic(start, apex, end, 0.25).unwrap();
        assert!(flatter.evaluate(0.5).y < c.evaluate(0.5).y);
    }

    #[test]
    fn conic_rejects_bad_rho() {
        let a = Vec3::new(0.0, 0.0, 0.0);
        let b = Vec3::new(1.0, 1.0, 0.0);
        let c = Vec3::new(2.0, 0.0, 0.0);
        assert!(nurbs_conic(a, b, c, 0.0).is_err());
        assert!(nurbs_conic(a, b, c, 1.0).is_err());
        assert!(nurbs_conic(a, b, c, 1.5).is_err());
        assert!(nurbs_conic(a, a, c, 0.5).is_err());
    }

    #[test]
    fn chamfer_cuts_both_curves_at_distances() {
        let c1 = NurbsCurve::line(Vec3::new(0.0, 0.0, 0.0), Vec3::new(10.0, 0.0, 0.0));
        let c2 = NurbsCurve::line(Vec3::new(10.0, 0.0, 0.0), Vec3::new(10.0, 10.0, 0.0));
        let chamfer = nurbs_chamfer_curves(&c1, &c2, 2.0, 3.0).unwrap();
        let (t0, t1) = chamfer.domain();
        vec_approx(chamfer.evaluate(t0), Vec3::new(8.0, 0.0, 0.0), 1e-6);
        vec_approx(chamfer.evaluate(t1), Vec3::new(10.0, 3.0, 0.0), 1e-6);
        vec_approx(chamfer.evaluate(0.5 * (t0 + t1)), Vec3::new(9.0, 1.5, 0.0), 1e-6);
    }

    #[test]
    fn chamfer_rejects_excessive_distance() {
        let c1 = NurbsCurve::line(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.0, 0.0));
        let c2 = NurbsCurve::line(Vec3::new(1.0, 0.0, 0.0), Vec3::new(1.0, 1.0, 0.0));
        assert!(nurbs_chamfer_curves(&c1, &c2, 5.0, 0.5).is_err());
        assert!(nurbs_chamfer_curves(&c1, &c2, 0.5, 0.0).is_err());
    }

    #[test]
    fn extend_line_exact_lengths() {
        let line = NurbsCurve::line(Vec3::new(0.0, 0.0, 0.0), Vec3::new(10.0, 0.0, 0.0));
        let extended = nurbs_extend_curve(&line, 2.0, 3.0).unwrap();
        vec_approx(
            extended.evaluate(extended.domain().0),
            Vec3::new(-2.0, 0.0, 0.0),
            1e-9,
        );
        vec_approx(
            extended.evaluate(extended.domain().1),
            Vec3::new(13.0, 0.0, 0.0),
            1e-9,
        );
        // The original segment is reproduced exactly in between.
        vec_approx(extended.evaluate(0.0), Vec3::new(0.0, 0.0, 0.0), 1e-9);
        vec_approx(extended.evaluate(1.0), Vec3::new(10.0, 0.0, 0.0), 1e-9);
        assert!(nurbs_extend_curve(&line, -1.0, 0.0).is_err());
        let same = nurbs_extend_curve(&line, 0.0, 0.0).unwrap();
        assert_eq!(same, line);
    }

    #[test]
    fn extend_preserves_cubic_shape() {
        let curve = standard_cubic();
        let extended = nurbs_extend_curve(&curve, 0.5, 0.25).unwrap();
        vec_approx(extended.evaluate(0.0), curve.evaluate(0.0), 1e-12);
        vec_approx(extended.evaluate(1.0), curve.evaluate(1.0), 1e-12);
        vec_approx(extended.evaluate(0.5), curve.evaluate(0.5), 1e-12);
        let (t0, t1) = extended.domain();
        assert!(t0 < 0.0 && t1 > 1.0);
        // New start lies on the start tangent line (direction -Y
        // from (0,0) for this curve) at distance ~0.5.
        let new_start = extended.evaluate(t0);
        approx(new_start.distance(curve.evaluate(0.0)), 0.5, 1e-9);
        approx(new_start.x, 0.0, 1e-9);
    }

    #[test]
    fn split_at_parameter_meets_and_reproduces() {
        let curve = standard_cubic();
        let (left, right) = nurbs_split_curve_at(&curve, 0.5).unwrap();
        approx(left.domain().0, 0.0, 1e-15);
        approx(right.domain().1, 1.0, 1e-15);
        vec_approx(left.evaluate(0.5), Vec3::new(0.5, 0.75, 0.0), 1e-12);
        vec_approx(right.evaluate(0.5), left.evaluate(0.5), 1e-12);
        vec_approx(left.evaluate(0.25), curve.evaluate(0.25), 1e-12);
        vec_approx(right.evaluate(0.75), curve.evaluate(0.75), 1e-12);
        assert!(nurbs_split_curve_at(&curve, 0.0).is_err());
        assert!(nurbs_split_curve_at(&curve, 1.5).is_err());
    }

    #[test]
    fn trim_domain_subcurve_endpoints() {
        let curve = standard_cubic();
        let trimmed = nurbs_trim_curve_domain(&curve, 0.25, 0.75).unwrap();
        vec_approx(trimmed.evaluate(0.25), curve.evaluate(0.25), 1e-12);
        vec_approx(trimmed.evaluate(0.75), curve.evaluate(0.75), 1e-12);
        vec_approx(trimmed.evaluate(0.5), curve.evaluate(0.5), 1e-12);
        assert!(nurbs_trim_curve_domain(&curve, 0.75, 0.25).is_err());
        assert!(nurbs_trim_curve_domain(&curve, -0.1, 0.5).is_err());
        let whole = nurbs_trim_curve_domain(&curve, 0.0, 1.0).unwrap();
        assert_eq!(whole, curve);
    }

    #[test]
    fn match_position_and_tangent() {
        let c1 = standard_cubic();
        let c2 = NurbsCurve::line(Vec3::new(5.0, 5.0, 0.0), Vec3::new(6.0, 5.0, 0.0));
        let matched0 = nurbs_match_curves(&c1, &c2, 0).unwrap();
        vec_approx(
            matched0.evaluate(matched0.domain().0),
            c1.evaluate(1.0),
            1e-9,
        );
        let matched1 = nurbs_match_curves(&c1, &c2, 1).unwrap();
        let want = c1.derivative(1.0).normalize();
        let got = matched1.derivative(matched1.domain().0).normalize();
        assert!(got.dot(want) > 0.999, "tangent dot {}", got.dot(want));
        vec_approx(
            matched1.evaluate(matched1.domain().0),
            c1.evaluate(1.0),
            1e-9,
        );
        assert!(nurbs_match_curves(&c1, &c2, 3).is_err());
    }

    #[test]
    fn match_curvature_second_derivative() {
        let c1 = standard_cubic();
        let c2 = cubic([
            Vec3::new(5.0, 0.0, 0.0),
            Vec3::new(5.0, 1.0, 0.0),
            Vec3::new(6.0, 1.0, 0.0),
            Vec3::new(6.0, 0.0, 0.0),
        ]);
        let matched = nurbs_match_curves(&c1, &c2, 2).unwrap();
        let s0 = matched.domain().0;
        vec_approx(matched.evaluate(s0), c1.evaluate(1.0), 1e-9);
        let got_t = matched.derivative(s0).normalize();
        let want_t = c1.derivative(1.0).normalize();
        assert!(got_t.dot(want_t) > 0.999);
        vec_approx(
            matched.second_derivative(s0),
            c1.second_derivative(1.0),
            1e-6,
        );
    }

    #[test]
    fn change_degree_elevation_is_exact() {
        let curve = standard_cubic();
        let raised = nurbs_change_degree(&curve, 5).unwrap();
        assert_eq!(raised.degree, 5);
        for &t in &[0.0, 0.2, 0.5, 0.83, 1.0] {
            vec_approx(raised.evaluate(t), curve.evaluate(t), 1e-9);
        }
        let same = nurbs_change_degree(&curve, 3).unwrap();
        assert_eq!(same, curve);
        assert!(nurbs_change_degree(&curve, 0).is_err());
    }

    #[test]
    fn change_degree_lowering_approximates() {
        let curve = standard_cubic();
        let lowered = nurbs_change_degree(&curve, 2).unwrap();
        assert_eq!(lowered.degree, 2);
        vec_approx(lowered.evaluate(0.0), curve.evaluate(0.0), 1e-9);
        vec_approx(lowered.evaluate(1.0), curve.evaluate(1.0), 1e-9);
        vec_approx(lowered.evaluate(0.5), curve.evaluate(0.5), 0.05);
        let line = nurbs_change_degree(&curve, 1).unwrap();
        assert_eq!(line.degree, 1);
        vec_approx(line.evaluate(0.0), curve.evaluate(0.0), 1e-9);
    }

    #[test]
    fn divide_by_count_equal_arclength() {
        let line = NurbsCurve::line(Vec3::new(0.0, 0.0, 0.0), Vec3::new(10.0, 0.0, 0.0));
        let pts = nurbs_divide_by_count(&line, 4).unwrap();
        assert_eq!(pts.len(), 5);
        for (i, (t, p)) in pts.iter().enumerate() {
            approx(*t, i as f64 / 4.0, 1e-9);
            vec_approx(*p, Vec3::new(2.5 * i as f64, 0.0, 0.0), 1e-9);
        }
        assert!(nurbs_divide_by_count(&line, 0).is_err());
        // Curved: consecutive chord lengths are near-equal.
        let curve = standard_cubic();
        let pts = nurbs_divide_by_count(&curve, 8).unwrap();
        assert_eq!(pts.len(), 9);
        let segs: Vec<f64> = pts.windows(2).map(|w| w[0].1.distance(w[1].1)).collect();
        let mean = segs.iter().sum::<f64>() / segs.len() as f64;
        for s in &segs {
            assert!((s - mean).abs() < 0.05 * mean, "seg {s} vs mean {mean}");
        }
    }

    #[test]
    fn divide_by_length_full_segments_plus_remainder() {
        let line = NurbsCurve::line(Vec3::new(0.0, 0.0, 0.0), Vec3::new(10.0, 0.0, 0.0));
        let pts = nurbs_divide_by_length(&line, 3.0).unwrap();
        let xs: Vec<f64> = pts.iter().map(|(_, p)| p.x).collect();
        assert_eq!(xs.len(), 5);
        for (got, want) in xs.iter().zip([0.0, 3.0, 6.0, 9.0, 10.0].iter()) {
            approx(*got, *want, 1e-9);
        }
        let even = nurbs_divide_by_length(&line, 2.0).unwrap();
        assert_eq!(even.len(), 6);
        let single = nurbs_divide_by_length(&line, 25.0).unwrap();
        assert_eq!(single.len(), 2);
        assert!(nurbs_divide_by_length(&line, 0.0).is_err());
        assert!(nurbs_divide_by_length(&line, -1.0).is_err());
    }

    #[test]
    fn tween_lines_midpoint_and_endpoints() {
        let c0 = NurbsCurve::line(Vec3::new(0.0, 0.0, 0.0), Vec3::new(2.0, 0.0, 0.0));
        let c1 = NurbsCurve::line(Vec3::new(0.0, 2.0, 0.0), Vec3::new(2.0, 2.0, 0.0));
        let tweens = nurbs_tween_curves(&c0, &c1, 3).unwrap();
        assert_eq!(tweens.len(), 3);
        assert_eq!(tweens[0], c0);
        assert_eq!(tweens[2], c1);
        let mid = tweens[1].evaluate(0.5);
        vec_approx(mid, Vec3::new(1.0, 1.0, 0.0), 1e-6);
        let five = nurbs_tween_curves(&c0, &c1, 5).unwrap();
        assert_eq!(five.len(), 5);
        vec_approx(five[1].evaluate(0.5), Vec3::new(1.0, 0.5, 0.0), 1e-6);
        assert!(nurbs_tween_curves(&c0, &c1, 0).is_err());
    }

    #[test]
    fn intersect_xy_crossing_and_parallel() {
        let c0 = NurbsCurve::line(Vec3::new(0.0, 0.0, 0.0), Vec3::new(2.0, 2.0, 0.0));
        let c1 = NurbsCurve::line(Vec3::new(0.0, 2.0, 5.0), Vec3::new(2.0, 0.0, 5.0));
        let hits = nurbs_curve_curve_intersect_xy(&c0, &c1, 1e-6);
        assert_eq!(hits.len(), 1);
        approx(hits[0].0, 0.5, 1e-6);
        approx(hits[0].1, 0.5, 1e-6);
        vec_approx(hits[0].2, Vec3::new(1.0, 1.0, 0.0), 1e-6);
        let parallel = NurbsCurve::line(Vec3::new(0.0, 1.0, 0.0), Vec3::new(2.0, 3.0, 0.0));
        assert!(nurbs_curve_curve_intersect_xy(&c0, &parallel, 1e-6).is_empty());
        assert!(nurbs_curve_curve_intersect_xy(&c0, &c1, -1.0).is_empty());
    }

    #[test]
    fn close_open_polyline_loops() {
        let pts = [
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(1.0, 0.0, 0.0),
            Vec3::new(1.0, 1.0, 0.0),
            Vec3::new(0.0, 1.0, 0.0),
        ];
        let open = NurbsCurve::polyline(&pts, false).unwrap();
        let closed = nurbs_close_curve(&open).unwrap();
        assert!(closed.closed);
        let (t0, t1) = closed.domain();
        vec_approx(closed.evaluate(t0), closed.evaluate(t1), 1e-9);
        vec_approx(closed.evaluate(t0), pts[0], 1e-9);
        let again = nurbs_close_curve(&closed).unwrap();
        assert_eq!(again, closed);
    }

    #[test]
    fn close_cubic_curve_makes_loop() {
        let curve = standard_cubic();
        let closed = nurbs_close_curve(&curve).unwrap();
        assert!(closed.closed);
        let (t0, t1) = closed.domain();
        vec_approx(closed.evaluate(t0), curve.evaluate(0.0), 1e-6);
        vec_approx(closed.evaluate(t1), curve.evaluate(0.0), 1e-6);
    }

    #[test]
    fn flip_reverses_direction_only() {
        let curve = standard_cubic();
        let flipped = nurbs_flip_curve(&curve);
        vec_approx(flipped.evaluate(0.0), curve.evaluate(1.0), 1e-12);
        vec_approx(flipped.evaluate(1.0), curve.evaluate(0.0), 1e-12);
        for &t in &[0.25, 0.5, 0.75] {
            vec_approx(flipped.evaluate(t), curve.evaluate(1.0 - t), 1e-9);
        }
    }

    #[test]
    fn simplify_collinear_curve_to_line() {
        let curve = cubic([
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(1.0, 0.0, 0.0),
            Vec3::new(2.0, 0.0, 0.0),
            Vec3::new(3.0, 0.0, 0.0),
        ]);
        let simplified = nurbs_simplify_curve(&curve, 0.01).unwrap();
        assert_eq!(simplified.control_points.len(), 2);
        assert_eq!(simplified.degree, 1);
        vec_approx(simplified.evaluate(0.5), Vec3::new(1.5, 0.0, 0.0), 1e-9);
        assert!(nurbs_simplify_curve(&curve, -1.0).is_err());
        let same = nurbs_simplify_curve(&curve, 0.0).unwrap();
        assert_eq!(same, curve);
    }

    #[test]
    fn simplify_respects_tolerance_on_curve() {
        let curve = standard_cubic();
        let simplified = nurbs_simplify_curve(&curve, 0.05).unwrap();
        let (t0, t1) = curve.domain();
        let mut max_dev = 0.0_f64;
        for i in 0..=50 {
            let p = curve.evaluate(t0 + (t1 - t0) * i as f64 / 50.0);
            max_dev = max_dev.max(simplified.closest_param(p).2);
        }
        assert!(max_dev <= 0.05, "max deviation {max_dev}");
        vec_approx(simplified.evaluate(simplified.domain().0), curve.evaluate(0.0), 1e-9);
        vec_approx(simplified.evaluate(simplified.domain().1), curve.evaluate(1.0), 1e-9);
    }
}
