//! Wave R6-4a: NURBS geometric analysis.
//!
//! Seven free functions built on the frozen `NurbsCurve` /
//! `NurbsSurface` / `BrepEdge` / `BrepSolid` types:
//!
//! - [`nurbs_curvature_comb`] samples a curve's curvature and emits the
//!   spine / comb-tip pairs used by Rhino's *CurvatureGraph*;
//! - [`nurbs_surface_gaussian_mean_curvature_grid`] evaluates Gaussian
//!   and mean curvature on a parameter grid;
//! - [`nurbs_draft_angle_grid`] evaluates the signed draft angle against
//!   a pull direction on a parameter grid;
//! - [`nurbs_edge_continuity_check`] classifies the junction between two
//!   B-Rep edges as G0 / G1 / G2;
//! - [`nurbs_brep_show_edges`] extracts display polylines for every face
//!   loop edge of a solid;
//! - [`nurbs_point_deviation`] measures point-to-surface distances;
//! - [`nurbs_crv_deviation`] measures the two-way maximum deviation
//!   between two curves.
//!
//! Semantics chosen where Rhino leaves room:
//! - curvature is the unsigned magnitude `k = |C' x C''| / |C'|^3`, and
//!   the comb is drawn along the principal normal
//!   `normalize(C'' - (C'' . T) T)` (zero at inflections), scaled by
//!   `scale * k`;
//! - grids sample the parameter domain uniformly, `u` rows by `v`
//!   columns, with the sample counts clamped to at least two per
//!   direction;
//! - the draft angle is signed: `asin(n . d)` in degrees with `n` the
//!   oriented surface normal and `d` the unit pull direction, so a face
//!   square to the pull is +/-90 degrees, a wall parallel to it is 0,
//!   and a negative value marks an undercut;
//! - edge continuity is judged at `a`'s end against `b`'s start,
//!   honouring each edge's `reversed` flag; the curvature gap compares
//!   curvature magnitudes;
//! - deviation distances are unsigned Euclidean distances from sampled
//!   points of one entity to the closest point of the other.

use crate::brep::{BrepEdge, BrepSolid};
use crate::curve::NurbsCurve;
use crate::ops::nurbs_surface_curvature;
use crate::surface::NurbsSurface;
use crate::{NurbsError, NurbsResult};
use openrhino_geom::Vec3;

fn invalid(message: impl Into<String>) -> NurbsError {
    NurbsError::Invalid(message.into())
}

fn finite_vec(v: Vec3) -> bool {
    v.x.is_finite() && v.y.is_finite() && v.z.is_finite()
}

/// Unsigned curvature magnitude `|C' x C''| / |C'|^3` at `t`.
fn curve_curvature(curve: &NurbsCurve, t: f64) -> f64 {
    let first = curve.derivative(t);
    let second = curve.second_derivative(t);
    let speed = first.length();
    if !speed.is_finite() || speed <= 1e-12 {
        return 0.0;
    }
    let value = first.cross(second).length() / (speed * speed * speed);
    if value.is_finite() {
        value
    } else {
        0.0
    }
}

/// Parameter of the edge's end / start along its own traversal
/// direction (`reversed` edges traverse their curve backwards).
fn end_param(edge: &BrepEdge) -> f64 {
    let (a, b) = edge.curve.domain();
    if edge.reversed {
        a
    } else {
        b
    }
}

fn start_param(edge: &BrepEdge) -> f64 {
    let (a, b) = edge.curve.domain();
    if edge.reversed {
        b
    } else {
        a
    }
}

/// Unit tangent of `edge` at its start or end, following the edge's
/// traversal direction; a vanishing analytic derivative falls back to a
/// short chord.
fn edge_tangent(edge: &BrepEdge, at_start: bool) -> Vec3 {
    let (a, b) = edge.curve.domain();
    let (t, sign) = match (at_start, edge.reversed) {
        (true, false) => (a, 1.0),
        (true, true) => (b, -1.0),
        (false, false) => (b, 1.0),
        (false, true) => (a, -1.0),
    };
    let derivative = edge.curve.derivative(t);
    if derivative.length() > 1e-14 && derivative.length().is_finite() {
        return derivative.normalize().scale(sign);
    }
    let eps = (b - a).abs() * 1e-6;
    let chord = if sign > 0.0 {
        edge.curve.evaluate(t + eps) - edge.curve.evaluate(t)
    } else {
        edge.curve.evaluate(t) - edge.curve.evaluate(t - eps)
    };
    if chord.length() > 1e-300 && chord.length().is_finite() {
        chord.normalize()
    } else {
        Vec3::zero()
    }
}

// ---------------------------------------------------------------------------
// Curvature comb
// ---------------------------------------------------------------------------

/// Curvature graph of a curve: the sampled spine points, the comb tips
/// (`spine + scale * k * principal_normal`) and the curvature magnitudes.
#[derive(Debug, Clone, PartialEq)]
pub struct CurvatureComb {
    /// Sampled parameters (uniform over the curve domain, ends included).
    pub params: Vec<f64>,
    /// Curve points `C(t)`.
    pub spine: Vec<Vec3>,
    /// Comb tips drawn from each spine point along the principal normal.
    pub tips: Vec<Vec3>,
    /// Curvature magnitude at each sample.
    pub curvature: Vec<f64>,
}

/// Samples `curve` at `samples` (at least 2) uniform parameters and
/// builds its curvature comb.
///
/// At each parameter the curvature is `k = |C' x C''| / |C'|^3` and the
/// comb direction is the unit principal normal
/// `normalize(C'' - (C'' . T) T)`; the tip is `C + scale * k * N`.
/// Straight segments give zero curvature and tips equal to the spine;
/// inflections (parallel `C'` and `C''`) also collapse the tip onto the
/// spine because the normal is undefined there.
pub fn nurbs_curvature_comb(
    curve: &NurbsCurve,
    samples: usize,
    scale: f64,
) -> NurbsResult<CurvatureComb> {
    if curve.control_points.is_empty() {
        return Err(invalid("curvature comb requires a non-empty curve"));
    }
    if !scale.is_finite() {
        return Err(invalid("curvature comb scale must be finite"));
    }
    let count = samples.max(2);
    let (t0, t1) = curve.domain();
    let mut comb = CurvatureComb {
        params: Vec::with_capacity(count),
        spine: Vec::with_capacity(count),
        tips: Vec::with_capacity(count),
        curvature: Vec::with_capacity(count),
    };
    for i in 0..count {
        let t = t0 + (t1 - t0) * i as f64 / (count - 1) as f64;
        let point = curve.evaluate(t);
        let first = curve.derivative(t);
        let second = curve.second_derivative(t);
        let speed = first.length();
        let mut curvature = 0.0;
        let mut normal = Vec3::zero();
        if speed > 1e-12 && speed.is_finite() {
            let k = first.cross(second).length() / (speed * speed * speed);
            if k.is_finite() {
                curvature = k;
            }
            let perpendicular = second - first.scale(second.dot(first) / (speed * speed));
            if perpendicular.length() > 1e-14 {
                normal = perpendicular.normalize();
            }
        }
        comb.params.push(t);
        comb.spine.push(point);
        comb.curvature.push(curvature);
        comb.tips.push(point + normal.scale(scale * curvature));
    }
    Ok(comb)
}

// ---------------------------------------------------------------------------
// Curvature grid
// ---------------------------------------------------------------------------

/// Gaussian and mean curvature sampled on a parameter grid.
#[derive(Debug, Clone, PartialEq)]
pub struct CurvatureGrid {
    /// Sampled `u` parameters (one per row).
    pub u_params: Vec<f64>,
    /// Sampled `v` parameters (one per column).
    pub v_params: Vec<f64>,
    /// Gaussian curvature, row-major `[iu][iv]`.
    pub gaussian: Vec<Vec<f64>>,
    /// Mean curvature, row-major `[iu][iv]`.
    pub mean: Vec<Vec<f64>>,
}

/// Evaluates Gaussian and mean curvature of `surface` on a uniform
/// `u_samples x v_samples` parameter grid (both counts clamped to at
/// least 2). Row `i` corresponds to `u_params[i]`, column `j` to
/// `v_params[j]`; each entry comes from [`nurbs_surface_curvature`].
pub fn nurbs_surface_gaussian_mean_curvature_grid(
    surface: &NurbsSurface,
    u_samples: usize,
    v_samples: usize,
) -> CurvatureGrid {
    let nu = u_samples.max(2);
    let nv = v_samples.max(2);
    let (u0, u1) = surface.domain_u();
    let (v0, v1) = surface.domain_v();
    let u_params: Vec<f64> = (0..nu)
        .map(|i| u0 + (u1 - u0) * i as f64 / (nu - 1) as f64)
        .collect();
    let v_params: Vec<f64> = (0..nv)
        .map(|j| v0 + (v1 - v0) * j as f64 / (nv - 1) as f64)
        .collect();
    let mut gaussian = Vec::with_capacity(nu);
    let mut mean = Vec::with_capacity(nu);
    for &u in &u_params {
        let mut row_gaussian = Vec::with_capacity(nv);
        let mut row_mean = Vec::with_capacity(nv);
        for &v in &v_params {
            let curvature = nurbs_surface_curvature(surface, u, v);
            row_gaussian.push(curvature.gaussian);
            row_mean.push(curvature.mean);
        }
        gaussian.push(row_gaussian);
        mean.push(row_mean);
    }
    CurvatureGrid {
        u_params,
        v_params,
        gaussian,
        mean,
    }
}

// ---------------------------------------------------------------------------
// Draft angle grid
// ---------------------------------------------------------------------------

/// Signed draft angle against a pull direction, sampled on a parameter
/// grid.
#[derive(Debug, Clone, PartialEq)]
pub struct DraftAngleGrid {
    /// Unit pull direction the angles were measured against.
    pub pull_direction: Vec3,
    /// Sampled `u` parameters (one per row).
    pub u_params: Vec<f64>,
    /// Sampled `v` parameters (one per column).
    pub v_params: Vec<f64>,
    /// Draft angles in degrees, row-major `[iu][iv]`.
    pub angles_deg: Vec<Vec<f64>>,
}

/// Evaluates the signed draft angle `asin(n . d)` (degrees) of
/// `surface` against `pull_direction` on a uniform
/// `u_samples x v_samples` parameter grid (counts clamped to at least
/// 2).
///
/// `n` is the oriented unit surface normal (`S_u x S_v`) and `d` the unit
/// pull direction: a face square to the pull reads +/-90 degrees, a wall
/// parallel to it reads 0, and a negative angle marks an undercut. The
/// pull direction must be finite and non-zero.
pub fn nurbs_draft_angle_grid(
    surface: &NurbsSurface,
    pull_direction: Vec3,
    u_samples: usize,
    v_samples: usize,
) -> NurbsResult<DraftAngleGrid> {
    if !finite_vec(pull_direction) || pull_direction.length() <= 1e-12 {
        return Err(invalid("pull direction must be finite and non-zero"));
    }
    let pull = pull_direction.normalize();
    let nu = u_samples.max(2);
    let nv = v_samples.max(2);
    let (u0, u1) = surface.domain_u();
    let (v0, v1) = surface.domain_v();
    let u_params: Vec<f64> = (0..nu)
        .map(|i| u0 + (u1 - u0) * i as f64 / (nu - 1) as f64)
        .collect();
    let v_params: Vec<f64> = (0..nv)
        .map(|j| v0 + (v1 - v0) * j as f64 / (nv - 1) as f64)
        .collect();
    let angles_deg = u_params
        .iter()
        .map(|&u| {
            v_params
                .iter()
                .map(|&v| {
                    let normal = surface.normal(u, v);
                    normal.dot(pull).clamp(-1.0, 1.0).asin().to_degrees()
                })
                .collect()
        })
        .collect();
    Ok(DraftAngleGrid {
        pull_direction: pull,
        u_params,
        v_params,
        angles_deg,
    })
}

// ---------------------------------------------------------------------------
// Edge continuity
// ---------------------------------------------------------------------------

/// Continuity report for the junction of two B-Rep edges.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EdgeContinuityReport {
    /// `|end(a) - start(b)|`.
    pub position_gap: f64,
    /// Angle between the outgoing tangent of `a` and the incoming
    /// tangent of `b` (degrees; `inf` when a tangent is undefined).
    pub tangent_angle_deg: f64,
    /// `|curvature(a, end) - curvature(b, start)|`.
    pub curvature_gap: f64,
    /// Position gap within tolerance (G0).
    pub g0: bool,
    /// G0 plus tangent angle within tolerance (G1).
    pub g1: bool,
    /// G1 plus curvature gap within tolerance (G2).
    pub g2: bool,
}

/// Classifies the junction between `a`'s end and `b`'s start as
/// G0 / G1 / G2.
///
/// Tangents follow each edge's traversal direction (`reversed` edges
/// traverse their curve backwards), and the curvature gap compares
/// curvature magnitudes `|C' x C''| / |C'|^3`. Tolerances must be finite
/// and non-negative; `angle_tol_deg` is in degrees.
pub fn nurbs_edge_continuity_check(
    a: &BrepEdge,
    b: &BrepEdge,
    pos_tol: f64,
    angle_tol_deg: f64,
    curvature_tol: f64,
) -> NurbsResult<EdgeContinuityReport> {
    for (name, value) in [
        ("pos_tol", pos_tol),
        ("angle_tol_deg", angle_tol_deg),
        ("curvature_tol", curvature_tol),
    ] {
        if !value.is_finite() || value < 0.0 {
            return Err(invalid(format!(
                "{name} must be finite and non-negative, got {value}"
            )));
        }
    }
    let position_gap = a.end().distance(b.start());
    let tangent_a = edge_tangent(a, false);
    let tangent_b = edge_tangent(b, true);
    let tangent_angle_deg = if tangent_a == Vec3::zero() || tangent_b == Vec3::zero() {
        f64::INFINITY
    } else {
        tangent_a.dot(tangent_b).clamp(-1.0, 1.0).acos().to_degrees()
    };
    let curvature_gap = (curve_curvature(&a.curve, end_param(a))
        - curve_curvature(&b.curve, start_param(b)))
    .abs();
    let g0 = position_gap <= pos_tol;
    let g1 = g0 && tangent_angle_deg <= angle_tol_deg;
    let g2 = g1 && curvature_gap <= curvature_tol;
    Ok(EdgeContinuityReport {
        position_gap,
        tangent_angle_deg,
        curvature_gap,
        g0,
        g1,
        g2,
    })
}

// ---------------------------------------------------------------------------
// B-Rep edge display
// ---------------------------------------------------------------------------

/// Samples one directed edge as a polyline of `count` points, following
/// its traversal direction.
fn sample_brep_edge(edge: &BrepEdge, count: usize) -> Vec<Vec3> {
    let (a, b) = edge.curve.domain();
    (0..count)
        .map(|i| {
            let t = i as f64 / (count - 1) as f64;
            let param = if edge.reversed {
                b + (a - b) * t
            } else {
                a + (b - a) * t
            };
            edge.curve.evaluate(param)
        })
        .collect()
}

/// The four boundary isocurves of an untrimmed face, each as a
/// `count`-point polyline.
fn surface_boundary_polylines(surface: &NurbsSurface, count: usize) -> Vec<Vec<Vec3>> {
    let (u0, u1) = surface.domain_u();
    let (v0, v1) = surface.domain_v();
    (0..4)
        .map(|side| {
            (0..count)
                .map(|i| {
                    let t = i as f64 / (count - 1) as f64;
                    match side {
                        0 => surface.evaluate(u0 + (u1 - u0) * t, v0),
                        1 => surface.evaluate(u0 + (u1 - u0) * t, v1),
                        2 => surface.evaluate(u0, v0 + (v1 - v0) * t),
                        _ => surface.evaluate(u1, v0 + (v1 - v0) * t),
                    }
                })
                .collect()
        })
        .collect()
}

/// Display polylines for every edge of `solid` (*ShowEdges*).
///
/// Each face loop edge becomes one polyline of `samples_per_edge`
/// points (clamped to at least 2), sampled in the edge's traversal
/// direction. Edges shared by two faces appear twice, once per face,
/// matching per-face display. A face with no trim loops falls back to
/// its four surface boundary isocurves.
pub fn nurbs_brep_show_edges(solid: &BrepSolid, samples_per_edge: usize) -> Vec<Vec<Vec3>> {
    let count = samples_per_edge.max(2);
    let mut polylines = Vec::new();
    for face in &solid.faces {
        if face.loops.is_empty() {
            polylines.extend(surface_boundary_polylines(&face.surface, count));
            continue;
        }
        for trim in &face.loops {
            for edge in &trim.edges {
                let sampled = sample_brep_edge(edge, count);
                if sampled.len() >= 2 {
                    polylines.push(sampled);
                }
            }
        }
    }
    polylines
}

// ---------------------------------------------------------------------------
// Deviation
// ---------------------------------------------------------------------------

/// Summary of a set of unsigned deviation distances.
#[derive(Debug, Clone, PartialEq)]
pub struct DeviationStats {
    /// Largest distance.
    pub max: f64,
    /// Arithmetic mean distance.
    pub mean: f64,
    /// Root-mean-square distance.
    pub rms: f64,
    /// One distance per input sample, in input order.
    pub per_sample: Vec<f64>,
}

impl DeviationStats {
    fn from_distances(per_sample: Vec<f64>) -> Self {
        let count = per_sample.len();
        let max = per_sample.iter().copied().fold(0.0_f64, f64::max);
        let (mean, rms) = if count == 0 {
            (0.0, 0.0)
        } else {
            let sum: f64 = per_sample.iter().sum();
            let sum_sq: f64 = per_sample.iter().map(|d| d * d).sum();
            (sum / count as f64, (sum_sq / count as f64).sqrt())
        };
        Self {
            max,
            mean,
            rms,
            per_sample,
        }
    }
}

/// Point-to-surface deviation: for every point, the distance to its
/// closest point on `surface` (via [`NurbsSurface::closest_uv`]).
///
/// Every point must be finite; an empty input returns all-zero stats.
pub fn nurbs_point_deviation(
    points: &[Vec3],
    surface: &NurbsSurface,
) -> NurbsResult<DeviationStats> {
    if points.iter().any(|p| !finite_vec(*p)) {
        return Err(invalid("deviation points must be finite"));
    }
    let distances = points
        .iter()
        .map(|&point| surface.closest_uv(point).3)
        .collect();
    Ok(DeviationStats::from_distances(distances))
}

/// Two-way curve deviation.
#[derive(Debug, Clone, PartialEq)]
pub struct CurveDeviation {
    /// Maximum distance from sampled points of `a` to `b`.
    pub max_a_to_b: f64,
    /// Maximum distance from sampled points of `b` to `a`.
    pub max_b_to_a: f64,
    /// Symmetric maximum, `max(max_a_to_b, max_b_to_a)`.
    pub max: f64,
    /// Mean over the combined one-way samples.
    pub mean: f64,
    /// Root-mean-square over the combined one-way samples.
    pub rms: f64,
    /// One distance per sample of `a` (to the closest point of `b`).
    pub per_sample_a_to_b: Vec<f64>,
    /// One distance per sample of `b` (to the closest point of `a`).
    pub per_sample_b_to_a: Vec<f64>,
}

/// Measures the deviation between two curves both ways: `samples` (at
/// least 2) uniform points of each curve are projected onto the other
/// with [`NurbsCurve::closest_param`], and the maximum, mean and RMS of
/// the two one-way distance sets are reported.
///
/// Both curves must be non-empty. Identical curves give zero; the metric
/// is the sampled (not continuous) two-way maximum, so it is a lower
/// bound of the true Hausdorff distance up to sampling.
pub fn nurbs_crv_deviation(
    a: &NurbsCurve,
    b: &NurbsCurve,
    samples: usize,
) -> NurbsResult<CurveDeviation> {
    if a.control_points.is_empty() || b.control_points.is_empty() {
        return Err(invalid("curve deviation requires two non-empty curves"));
    }
    let count = samples.max(2);
    let sample_distances = |from: &NurbsCurve, to: &NurbsCurve| -> Vec<f64> {
        let (t0, t1) = from.domain();
        (0..count)
            .map(|i| {
                let t = t0 + (t1 - t0) * i as f64 / (count - 1) as f64;
                to.closest_param(from.evaluate(t)).2
            })
            .collect()
    };
    let a_to_b = sample_distances(a, b);
    let b_to_a = sample_distances(b, a);
    let max_a_to_b = a_to_b.iter().copied().fold(0.0_f64, f64::max);
    let max_b_to_a = b_to_a.iter().copied().fold(0.0_f64, f64::max);
    let mut combined = a_to_b.clone();
    combined.extend_from_slice(&b_to_a);
    let stats = DeviationStats::from_distances(combined);
    Ok(CurveDeviation {
        max_a_to_b,
        max_b_to_a,
        max: max_a_to_b.max(max_b_to_a),
        mean: stats.mean,
        rms: stats.rms,
        per_sample_a_to_b: a_to_b,
        per_sample_b_to_a: b_to_a,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brep::BrepFace;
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

    fn edge(curve: NurbsCurve, reversed: bool) -> BrepEdge {
        BrepEdge::new(curve, reversed)
    }

    // -- curvature comb ----------------------------------------------------

    #[test]
    fn curvature_comb_line_is_flat() {
        let line = NurbsCurve::line(Vec3::zero(), Vec3::new(3.0, 0.0, 0.0));
        let comb = nurbs_curvature_comb(&line, 5, 1.0).unwrap();
        assert_eq!(comb.params.len(), 5);
        assert_eq!(comb.spine.len(), 5);
        assert_eq!(comb.tips.len(), 5);
        assert_eq!(comb.curvature.len(), 5);
        approx(comb.params[0], 0.0, 1e-12);
        approx(comb.params[4], 1.0, 1e-12);
        for (i, &k) in comb.curvature.iter().enumerate() {
            approx(k, 0.0, 1e-12);
            vec_approx(comb.tips[i], comb.spine[i], 1e-12);
        }
    }

    #[test]
    fn curvature_comb_circle_points_inward() {
        let circle = NurbsCurve::circle(Plane::xy(), 2.0);
        let comb = nurbs_curvature_comb(&circle, 9, 1.0).unwrap();
        for i in 0..comb.spine.len() {
            approx(comb.curvature[i], 0.5, 1e-9);
            approx(comb.spine[i].length(), 2.0, 1e-9);
            // One unit of curvature (scale 1) pulls the tip 0.5 inward.
            approx(comb.tips[i].length(), 1.5, 1e-9);
        }
    }

    #[test]
    fn curvature_comb_clamps_samples_and_validates() {
        let line = NurbsCurve::line(Vec3::zero(), Vec3::new(1.0, 0.0, 0.0));
        let comb = nurbs_curvature_comb(&line, 0, 2.0).unwrap();
        assert_eq!(comb.params.len(), 2);
        assert_eq!(comb.spine.len(), 2);
        assert!(nurbs_curvature_comb(&line, 4, f64::NAN).is_err());
        let empty = NurbsCurve::unchecked(1, vec![0.0, 0.0, 1.0, 1.0], Vec::new(), false);
        assert!(nurbs_curvature_comb(&empty, 4, 1.0).is_err());
    }

    // -- curvature grid ----------------------------------------------------

    #[test]
    fn curvature_grid_on_plane_is_zero() {
        let plane = NurbsSurface::plane(Plane::xy(), 2.0, 2.0);
        let grid = nurbs_surface_gaussian_mean_curvature_grid(&plane, 3, 4);
        assert_eq!(grid.u_params.len(), 3);
        assert_eq!(grid.v_params.len(), 4);
        assert_eq!(grid.gaussian.len(), 3);
        assert_eq!(grid.gaussian[0].len(), 4);
        assert_eq!(grid.mean.len(), 3);
        approx(grid.u_params[0], 0.0, 1e-12);
        approx(grid.u_params[2], 1.0, 1e-12);
        approx(grid.v_params[0], 0.0, 1e-12);
        approx(grid.v_params[3], 1.0, 1e-12);
        for row in &grid.gaussian {
            for &k in row {
                approx(k, 0.0, 1e-9);
            }
        }
        for row in &grid.mean {
            for &h in row {
                approx(h, 0.0, 1e-9);
            }
        }
    }

    #[test]
    fn curvature_grid_on_cylinder() {
        let circle = NurbsCurve::circle(Plane::xy(), 1.0);
        let cylinder = NurbsSurface::extrude(&circle, Vec3::new(0.0, 0.0, 3.0));
        let grid = nurbs_surface_gaussian_mean_curvature_grid(&cylinder, 5, 3);
        assert_eq!(grid.gaussian.len(), 5);
        assert_eq!(grid.gaussian[0].len(), 3);
        for row in &grid.gaussian {
            for &k in row {
                approx(k, 0.0, 1e-6);
            }
        }
        // One principal curvature is 1 / r = 1, the other is 0, so
        // |H| = 1 / 2 (the sign depends on the normal orientation).
        for row in &grid.mean {
            for &h in row {
                approx(h.abs(), 0.5, 1e-3);
            }
        }
    }

    // -- draft angle -------------------------------------------------------

    #[test]
    fn draft_angles_on_planar_patch() {
        let plane = NurbsSurface::plane(Plane::xy(), 2.0, 2.0);
        let up = nurbs_draft_angle_grid(&plane, Vec3::unit_z(), 3, 3).unwrap();
        vec_approx(up.pull_direction, Vec3::unit_z(), 1e-12);
        for row in &up.angles_deg {
            for &angle in row {
                approx(angle, 90.0, 1e-9);
            }
        }
        let side = nurbs_draft_angle_grid(&plane, Vec3::unit_x(), 2, 2).unwrap();
        for row in &side.angles_deg {
            for &angle in row {
                approx(angle, 0.0, 1e-9);
            }
        }
        let down = nurbs_draft_angle_grid(&plane, Vec3::new(0.0, 0.0, -1.0), 2, 2).unwrap();
        for row in &down.angles_deg {
            for &angle in row {
                approx(angle, -90.0, 1e-9);
            }
        }
        assert!(nurbs_draft_angle_grid(&plane, Vec3::zero(), 2, 2).is_err());
    }

    #[test]
    fn draft_angles_cylinder_walls() {
        let circle = NurbsCurve::circle(Plane::xy(), 2.0);
        let cylinder = NurbsSurface::extrude(&circle, Vec3::new(0.0, 0.0, 5.0));
        // Pull along the axis: the wall is parallel to it everywhere.
        let axial = nurbs_draft_angle_grid(&cylinder, Vec3::unit_z(), 4, 3).unwrap();
        for row in &axial.angles_deg {
            for &angle in row {
                approx(angle, 0.0, 1e-9);
            }
        }
        // Pull across the axis: the wall sweeps from square to undercut.
        let across = nurbs_draft_angle_grid(&cylinder, Vec3::unit_x(), 9, 2).unwrap();
        let flat = across
            .angles_deg
            .iter()
            .flatten()
            .filter(|a| a.abs() < 1e-6)
            .count();
        let has_square = across
            .angles_deg
            .iter()
            .flatten()
            .any(|a| (a.abs() - 90.0).abs() < 1e-6);
        assert!(flat > 0, "expected some zero draft angles, got {across:?}");
        assert!(has_square, "expected a square face, got {across:?}");
    }

    // -- edge continuity ---------------------------------------------------

    #[test]
    fn edge_continuity_collinear_lines() {
        let a = edge(
            NurbsCurve::line(Vec3::zero(), Vec3::new(1.0, 0.0, 0.0)),
            false,
        );
        let b = edge(
            NurbsCurve::line(Vec3::new(1.0, 0.0, 0.0), Vec3::new(2.0, 0.0, 0.0)),
            false,
        );
        let report = nurbs_edge_continuity_check(&a, &b, 1e-9, 1e-6, 1e-9).unwrap();
        approx(report.position_gap, 0.0, 1e-12);
        approx(report.tangent_angle_deg, 0.0, 1e-9);
        approx(report.curvature_gap, 0.0, 1e-12);
        assert!(report.g0);
        assert!(report.g1);
        assert!(report.g2);
    }

    #[test]
    fn edge_continuity_right_angle_is_g0_only() {
        let a = edge(
            NurbsCurve::line(Vec3::zero(), Vec3::new(1.0, 0.0, 0.0)),
            false,
        );
        let b = edge(
            NurbsCurve::line(Vec3::new(1.0, 0.0, 0.0), Vec3::new(1.0, 1.0, 0.0)),
            false,
        );
        let report = nurbs_edge_continuity_check(&a, &b, 1e-9, 1e-6, 1e-9).unwrap();
        assert!(report.g0);
        assert!(!report.g1);
        assert!(!report.g2);
        approx(report.tangent_angle_deg, 90.0, 1e-9);
    }

    #[test]
    fn edge_continuity_disjoint_edges() {
        let a = edge(
            NurbsCurve::line(Vec3::zero(), Vec3::new(1.0, 0.0, 0.0)),
            false,
        );
        let b = edge(
            NurbsCurve::line(Vec3::new(5.0, 0.0, 0.0), Vec3::new(6.0, 0.0, 0.0)),
            false,
        );
        let report = nurbs_edge_continuity_check(&a, &b, 1e-9, 1e-6, 1e-9).unwrap();
        approx(report.position_gap, 4.0, 1e-12);
        assert!(!report.g0);
        assert!(!report.g1);
        assert!(!report.g2);
    }

    #[test]
    fn edge_continuity_respects_reversal() {
        // `a` runs 1 -> 0 (reversed), `b` runs 0 -> -1: they meet head to
        // tail at the origin with matching -X tangents.
        let a = edge(
            NurbsCurve::line(Vec3::zero(), Vec3::new(1.0, 0.0, 0.0)),
            true,
        );
        let b = edge(
            NurbsCurve::line(Vec3::zero(), Vec3::new(-1.0, 0.0, 0.0)),
            false,
        );
        let report = nurbs_edge_continuity_check(&a, &b, 1e-9, 1e-6, 1e-9).unwrap();
        approx(report.position_gap, 0.0, 1e-12);
        approx(report.tangent_angle_deg, 0.0, 1e-9);
        assert!(report.g0);
        assert!(report.g1);
        // Without the reversal the junction is a 180-degree fold.
        let a_forward = edge(
            NurbsCurve::line(Vec3::zero(), Vec3::new(1.0, 0.0, 0.0)),
            false,
        );
        let folded = nurbs_edge_continuity_check(&a_forward, &b, 1e-9, 1e-6, 1e-9).unwrap();
        approx(folded.tangent_angle_deg, 180.0, 1e-9);
        assert!(!folded.g1);
    }

    #[test]
    fn edge_continuity_detects_curvature_mismatch() {
        let arc = NurbsCurve::arc_on_plane(Plane::xy(), 1.0, 0.0, 90.0).unwrap();
        // The arc ends at (0, 1, 0) with tangent -X; the line continues -X.
        let line = NurbsCurve::line(
            Vec3::new(0.0, 1.0, 0.0),
            Vec3::new(-1.0, 1.0, 0.0),
        );
        let report = nurbs_edge_continuity_check(
            &edge(arc, false),
            &edge(line, false),
            1e-9,
            1e-6,
            1e-3,
        )
        .unwrap();
        assert!(report.g0);
        assert!(report.g1);
        assert!(!report.g2);
        approx(report.curvature_gap, 1.0, 1e-9);
        assert!(nurbs_edge_continuity_check(
            &edge(NurbsCurve::line(Vec3::zero(), Vec3::unit_x()), false),
            &edge(NurbsCurve::line(Vec3::zero(), Vec3::unit_x()), false),
            -1.0,
            1.0,
            1.0,
        )
        .is_err());
    }

    // -- B-Rep show edges --------------------------------------------------

    #[test]
    fn brep_show_edges_box() {
        let solid = BrepSolid::box_solid(Vec3::zero(), 2.0, 2.0, 2.0);
        let edges = nurbs_brep_show_edges(&solid, 5);
        // Six faces with four boundary edges each.
        assert_eq!(edges.len(), 24);
        for polyline in &edges {
            assert_eq!(polyline.len(), 5);
            for point in polyline {
                assert!(point.x.abs() <= 1.0 + 1e-9);
                assert!(point.y.abs() <= 1.0 + 1e-9);
                assert!(point.z.abs() <= 1.0 + 1e-9);
                let on_boundary = (point.x.abs() - 1.0).abs() < 1e-9
                    || (point.y.abs() - 1.0).abs() < 1e-9
                    || (point.z.abs() - 1.0).abs() < 1e-9;
                assert!(on_boundary, "point {point:?} is not on the box boundary");
            }
        }
        // Sample count is clamped to at least two points.
        let clamped = nurbs_brep_show_edges(&solid, 1);
        assert!(clamped.iter().all(|polyline| polyline.len() == 2));
    }

    #[test]
    fn brep_show_edges_untrimmed_fallback() {
        let face = BrepFace {
            surface: NurbsSurface::plane(Plane::xy(), 2.0, 2.0),
            loops: Vec::new(),
            reversed: false,
            uv_loops: Vec::new(),
        };
        let solid = BrepSolid {
            name: "open".to_string(),
            faces: vec![face],
            closed: false,
        };
        let edges = nurbs_brep_show_edges(&solid, 3);
        assert_eq!(edges.len(), 4);
        for polyline in &edges {
            assert_eq!(polyline.len(), 3);
            for point in polyline {
                approx(point.z, 0.0, 1e-12);
            }
        }
    }

    // -- point deviation ---------------------------------------------------

    #[test]
    fn point_deviation_on_plane() {
        let plane = NurbsSurface::plane(Plane::xy(), 4.0, 4.0);
        let points = [
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(1.0, 1.0, 0.0),
            Vec3::new(0.0, 0.0, 3.0),
        ];
        let stats = nurbs_point_deviation(&points, &plane).unwrap();
        assert_eq!(stats.per_sample.len(), 3);
        approx(stats.per_sample[0], 0.0, 1e-9);
        approx(stats.per_sample[1], 0.0, 1e-9);
        approx(stats.per_sample[2], 3.0, 1e-6);
        approx(stats.max, 3.0, 1e-6);
        approx(stats.mean, 1.0, 1e-6);
        approx(stats.rms, (3.0_f64).sqrt(), 1e-6);
        assert!(nurbs_point_deviation(&[Vec3::new(f64::NAN, 0.0, 0.0)], &plane).is_err());
    }

    #[test]
    fn point_deviation_empty_is_zero() {
        let plane = NurbsSurface::plane(Plane::xy(), 1.0, 1.0);
        let stats = nurbs_point_deviation(&[], &plane).unwrap();
        assert!(stats.per_sample.is_empty());
        approx(stats.max, 0.0, 1e-12);
        approx(stats.mean, 0.0, 1e-12);
        approx(stats.rms, 0.0, 1e-12);
    }

    // -- curve deviation ---------------------------------------------------

    #[test]
    fn crv_deviation_identical_curves_is_zero() {
        let circle = NurbsCurve::circle(Plane::xy(), 2.0);
        let deviation = nurbs_crv_deviation(&circle, &circle, 16).unwrap();
        approx(deviation.max_a_to_b, 0.0, 1e-6);
        approx(deviation.max_b_to_a, 0.0, 1e-6);
        approx(deviation.max, 0.0, 1e-6);
        approx(deviation.mean, 0.0, 1e-6);
        assert_eq!(deviation.per_sample_a_to_b.len(), 16);
        assert_eq!(deviation.per_sample_b_to_a.len(), 16);
    }

    #[test]
    fn crv_deviation_parallel_lines() {
        let a = NurbsCurve::line(Vec3::zero(), Vec3::new(10.0, 0.0, 0.0));
        let b = NurbsCurve::line(
            Vec3::new(0.0, 2.0, 0.0),
            Vec3::new(10.0, 2.0, 0.0),
        );
        let deviation = nurbs_crv_deviation(&a, &b, 9).unwrap();
        approx(deviation.max_a_to_b, 2.0, 1e-9);
        approx(deviation.max_b_to_a, 2.0, 1e-9);
        approx(deviation.max, 2.0, 1e-9);
        approx(deviation.mean, 2.0, 1e-9);
        approx(deviation.rms, 2.0, 1e-9);
    }

    #[test]
    fn crv_deviation_arc_vs_chord() {
        let arc = NurbsCurve::arc_on_plane(Plane::xy(), 1.0, 0.0, 180.0).unwrap();
        let chord = NurbsCurve::line(
            Vec3::new(1.0, 0.0, 0.0),
            Vec3::new(-1.0, 0.0, 0.0),
        );
        let deviation = nurbs_crv_deviation(&arc, &chord, 33).unwrap();
        // The sagitta of the unit semicircle over its diameter is 1.
        approx(deviation.max_a_to_b, 1.0, 1e-3);
        approx(deviation.max, 1.0, 1e-3);
        assert!(nurbs_crv_deviation(&arc, &chord, 33).unwrap().max > 0.99);
    }
}
