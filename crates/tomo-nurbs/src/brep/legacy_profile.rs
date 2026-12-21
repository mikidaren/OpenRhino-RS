//! Legacy curve-based face/profile construction (unchanged behavior).
use super::{BrepEdge, TrimLoop, curve_is_degenerate};
use crate::curve::{ControlPoint,NurbsCurve};
use crate::surface::NurbsSurface;
use crate::{NurbsError,NurbsResult};
use tomo_geom::{Plane,Vec3};

fn cp(pos: Vec3, weight: f64) -> ControlPoint {
    ControlPoint { pos, weight }
}

/// Evenly sampled curve points.  Closed curves wrap without repeating
/// the seam point; open curves include both ends.
pub(super) fn sample_curve_points(curve: &NurbsCurve, samples: usize) -> Vec<Vec3> {
    if curve.control_points.is_empty() {
        return Vec::new();
    }
    let count = samples.max(2);
    let (a, b) = curve.domain();
    (0..count)
        .map(|i| {
            let t = if curve.closed {
                a + (b - a) * i as f64 / count as f64
            } else {
                a + (b - a) * i as f64 / (count - 1) as f64
            };
            curve.evaluate(t)
        })
        .collect()
}

/// Degree-1 curve through `points` (fallback when cubic
/// interpolation is impossible); closed input gets an explicit
/// closing point so evaluation still covers the whole loop.
fn polyline_curve(points: Vec<Vec3>, closed: bool) -> NurbsCurve {
    let mut pts = points;
    if closed {
        if let Some(first) = pts.first().copied() {
            if pts.last() != Some(&first) {
                pts.push(first);
            }
        }
    }
    let count = pts.len();
    let mut knots = Vec::with_capacity(count + 2);
    knots.push(0.0);
    knots.push(0.0);
    if count > 2 {
        for i in 1..count - 1 {
            knots.push(i as f64 / (count - 1) as f64);
        }
    }
    knots.push(1.0);
    knots.push(1.0);
    NurbsCurve {
        degree: 1,
        knots,
        control_points: pts.into_iter().map(|p| cp(p, 1.0)).collect(),
        closed: false,
    }
}

/// Pulls a 3D `curve` onto `surface`: every sample maps to its
/// closest surface point, giving the UV trim polygon plus a NURBS
/// curve interpolated through the on-surface points.
pub fn project_curve_to_surface_uv(
    surface: &NurbsSurface,
    curve: &NurbsCurve,
    samples: usize,
) -> (Vec<[f64; 2]>, NurbsCurve) {
    let points = sample_curve_points(curve, samples);
    let uv: Vec<[f64; 2]> = points
        .iter()
        .map(|point| {
            let (u, v, _, _) = surface.closest_uv(*point);
            [u, v]
        })
        .collect();
    let on_surface: Vec<Vec3> = uv
        .iter()
        .map(|&[u, v]| surface.evaluate(u, v))
        .collect();
    let pulled = match NurbsCurve::interpolate_cubic(&on_surface, curve.closed) {
        Ok(pulled) => pulled,
        Err(_) => polyline_curve(on_surface, curve.closed),
    };
    (uv, pulled)
}

/// One trim loop from an on-surface curve.  Closed curves split at
/// their parameter midpoint into two `BrepEdge`s so STEP import sees
/// clean open edges instead of a single periodic one.
pub(super) fn loop_from_trim_curve(curve: NurbsCurve, closed: bool) -> NurbsResult<TrimLoop> {
    if curve_is_degenerate(&curve) {
        return Err(NurbsError::Invalid(
            "trim curve projects to a single point on the surface".to_string(),
        ));
    }
    if closed {
        let (a, b) = curve.domain();
        if let Ok((first, second)) = curve.split_at((a + b) * 0.5) {
            return Ok(TrimLoop {
                closed: true,
                edges: vec![
                    BrepEdge {
                        curve: first,
                        reversed: false,
                    },
                    BrepEdge {
                        curve: second,
                        reversed: false,
                    },
                ],
            });
        }
        return Ok(TrimLoop {
            closed: true,
            edges: vec![BrepEdge {
                curve,
                reversed: false,
            }],
        });
    }
    Ok(TrimLoop {
        closed: false,
        edges: vec![BrepEdge {
            curve,
            reversed: false,
        }],
    })
}

/// Eigenvector and eigenvalue of the smallest eigenvalue of a
/// symmetric 3x3 matrix, via Jacobi rotations.
fn smallest_eigenvector(matrix: [[f64; 3]; 3]) -> (Vec3, f64) {
    let mut a = matrix;
    let mut v = [
        [1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        [0.0, 0.0, 1.0],
    ];
    let scale = a[0][0].abs().max(a[1][1].abs()).max(a[2][2].abs());
    let tolerance = (scale * 1e-15).max(1e-30);
    for _ in 0..64 {
        let mut p = 0usize;
        let mut q = 1usize;
        let mut off = a[0][1].abs();
        if a[0][2].abs() > off {
            p = 0;
            q = 2;
            off = a[0][2].abs();
        }
        if a[1][2].abs() > off {
            p = 1;
            q = 2;
            off = a[1][2].abs();
        }
        if off <= tolerance {
            break;
        }
        let app = a[p][p];
        let aqq = a[q][q];
        let apq = a[p][q];
        // Stable Jacobi step: tan(theta) is the smaller root of
        // apq t^2 - (app - aqq) t - apq = 0.
        let tau = (aqq - app) / (2.0 * apq);
        let sign = if tau < 0.0 { -1.0 } else { 1.0 };
        let t = sign / (tau.abs() + (1.0 + tau * tau).sqrt());
        let c = 1.0 / (1.0 + t * t).sqrt();
        let s = t * c;
        // A <- J^T A J and V <- V J (column rotation first).
        for i in 0..3 {
            let (x, y) = (a[i][p], a[i][q]);
            a[i][p] = c * x - s * y;
            a[i][q] = s * x + c * y;
            let (vx, vy) = (v[i][p], v[i][q]);
            v[i][p] = c * vx - s * vy;
            v[i][q] = s * vx + c * vy;
        }
        for j in 0..3 {
            let (x, y) = (a[p][j], a[q][j]);
            a[p][j] = c * x - s * y;
            a[q][j] = s * x + c * y;
        }
    }
    let mut index = 0usize;
    if a[1][1] < a[index][index] {
        index = 1;
    }
    if a[2][2] < a[index][index] {
        index = 2;
    }
    (
        Vec3::new(v[0][index], v[1][index], v[2][index]).normalize(),
        a[index][index],
    )
}

/// Least-squares best-fit plane of a curve: the centroid of evenly
/// sampled points plus the smallest-eigenvalue direction of their
/// scatter matrix, signed to follow the curve's Newell winding so a
/// counter-clockwise outer loop faces the resulting normal.
pub(super) fn best_fit_plane(curve: &NurbsCurve) -> NurbsResult<Plane> {
    let points = sample_curve_points(curve, 64);
    if points.len() < 3 {
        return Err(NurbsError::Invalid(
            "cannot fit a plane to a curve with fewer than 3 samples".to_string(),
        ));
    }
    let mut centre = Vec3::zero();
    for point in &points {
        centre = centre.add(*point);
    }
    centre = centre.scale(1.0 / points.len() as f64);
    let mut scatter = [[0.0f64; 3]; 3];
    for point in &points {
        let d = point.sub(centre);
        let coords = [d.x, d.y, d.z];
        for i in 0..3 {
            for j in 0..3 {
                scatter[i][j] += coords[i] * coords[j];
            }
        }
    }
    let (normal, _) = smallest_eigenvector(scatter);
    if normal == Vec3::zero() {
        return Err(NurbsError::Invalid(
            "outer curve is degenerate; no plane can be fitted".to_string(),
        ));
    }
    let mut winding = Vec3::zero();
    let count = points.len();
    for i in 0..count {
        winding = winding.add(points[i].cross(points[(i + 1) % count]));
    }
    let normal = if winding.dot(normal) < 0.0 {
        normal.scale(-1.0)
    } else {
        normal
    };
    Ok(Plane::from_origin_normal(centre, normal))
}

/// Exact rational circle (9 control points, degree 2, 90-degree
/// segments) in the plane spanned by `e1`/`e2` around `centre`.
pub(super) fn circle_curve(centre: Vec3, radius: f64, e1: Vec3, e2: Vec3) -> NurbsCurve {
    let cos45 = std::f64::consts::FRAC_1_SQRT_2;
    let mut control_points = Vec::with_capacity(9);
    for segment in 0..4 {
        let theta0 = segment as f64 * std::f64::consts::FRAC_PI_2;
        let mid = theta0 + std::f64::consts::FRAC_PI_4;
        let point = |theta: f64, scale: f64| {
            centre
                .add(e1.scale(radius * scale * theta.cos()))
                .add(e2.scale(radius * scale * theta.sin()))
        };
        control_points.push(cp(point(theta0, 1.0), 1.0));
        control_points.push(cp(point(mid, 1.0 / cos45), cos45));
    }
    control_points.push(cp(
        centre.add(e1.scale(radius)),
        1.0,
    ));
    NurbsCurve {
        degree: 2,
        knots: vec![0.0, 0.0, 0.0, 0.25, 0.25, 0.5, 0.5, 0.75, 0.75, 1.0, 1.0, 1.0],
        control_points,
        closed: true,
    }
}

/// Semicircle profile from the south pole to the north pole in the XZ
/// plane (degree 2, two exact 90-degree rational segments).
pub(super) fn semicircle_profile(centre: Vec3, radius: f64) -> NurbsCurve {
    let cos45 = std::f64::consts::FRAC_1_SQRT_2;
    let at = |x: f64, z: f64| centre.add(Vec3::new(x, 0.0, z));
    NurbsCurve {
        degree: 2,
        knots: vec![0.0, 0.0, 0.0, 0.5, 0.5, 1.0, 1.0, 1.0],
        control_points: vec![
            cp(at(0.0, -radius), 1.0),
            cp(at(radius, -radius), cos45),
            cp(at(radius, 0.0), 1.0),
            cp(at(radius, radius), cos45),
            cp(at(0.0, radius), 1.0),
        ],
        closed: false,
    }
}

/// Planar fan cap from `centre` to a (planar, closed) profile curve:
/// the `v = 0` row collapses to the centre, the `v = 1` row is the
/// profile itself.  Homogeneous blending keeps every point on the
/// straight segment centre-to-profile, so a planar profile yields an
/// exactly planar cap regardless of the profile weights.
pub(super) fn cap_fan(profile: &NurbsCurve, centre: Vec3) -> NurbsSurface {
    let mut control_points = Vec::with_capacity(profile.control_points.len() * 2);
    for point in &profile.control_points {
        control_points.push(cp(centre, 1.0));
        control_points.push(*point);
    }
    NurbsSurface {
        degree_u: profile.degree,
        degree_v: 1,
        knots_u: profile.knots.clone(),
        knots_v: vec![0.0, 0.0, 1.0, 1.0],
        num_u: profile.control_points.len(),
        num_v: 2,
        control_points,
    }
}

pub(super) fn centroid(curve: &NurbsCurve) -> Vec3 {
    if curve.control_points.is_empty() {
        return Vec3::zero();
    }
    let mut sum = Vec3::zero();
    for point in &curve.control_points {
        sum = sum.add(point.pos);
    }
    sum.scale(1.0 / curve.control_points.len() as f64)
}

pub(super) fn orient_outward(surface: NurbsSurface, outward_reference: Vec3, at: Vec3) -> NurbsSurface {
    let (u0, u1) = surface.domain_u();
    let (v0, v1) = surface.domain_v();
    let du = surface.derivatives((u0 + u1) * 0.5, (v0 + v1) * 0.5);
    let _ = at;
    if du.1.cross(du.2).dot(outward_reference) < 0.0 {
        surface.flip_normal()
    } else {
        surface
    }
}

