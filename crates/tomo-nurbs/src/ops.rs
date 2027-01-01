//! Engineering operations on NURBS curves and surfaces: exact
//! rational fillet arcs at corners, planar offsets, isoparametric
//! curve extraction, and differential (Gaussian / mean / principal)
//! surface curvature analysis.

use crate::basis::{basis_funs, clamped_uniform_knots, find_span};
use crate::{ControlPoint, NurbsCurve, NurbsError, NurbsResult, NurbsSurface};
use tomo_geom::Vec3;

fn finite_vec(v: Vec3) -> bool {
    v.x.is_finite() && v.y.is_finite() && v.z.is_finite()
}

/// Clamp `value` into `domain` (midpoint for a non-finite value or a
/// degenerate domain).
fn clamp_param(value: f64, domain: (f64, f64)) -> f64 {
    let (lo, hi) = domain;
    if !lo.is_finite() || !hi.is_finite() || hi < lo {
        return if value.is_finite() { value } else { 0.0 };
    }
    if value.is_finite() {
        value.clamp(lo, hi)
    } else {
        0.5 * (lo + hi)
    }
}

/// Finite-difference step inside a parameter domain: the nominal
/// `1e-4`, shrunk on tiny domains so two-step one-sided stencils stay
/// inside the domain.
fn fd_step(domain: (f64, f64)) -> f64 {
    let span = domain.1 - domain.0;
    if span.is_finite() && span > 0.0 {
        1.0e-4_f64.min(0.25 * span)
    } else {
        0.0
    }
}

/// Smooth cubic curve interpolating `points` (global cubic
/// interpolation), with a polyline fallback for degenerate inputs.
fn interpolating_curve(points: &[Vec3], closed: bool) -> NurbsCurve {
    if points.is_empty() {
        return NurbsCurve::line(Vec3::zero(), Vec3::zero());
    }
    if points.len() == 1 {
        return NurbsCurve::line(points[0], points[0]);
    }
    let mut pts: Vec<Vec3> = Vec::with_capacity(points.len());
    for &p in points {
        if !finite_vec(p) {
            continue;
        }
        if pts.last().map_or(true, |last: &Vec3| last.distance(p) > 1e-12) {
            pts.push(p);
        }
    }
    if pts.is_empty() {
        return NurbsCurve::line(Vec3::zero(), Vec3::zero());
    }
    if pts.len() == 1 {
        return NurbsCurve::line(pts[0], pts[0]);
    }
    let closed = closed
        && pts.len() >= 3
        && pts.first().unwrap().distance(*pts.last().unwrap()) < 1e-9;
    if closed {
        pts.pop();
    }
    if let Ok(curve) = NurbsCurve::interpolate_cubic(&pts, closed) {
        return curve;
    }
    NurbsCurve::polyline(&pts, closed)
        .unwrap_or_else(|_| NurbsCurve::line(pts[0], pts[pts.len() - 1]))
}

/// Exact rational-arc fillet of the corner at `corner` between the
/// segments toward `p0` and `p1`.
///
/// Returns `(t0, t1, arc)` where `t0` lies on `corner -> p0` and
/// `t1` on `corner -> p1`, each at distance
/// `d = radius / tan(alpha / 2)` from `corner` (`alpha` is the angle
/// between the two segments), and `arc` is the exact rational
/// quadratic Bezier circle with control points `[t0, corner, t1]`,
/// weights `[1, cos(theta / 2), 1]` for the sweep
/// `theta = pi - alpha`, and knots `[0, 0, 0, 1, 1, 1]`. Every point
/// of `arc` is at Euclidean distance `radius` from the arc centre.
///
/// Returns `None` for a non-positive or non-finite radius, degenerate
/// or collinear segments, or when `d` exceeds either segment length.
pub fn nurbs_fillet_corner(
    p0: Vec3,
    corner: Vec3,
    p1: Vec3,
    radius: f64,
) -> Option<(Vec3, Vec3, NurbsCurve)> {
    if !radius.is_finite() || radius <= 0.0 {
        return None;
    }
    if !finite_vec(p0) || !finite_vec(corner) || !finite_vec(p1) {
        return None;
    }
    let v0 = p0 - corner;
    let v1 = p1 - corner;
    let len0 = v0.length();
    let len1 = v1.length();
    if !len0.is_finite() || !len1.is_finite() || len0 < 1e-12 || len1 < 1e-12 {
        return None;
    }
    let u0 = v0.scale(1.0 / len0);
    let u1 = v1.scale(1.0 / len1);
    let sin_alpha = u0.cross(u1).length();
    if !sin_alpha.is_finite() || sin_alpha < 1e-12 {
        return None;
    }
    let alpha = u0.dot(u1).clamp(-1.0, 1.0).acos();
    if !(alpha > 1e-12) || !(std::f64::consts::PI - alpha > 1e-12) {
        return None;
    }
    let tan_half = (0.5 * alpha).tan();
    if !tan_half.is_finite() || tan_half <= 0.0 {
        return None;
    }
    let d = radius / tan_half;
    if !d.is_finite() || d <= 0.0 || d > len0 || d > len1 {
        return None;
    }
    let t0 = corner + u0.scale(d);
    let t1 = corner + u1.scale(d);
    let theta = std::f64::consts::PI - alpha;
    let w_mid = (0.5 * theta).cos();
    if !w_mid.is_finite() || w_mid <= 0.0 {
        return None;
    }
    let arc = NurbsCurve::new(
        2,
        vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
        vec![
            ControlPoint::new(t0, 1.0),
            ControlPoint::new(corner, w_mid),
            ControlPoint::new(t1, 1.0),
        ],
        false,
    )
    .ok()?;
    Some((t0, t1, arc))
}

/// Planar (XY) offset of `curve` by `distance` along the unit
/// left-hand normal `(-t_y, t_x, 0)` of the (XY-projected) curve
/// tangent. `samples` points are sampled along the curve (at least
/// 8) and a smooth cubic interpolating NURBS curve through the
/// offset points is returned. A positive distance offsets to the
/// left of the direction of travel; a negative distance offsets to
/// the right.
pub fn nurbs_offset_planar_curve(
    curve: &NurbsCurve,
    distance: f64,
    samples: usize,
) -> NurbsCurve {
    let distance = if distance.is_finite() { distance } else { 0.0 };
    let (u0, u1) = curve.domain();
    if curve.control_points.is_empty() || !(u1 > u0) {
        return curve.clone();
    }
    let n = samples.max(8);
    let points: Vec<Vec3> = (0..n)
        .map(|i| {
            let t = i as f64 / (n - 1) as f64;
            let u = u0 + (u1 - u0) * t;
            let point = curve.evaluate(u);
            let deriv = curve.derivative(u);
            let xy_len = deriv.x.hypot(deriv.y);
            let normal = if xy_len.is_finite() && xy_len > 1e-14 {
                Vec3::new(-deriv.y / xy_len, deriv.x / xy_len, 0.0)
            } else {
                Vec3::unit_x()
            };
            point + normal.scale(distance)
        })
        .collect();
    interpolating_curve(&points, curve.closed)
}

/// Isoparametric curve of `surface` at `v = fixed_param` running
/// along `u` (`along_u == true`), or at `u = fixed_param` running
/// along `v` (`along_u == false`), sampled with `samples` points (at
/// least 8) into a smooth cubic interpolating NURBS curve.
pub fn nurbs_surface_iso_curve(
    surface: &NurbsSurface,
    along_u: bool,
    fixed_param: f64,
    samples: usize,
) -> NurbsCurve {
    let n = samples.max(8);
    let points: Vec<Vec3> = if along_u {
        let v = clamp_param(fixed_param, surface.domain_v());
        let (u0, u1) = surface.domain_u();
        (0..n)
            .map(|i| {
                let t = i as f64 / (n - 1) as f64;
                surface.evaluate(u0 + (u1 - u0) * t, v)
            })
            .collect()
    } else {
        let u = clamp_param(fixed_param, surface.domain_u());
        let (v0, v1) = surface.domain_v();
        (0..n)
            .map(|i| {
                let t = i as f64 / (n - 1) as f64;
                surface.evaluate(u, v0 + (v1 - v0) * t)
            })
            .collect()
    };
    interpolating_curve(&points, false)
}

/// Differential curvature of a surface at one parameter point.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SurfaceCurvature {
    /// Surface point `S(u, v)`.
    pub point: Vec3,
    /// Unit normal `(S_u x S_v).normalize()`.
    pub normal: Vec3,
    /// Gaussian curvature `K = (L N - M^2) / (E G - F^2)`.
    pub gaussian: f64,
    /// Mean curvature `H = (E N - 2 F M + G L) / (2 (E G - F^2))`.
    pub mean: f64,
    /// Larger principal curvature `H + sqrt(max(H^2 - K, 0))`.
    pub k1: f64,
    /// Smaller principal curvature `H - sqrt(max(H^2 - K, 0))`.
    pub k2: f64,
}

fn first_u(surface: &NurbsSurface, u: f64, v: f64, h: f64, domain: (f64, f64)) -> Vec3 {
    if !(h > 0.0) {
        return Vec3::zero();
    }
    let s = |uu: f64, vv: f64| surface.evaluate(uu, vv);
    if u - h >= domain.0 && u + h <= domain.1 {
        (s(u + h, v) - s(u - h, v)).scale(1.0 / (2.0 * h))
    } else if u - h < domain.0 {
        (s(u, v).scale(-3.0) + s(u + h, v).scale(4.0) - s(u + 2.0 * h, v))
            .scale(1.0 / (2.0 * h))
    } else {
        (s(u, v).scale(3.0) - s(u - h, v).scale(4.0) + s(u - 2.0 * h, v))
            .scale(1.0 / (2.0 * h))
    }
}

fn first_v(surface: &NurbsSurface, u: f64, v: f64, h: f64, domain: (f64, f64)) -> Vec3 {
    if !(h > 0.0) {
        return Vec3::zero();
    }
    let s = |uu: f64, vv: f64| surface.evaluate(uu, vv);
    if v - h >= domain.0 && v + h <= domain.1 {
        (s(u, v + h) - s(u, v - h)).scale(1.0 / (2.0 * h))
    } else if v - h < domain.0 {
        (s(u, v).scale(-3.0) + s(u, v + h).scale(4.0) - s(u, v + 2.0 * h))
            .scale(1.0 / (2.0 * h))
    } else {
        (s(u, v).scale(3.0) - s(u, v - h).scale(4.0) + s(u, v - 2.0 * h))
            .scale(1.0 / (2.0 * h))
    }
}

fn second_u(surface: &NurbsSurface, u: f64, v: f64, h: f64, domain: (f64, f64)) -> Vec3 {
    if !(h > 0.0) {
        return Vec3::zero();
    }
    let s = |uu: f64, vv: f64| surface.evaluate(uu, vv);
    if u - h >= domain.0 && u + h <= domain.1 {
        (s(u + h, v) - s(u, v).scale(2.0) + s(u - h, v)).scale(1.0 / (h * h))
    } else if u - h < domain.0 {
        (s(u, v) - s(u + h, v).scale(2.0) + s(u + 2.0 * h, v)).scale(1.0 / (h * h))
    } else {
        (s(u, v) - s(u - h, v).scale(2.0) + s(u - 2.0 * h, v)).scale(1.0 / (h * h))
    }
}

fn second_v(surface: &NurbsSurface, u: f64, v: f64, h: f64, domain: (f64, f64)) -> Vec3 {
    if !(h > 0.0) {
        return Vec3::zero();
    }
    let s = |uu: f64, vv: f64| surface.evaluate(uu, vv);
    if v - h >= domain.0 && v + h <= domain.1 {
        (s(u, v + h) - s(u, v).scale(2.0) + s(u, v - h)).scale(1.0 / (h * h))
    } else if v - h < domain.0 {
        (s(u, v) - s(u, v + h).scale(2.0) + s(u, v + 2.0 * h)).scale(1.0 / (h * h))
    } else {
        (s(u, v) - s(u, v - h).scale(2.0) + s(u, v - 2.0 * h)).scale(1.0 / (h * h))
    }
}

/// Mixed partial `S_uv`: difference of first-order `S_u` stencils
/// across `v`, with one-sided stencils at the `v` edges.
fn mixed_uv(
    surface: &NurbsSurface,
    u: f64,
    v: f64,
    hu: f64,
    hv: f64,
    domain_u: (f64, f64),
    domain_v: (f64, f64),
) -> Vec3 {
    if !(hv > 0.0) {
        return Vec3::zero();
    }
    let su = |vv: f64| first_u(surface, u, vv, hu, domain_u);
    if v - hv >= domain_v.0 && v + hv <= domain_v.1 {
        (su(v + hv) - su(v - hv)).scale(1.0 / (2.0 * hv))
    } else if v - hv < domain_v.0 {
        (su(v).scale(-3.0) + su(v + hv).scale(4.0) - su(v + 2.0 * hv))
            .scale(1.0 / (2.0 * hv))
    } else {
        (su(v).scale(3.0) - su(v - hv).scale(4.0) + su(v - 2.0 * hv))
            .scale(1.0 / (2.0 * hv))
    }
}

/// Gaussian, mean and principal curvatures of `surface` at `(u, v)`.
///
/// First (`S_u, S_v`) and second (`S_uu, S_uv, S_vv`) partials are
/// obtained by central finite differences with `h = 1e-4` in the
/// interior and second-order one-sided three-point stencils at the
/// domain edges. With `n = (S_u x S_v).normalize()`, first form
/// `(E, F, G) = (S_u.S_u, S_u.S_v, S_v.S_v)` and second form
/// `(L, M, N) = (S_uu.n, S_uv.n, S_vv.n)`:
///
/// `K = (L N - M^2) / (E G - F^2)`,
/// `H = (E N - 2 F M + G L) / (2 (E G - F^2))`,
/// `k1, k2 = H +/- sqrt(max(H^2 - K, 0))`.
///
/// At a degenerate point (vanishing first form determinant) the
/// curvatures are reported as zero with the surface's probed normal.
pub fn nurbs_surface_curvature(surface: &NurbsSurface, u: f64, v: f64) -> SurfaceCurvature {
    let domain_u = surface.domain_u();
    let domain_v = surface.domain_v();
    let uc = clamp_param(u, domain_u);
    let vc = clamp_param(v, domain_v);
    let point = surface.evaluate(uc, vc);

    let hu = fd_step(domain_u);
    let hv = fd_step(domain_v);
    let su = first_u(surface, uc, vc, hu, domain_u);
    let sv = first_v(surface, uc, vc, hv, domain_v);
    let suu = second_u(surface, uc, vc, hu, domain_u);
    let svv = second_v(surface, uc, vc, hv, domain_v);
    let suv = mixed_uv(surface, uc, vc, hu, hv, domain_u, domain_v);

    let mut normal = su.cross(sv).normalize();
    if normal == Vec3::zero() {
        normal = surface.normal(uc, vc);
    }

    let e = su.dot(su);
    let f = su.dot(sv);
    let g = sv.dot(sv);
    let det = e * g - f * f;
    if !det.is_finite() || det.abs() <= 1e-300 || !e.is_finite() || !g.is_finite() {
        return SurfaceCurvature {
            point,
            normal,
            gaussian: 0.0,
            mean: 0.0,
            k1: 0.0,
            k2: 0.0,
        };
    }
    let l = suu.dot(normal);
    let m = suv.dot(normal);
    let nn = svv.dot(normal);
    let gaussian = (l * nn - m * m) / det;
    let mean = (e * nn - 2.0 * f * m + g * l) / (2.0 * det);
    let disc = (mean * mean - gaussian).max(0.0).sqrt();
    SurfaceCurvature {
        point,
        normal,
        gaussian,
        mean,
        k1: mean + disc,
        k2: mean - disc,
    }
}

fn invalid(message: impl Into<String>) -> NurbsError {
    NurbsError::Invalid(message.into())
}

/// Solve `matrix * x = rhs` (right-hand sides packed as points) by
/// Gauss-Jordan elimination with partial pivoting.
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

/// `count` points on `curve` at equal linear or approximate curved lengths. With
/// `distinct_closed` the points are the distinct points around
/// the loop (the last is not a repeat of the first); otherwise
/// both ends are included.
fn arc_length_resample(curve: &NurbsCurve, count: usize, distinct_closed: bool) -> Vec<Vec3> {
    if count == 0 {
        return Vec::new();
    }
    let (lo, hi) = curve.domain();
    if !(hi > lo) {
        return vec![curve.evaluate(lo); count];
    }
    const DENSE: usize = 2048;
    let mut dense = Vec::with_capacity(DENSE + 1);
    let mut cumulative = Vec::with_capacity(DENSE + 1);
    let mut total = 0.0;
    let mut push = |u| {
        let point = curve.evaluate(u);
        if let Some(&(_, previous)) = dense.last() {
            total += point.distance(previous);
        }
        dense.push((u, point));
        cumulative.push(total);
    };
    // Build the length table in the source knot spans. Nonzero degree-one
    // spans are straight even with rational weights, so their endpoints
    // give the actual polygon length. Give each curved span interior samples
    // even if it occupies a minute part of the total knot domain.
    let domain_knots = &curve.knots[curve.degree..=curve.control_points.len()];
    for span in domain_knots.windows(2).filter(|k| k[1] > k[0]) {
        let width = span[1] - span[0];
        let samples = if curve.degree == 1 {
            1
        } else {
            ((width / (hi - lo) * DENSE as f64).ceil() as usize).max(4)
        };
        for i in 0..samples {
            push(width.mul_add(i as f64 / samples as f64, span[0]));
        }
    }
    push(hi);
    if !total.is_finite() || total <= 1e-300 {
        return vec![dense[0].1; count];
    }
    let mut result = Vec::with_capacity(count);
    let mut segment = 0usize;
    for i in 0..count {
        let target = if distinct_closed {
            total * i as f64 / count as f64
        } else if count == 1 {
            0.0
        } else {
            total * i as f64 / (count - 1) as f64
        };
        while segment + 1 < cumulative.len() && cumulative[segment + 1] < target {
            segment += 1;
        }
        if segment + 1 >= dense.len() {
            result.push(dense[dense.len() - 1].1);
        } else {
            let seg_len = cumulative[segment + 1] - cumulative[segment];
            let t = if seg_len > 0.0 {
                ((target - cumulative[segment]) / seg_len).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let (u, a) = dense[segment];
            let (v, b) = dense[segment + 1];
            result.push(if t == 0. {
                a
            } else if t == 1. {
                b
            } else if curve.degree == 1 {
                a.lerp(b, t)
            } else {
                curve.evaluate((v - u).mul_add(t, u))
            });
        }
    }
    result
}

/// Global interpolation of `points` at the given `degree`
/// (clamped to `1..points.len()`): chord-length
/// parameters, Piegl knot averaging, clamped knots over `[0, 1]`.
fn global_interpolate_open(points: &[Vec3], degree: usize) -> NurbsResult<NurbsCurve> {
    let n = points.len();
    if n < 2 {
        return Err(invalid("global interpolation requires at least two points"));
    }
    if points.iter().any(|p| !finite_vec(*p)) {
        return Err(invalid("interpolation points must be finite"));
    }
    let p = degree.clamp(1, n - 1);
    let mut increments: Vec<f64> = points.windows(2).map(|w| w[0].distance(w[1])).collect();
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
    let solved = solve_linear_system(matrix, points)?;
    let cps: Vec<ControlPoint> = solved.iter().map(|&pos| ControlPoint::unweighted(pos)).collect();
    NurbsCurve::new(p, knots, cps, false)
}

/// Periodic global interpolation of the distinct loop points
/// `points` at the given `degree` (`1..=7`, clamped to
/// `points.len() - 1`): uniform parameters `i / m`, uniform
/// periodic knots over `[0, 1]` and cyclically extended control
/// points (the same construction as the closed cubic
/// interpolation in `curve.rs`, generalized to any degree).
fn global_interpolate_closed(points: &[Vec3], degree: usize) -> NurbsResult<NurbsCurve> {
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
    let solved = solve_linear_system(matrix, points)?;
    let cps: Vec<ControlPoint> = (0..num_q)
        .map(|j| {
            let idx = (j as i64 - 1).rem_euclid(m as i64) as usize;
            ControlPoint::unweighted(solved[idx])
        })
        .collect();
    NurbsCurve::new(p, knots, cps, true)
}

/// Rhino *Crv2View*: build the 3D curve combining a plan (XY)
/// curve with an elevation curve.
///
/// The elevation is auto-detected as an X-Z profile when
/// `elev_curve`'s X span is at least its Y span, and as a Y-Z
/// profile otherwise. `plan_xy` is sampled at `samples` points
/// (at least 2); for each sample the matching elevation
/// parameter is located by the closest horizontal coordinate
/// (dense sampling of `elev_curve` followed by Newton refinement
/// of the horizontal coordinate in the bracketing segment), its
/// Z is taken, and a smooth degree-3 NURBS curve interpolating
/// the resulting 3D points `(x, y, z)` is returned.
pub fn nurbs_crv_2view(
    plan_xy: &NurbsCurve,
    elev_curve: &NurbsCurve,
    samples: usize,
) -> NurbsResult<NurbsCurve> {
    plan_xy.validate()?;
    elev_curve.validate()?;
    let n = samples.max(2);
    let (plo, phi) = plan_xy.domain();
    let (elo, ehi) = elev_curve.domain();
    if !(phi > plo) || !(ehi > elo) {
        return Err(invalid("crv2view requires curves with positive-length domains"));
    }
    // Auto-detect X-Z vs Y-Z elevation from the sampled spans.
    let mut min_x = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    for i in 0..=256 {
        let u = elo + (ehi - elo) * i as f64 / 256.0;
        let p = elev_curve.evaluate(u);
        min_x = min_x.min(p.x);
        max_x = max_x.max(p.x);
        min_y = min_y.min(p.y);
        max_y = max_y.max(p.y);
    }
    let use_x = (max_x - min_x) >= (max_y - min_y);
    let horizontal = |p: Vec3| if use_x { p.x } else { p.y };

    // Dense elevation samples for the nearest-horizontal search.
    const DENSE: usize = 1024;
    let mut elev_horiz = Vec::with_capacity(DENSE + 1);
    for i in 0..=DENSE {
        let u = elo + (ehi - elo) * i as f64 / DENSE as f64;
        elev_horiz.push(horizontal(elev_curve.evaluate(u)));
    }

    let mut points: Vec<Vec3> = Vec::with_capacity(n);
    for i in 0..n {
        let pu = plo + (phi - plo) * i as f64 / (n - 1) as f64;
        let plan_point = plan_xy.evaluate(pu);
        let target = horizontal(plan_point);
        let mut best_idx = 0usize;
        let mut best_gap = f64::INFINITY;
        for (idx, &h) in elev_horiz.iter().enumerate() {
            let gap = (h - target).abs();
            if gap < best_gap {
                best_gap = gap;
                best_idx = idx;
            }
        }
        let bracket_lo = elo
            + (ehi - elo) * best_idx.saturating_sub(1) as f64 / DENSE as f64;
        let bracket_hi = elo
            + (ehi - elo) * (best_idx + 1).min(DENSE) as f64 / DENSE as f64;
        // Newton refinement of horiz(v) - target = 0 in the bracket.
        let mut v = elo + (ehi - elo) * best_idx as f64 / DENSE as f64;
        for _ in 0..32 {
            let ep = elev_curve.evaluate(v);
            let ed = elev_curve.derivative(v);
            let err = horizontal(ep) - target;
            if !err.is_finite() || err.abs() <= 1e-12 * (1.0 + target.abs()) {
                break;
            }
            let dh = if use_x { ed.x } else { ed.y };
            if !dh.is_finite() || dh.abs() < 1e-14 {
                break;
            }
            let next = (v - err / dh).clamp(bracket_lo, bracket_hi);
            if !next.is_finite() {
                break;
            }
            let converged = (next - v).abs() <= 1e-13 * (ehi - elo);
            v = next;
            if converged {
                break;
            }
        }
        let z = elev_curve.evaluate(v).z;
        let point = Vec3::new(plan_point.x, plan_point.y, z);
        if points.last().map_or(true, |last: &Vec3| last.distance(point) > 1e-12) {
            points.push(point);
        }
    }
    if points.len() < 2 {
        return Err(invalid("crv2view produced fewer than two distinct points"));
    }
    NurbsCurve::interpolate_cubic(&points, false)
}

/// Blend curve joining the end of `c0` to the start of `c1`.
///
/// Cubic ($G^1$, degree 3, 4 control points) when `g2 == false`,
/// quintic ($G^2$, degree 5, 6 control points) when `g2 == true`.
/// Both are clamped Bezier curves over `[0, 1]` matching the end
/// positions exactly, with first derivatives scaled by
/// `bulge0` / `bulge1` (`C'(0) = bulge0 * c0'(end)`,
/// `C'(1) = bulge1 * c1'(start)`); the quintic additionally
/// matches the second derivatives of the locally reparameterized
/// source curves: `C''(0) = bulge0² * c0''(end)`,
/// `C''(1) = bulge1² * c1''(start)`. This preserves the geometric
/// curvature vector even when the parameter speed changes. The
/// bulges must be positive and finite.
///
/// For a Bezier curve `C'(0) = p (P1 - P0)`,
/// `C'(1) = p (P_p - P_{p-1})`, `C''(0) = p (p - 1) (P2 - 2 P1 +
/// P0)` and `C''(1) = p (p - 1) (P_p - 2 P_{p-1} + P_{p-2})`,
/// which gives the interior control points below directly.
pub fn nurbs_blend_curves(
    c0: &NurbsCurve,
    c1: &NurbsCurve,
    g2: bool,
    bulge0: f64,
    bulge1: f64,
) -> NurbsResult<NurbsCurve> {
    c0.validate()?;
    c1.validate()?;
    if !bulge0.is_finite() || bulge0 <= 0.0 {
        return Err(invalid(format!(
            "bulge0 must be positive and finite, got {bulge0}"
        )));
    }
    if !bulge1.is_finite() || bulge1 <= 0.0 {
        return Err(invalid(format!(
            "bulge1 must be positive and finite, got {bulge1}"
        )));
    }
    let c0_hi = c0.domain().1;
    let c1_lo = c1.domain().0;
    let start = c0.evaluate(c0_hi);
    let end = c1.evaluate(c1_lo);
    let d0 = c0.derivative(c0_hi);
    let d1 = c1.derivative(c1_lo);
    if !g2 {
        let p1 = start + d0.scale(bulge0 / 3.0);
        let p2 = end - d1.scale(bulge1 / 3.0);
        let cps = vec![
            ControlPoint::unweighted(start),
            ControlPoint::unweighted(p1),
            ControlPoint::unweighted(p2),
            ControlPoint::unweighted(end),
        ];
        return NurbsCurve::new(3, vec![0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0], cps, false);
    }
    let s0 = c0.second_derivative(c0_hi);
    let s1 = c1.second_derivative(c1_lo);
    // Chain rule for a local parameter rate b: first derivatives
    // scale by b, second derivatives by b². Without the square, the
    // geometric curvature vector changes by 1/b² despite matching
    // endpoint and tangent direction. Preserve the existing G1 speed
    // controls and default-bulge control points.
    let p1 = start + d0.scale(bulge0 / 5.0);
    let p2 = start.scale(-1.0) + p1.scale(2.0) + s0.scale(bulge0).scale(bulge0 / 20.0);
    let p4 = end - d1.scale(bulge1 / 5.0);
    let p3 = end.scale(-1.0) + p4.scale(2.0) + s1.scale(bulge1).scale(bulge1 / 20.0);
    let cps = vec![
        ControlPoint::unweighted(start),
        ControlPoint::unweighted(p1),
        ControlPoint::unweighted(p2),
        ControlPoint::unweighted(p3),
        ControlPoint::unweighted(p4),
        ControlPoint::unweighted(end),
    ];
    NurbsCurve::new(
        5,
        vec![0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0],
        cps,
        false,
    )
}

pub(crate) const REBUILD_MAX_DEGREE: usize = 11;

/// Least-squares fit with exactly fixed endpoints. Samples arrive in knot
/// order, so each new row and the rows already in its Givens QR have no
/// support beyond its last basis index. The upper factor has only degree
/// superdiagonals, and the solve never squares the condition number.
fn approximate_curve_clamped(
    samples: &[Vec3],
    degree: usize,
    count: usize,
) -> NurbsResult<NurbsCurve> {
    let knots = clamped_uniform_knots(count, degree);
    let width = degree + 1;
    let interior = count - 2;
    let mut upper = vec![0.0_f64; interior * width];
    let mut rhs = vec![Vec3::zero(); interior];
    let mut row = vec![0.0; width];
    let start = samples[0];
    let end = samples[samples.len() - 1];
    let steps = samples.len() - 1;

    for (i, &point) in samples.iter().enumerate().take(steps).skip(1) {
        let t = i as f64 / steps as f64;
        let span = find_span(count - 1, degree, t, &knots);
        let basis = basis_funs(span, t, degree, &knots);
        let first_basis = span - degree;
        let first = first_basis.max(1);
        let last = span.min(count - 2);
        let mut value = point;
        for (offset, weight) in basis.into_iter().enumerate() {
            let j = first_basis + offset;
            if j == 0 {
                value = value - start.scale(weight);
            } else if j == count - 1 {
                value = value - end.scale(weight);
            } else {
                row[j - first] = weight;
            }
        }
        for j in first..=last {
            let a = row[j - first];
            if a == 0.0 {
                continue;
            }
            let r = (j - 1) * width;
            let diagonal = upper[r];
            let scale = diagonal.max(a.abs());
            let x = diagonal / scale;
            let y = a / scale;
            let norm = (x * x + y * y).sqrt();
            let (c, s) = (x / norm, y / norm);
            upper[r] = scale * norm;
            for k in j + 1..=last {
                let b = upper[r + k - j];
                let w = row[k - first];
                upper[r + k - j] = c * b + s * w;
                row[k - first] = c * w - s * b;
            }
            let b = rhs[j - 1];
            rhs[j - 1] = b.scale(c) + value.scale(s);
            value = value.scale(c) - b.scale(s);
        }
    }

    for i in (0..interior).rev() {
        let r = i * width;
        let mut value = rhs[i];
        for j in i + 1..(i + width).min(interior) {
            value = value - rhs[j].scale(upper[r + j - i]);
        }
        let diagonal = upper[r];
        if diagonal == 0.0 {
            return Err(invalid("Rebuild approximation has a singular basis"));
        }
        rhs[i] = value.scale(1.0 / diagonal);
    }
    let cps = std::iter::once(start)
        .chain(rhs)
        .chain(std::iter::once(end))
        .map(ControlPoint::unweighted)
        .collect();
    NurbsCurve::new(degree, knots, cps, false)
}

/// Native Rebuild uses an endpoint-clamped fit, including both seam samples
/// when the source is closed. The session owns the requested pole count.
pub(crate) fn rebuild_curve_clamped(
    curve: &NurbsCurve,
    degree: usize,
    count: usize,
) -> NurbsResult<NurbsCurve> {
    curve.validate()?;
    if degree <= 7 {
        return global_interpolate_open(&arc_length_resample(curve, count, false), degree);
    }

    // Interpolating one point per pole can oscillate dramatically between
    // samples at high degree. Fit an oversampled source in local coordinates
    // instead, with uniform knots and exact endpoint constraints.
    let origin = curve.control_points[0].pos;
    let mut local = curve.clone();
    for cp in &mut local.control_points {
        cp.pos = cp.pos - origin;
    }
    let samples = arc_length_resample(&local, count * 16 + 1, false);
    let mut fitted = approximate_curve_clamped(&samples, degree, count)?;
    for cp in &mut fitted.control_points {
        cp.pos = cp.pos + origin;
    }
    fitted.control_points[0].pos = curve.start_point();
    fitted.control_points[count - 1].pos = curve.end_point();
    Ok(fitted)
}

/// Rebuild `curve` at the given `degree` (`1..=7`, clamped to
/// `ctrl_count - 1`) with `ctrl_count` control points: the curve
/// is resampled at uniform arc length and a global NURBS curve
/// interpolating those points is built. Closed curves rebuild
/// as periodic closed curves through the resampled loop points.
pub fn nurbs_rebuild_curve(
    curve: &NurbsCurve,
    degree: usize,
    ctrl_count: usize,
) -> NurbsResult<NurbsCurve> {
    curve.validate()?;
    if ctrl_count < 2 {
        return Err(invalid(format!(
            "rebuild requires at least two control points, got {ctrl_count}"
        )));
    }
    if curve.closed {
        let points = arc_length_resample(curve, ctrl_count, true);
        global_interpolate_closed(&points, degree)
    } else {
        let points = arc_length_resample(curve, ctrl_count, false);
        global_interpolate_open(&points, degree.min(7))
    }
}

/// Orthonormal frame on a curve at one parameter: `origin` on the
/// curve, unit `tangent` along the curve, and unit `normal` /
/// `binormal` spanning the perpendicular plane (right-handed:
/// `binormal = tangent x normal`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CurveFrame {
    pub origin: Vec3,
    pub tangent: Vec3,
    pub normal: Vec3,
    pub binormal: Vec3,
}

/// A unit vector perpendicular to the unit vector `tangent`:
/// the coordinate axis least aligned with `tangent`, projected
/// onto the perpendicular plane and normalized.
fn arbitrary_perp(tangent: Vec3) -> Vec3 {
    // Prefer X on near-ties (within 1e-9 of the minimum |dot|):
    // a +Y tangent from a curve evaluation can carry a tiny
    // non-zero X component whose |dot| loses to an exactly-zero
    // Z |dot|, which would flip the frame normal from +X to +Z.
    let axes = [Vec3::unit_x(), Vec3::unit_y(), Vec3::unit_z()];
    let mut dots = [f64::INFINITY; 3];
    for (i, axis) in axes.iter().enumerate() {
        dots[i] = axis.dot(tangent).abs();
    }
    let min_dot = dots.iter().copied().fold(f64::INFINITY, f64::min);
    let best = axes
        .iter()
        .zip(dots.iter())
        .find(|(_, d)| **d <= min_dot + 1e-9)
        .map(|(axis, _)| *axis)
        .unwrap_or(Vec3::unit_x());
    (best - tangent.scale(best.dot(tangent))).normalize()
}

/// Reflection of `v` across the plane with unit normal
/// `plane_normal` (through the origin).
fn reflect_across_plane(v: Vec3, plane_normal: Vec3) -> Vec3 {
    if plane_normal.length() < 1e-300 {
        return v;
    }
    v - plane_normal.scale(2.0 * v.dot(plane_normal))
}

/// Double-reflection parallel transport of `normal` (perpendicular
/// to the unit `tangent_from`) to a vector perpendicular to the
/// unit `tangent_to`, with no twist about the tangent: reflect
/// across the bisector plane of the two tangents, then across
/// the tangent plane at the new tangent. The composition is the
/// minimal rotation taking `tangent_from` to `tangent_to`, i.e.
/// the discrete rotation-minimizing (Bishop) transport.
fn transport_normal(normal: Vec3, tangent_from: Vec3, tangent_to: Vec3) -> Vec3 {
    let bisector = tangent_from + tangent_to;
    if bisector.length() < 1e-12 {
        // Opposite tangents: a half-turn about the binormal of
        // the previous frame sends tangent_from to tangent_to
        // and normal to -normal.
        return normal.scale(-1.0);
    }
    let after_first = reflect_across_plane(normal, bisector.normalize());
    reflect_across_plane(after_first, tangent_to)
}

/// `count` rotation-minimizing (Bishop) perpendicular frames
/// along `curve`, at parameters uniform over the domain
/// including both ends (`count == 1` gives the start frame;
/// `count == 0` or an empty curve gives no frames).
///
/// Frames are propagated by double-reflection parallel transport
/// of the normal from one sampled tangent to the next, so the
/// normal does not twist about the tangent (twist-free): between
/// neighbouring frames it rotates only as much as the tangent
/// itself turns.
pub fn nurbs_perp_frames(curve: &NurbsCurve, count: usize) -> Vec<CurveFrame> {
    if count == 0 || curve.control_points.is_empty() {
        return Vec::new();
    }
    let (lo, hi) = curve.domain();
    let param = |i: usize| {
        if count == 1 {
            lo
        } else {
            lo + (hi - lo) * i as f64 / (count - 1) as f64
        }
    };
    // Unit tangents along the samples, carrying the previous
    // tangent over any sample where the derivative vanishes.
    let mut fallback = Vec3::unit_x();
    for i in 0..count {
        let t = curve.tangent(param(i));
        if t.length() > 1e-12 {
            fallback = t.normalize();
            break;
        }
    }
    let mut tangents = Vec::with_capacity(count);
    let mut previous = fallback;
    for i in 0..count {
        let t = curve.tangent(param(i));
        if t.length() > 1e-12 && t.x.is_finite() && t.y.is_finite() && t.z.is_finite() {
            previous = t.normalize();
        }
        tangents.push(previous);
    }

    let mut frames = Vec::with_capacity(count);
    let t0 = tangents[0];
    let n0 = arbitrary_perp(t0);
    frames.push(CurveFrame {
        origin: curve.evaluate(param(0)),
        tangent: t0,
        normal: n0,
        binormal: t0.cross(n0).normalize(),
    });
    for i in 1..count {
        let prev = frames[i - 1];
        let t = tangents[i];
        let transported = transport_normal(prev.normal, prev.tangent, t);
        // Re-orthogonalize against the (possibly re-used) tangent;
        // fall back to the transported / previous normal, then to
        // an arbitrary perpendicular, if transport degenerates.
        let mut n = transported - t.scale(transported.dot(t));
        if n.length() < 1e-12 {
            let from_prev = prev.normal - t.scale(prev.normal.dot(t));
            n = if from_prev.length() >= 1e-12 {
                from_prev
            } else {
                arbitrary_perp(t)
            };
        }
        let n = n.normalize();
        frames.push(CurveFrame {
            origin: curve.evaluate(param(i)),
            tangent: t,
            normal: n,
            binormal: t.cross(n).normalize(),
        });
    }
    frames
}

#[cfg(test)]
mod tests {
    use super::*;
    use tomo_geom::Plane;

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

    fn fillet_center(corner: Vec3, u0: Vec3, u1: Vec3, radius: f64) -> Vec3 {
        let alpha = u0.dot(u1).clamp(-1.0, 1.0).acos();
        let bisector = (u0 + u1).normalize();
        corner + bisector.scale(radius / (0.5 * alpha).sin())
    }

    fn check_exact_fillet(
        p0: Vec3,
        corner: Vec3,
        p1: Vec3,
        radius: f64,
    ) -> (Vec3, Vec3, NurbsCurve) {
        let (t0, t1, arc) = nurbs_fillet_corner(p0, corner, p1, radius).expect("valid fillet");
        let v0 = p0 - corner;
        let v1 = p1 - corner;
        let u0 = v0.normalize();
        let u1 = v1.normalize();
        let alpha = u0.dot(u1).clamp(-1.0, 1.0).acos();
        let d = radius / (0.5 * alpha).tan();
        vec_approx(t0, corner + u0.scale(d), 1e-12);
        vec_approx(t1, corner + u1.scale(d), 1e-12);
        approx(t0.distance(corner), d, 1e-12);
        approx(t1.distance(corner), d, 1e-12);
        assert_eq!(arc.degree, 2);
        assert_eq!(arc.knots, vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0]);
        assert_eq!(arc.control_points.len(), 3);
        vec_approx(arc.control_points[0].pos, t0, 1e-12);
        vec_approx(arc.control_points[1].pos, corner, 1e-12);
        vec_approx(arc.control_points[2].pos, t1, 1e-12);
        approx(arc.control_points[0].weight, 1.0, 1e-12);
        approx(
            arc.control_points[1].weight,
            (0.5 * (std::f64::consts::PI - alpha)).cos(),
            1e-12,
        );
        approx(arc.control_points[2].weight, 1.0, 1e-12);
        vec_approx(arc.evaluate(0.0), t0, 1e-12);
        vec_approx(arc.evaluate(1.0), t1, 1e-12);
        let center = fillet_center(corner, u0, u1, radius);
        for step in 0..=200 {
            let t = step as f64 / 200.0;
            let p = arc.evaluate(t);
            approx(p.distance(center), radius, 1e-9);
        }
        (t0, t1, arc)
    }

    fn sphere_patch(radius: f64) -> NurbsSurface {
        let profile =
            NurbsCurve::arc_on_plane(Plane::xz(), radius, 0.0, 90.0).expect("profile arc");
        NurbsSurface::revolve(&profile, Vec3::zero(), Vec3::unit_z(), 90.0)
    }

    fn paraboloid_patch() -> NurbsSurface {
        let abc = [0.0, 0.5, 1.0];
        let sq = [0.0, 0.0, 1.0];
        let mut cps = Vec::with_capacity(9);
        for iu in 0..3 {
            for iv in 0..3 {
                cps.push(ControlPoint::unweighted(Vec3::new(
                    abc[iu],
                    abc[iv],
                    sq[iu] + sq[iv],
                )));
            }
        }
        NurbsSurface::new(
            2,
            2,
            vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
            vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
            3,
            3,
            cps,
        )
        .expect("paraboloid patch")
    }

    #[test]
    fn fillet_90_degree_corner_exact_rational_arc() {
        let p0 = Vec3::new(0.0, 0.0, 0.0);
        let corner = Vec3::new(10.0, 0.0, 0.0);
        let p1 = Vec3::new(10.0, 10.0, 0.0);
        let (t0, t1, arc) = check_exact_fillet(p0, corner, p1, 3.0);
        vec_approx(t0, Vec3::new(7.0, 0.0, 0.0), 1e-12);
        vec_approx(t1, Vec3::new(10.0, 3.0, 0.0), 1e-12);
        approx(
            arc.control_points[1].weight,
            std::f64::consts::FRAC_1_SQRT_2,
            1e-12,
        );
        let center = Vec3::new(7.0, 3.0, 0.0);
        for step in 0..=100 {
            let p = arc.evaluate(step as f64 / 100.0);
            approx(p.distance(center), 3.0, 1e-9);
        }
        let mid = arc.evaluate(0.5);
        let toward_corner = (corner - center).normalize();
        vec_approx(mid, center + toward_corner.scale(3.0), 1e-9);
    }

    #[test]
    fn fillet_60_and_120_degree_corners_exact_arc() {
        let corner = Vec3::zero();
        for &alpha_deg in &[60.0_f64, 120.0_f64] {
            let a = alpha_deg.to_radians();
            let p0 = Vec3::new(10.0, 0.0, 0.0);
            let p1 = Vec3::new(10.0 * a.cos(), 10.0 * a.sin(), 0.0);
            let radius = 2.0;
            let (t0, t1, arc) = check_exact_fillet(p0, corner, p1, radius);
            let d = radius / (0.5 * a).tan();
            approx(t0.distance(corner), d, 1e-12);
            approx(t1.distance(corner), d, 1e-12);
            approx(
                arc.control_points[1].weight,
                (0.5 * (std::f64::consts::PI - a)).cos(),
                1e-12,
            );
        }
    }

    #[test]
    fn fillet_rejects_degenerate_and_oversized_radius() {
        let p0 = Vec3::new(0.0, 0.0, 0.0);
        let corner = Vec3::new(10.0, 0.0, 0.0);
        let p1 = Vec3::new(10.0, 10.0, 0.0);
        assert!(nurbs_fillet_corner(p0, corner, p1, 0.0).is_none());
        assert!(nurbs_fillet_corner(p0, corner, p1, -1.0).is_none());
        assert!(nurbs_fillet_corner(p0, corner, p1, f64::NAN).is_none());
        assert!(nurbs_fillet_corner(p0, corner, p1, f64::INFINITY).is_none());
        assert!(nurbs_fillet_corner(
            Vec3::new(8.0, 0.0, 0.0),
            corner,
            Vec3::new(10.0, 2.0, 0.0),
            5.0,
        )
        .is_none());
        assert!(nurbs_fillet_corner(p0, corner, Vec3::new(10.0, 1.5, 0.0), 2.0).is_none());
        assert!(nurbs_fillet_corner(
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(5.0, 0.0, 0.0),
            Vec3::new(10.0, 0.0, 0.0),
            1.0,
        )
        .is_none());
        assert!(nurbs_fillet_corner(
            Vec3::new(10.0, 0.0, 0.0),
            Vec3::zero(),
            Vec3::new(9.0, 0.0, 0.0),
            1.0,
        )
        .is_none());
        assert!(nurbs_fillet_corner(corner, corner, p1, 1.0).is_none());
        assert!(nurbs_fillet_corner(p0, corner, corner, 1.0).is_none());
    }

    #[test]
    fn offset_straight_line_exact_parallel_distance() {
        let line = NurbsCurve::line(Vec3::new(0.0, 0.0, 0.0), Vec3::new(10.0, 0.0, 0.0));
        let offset = nurbs_offset_planar_curve(&line, 2.0, 9);
        for step in 0..=40 {
            let t = step as f64 / 40.0;
            let p = offset.evaluate(t);
            approx(p.y, 2.0, 1e-9);
            approx(p.z, 0.0, 1e-9);
            assert!(p.x >= -1e-9 && p.x <= 10.0 + 1e-9, "x={}", p.x);
        }
        vec_approx(offset.evaluate(0.0), Vec3::new(0.0, 2.0, 0.0), 1e-9);
        vec_approx(offset.evaluate(1.0), Vec3::new(10.0, 2.0, 0.0), 1e-9);
        vec_approx(offset.evaluate(0.5), Vec3::new(5.0, 2.0, 0.0), 1e-9);
        let sparse = nurbs_offset_planar_curve(&line, 2.0, 1);
        vec_approx(sparse.evaluate(0.5), Vec3::new(5.0, 2.0, 0.0), 1e-9);
    }

    #[test]
    fn offset_quarter_circle_changes_radius_by_distance() {
        let radius = 3.0;
        let arc = NurbsCurve::arc_on_plane(Plane::xy(), radius, 0.0, 90.0).unwrap();
        let offset = nurbs_offset_planar_curve(&arc, -1.0, 33);
        vec_approx(offset.evaluate(0.0), Vec3::new(4.0, 0.0, 0.0), 1e-9);
        vec_approx(offset.evaluate(1.0), Vec3::new(0.0, 4.0, 0.0), 1e-9);
        for step in 0..=40 {
            let p = offset.evaluate(step as f64 / 40.0);
            approx(p.length(), radius + 1.0, 1e-3);
            approx(p.z, 0.0, 1e-9);
        }
        let inward = nurbs_offset_planar_curve(&arc, 0.5, 33);
        for step in 0..=40 {
            let p = inward.evaluate(step as f64 / 40.0);
            approx(p.length(), radius - 0.5, 1e-3);
        }
    }

    #[test]
    fn iso_curve_matches_surface_evaluation() {
        let surface = NurbsSurface::plane(Plane::xy(), 4.0, 2.0);
        let along_u = nurbs_surface_iso_curve(&surface, true, 0.25, 17);
        vec_approx(along_u.evaluate(0.0), surface.evaluate(0.0, 0.25), 1e-9);
        vec_approx(along_u.evaluate(1.0), surface.evaluate(1.0, 0.25), 1e-9);
        vec_approx(along_u.evaluate(0.5), surface.evaluate(0.5, 0.25), 1e-7);
        vec_approx(along_u.evaluate(0.5), Vec3::new(0.0, -0.5, 0.0), 1e-7);
        for step in 0..=40 {
            let p = along_u.evaluate(step as f64 / 40.0);
            approx(p.y, -0.5, 1e-9);
            approx(p.z, 0.0, 1e-9);
        }
        let along_v = nurbs_surface_iso_curve(&surface, false, 0.75, 17);
        vec_approx(along_v.evaluate(0.0), surface.evaluate(0.75, 0.0), 1e-9);
        vec_approx(along_v.evaluate(1.0), surface.evaluate(0.75, 1.0), 1e-9);
        vec_approx(along_v.evaluate(0.5), Vec3::new(1.0, 0.0, 0.0), 1e-7);
        for step in 0..=20 {
            let p = along_v.evaluate(step as f64 / 20.0);
            approx(p.x, 1.0, 1e-9);
            approx(p.z, 0.0, 1e-9);
        }
    }

    #[test]
    fn iso_curve_on_sphere_stays_on_surface() {
        let radius = 2.0;
        let sphere = sphere_patch(radius);
        for step in 0..=10 {
            let t = step as f64 / 10.0;
            approx(sphere.evaluate(t, 0.5).length(), radius, 1e-9);
            approx(sphere.evaluate(0.5, t).length(), radius, 1e-9);
        }
        let iso = nurbs_surface_iso_curve(&sphere, true, 0.5, 33);
        vec_approx(iso.evaluate(0.0), sphere.evaluate(0.0, 0.5), 1e-9);
        vec_approx(iso.evaluate(1.0), sphere.evaluate(1.0, 0.5), 1e-9);
        for step in 0..=40 {
            let p = iso.evaluate(step as f64 / 40.0);
            approx(p.length(), radius, 1e-3);
        }
        let iso_v = nurbs_surface_iso_curve(&sphere, false, 0.5, 33);
        vec_approx(iso_v.evaluate(0.0), sphere.evaluate(0.5, 0.0), 1e-9);
        vec_approx(iso_v.evaluate(1.0), sphere.evaluate(0.5, 1.0), 1e-9);
        for step in 0..=20 {
            approx(iso_v.evaluate(step as f64 / 20.0).length(), radius, 1e-3);
        }
    }

    #[test]
    fn curvature_on_flat_plane_is_zero() {
        let surface = NurbsSurface::plane(Plane::xy(), 4.0, 4.0);
        for &(u, v) in &[(0.5, 0.5), (0.25, 0.75), (0.0, 0.0), (1.0, 1.0)] {
            let c = nurbs_surface_curvature(&surface, u, v);
            vec_approx(c.point, surface.evaluate(u, v), 1e-12);
            vec_approx(c.normal, Vec3::unit_z(), 1e-12);
            approx(c.gaussian, 0.0, 1e-9);
            approx(c.mean, 0.0, 1e-9);
            approx(c.k1, 0.0, 1e-9);
            approx(c.k2, 0.0, 1e-9);
        }
    }

    #[test]
    fn curvature_on_cylinder_and_sphere_matches_analytical() {
        let radius = 2.0;
        let arc = NurbsCurve::arc_on_plane(Plane::xy(), radius, 0.0, 90.0).unwrap();
        let cylinder = NurbsSurface::extrude(&arc, Vec3::new(0.0, 0.0, 3.0));
        let cyl = nurbs_surface_curvature(&cylinder, 0.5, 0.5);
        approx(cyl.point.x.hypot(cyl.point.y), radius, 1e-9);
        approx(cyl.point.z, 1.5, 1e-9);
        approx(cyl.gaussian.abs(), 0.0, 1e-2);
        approx(cyl.mean.abs(), 1.0 / (2.0 * radius), 1e-3);
        let (hi, lo) = (cyl.k1.max(cyl.k2), cyl.k1.min(cyl.k2));
        approx(hi.abs(), 0.0, 1e-2);
        approx(lo.abs(), 1.0 / radius, 1e-3);
        approx(cyl.k1 * cyl.k2, cyl.gaussian, 1e-6);
        approx(hi + lo, 2.0 * cyl.mean, 1e-12);

        let sphere = sphere_patch(radius);
        for &(u, v) in &[(0.5, 0.5), (0.3, 0.4), (0.7, 0.2)] {
            let c = nurbs_surface_curvature(&sphere, u, v);
            approx(c.point.length(), radius, 1e-9);
            approx(c.normal.length(), 1.0, 1e-12);
            approx(c.gaussian, 1.0 / (radius * radius), 1e-3);
            approx(c.mean.abs(), 1.0 / radius, 1e-3);
            approx(c.k1.abs(), 1.0 / radius, 1e-3);
            approx(c.k2.abs(), 1.0 / radius, 1e-3);
            approx((c.k1 - c.k2).abs(), 0.0, 2e-3);
            approx(c.k1 * c.k2, c.gaussian, 1e-6);
        }
    }

    #[test]
    fn curvature_at_boundary_uses_one_sided_stencils() {
        let surface = paraboloid_patch();
        vec_approx(
            surface.evaluate(0.0, 0.5),
            Vec3::new(0.0, 0.5, 0.25),
            1e-12,
        );
        vec_approx(
            surface.evaluate(0.3, 0.4),
            Vec3::new(0.3, 0.4, 0.09 + 0.16),
            1e-12,
        );
        let sqrt2 = std::f64::consts::SQRT_2;
        let c = nurbs_surface_curvature(&surface, 0.0, 0.5);
        vec_approx(c.point, Vec3::new(0.0, 0.5, 0.25), 1e-12);
        vec_approx(
            c.normal,
            Vec3::new(0.0, -1.0, 1.0).scale(1.0 / sqrt2),
            1e-9,
        );
        approx(c.gaussian, 1.0, 1e-6);
        approx(c.mean, 3.0 * sqrt2 / 4.0, 1e-6);
        let c1 = nurbs_surface_curvature(&surface, 1.0, 0.5);
        vec_approx(c1.point, Vec3::new(1.0, 0.5, 1.25), 1e-12);
        approx(c1.gaussian, 1.0 / 9.0, 1e-6);
        approx(c1.mean, 7.0 / (6.0 * 6.0_f64.sqrt()), 1e-6);
        approx(c1.k1 * c1.k2, c1.gaussian, 1e-9);
    }

    #[test]
    fn crv2view_xz_elevation_preserves_plan_xy() {
        // Plan runs along X with Y drifting from -3 to 3; the
        // elevation is the X-Z parabola through (0,0,0), (5,0,5),
        // (10,0,0), i.e. z(x) = 20 * (x/10) * (1 - x/10).
        let plan_pts = [
            Vec3::new(0.0, -3.0, 0.0),
            Vec3::new(5.0, 0.0, 0.0),
            Vec3::new(10.0, 3.0, 0.0),
        ];
        let plan = NurbsCurve::interpolate_cubic(&plan_pts, false).unwrap();
        let elev_pts = [
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(5.0, 0.0, 5.0),
            Vec3::new(10.0, 0.0, 0.0),
        ];
        let elev = NurbsCurve::interpolate_cubic(&elev_pts, false).unwrap();
        let view = nurbs_crv_2view(&plan, &elev, 9).unwrap();
        assert_eq!(view.degree, 3);
        assert!(!view.closed);
        vec_approx(view.evaluate(0.0), Vec3::new(0.0, -3.0, 0.0), 1e-9);
        vec_approx(view.evaluate(1.0), Vec3::new(10.0, 3.0, 0.0), 1e-9);
        vec_approx(view.evaluate(0.5), Vec3::new(5.0, 0.0, 5.0), 1e-8);
        // Everywhere the Z follows the elevation parabola in X
        // (not in Y: at x = 0, y = -3, the Y-Z reading would also
        // give z = 0 only by coincidence at the ends, but the
        // mid-height at x = 5 with y = 0 distinguishes them only
        // through the endpoints above; check the whole profile).
        for step in 0..=40 {
            let p = view.evaluate(step as f64 / 40.0);
            let expected_z = 20.0 * (p.x / 10.0) * (1.0 - p.x / 10.0);
            assert!(
                (p.z - expected_z).abs() < 0.08,
                "x={} z={} expected about {expected_z}",
                p.x,
                p.z
            );
            assert!(p.z >= -1e-9, "z={}", p.z);
        }
        // Empty / degenerate inputs are rejected.
        let empty = NurbsCurve::unchecked(0, vec![0.0, 1.0], Vec::new(), false);
        assert!(nurbs_crv_2view(&empty, &elev, 9).is_err());
        assert!(nurbs_crv_2view(&plan, &empty, 9).is_err());
    }

    #[test]
    fn crv2view_yz_elevation_auto_detected() {
        // Plan runs along Y; the elevation varies in Y-Z (x span
        // zero, y span 10), so Z must be matched by Y.
        let plan = NurbsCurve::line(Vec3::new(2.0, 0.0, 0.0), Vec3::new(2.0, 10.0, 0.0));
        let elev_pts = [
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(0.0, 5.0, 4.0),
            Vec3::new(0.0, 10.0, 0.0),
        ];
        let elev = NurbsCurve::interpolate_cubic(&elev_pts, false).unwrap();
        let view = nurbs_crv_2view(&plan, &elev, 9).unwrap();
        assert_eq!(view.degree, 3);
        vec_approx(view.evaluate(0.0), Vec3::new(2.0, 0.0, 0.0), 1e-9);
        vec_approx(view.evaluate(1.0), Vec3::new(2.0, 10.0, 0.0), 1e-9);
        vec_approx(view.evaluate(0.5), Vec3::new(2.0, 5.0, 4.0), 1e-8);
        for step in 0..=20 {
            let p = view.evaluate(step as f64 / 20.0);
            approx(p.x, 2.0, 1e-9);
            let expected_z = 16.0 * (p.y / 10.0) * (1.0 - p.y / 10.0);
            assert!(
                (p.z - expected_z).abs() < 0.08,
                "y={} z={} expected about {expected_z}",
                p.y,
                p.z
            );
        }
    }

    #[test]
    fn blend_g1_cubic_matches_positions_and_scaled_derivatives() {
        let c0 = NurbsCurve::line(Vec3::new(0.0, 0.0, 0.0), Vec3::new(10.0, 0.0, 0.0));
        let c1 = NurbsCurve::line(Vec3::new(10.0, 0.0, 0.0), Vec3::new(10.0, 10.0, 0.0));
        let blend = nurbs_blend_curves(&c0, &c1, false, 1.0, 1.0).unwrap();
        assert_eq!(blend.degree, 3);
        assert_eq!(blend.control_points.len(), 4);
        assert_eq!(blend.knots, vec![0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0]);
        // The blend joins c0's end to c1's start: both are the
        // corner (10, 0, 0), so the blend ends there (not at c1's
        // end (10, 10, 0)), heading along c1's start derivative.
        vec_approx(blend.evaluate(0.0), Vec3::new(10.0, 0.0, 0.0), 1e-12);
        vec_approx(blend.evaluate(1.0), Vec3::new(10.0, 0.0, 0.0), 1e-12);
        vec_approx(blend.derivative(0.0), Vec3::new(10.0, 0.0, 0.0), 1e-12);
        vec_approx(blend.derivative(1.0), Vec3::new(0.0, 10.0, 0.0), 1e-12);
        // Interior control points of the unscaled Hermite cubic.
        vec_approx(
            blend.control_points[1].pos,
            Vec3::new(10.0 + 10.0 / 3.0, 0.0, 0.0),
            1e-12,
        );
        vec_approx(
            blend.control_points[2].pos,
            Vec3::new(10.0, -10.0 / 3.0, 0.0),
            1e-12,
        );

        // Bulges scale the end derivatives.
        let scaled = nurbs_blend_curves(&c0, &c1, false, 0.5, 2.0).unwrap();
        vec_approx(scaled.derivative(0.0), Vec3::new(5.0, 0.0, 0.0), 1e-12);
        vec_approx(scaled.derivative(1.0), Vec3::new(0.0, 20.0, 0.0), 1e-12);
        vec_approx(scaled.evaluate(0.0), Vec3::new(10.0, 0.0, 0.0), 1e-12);
        vec_approx(scaled.evaluate(1.0), Vec3::new(10.0, 0.0, 0.0), 1e-12);

        // Directional G1 on curved inputs: end tangents stay
        // parallel to the source tangents for any bulge.
        let curved0 = NurbsCurve::from_control_points(
            &[
                Vec3::new(0.0, 0.0, 0.0),
                Vec3::new(2.0, 0.0, 0.0),
                Vec3::new(4.0, 2.0, 0.0),
                Vec3::new(6.0, 2.0, 0.0),
            ],
            3,
            false,
        )
        .unwrap();
        let curved1 = NurbsCurve::from_control_points(
            &[
                Vec3::new(6.0, 2.0, 0.0),
                Vec3::new(6.0, 4.0, 0.0),
                Vec3::new(8.0, 6.0, 0.0),
                Vec3::new(10.0, 6.0, 0.0),
            ],
            3,
            false,
        )
        .unwrap();
        let curved = nurbs_blend_curves(&curved0, &curved1, false, 0.7, 1.3).unwrap();
        vec_approx(
            curved.derivative(0.0),
            curved0.derivative(1.0).scale(0.7),
            1e-12,
        );
        vec_approx(
            curved.derivative(1.0),
            curved1.derivative(0.0).scale(1.3),
            1e-12,
        );
        approx(
            curved.tangent(0.0).dot(curved0.tangent(1.0)),
            1.0,
            1e-12,
        );
        approx(
            curved.tangent(1.0).dot(curved1.tangent(0.0)),
            1.0,
            1e-12,
        );

        // Invalid bulges are rejected.
        assert!(nurbs_blend_curves(&c0, &c1, false, 0.0, 1.0).is_err());
        assert!(nurbs_blend_curves(&c0, &c1, false, 1.0, -1.0).is_err());
        assert!(nurbs_blend_curves(&c0, &c1, false, f64::NAN, 1.0).is_err());
        assert!(nurbs_blend_curves(&c0, &c1, true, 1.0, f64::INFINITY).is_err());
    }

    #[test]
    fn blend_g2_quintic_matches_positions_first_and_second_derivatives() {
        // c0 ends at (6,2,0) heading +X with C'(1) = (6,0,0) and
        // C''(1) = 6 (P3 - 2 P2 + P1) = (0,-12,0). c1 starts at
        // the same point heading +Y with C'(0) = (0,6,0) and
        // C''(0) = 6 (P2 - 2 P1 + P0) = (12,0,0).
        let c0 = NurbsCurve::from_control_points(
            &[
                Vec3::new(0.0, 0.0, 0.0),
                Vec3::new(2.0, 0.0, 0.0),
                Vec3::new(4.0, 2.0, 0.0),
                Vec3::new(6.0, 2.0, 0.0),
            ],
            3,
            false,
        )
        .unwrap();
        let c1 = NurbsCurve::from_control_points(
            &[
                Vec3::new(6.0, 2.0, 0.0),
                Vec3::new(6.0, 4.0, 0.0),
                Vec3::new(8.0, 6.0, 0.0),
                Vec3::new(10.0, 6.0, 0.0),
            ],
            3,
            false,
        )
        .unwrap();
        vec_approx(c0.second_derivative(1.0), Vec3::new(0.0, -12.0, 0.0), 1e-12);
        vec_approx(c1.second_derivative(0.0), Vec3::new(12.0, 0.0, 0.0), 1e-12);

        let blend = nurbs_blend_curves(&c0, &c1, true, 1.0, 1.0).unwrap();
        assert_eq!(blend.degree, 5);
        assert_eq!(blend.control_points.len(), 6);
        assert_eq!(
            blend.knots,
            vec![0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0]
        );
        vec_approx(blend.evaluate(0.0), Vec3::new(6.0, 2.0, 0.0), 1e-12);
        vec_approx(blend.evaluate(1.0), Vec3::new(6.0, 2.0, 0.0), 1e-12);
        vec_approx(blend.derivative(0.0), Vec3::new(6.0, 0.0, 0.0), 1e-12);
        vec_approx(blend.derivative(1.0), Vec3::new(0.0, 6.0, 0.0), 1e-12);
        vec_approx(blend.second_derivative(0.0), Vec3::new(0.0, -12.0, 0.0), 1e-9);
        vec_approx(blend.second_derivative(1.0), Vec3::new(12.0, 0.0, 0.0), 1e-9);
        vec_approx(
            blend.second_derivative(0.0),
            c0.second_derivative(1.0),
            1e-9,
        );
        vec_approx(
            blend.second_derivative(1.0),
            c1.second_derivative(0.0),
            1e-9,
        );

        // Changing first-derivative speed requires squared scaling
        // of the second derivative for geometric G2.
        let scaled = nurbs_blend_curves(&c0, &c1, true, 0.5, 2.0).unwrap();
        assert_eq!(scaled.degree, 5);
        vec_approx(scaled.derivative(0.0), Vec3::new(3.0, 0.0, 0.0), 1e-12);
        vec_approx(scaled.derivative(1.0), Vec3::new(0.0, 12.0, 0.0), 1e-12);
        vec_approx(scaled.second_derivative(0.0), Vec3::new(0.0, -3.0, 0.0), 1e-9);
        vec_approx(scaled.second_derivative(1.0), Vec3::new(48.0, 0.0, 0.0), 1e-9);
        vec_approx(scaled.evaluate(0.0), Vec3::new(6.0, 2.0, 0.0), 1e-12);
        vec_approx(scaled.evaluate(1.0), Vec3::new(6.0, 2.0, 0.0), 1e-12);
    }

    #[test]
    fn rebuild_curve_degrees_counts_endpoints_and_shape() {
        let original = NurbsCurve::from_control_points(
            &[
                Vec3::new(0.0, 0.0, 0.0),
                Vec3::new(0.0, 3.0, 0.0),
                Vec3::new(3.0, 3.0, 1.0),
                Vec3::new(6.0, 0.0, 1.0),
                Vec3::new(8.0, 0.0, 0.0),
            ],
            3,
            false,
        )
        .unwrap();
        let max_deviation = |rebuilt: &NurbsCurve| -> f64 {
            let mut worst = 0.0f64;
            for step in 0..=40 {
                let p = rebuilt.evaluate(step as f64 / 40.0);
                worst = worst.max(original.closest_param(p).2);
            }
            for step in 0..=40 {
                let p = original.evaluate(step as f64 / 40.0);
                worst = worst.max(rebuilt.closest_param(p).2);
            }
            worst
        };

        let rebuilt5 = nurbs_rebuild_curve(&original, 5, 12).unwrap();
        assert_eq!(rebuilt5.degree, 5);
        assert_eq!(rebuilt5.control_points.len(), 12);
        assert!(!rebuilt5.closed);
        vec_approx(rebuilt5.evaluate(0.0), original.evaluate(0.0), 1e-9);
        vec_approx(rebuilt5.evaluate(1.0), original.evaluate(1.0), 1e-9);
        assert!(max_deviation(&rebuilt5) < 0.05, "degree-5 deviation");

        let rebuilt3 = nurbs_rebuild_curve(&original, 3, 20).unwrap();
        assert_eq!(rebuilt3.degree, 3);
        assert_eq!(rebuilt3.control_points.len(), 20);
        vec_approx(rebuilt3.evaluate(0.0), original.evaluate(0.0), 1e-9);
        vec_approx(rebuilt3.evaluate(1.0), original.evaluate(1.0), 1e-9);
        assert!(max_deviation(&rebuilt3) < 0.02, "degree-3 deviation");

        let rebuilt7 = nurbs_rebuild_curve(&original, 7, 16).unwrap();
        assert_eq!(rebuilt7.degree, 7);
        assert_eq!(rebuilt7.control_points.len(), 16);
        vec_approx(rebuilt7.evaluate(0.0), original.evaluate(0.0), 1e-9);
        vec_approx(rebuilt7.evaluate(1.0), original.evaluate(1.0), 1e-9);
        assert!(max_deviation(&rebuilt7) < 0.1, "degree-7 deviation");

        // Degree clamped to ctrl_count - 1.
        let rebuilt_clamped = nurbs_rebuild_curve(&original, 5, 3).unwrap();
        assert_eq!(rebuilt_clamped.degree, 2);
        assert_eq!(rebuilt_clamped.control_points.len(), 3);

        // Two control points: the chord line between the ends.
        let rebuilt_line = nurbs_rebuild_curve(&original, 1, 2).unwrap();
        assert_eq!(rebuilt_line.degree, 1);
        assert_eq!(rebuilt_line.control_points.len(), 2);
        vec_approx(
            rebuilt_line.evaluate(0.5),
            original.evaluate(0.0).lerp(original.evaluate(1.0), 0.5),
            1e-9,
        );

        // Straight lines rebuild exactly at any degree.
        let line = NurbsCurve::line(Vec3::new(0.0, 0.0, 0.0), Vec3::new(10.0, 0.0, 0.0));
        let rebuilt_line5 = nurbs_rebuild_curve(&line, 5, 8).unwrap();
        assert_eq!(rebuilt_line5.degree, 5);
        for step in 0..=20 {
            let p = rebuilt_line5.evaluate(step as f64 / 20.0);
            approx(p.y, 0.0, 1e-9);
            approx(p.z, 0.0, 1e-9);
            assert!(p.x >= -1e-9 && p.x <= 10.0 + 1e-9, "x={}", p.x);
        }

        assert!(nurbs_rebuild_curve(&original, 3, 1).is_err());
        assert!(nurbs_rebuild_curve(&original, 3, 0).is_err());
        let empty = NurbsCurve::unchecked(0, vec![0.0, 1.0], Vec::new(), false);
        assert!(nurbs_rebuild_curve(&empty, 3, 8).is_err());
    }

    #[test]
    fn rebuild_closed_circle_stays_closed_and_circular() {
        let circle = NurbsCurve::circle_on_plane(Plane::xy(), 2.0).unwrap();
        let rebuilt = nurbs_rebuild_curve(&circle, 3, 12).unwrap();
        assert!(rebuilt.closed);
        assert_eq!(rebuilt.degree, 3);
        vec_approx(rebuilt.evaluate(0.0), rebuilt.evaluate(1.0), 1e-9);
        vec_approx(rebuilt.evaluate(0.0), circle.evaluate(0.0), 1e-9);
        for step in 0..=80 {
            let p = rebuilt.evaluate(step as f64 / 80.0);
            approx(p.length(), 2.0, 0.05);
            approx(p.z, 0.0, 1e-9);
        }
        approx(
            rebuilt.approximate_length(400),
            2.0 * std::f64::consts::PI * 2.0,
            0.1,
        );
    }

    #[test]
    fn perp_frames_orthonormal_on_helix() {
        let helix_pts: Vec<Vec3> = (0..9)
            .map(|i| {
                let a = i as f64 * std::f64::consts::PI / 4.0;
                Vec3::new(2.0 * a.cos(), 2.0 * a.sin(), i as f64 * 0.35)
            })
            .collect();
        let helix = NurbsCurve::interpolate_cubic(&helix_pts, false).unwrap();
        let count = 25usize;
        let frames = nurbs_perp_frames(&helix, count);
        assert_eq!(frames.len(), count);
        assert!(nurbs_perp_frames(&helix, 0).is_empty());
        let single = nurbs_perp_frames(&helix, 1);
        assert_eq!(single.len(), 1);
        vec_approx(single[0].origin, helix.evaluate(0.0), 1e-12);

        for (i, frame) in frames.iter().enumerate() {
            let u = i as f64 / (count - 1) as f64;
            vec_approx(frame.origin, helix.evaluate(u), 1e-12);
            // Tangent is the curve's unit tangent there.
            vec_approx(frame.tangent, helix.tangent(u), 1e-9);
            approx(frame.tangent.length(), 1.0, 1e-12);
            approx(frame.normal.length(), 1.0, 1e-12);
            approx(frame.binormal.length(), 1.0, 1e-12);
            approx(frame.tangent.dot(frame.normal), 0.0, 1e-12);
            approx(frame.tangent.dot(frame.binormal), 0.0, 1e-12);
            approx(frame.normal.dot(frame.binormal), 0.0, 1e-12);
            vec_approx(
                frame.binormal,
                frame.tangent.cross(frame.normal),
                1e-12,
            );
        }
        // Twist-free continuity: neighbouring normals and
        // binormals turn only as much as the tangent turns.
        for pair in frames.windows(2) {
            assert!(
                pair[0].normal.dot(pair[1].normal) > 0.85,
                "normal jump {:?} -> {:?}",
                pair[0].normal,
                pair[1].normal
            );
            assert!(pair[0].binormal.dot(pair[1].binormal) > 0.85);
        }
    }

    #[test]
    fn perp_frames_on_planar_circle_have_constant_binormal() {
        let circle = NurbsCurve::circle_on_plane(Plane::xy(), 3.0).unwrap();
        let frames = nurbs_perp_frames(&circle, 17);
        assert_eq!(frames.len(), 17);
        // At (3,0,0) the tangent is +Y; the least-aligned axis is
        // X, so the Bishop normal starts along +X and the
        // binormal along -Z, and for a planar curve the binormal
        // of a rotation-minimizing frame stays constant.
        vec_approx(frames[0].tangent, Vec3::unit_y(), 1e-12);
        vec_approx(frames[0].normal, Vec3::unit_x(), 1e-12);
        for frame in &frames {
            vec_approx(frame.binormal, Vec3::new(0.0, 0.0, -1.0), 1e-9);
            approx(frame.normal.length(), 1.0, 1e-12);
            approx(frame.tangent.dot(frame.normal), 0.0, 1e-12);
            let u = frames
                .iter()
                .position(|f| std::ptr::eq(f, frame))
                .unwrap() as f64
                / 16.0;
            vec_approx(frame.origin, circle.evaluate(u), 1e-12);
            vec_approx(frame.tangent, circle.tangent(u), 1e-9);
        }
        for pair in frames.windows(2) {
            assert!(pair[0].normal.dot(pair[1].normal) > 0.9);
        }
        // Straight line: the frame is constant.
        let line = NurbsCurve::line(Vec3::new(0.0, 0.0, 0.0), Vec3::new(5.0, 0.0, 0.0));
        for frame in nurbs_perp_frames(&line, 5) {
            vec_approx(frame.tangent, Vec3::unit_x(), 1e-12);
            vec_approx(frame.normal, Vec3::unit_y(), 1e-12);
            vec_approx(frame.binormal, Vec3::unit_z(), 1e-12);
        }
    }
}
