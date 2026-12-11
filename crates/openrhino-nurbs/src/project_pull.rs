//! Exact curve/surface projection kernels:
//!
//! * [`nurbs_project_curve_to_surface`] projects a curve onto a
//!   surface along a direction (Rhino *Project*), ray-casting every
//!   curve sample and refining the hits with Newton iterations.
//! * [`nurbs_pull_curve_to_surface`] pulls a curve onto a surface by
//!   closest point (Rhino *Pull*).
//! * [`nurbs_extract_isocurve`] extracts an exact isoparametric
//!   curve: collapsing the fixed direction's basis onto the control
//!   net reproduces `surface.evaluate(u, v)` to machine precision.

use crate::basis::{basis_funs, find_span};
use crate::curve::{ControlPoint, NurbsCurve};
use crate::surface::NurbsSurface;
use crate::{NurbsError, NurbsResult};
use openrhino_geom::Vec3;

fn invalid(message: impl Into<String>) -> NurbsError {
    NurbsError::Invalid(message.into())
}

fn finite_vec(v: Vec3) -> bool {
    v.x.is_finite() && v.y.is_finite() && v.z.is_finite()
}

/// A surface is usable when it has a rectangular control net and
/// finite knot vectors.
fn surface_is_usable(surface: &NurbsSurface) -> bool {
    surface.num_u > 0
        && surface.num_v > 0
        && surface.control_points.len() == surface.num_u * surface.num_v
        && !surface.knots_u.is_empty()
        && !surface.knots_v.is_empty()
        && surface.knots_u.iter().all(|k| k.is_finite())
        && surface.knots_v.iter().all(|k| k.is_finite())
        && surface
            .control_points
            .iter()
            .all(|cp| finite_vec(cp.pos) && cp.weight.is_finite() && cp.weight > 0.0)
}

fn sample_count(samples: usize) -> usize {
    samples.clamp(2, 4096)
}

/// `samples` points evenly spaced in the curve parameter domain.
fn sample_points(curve: &NurbsCurve, samples: usize) -> Vec<Vec3> {
    let (u0, u1) = curve.domain();
    let count = sample_count(samples);
    (0..count)
        .map(|i| curve.evaluate(u0 + (u1 - u0) * i as f64 / (count - 1) as f64))
        .collect()
}

/// Refines a ray/surface seed `(u, v)` by Newton iterations on
/// `S(u, v) - origin - t * dir = 0` (three equations, three
/// unknowns). Returns the UV of a converged hit, if any.
fn refine_ray_hit(
    surface: &NurbsSurface,
    origin: Vec3,
    dir: Vec3,
    u_seed: f64,
    v_seed: f64,
) -> Option<(f64, f64)> {
    let (u0, u1) = surface.domain_u();
    let (v0, v1) = surface.domain_v();
    let mut u = u_seed.clamp(u0, u1);
    let mut v = v_seed.clamp(v0, v1);
    let mut t = (surface.evaluate(u, v) - origin).dot(dir);
    let mut best = (u, v, f64::INFINITY);
    let c = dir.scale(-1.0);
    for _ in 0..60 {
        let (s, su, sv) = surface.derivatives(u, v);
        let r = origin + dir.scale(t) - s;
        let residual = r.length();
        if residual < best.2 {
            best = (u, v, residual);
        }
        if residual <= 1e-11 {
            break;
        }
        let bxc = sv.cross(c);
        let det = su.dot(bxc);
        if !det.is_finite() || det.abs() < 1e-14 {
            break;
        }
        let du = r.dot(bxc) / det;
        let dv = su.dot(r.cross(c)) / det;
        let dt = su.dot(sv.cross(r)) / det;
        if !(du.is_finite() && dv.is_finite() && dt.is_finite()) {
            break;
        }
        u = (u + du).clamp(u0, u1);
        v = (v + dv).clamp(v0, v1);
        t += dt;
    }
    if best.2 <= 1e-8 {
        Some((best.0, best.1))
    } else {
        None
    }
}

/// All ray/surface hits sorted by ray parameter: `(t, u, v)` with
/// `t >= 0`.
fn ray_surface_hits(surface: &NurbsSurface, origin: Vec3, direction: Vec3) -> Vec<(f64, f64, f64)> {
    if !finite_vec(direction) || direction.length() < 1e-12 {
        return Vec::new();
    }
    let dir = direction.normalize();
    let (u0, u1) = surface.domain_u();
    let (v0, v1) = surface.domain_v();
    if !(u1 > u0) || !(v1 > v0) {
        return Vec::new();
    }
    let nu = (surface.num_u * 3).clamp(12, 40);
    let nv = (surface.num_v * 3).clamp(12, 40);
    let mut candidates: Vec<(f64, f64, f64)> = Vec::with_capacity((nu + 1) * (nv + 1));
    for iu in 0..=nu {
        let u = u0 + (u1 - u0) * iu as f64 / nu as f64;
        for iv in 0..=nv {
            let v = v0 + (v1 - v0) * iv as f64 / nv as f64;
            let s = surface.evaluate(u, v);
            let t = (s - origin).dot(dir);
            if t < -1e-9 {
                continue;
            }
            let offset = s - origin - dir.scale(t);
            candidates.push((u, v, offset.dot(offset)));
        }
    }
    candidates.sort_by(|a, b| a.2.partial_cmp(&b.2).unwrap_or(std::cmp::Ordering::Equal));
    let mut hits: Vec<(f64, f64, f64)> = Vec::new();
    for &(u, v, _) in candidates.iter().take(8) {
        if let Some((hu, hv)) = refine_ray_hit(surface, origin, dir, u, v) {
            let point = surface.evaluate(hu, hv);
            let t = (point - origin).dot(dir);
            if t >= -1e-7 {
                hits.push((t.max(0.0), hu, hv));
            }
        }
    }
    hits.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    hits.dedup_by(|a, b| (a.0 - b.0).abs() < 1e-7 && (a.1 - b.1).abs() < 1e-7);
    hits
}

/// Projects `curve` onto `surface` along `direction` (Rhino
/// *Project*): every curve sample casts a ray along `direction`,
/// the first surface hit is kept, and contiguous hit runs are
/// interpolated into NURBS curves. Samples that miss split the
/// result into several curves (an empty vector when nothing hits).
pub fn nurbs_project_curve_to_surface(
    curve: &NurbsCurve,
    surface: &NurbsSurface,
    direction: Vec3,
    samples: usize,
) -> NurbsResult<Vec<NurbsCurve>> {
    if !finite_vec(direction) || direction.length() < 1e-12 {
        return Err(invalid(
            "nurbs_project_curve_to_surface: direction must be non-zero and finite",
        ));
    }
    if !surface_is_usable(surface) {
        return Err(invalid(
            "nurbs_project_curve_to_surface: surface is empty or invalid",
        ));
    }
    let points = sample_points(curve, samples);
    let total = points.len();
    let mut runs: Vec<Vec<Vec3>> = Vec::new();
    let mut current: Vec<Vec3> = Vec::new();
    for point in points {
        match ray_surface_hits(surface, point, direction).first() {
            Some(&(_, u, v)) => current.push(surface.evaluate(u, v)),
            None => {
                if current.len() >= 2 {
                    runs.push(std::mem::take(&mut current));
                } else {
                    current.clear();
                }
            }
        }
    }
    if current.len() >= 2 {
        runs.push(current);
    }
    let mut curves = Vec::with_capacity(runs.len());
    for run in runs {
        let closed = curve.closed && run.len() == total && run.len() > 2;
        let projected = NurbsCurve::interpolate_cubic(&run, closed)
            .or_else(|_| NurbsCurve::polyline(&run, closed))?;
        curves.push(projected);
    }
    Ok(curves)
}

/// Pulls `curve` onto `surface` by closest point (Rhino *Pull*):
/// every curve sample maps to its closest surface point and the
/// on-surface points are interpolated into a NURBS curve lying on
/// the surface.
pub fn nurbs_pull_curve_to_surface(
    curve: &NurbsCurve,
    surface: &NurbsSurface,
    samples: usize,
) -> NurbsResult<NurbsCurve> {
    if !surface_is_usable(surface) {
        return Err(invalid(
            "nurbs_pull_curve_to_surface: surface is empty or invalid",
        ));
    }
    let mut on_surface: Vec<Vec3> = Vec::new();
    for point in sample_points(curve, samples) {
        if !finite_vec(point) {
            return Err(invalid(
                "nurbs_pull_curve_to_surface: curve sampled a non-finite point",
            ));
        }
        let (_, _, closest, _) = surface.closest_uv(point);
        if !finite_vec(closest) {
            return Err(invalid(
                "nurbs_pull_curve_to_surface: closest surface point is not finite",
            ));
        }
        if on_surface
            .last()
            .map_or(true, |previous: &Vec3| previous.distance(closest) > 1e-12)
        {
            on_surface.push(closest);
        }
    }
    if on_surface.len() < 2 {
        return Err(invalid(
            "nurbs_pull_curve_to_surface: the curve collapses to a single surface point",
        ));
    }
    let closed = curve.closed && on_surface.len() > 2;
    if closed {
        // Closed interpolation assumes roughly uniform spacing, which
        // parameter-uniform samples of the source curve do not provide
        // on the surface. Resample the pulled points at uniform
        // arc-length intervals along the closed loop and re-snap each
        // resampled point onto the surface before interpolating.
        let mut loop_points: Vec<Vec3> = on_surface.clone();
        if loop_points.len() > 2
            && loop_points.first().map_or(false, |first| {
                first.distance(*loop_points.last().unwrap()) <= 1e-12
            })
        {
            loop_points.pop();
        }
        let n = loop_points.len();
        if n > 2 {
            let mut lengths = Vec::with_capacity(n);
            let mut total = 0.0;
            for i in 0..n {
                let l = loop_points[i].distance(loop_points[(i + 1) % n]);
                lengths.push(l);
                total += l;
            }
            if total > 1e-12 {
                let mut resampled: Vec<Vec3> = Vec::with_capacity(n);
                let mut seg = 0usize;
                let mut seg_start = 0.0;
                for k in 0..n {
                    let target = total * k as f64 / n as f64;
                    while seg_start + lengths[seg] < target && seg + 1 < n {
                        seg_start += lengths[seg];
                        seg += 1;
                    }
                    let f = if lengths[seg] > 0.0 {
                        ((target - seg_start) / lengths[seg]).clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    let pt =
                        loop_points[seg] + (loop_points[(seg + 1) % n] - loop_points[seg]).scale(f);
                    let (_, _, snapped, _) = surface.closest_uv(pt);
                    if !finite_vec(snapped) {
                        return Err(invalid(
                            "nurbs_pull_curve_to_surface: closest surface point is not finite",
                        ));
                    }
                    if resampled
                        .last()
                        .map_or(true, |previous: &Vec3| previous.distance(snapped) > 1e-12)
                    {
                        resampled.push(snapped);
                    }
                }
                if resampled.len() > 2
                    && resampled.first().map_or(false, |first| {
                        first.distance(*resampled.last().unwrap()) <= 1e-12
                    })
                {
                    resampled.pop();
                }
                if resampled.len() > 2 {
                    return NurbsCurve::interpolate_cubic(&resampled, true)
                        .or_else(|_| NurbsCurve::polyline(&resampled, true));
                }
            }
        }
    }
    NurbsCurve::interpolate_cubic(&on_surface, closed)
        .or_else(|_| NurbsCurve::polyline(&on_surface, closed))
}

/// Extracts the exact isoparametric curve of `surface`:
/// `u = param` when `is_u` is true (the curve runs along `v`),
/// `v = param` otherwise. The fixed direction's basis is collapsed
/// onto the control net in homogeneous coordinates, so the curve
/// reproduces `surface.evaluate(u, v)` exactly (the parameter is
/// clamped into the surface domain).
pub fn nurbs_extract_isocurve(
    surface: &NurbsSurface,
    is_u: bool,
    param: f64,
) -> NurbsResult<NurbsCurve> {
    if !surface_is_usable(surface) {
        return Err(invalid(
            "nurbs_extract_isocurve: surface is empty or invalid",
        ));
    }
    if !param.is_finite() {
        return Err(invalid("nurbs_extract_isocurve: parameter must be finite"));
    }
    let (fix_knots, fix_degree, fix_num) = if is_u {
        (&surface.knots_u, surface.degree_u, surface.num_u)
    } else {
        (&surface.knots_v, surface.degree_v, surface.num_v)
    };
    let (var_knots, var_degree, var_num) = if is_u {
        (&surface.knots_v, surface.degree_v, surface.num_v)
    } else {
        (&surface.knots_u, surface.degree_u, surface.num_u)
    };
    let fix_start = fix_knots[fix_degree.min(fix_knots.len() - 1)];
    let fix_end = fix_knots[fix_num.min(fix_knots.len() - 1)];
    let t = param.clamp(fix_start.min(fix_end), fix_start.max(fix_end));
    let span = find_span(fix_num - 1, fix_degree, t, fix_knots);
    let basis = basis_funs(span, t, fix_degree, fix_knots);
    let first = span.saturating_sub(fix_degree);
    let mut control_points = Vec::with_capacity(var_num);
    for cross in 0..var_num {
        let mut homogeneous = [0.0f64; 4];
        for (offset, value) in basis.iter().enumerate() {
            let fix_index = first + offset;
            if fix_index >= fix_num {
                break;
            }
            let cp = if is_u {
                &surface.control_points[fix_index * surface.num_v + cross]
            } else {
                &surface.control_points[cross * surface.num_v + fix_index]
            };
            let weight = cp.weight;
            homogeneous[0] += value * weight * cp.pos.x;
            homogeneous[1] += value * weight * cp.pos.y;
            homogeneous[2] += value * weight * cp.pos.z;
            homogeneous[3] += value * weight;
        }
        if homogeneous[3].abs() > 1e-300 {
            control_points.push(ControlPoint::new(
                Vec3::new(
                    homogeneous[0] / homogeneous[3],
                    homogeneous[1] / homogeneous[3],
                    homogeneous[2] / homogeneous[3],
                ),
                homogeneous[3],
            ));
        } else {
            control_points.push(ControlPoint::unweighted(Vec3::zero()));
        }
    }
    if control_points.len() == 1 {
        return NurbsCurve::new(0, vec![0.0, 1.0], control_points, false);
    }
    let degree = var_degree.min(control_points.len() - 1);
    NurbsCurve::new(degree, var_knots.clone(), control_points, false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use openrhino_geom::Plane;

    fn plane_surface() -> NurbsSurface {
        NurbsSurface::plane(Plane::xy(), 4.0, 4.0)
    }

    fn cylinder_surface() -> NurbsSurface {
        NurbsSurface::extrude(
            &NurbsCurve::circle_on_plane(Plane::xy(), 1.0).unwrap(),
            Vec3::new(0.0, 0.0, 3.0),
        )
    }

    fn sphere_surface() -> NurbsSurface {
        NurbsSurface::revolve(
            &NurbsCurve::arc(Plane::xz(), 1.0, 0.0, 90.0),
            Vec3::zero(),
            Vec3::unit_z(),
            360.0,
        )
    }

    /// Every point along `curve` lies within `tol` of `surface`.
    fn assert_on_surface(surface: &NurbsSurface, curve: &NurbsCurve, tol: f64) {
        let (u0, u1) = curve.domain();
        for i in 0..=32 {
            let p = curve.evaluate(u0 + (u1 - u0) * i as f64 / 32.0);
            let (_, _, _, distance) = surface.closest_uv(p);
            assert!(
                distance < tol,
                "curve point {p:?} is {distance} away from the surface"
            );
        }
    }

    /// The extracted isocurve reproduces `surface.evaluate` exactly.
    fn assert_isocurve_matches(surface: &NurbsSurface, is_u: bool, param: f64) {
        let curve = nurbs_extract_isocurve(surface, is_u, param).unwrap();
        let (t0, t1) = if is_u {
            surface.domain_v()
        } else {
            surface.domain_u()
        };
        let (c0, c1) = curve.domain();
        for i in 0..=20 {
            let fraction = i as f64 / 20.0;
            let t = t0 + (t1 - t0) * fraction;
            let expected = if is_u {
                surface.evaluate(param, t)
            } else {
                surface.evaluate(t, param)
            };
            let actual = curve.evaluate(c0 + (c1 - c0) * fraction);
            assert!(
                actual.distance(expected) < 1e-9,
                "isocurve {actual:?} != surface {expected:?}"
            );
        }
    }

    #[test]
    fn isocurve_u_on_plane_matches_surface_evaluation() {
        let surface = plane_surface();
        assert_isocurve_matches(&surface, true, 0.25);
        assert_isocurve_matches(&surface, true, 0.75);
    }

    #[test]
    fn isocurve_v_on_cylinder_matches_surface_evaluation() {
        let surface = cylinder_surface();
        for param in [0.0, 0.3, 0.9] {
            assert_isocurve_matches(&surface, false, param);
        }
    }

    #[test]
    fn isocurve_on_sphere_matches_surface_evaluation() {
        let surface = sphere_surface();
        for param in [0.0, 0.5, 1.0] {
            assert_isocurve_matches(&surface, true, param);
            assert_isocurve_matches(&surface, false, param);
        }
    }

    #[test]
    fn isocurve_clamps_out_of_domain_parameter() {
        let surface = plane_surface();
        let low = nurbs_extract_isocurve(&surface, true, -5.0).unwrap();
        let high = nurbs_extract_isocurve(&surface, true, 5.0).unwrap();
        let (u0, u1) = surface.domain_u();
        let expected_low = surface.evaluate(u0, 0.5);
        let expected_high = surface.evaluate(u1, 0.5);
        let (c0, c1) = low.domain();
        assert!(low.evaluate(c0 + (c1 - c0) * 0.5).distance(expected_low) < 1e-9);
        let (c0, c1) = high.domain();
        assert!(high.evaluate(c0 + (c1 - c0) * 0.5).distance(expected_high) < 1e-9);
    }

    #[test]
    fn isocurve_rejects_invalid_inputs() {
        let mut empty = plane_surface();
        empty.control_points.clear();
        assert!(nurbs_extract_isocurve(&empty, true, 0.5).is_err());
        assert!(nurbs_extract_isocurve(&plane_surface(), true, f64::NAN).is_err());
    }

    #[test]
    fn project_curve_onto_plane() {
        let surface = plane_surface();
        let curve = NurbsCurve::line(Vec3::new(-1.0, 1.0, 2.0), Vec3::new(1.0, -1.0, 2.0));
        let projected =
            nurbs_project_curve_to_surface(&curve, &surface, Vec3::new(0.0, 0.0, -1.0), 24)
                .unwrap();
        assert_eq!(projected.len(), 1);
        let result = &projected[0];
        assert!(result.start_point().distance(Vec3::new(-1.0, 1.0, 0.0)) < 1e-6);
        assert!(result.end_point().distance(Vec3::new(1.0, -1.0, 0.0)) < 1e-6);
        assert_on_surface(&surface, result, 1e-6);
    }

    #[test]
    fn project_curve_onto_cylinder() {
        let surface = cylinder_surface();
        let curve = NurbsCurve::line(Vec3::new(2.0, 0.0, 1.0), Vec3::new(2.0, 0.0, 2.0));
        let projected =
            nurbs_project_curve_to_surface(&curve, &surface, Vec3::new(-1.0, 0.0, 0.0), 24)
                .unwrap();
        assert_eq!(projected.len(), 1);
        let result = &projected[0];
        for point in [result.start_point(), result.end_point()] {
            assert!((point.x - 1.0).abs() < 1e-6, "{point:?}");
            assert!(point.y.abs() < 1e-6, "{point:?}");
        }
        assert_on_surface(&surface, result, 1e-3);
    }

    #[test]
    fn project_curve_onto_curved_surface() {
        let surface = sphere_surface();
        let curve = NurbsCurve::line(Vec3::new(0.5, 0.1, 5.0), Vec3::new(0.5, -0.1, 5.0));
        let projected =
            nurbs_project_curve_to_surface(&curve, &surface, Vec3::new(0.0, 0.0, -1.0), 16)
                .unwrap();
        assert_eq!(projected.len(), 1);
        let result = &projected[0];
        for point in [result.start_point(), result.end_point()] {
            assert!((point.z - (1.0 - point.x * point.x - point.y * point.y).sqrt()).abs() < 1e-5);
        }
        assert_on_surface(&surface, result, 1e-3);
    }

    #[test]
    fn project_curve_miss_returns_empty() {
        let surface = plane_surface();
        let curve = NurbsCurve::line(Vec3::new(-1.0, 0.0, 2.0), Vec3::new(1.0, 0.0, 2.0));
        // Ray parallel to the plane: no intersections.
        let projected =
            nurbs_project_curve_to_surface(&curve, &surface, Vec3::new(1.0, 0.0, 0.0), 8).unwrap();
        assert!(projected.is_empty());
    }

    #[test]
    fn project_rejects_zero_direction() {
        let surface = plane_surface();
        let curve = NurbsCurve::line(Vec3::zero(), Vec3::unit_x());
        assert!(nurbs_project_curve_to_surface(&curve, &surface, Vec3::zero(), 8).is_err());
        let mut empty = plane_surface();
        empty.control_points.clear();
        assert!(
            nurbs_project_curve_to_surface(&curve, &empty, Vec3::new(0.0, 0.0, -1.0), 8).is_err()
        );
    }

    #[test]
    fn pull_curve_to_plane_stays_on_surface() {
        let surface = plane_surface();
        let curve = NurbsCurve::line(Vec3::new(-1.0, 1.0, 2.0), Vec3::new(1.0, -1.0, 2.0));
        let pulled = nurbs_pull_curve_to_surface(&curve, &surface, 32).unwrap();
        assert_on_surface(&surface, &pulled, 1e-6);
        assert!(pulled.start_point().z.abs() < 1e-6);
        assert!(pulled.end_point().z.abs() < 1e-6);
    }

    #[test]
    fn pull_curve_to_cylinder_distance_below_1e_4() {
        let surface = cylinder_surface();
        let curve = NurbsCurve::line(Vec3::new(2.0, 0.0, 1.0), Vec3::new(2.0, 0.0, 2.0));
        let pulled = nurbs_pull_curve_to_surface(&curve, &surface, 48).unwrap();
        assert_on_surface(&surface, &pulled, 1e-4);
        for point in [pulled.start_point(), pulled.end_point()] {
            let radius = (point.x * point.x + point.y * point.y).sqrt();
            assert!((radius - 1.0).abs() < 1e-4, "{point:?}");
        }
    }

    #[test]
    fn pull_closed_curve_to_sphere() {
        let surface = sphere_surface();
        let circle = NurbsCurve::circle_on_plane(
            Plane::from_origin_normal(Vec3::new(0.0, 0.0, 2.0), Vec3::unit_z()),
            1.0,
        )
        .unwrap();
        let pulled = nurbs_pull_curve_to_surface(&circle, &surface, 96).unwrap();
        assert!(pulled.closed);
        assert_on_surface(&surface, &pulled, 1e-4);
    }
}
