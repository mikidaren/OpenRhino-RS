//! Engineering operations on NURBS curves and surfaces: exact
//! rational fillet arcs at corners, planar offsets, isoparametric
//! curve extraction, and differential (Gaussian / mean / principal)
//! surface curvature analysis.

use crate::{ControlPoint, NurbsCurve, NurbsSurface};
use openrhino_geom::Vec3;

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
}
