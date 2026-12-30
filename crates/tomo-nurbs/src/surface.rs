//! Rational tensor-product NURBS surfaces.
//!
//! Control points are stored row-major with index `iu * num_v + iv`, so
//! `control_points.len() == num_u * num_v`.  Evaluation is performed in
//! homogeneous coordinates using the frozen [`crate::basis`] API, which
//! gives exact partial derivatives and therefore an analytic unit normal.

use crate::basis::{basis_funs, clamped_uniform_knots, ders_basis_funs, validate_knots};
use crate::curve::{ControlPoint, NurbsCurve};
use crate::{NurbsError, NurbsResult};
use tomo_geom::{Curve, CurveKind, Plane, TriMesh, Vec3};
use serde::{Deserialize, Serialize};

/// A rational B-spline surface.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NurbsSurface {
    pub degree_u: usize,
    pub degree_v: usize,
    pub knots_u: Vec<f64>,
    pub knots_v: Vec<f64>,
    pub num_u: usize,
    pub num_v: usize,
    pub control_points: Vec<ControlPoint>,
}

fn domain_of(knots: &[f64], degree: usize, num_ctrl: usize) -> (f64, f64) {
    if knots.is_empty() || num_ctrl == 0 {
        return (0.0, 0.0);
    }
    let start = knots[degree.min(knots.len() - 1)];
    let end = knots[num_ctrl.min(knots.len() - 1)];
    (start, end)
}

fn clamp_domain(u: f64, knots: &[f64], degree: usize, num_ctrl: usize) -> f64 {
    let (start, end) = domain_of(knots, degree, num_ctrl);
    if end > start && start.is_finite() && end.is_finite() {
        u.clamp(start, end)
    } else {
        start
    }
}

/// Span index computed directly from the knot vector.  This is the
/// standard `[knots[i], knots[i+1])` search, special-casing the domain
/// end to the last span.
fn span_of(num_ctrl: usize, degree: usize, u: f64, knots: &[f64]) -> usize {
    if num_ctrl == 0 || knots.len() < 2 {
        return 0;
    }
    let last = num_ctrl - 1;
    if degree >= num_ctrl {
        return last;
    }
    let domain_end = knots[num_ctrl.min(knots.len() - 1)];
    if u >= domain_end {
        return last;
    }
    let domain_start = knots[degree.min(knots.len() - 1)];
    if u <= domain_start {
        return degree;
    }
    for span in degree..num_ctrl {
        if span + 1 >= knots.len() {
            break;
        }
        if u < knots[span + 1] {
            return span;
        }
    }
    last
}

fn der_row(ders: &[Vec<f64>], which: usize, degree: usize) -> Vec<f64> {
    if which < ders.len() && !ders[which].is_empty() {
        let mut row = ders[which].clone();
        row.resize(degree + 1, 0.0);
        row.truncate(degree + 1);
        row
    } else {
        vec![0.0; degree + 1]
    }
}

fn homogeneous(cp: &ControlPoint) -> [f64; 4] {
    [
        cp.pos.x * cp.weight,
        cp.pos.y * cp.weight,
        cp.pos.z * cp.weight,
        cp.weight,
    ]
}

fn from_homogeneous(h: [f64; 4]) -> ControlPoint {
    if h[3].is_finite() && h[3].abs() > 1e-300 {
        ControlPoint {
            pos: Vec3::new(h[0] / h[3], h[1] / h[3], h[2] / h[3]),
            weight: h[3],
        }
    } else {
        ControlPoint {
            pos: Vec3::new(h[0], h[1], h[2]),
            weight: 1.0,
        }
    }
}

fn basis_at(num_ctrl: usize, degree: usize, knots: &[f64], u: f64) -> Vec<f64> {
    let mut out = vec![0.0; num_ctrl];
    if num_ctrl == 0 || knots.is_empty() {
        return out;
    }
    let uc = clamp_domain(u, knots, degree, num_ctrl);
    let span = span_of(num_ctrl, degree, uc, knots);
    let values = basis_funs(span, uc, degree, knots);
    let first = span.saturating_sub(degree);
    for (offset, value) in values.iter().enumerate() {
        let index = first + offset;
        if index < num_ctrl {
            out[index] = *value;
        }
    }
    out
}

fn greville_points(knots: &[f64], degree: usize, num_ctrl: usize) -> Vec<f64> {
    if num_ctrl == 0 || knots.is_empty() {
        return Vec::new();
    }
    if degree == 0 {
        return (0..num_ctrl)
            .map(|i| knots[i.min(knots.len() - 1)])
            .collect();
    }
    (0..num_ctrl)
        .map(|i| {
            let mut sum = 0.0;
            for k in 1..=degree {
                sum += knots[(i + k).min(knots.len() - 1)];
            }
            sum / degree as f64
        })
        .collect()
}

/// Solves `matrix * x = rhs` (multiple right-hand sides) by Gauss-Jordan
/// elimination with partial pivoting.  Returns `None` when singular.
fn solve_linear_system(matrix: &[Vec<f64>], rhs: &[Vec<f64>]) -> Option<Vec<Vec<f64>>> {
    let n = matrix.len();
    if n == 0 || rhs.len() != n || matrix.iter().any(|row| row.len() != n) {
        return None;
    }
    let m = rhs[0].len();
    if rhs.iter().any(|row| row.len() != m) {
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
            let candidate = aug[row][col].abs();
            if candidate > pivot_abs {
                pivot_abs = candidate;
                pivot_row = row;
            }
        }
        if pivot_abs < 1e-12 || !pivot_abs.is_finite() {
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
                    let value = aug[col][j] * factor;
                    aug[row][j] -= value;
                }
            }
        }
    }
    Some(aug.iter().map(|row| row[n..].to_vec()).collect())
}

fn curve_homogeneous_at(curve: &NurbsCurve, u: f64) -> [f64; 4] {
    if curve.control_points.is_empty() {
        return [0.0, 0.0, 0.0, 1.0];
    }
    let num = curve.control_points.len();
    let degree = curve.degree;
    let uc = clamp_domain(u, &curve.knots, degree, num);
    let span = span_of(num, degree, uc, &curve.knots);
    let ders = ders_basis_funs(span, uc, degree, 0, &curve.knots);
    let values = der_row(&ders, 0, degree);
    let first = span.saturating_sub(degree);
    let mut acc = [0.0f64; 4];
    for (offset, value) in values.iter().enumerate() {
        let index = first + offset;
        if index < num {
            let h = homogeneous(&curve.control_points[index]);
            for c in 0..4 {
                acc[c] += value * h[c];
            }
        }
    }
    acc
}

fn normalize_curve(curve: &NurbsCurve) -> NurbsCurve {
    let (start, end) = domain_of(&curve.knots, curve.degree, curve.control_points.len());
    if !(end > start) || !start.is_finite() || !end.is_finite() {
        return curve.clone();
    }
    let span = end - start;
    let knots = curve
        .knots
        .iter()
        .map(|k| ((k - start) / span).clamp(0.0, 1.0))
        .collect();
    NurbsCurve {
        degree: curve.degree,
        knots,
        control_points: curve.control_points.clone(),
        closed: curve.closed,
    }
}

fn knot_multiplicity(knots: &[f64], value: f64) -> usize {
    knots.iter().filter(|k| (**k - value).abs() <= 1e-10).count()
}

fn unique_knot_values(knots: &[f64]) -> Vec<f64> {
    let mut values: Vec<f64> = Vec::new();
    for knot in knots {
        match values.last() {
            Some(last) if (*knot - *last).abs() <= 1e-10 => {}
            _ => values.push(*knot),
        }
    }
    values
}

fn bezier_elevate_segment(points: &[[f64; 4]]) -> Vec<[f64; 4]> {
    if points.is_empty() {
        return Vec::new();
    }
    let degree = points.len() - 1;
    let mut elevated = Vec::with_capacity(points.len() + 1);
    elevated.push(points[0]);
    for i in 1..points.len() {
        let alpha = i as f64 / (degree + 1) as f64;
        let mut blended = [0.0f64; 4];
        for c in 0..4 {
            blended[c] = alpha * points[i - 1][c] + (1.0 - alpha) * points[i][c];
        }
        elevated.push(blended);
    }
    elevated.push(points[degree]);
    elevated
}

/// Raises the degree of a curve by extracting its Bezier segments
/// (inserting interior knots to full multiplicity with the frozen
/// `insert_knot`), elevating each segment, and reassembling.  Falls back
/// to the input curve if any step is not applicable.
fn elevate_curve(curve: NurbsCurve, target_degree: usize) -> NurbsCurve {
    let mut current = curve;
    while current.degree < target_degree {
        let degree = current.degree;
        let num = current.control_points.len();
        if num == 0 || degree >= num {
            break;
        }
        let (dom_start, dom_end) = domain_of(&current.knots, degree, num);
        let interiors: Vec<f64> = unique_knot_values(&current.knots)
            .into_iter()
            .filter(|v| *v > dom_start + 1e-12 && *v < dom_end - 1e-12)
            .collect();
        let mut feasible = true;
        for value in &interiors {
            while knot_multiplicity(&current.knots, *value) < degree {
                match current.insert_knot(*value) {
                    Ok(inserted) => current = inserted,
                    Err(_) => {
                        feasible = false;
                        break;
                    }
                }
            }
            if !feasible {
                break;
            }
        }
        if !feasible
            || interiors
                .iter()
                .any(|v| knot_multiplicity(&current.knots, *v) != degree)
        {
            break;
        }
        let distinct = unique_knot_values(&current.knots);
        if distinct.len() < 2 {
            break;
        }
        let spans = distinct.len() - 1;
        if current.control_points.len() != spans * degree + 1 {
            break;
        }
        let homogeneous_points: Vec<[f64; 4]> = current
            .control_points
            .iter()
            .map(homogeneous)
            .collect();
        let mut new_homogeneous: Vec<[f64; 4]> = Vec::new();
        for segment in 0..spans {
            let start = segment * degree;
            let elevated =
                bezier_elevate_segment(&homogeneous_points[start..start + degree + 1]);
            if segment == 0 {
                new_homogeneous.extend_from_slice(&elevated);
            } else {
                new_homogeneous.extend_from_slice(&elevated[1..]);
            }
        }
        let mut new_knots: Vec<f64> = Vec::new();
        for (index, value) in distinct.iter().enumerate() {
            let multiplicity = if index == 0 || index + 1 == distinct.len() {
                degree + 2
            } else {
                degree + 1
            };
            for _ in 0..multiplicity {
                new_knots.push(*value);
            }
        }
        current = NurbsCurve {
            degree: degree + 1,
            knots: new_knots,
            control_points: new_homogeneous.iter().map(|h| from_homogeneous(*h)).collect(),
            closed: current.closed,
        };
    }
    current
}

/// Brings sections to domain `[0, 1]`, a common degree and a common
/// (union) knot vector with full insertion, so every returned curve has
/// the same number of control points.  Falls back to Greville-point
/// interpolation on a common knot vector if insertion cannot unify them.
fn unify_sections(sections: &[NurbsCurve]) -> Vec<NurbsCurve> {
    if sections.is_empty() {
        return Vec::new();
    }
    let normalized: Vec<NurbsCurve> = sections.iter().map(normalize_curve).collect();
    let max_degree = normalized.iter().map(|c| c.degree).max().unwrap_or(1);
    let elevated: Vec<NurbsCurve> = normalized
        .into_iter()
        .map(|c| elevate_curve(c, max_degree))
        .collect();

    let mut distinct: Vec<f64> = Vec::new();
    for curve in &elevated {
        for value in unique_knot_values(&curve.knots) {
            if distinct.iter().all(|v: &f64| (v - value).abs() > 1e-10) {
                distinct.push(value);
            }
        }
    }
    distinct.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    if distinct.is_empty() {
        distinct = vec![0.0, 1.0];
    }

    let mut multiplicities: Vec<usize> = distinct
        .iter()
        .map(|value| {
            elevated
                .iter()
                .map(|curve| knot_multiplicity(&curve.knots, *value))
                .max()
                .unwrap_or(1)
        })
        .collect();
    if let Some(first) = multiplicities.first_mut() {
        *first = (*first).max(max_degree + 1);
    }
    if let Some(last) = multiplicities.last_mut() {
        *last = (*last).max(max_degree + 1);
    }
    let mut target_knots: Vec<f64> = Vec::new();
    for (value, count) in distinct.iter().zip(multiplicities.iter()) {
        for _ in 0..*count {
            target_knots.push(*value);
        }
    }

    let mut inserted: Vec<NurbsCurve> = Vec::with_capacity(elevated.len());
    for curve in &elevated {
        let mut current = curve.clone();
        for (value, count) in distinct.iter().zip(multiplicities.iter()) {
            if *value > 1e-12 && *value < 1.0 - 1e-12 {
                let mut guard = 0usize;
                while knot_multiplicity(&current.knots, *value) < *count && guard < 64 {
                    match current.insert_knot(*value) {
                        Ok(next) => current = next,
                        Err(_) => break,
                    }
                    guard += 1;
                }
            }
        }
        inserted.push(current);
    }

    let unified = !inserted.is_empty()
        && inserted.iter().all(|c| {
            c.degree == max_degree
                && c.control_points.len() == inserted[0].control_points.len()
                && c.knots.len() == inserted[0].knots.len()
                && c.knots
                    .iter()
                    .zip(inserted[0].knots.iter())
                    .all(|(a, b)| (a - b).abs() <= 1e-9)
        });
    if unified {
        return inserted;
    }

    // Fallback: interpolate every (elevated) section, in homogeneous
    // coordinates, at the Greville points of the common knot vector.
    let common_knots = if target_knots.len() > max_degree + 1 {
        target_knots
    } else {
        let num = elevated
            .iter()
            .map(|c| c.control_points.len())
            .max()
            .unwrap_or(2);
        clamped_uniform_knots(num.max(max_degree + 1), max_degree)
    };
    let num_common = common_knots.len().saturating_sub(max_degree + 1);
    if num_common == 0 {
        return elevated;
    }
    let greville = greville_points(&common_knots, max_degree, num_common);
    let matrix: Vec<Vec<f64>> = greville
        .iter()
        .map(|g| basis_at(num_common, max_degree, &common_knots, *g))
        .collect();
    elevated
        .into_iter()
        .map(|curve| {
            let rhs: Vec<Vec<f64>> = greville
                .iter()
                .map(|g| curve_homogeneous_at(&curve, *g).to_vec())
                .collect();
            let control_points = match solve_linear_system(&matrix, &rhs) {
                Some(solved) => solved
                    .iter()
                    .map(|row| from_homogeneous([row[0], row[1], row[2], row[3]]))
                    .collect(),
                None => greville
                    .iter()
                    .map(|g| from_homogeneous(curve_homogeneous_at(&curve, *g)))
                    .collect(),
            };
            NurbsCurve {
                degree: max_degree,
                knots: common_knots.clone(),
                control_points,
                closed: curve.closed,
            }
        })
        .collect()
}

fn orthonormal_basis(axis_in: Vec3) -> (Vec3, Vec3, Vec3) {
    let mut axis = axis_in.normalize();
    if axis == Vec3::zero() {
        axis = Vec3::unit_z();
    }
    let candidates = [Vec3::unit_x(), Vec3::unit_y(), Vec3::unit_z()];
    let mut best = Vec3::unit_x();
    let mut best_dot = f64::INFINITY;
    for candidate in candidates {
        let dot = candidate.dot(axis).abs();
        if dot < best_dot {
            best_dot = dot;
            best = candidate;
        }
    }
    let mut e1 = best.sub(axis.scale(best.dot(axis))).normalize();
    if e1 == Vec3::zero() {
        e1 = axis.cross(Vec3::unit_x()).normalize();
    }
    if e1 == Vec3::zero() {
        e1 = axis.cross(Vec3::unit_y()).normalize();
    }
    let e2 = axis.cross(e1);
    (axis, e1, e2)
}

fn revolve_point(
    point: Vec3,
    origin: Vec3,
    axis: Vec3,
    e1: Vec3,
    e2: Vec3,
    theta: f64,
    radial_scale: f64,
) -> Vec3 {
    let relative = point.sub(origin);
    let axial = relative.dot(axis);
    let radial_x = relative.dot(e1);
    let radial_y = relative.dot(e2);
    let (sin, cos) = theta.sin_cos();
    let rotated_x = radial_x * cos - radial_y * sin;
    let rotated_y = radial_x * sin + radial_y * cos;
    origin
        .add(axis.scale(axial))
        .add(e1.scale(rotated_x * radial_scale))
        .add(e2.scale(rotated_y * radial_scale))
}

fn surface_invalid(message: impl Into<String>) -> NurbsError {
    NurbsError::Invalid(message.into())
}

#[allow(dead_code)]
fn finite_vec(v: Vec3) -> bool {
    v.x.is_finite() && v.y.is_finite() && v.z.is_finite()
}

#[allow(dead_code)]
fn control_point_finite(cp: &ControlPoint) -> bool {
    finite_vec(cp.pos) && cp.weight.is_finite() && cp.weight > 0.0
}

/// Point on `curve` at fraction `t` of its own domain.
fn curve_point_at_fraction(curve: &NurbsCurve, t: f64) -> Vec3 {
    let (start, end) = curve.domain();
    if !(end > start) {
        return curve.evaluate(start);
    }
    curve.evaluate(start + (end - start) * t.clamp(0.0, 1.0))
}

/// Derivative with respect to the normalized fraction `t` (so a curve
/// reparameterized to `[0, 1]` has the same fraction-derivative).
fn curve_derivative_at_fraction(curve: &NurbsCurve, t: f64) -> Vec3 {
    let (start, end) = curve.domain();
    if !(end > start) {
        return Vec3::zero();
    }
    curve
        .derivative(start + (end - start) * t.clamp(0.0, 1.0))
        .scale(end - start)
}

#[allow(dead_code)]
fn binomial(n: usize, k: usize) -> f64 {
    if k > n {
        return 0.0;
    }
    let k = k.min(n - k);
    let mut result = 1.0f64;
    for i in 0..k {
        result *= (n - i) as f64;
        result /= (i + 1) as f64;
    }
    result
}

/// Averaged (interpolatory) knot vector for parameters `params`.
fn averaged_knots(params: &[f64], degree: usize) -> Vec<f64> {
    let n = params.len();
    if n == 0 {
        return vec![0.0, 1.0];
    }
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
            let mut sum = 0.0;
            for p in params.iter().skip(start).take(degree) {
                sum += p;
            }
            knots[idx] = sum / degree as f64;
        }
    }
    knots
}

/// Interpolating curve through `points` at uniform parameters.
#[allow(dead_code)]
fn interpolate_curve_through_points(points: &[Vec3]) -> NurbsResult<NurbsCurve> {
    if points.len() < 2 {
        return Err(surface_invalid("cannot interpolate fewer than two points"));
    }
    if points.iter().any(|p| !finite_vec(*p)) {
        return Err(surface_invalid("interpolation points must be finite"));
    }
    let degree = (points.len() - 1).min(3).max(1);
    let params: Vec<f64> = (0..points.len())
        .map(|i| i as f64 / (points.len() - 1) as f64)
        .collect();
    let knots = averaged_knots(&params, degree);
    let matrix: Vec<Vec<f64>> = params
        .iter()
        .map(|t| basis_at(points.len(), degree, &knots, *t))
        .collect();
    let rhs: Vec<Vec<f64>> = points.iter().map(|p| vec![p.x, p.y, p.z]).collect();
    let control_points = match solve_linear_system(&matrix, &rhs) {
        Some(rows) => rows
            .iter()
            .map(|r| ControlPoint {
                pos: Vec3::new(r[0], r[1], r[2]),
                weight: 1.0,
            })
            .collect(),
        None => points
            .iter()
            .map(|p| ControlPoint {
                pos: *p,
                weight: 1.0,
            })
            .collect(),
    };
    Ok(NurbsCurve {
        degree,
        knots,
        control_points,
        closed: false,
    })
}

/// Union of knot values from several `[0, 1]` knot vectors, expressed
/// at `degree`: endpoints get multiplicity `degree + 1`, interior
/// values get the largest multiplicity they have in any source
/// (capped at `degree`).
#[allow(dead_code)]
fn union_knots(sources: &[(Vec<f64>, usize)], degree: usize) -> Vec<f64> {
    let degree = degree.max(1);
    let mut values: Vec<f64> = Vec::new();
    for (knots, _) in sources {
        for knot in knots {
            if !knot.is_finite() {
                continue;
            }
            let value = knot.clamp(0.0, 1.0);
            if values.iter().all(|v: &f64| (v - value).abs() > 1e-9) {
                values.push(value);
            }
        }
    }
    values.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    if values.is_empty() {
        values = vec![0.0, 1.0];
    }
    if values[0] > 1e-9 {
        values.insert(0, 0.0);
    }
    if *values.last().unwrap() < 1.0 - 1e-9 {
        values.push(1.0);
    }
    let mut out = Vec::new();
    for value in &values {
        let multiplicity = if *value <= 1e-9 || *value >= 1.0 - 1e-9 {
            degree + 1
        } else {
            sources
                .iter()
                .map(|(knots, _)| {
                    knots
                        .iter()
                        .filter(|k| ((*k).clamp(0.0, 1.0) - value).abs() <= 1e-9)
                        .count()
                })
                .max()
                .unwrap_or(1)
                .clamp(1, degree)
        };
        for _ in 0..multiplicity {
            out.push(*value);
        }
    }
    out
}

/// Tensor-product B-spline surface interpolating `samples[iu][iv]` at
/// the Greville points of the given knot vectors (unit weights).
fn tensor_interpolate_samples(
    samples: &[Vec<Vec3>],
    degree_u: usize,
    degree_v: usize,
    knots_u: &[f64],
    knots_v: &[f64],
) -> NurbsSurface {
    let num_u = knots_u.len().saturating_sub(degree_u + 1);
    let num_v = knots_v.len().saturating_sub(degree_v + 1);
    if num_u == 0 || num_v == 0 || samples.len() != num_u {
        return NurbsSurface::plane(Plane::xy(), 1.0, 1.0);
    }
    let greville_u = greville_points(knots_u, degree_u, num_u);
    let greville_v = greville_points(knots_v, degree_v, num_v);
    let matrix_u: Vec<Vec<f64>> = greville_u
        .iter()
        .map(|g| basis_at(num_u, degree_u, knots_u, *g))
        .collect();
    let matrix_v: Vec<Vec<f64>> = greville_v
        .iter()
        .map(|g| basis_at(num_v, degree_v, knots_v, *g))
        .collect();
    let rhs_u: Vec<Vec<f64>> = (0..num_u)
        .map(|iu| {
            let mut row = Vec::with_capacity(num_v * 3);
            for p in &samples[iu] {
                row.extend_from_slice(&[p.x, p.y, p.z]);
            }
            row
        })
        .collect();
    let control_points = match solve_linear_system(&matrix_u, &rhs_u) {
        Some(q) => {
            let rhs_v: Vec<Vec<f64>> = (0..num_v)
                .map(|iv| {
                    let mut row = Vec::with_capacity(num_u * 3);
                    for iu in 0..num_u {
                        row.extend_from_slice(&[q[iu][iv * 3], q[iu][iv * 3 + 1], q[iu][iv * 3 + 2]]);
                    }
                    row
                })
                .collect();
            match solve_linear_system(&matrix_v, &rhs_v) {
                Some(p) => {
                    let mut cps = Vec::with_capacity(num_u * num_v);
                    for iu in 0..num_u {
                        for iv in 0..num_v {
                            let row = &p[iv];
                            cps.push(ControlPoint {
                                pos: Vec3::new(row[iu * 3], row[iu * 3 + 1], row[iu * 3 + 2]),
                                weight: 1.0,
                            });
                        }
                    }
                    cps
                }
                None => samples_to_control_points(samples, num_u, num_v),
            }
        }
        None => samples_to_control_points(samples, num_u, num_v),
    };
    NurbsSurface {
        degree_u,
        degree_v,
        knots_u: knots_u.to_vec(),
        knots_v: knots_v.to_vec(),
        num_u,
        num_v,
        control_points,
    }
}

/// Converts power-basis coefficients `c[0] + c[1] s + ...` to the
/// control points of the single-segment Bezier curve of the same
/// degree representing that polynomial.
#[allow(dead_code)]
fn power_to_bezier_points(coeffs: &[Vec3]) -> Vec<Vec3> {
    if coeffs.is_empty() {
        return vec![Vec3::zero()];
    }
    let degree = coeffs.len() - 1;
    (0..=degree)
        .map(|i| {
            let mut sum = Vec3::zero();
            for k in 0..=i {
                let factor = binomial(i, k) / binomial(degree, k);
                sum = sum.add(coeffs[k].scale(factor));
            }
            sum
        })
        .collect()
}

#[allow(dead_code)]
struct EdgeInfo {
    point: Vec3,
    /// Derivative pointing out of the surface across this edge.
    cross_out: Vec3,
    /// Second derivative along the cross-boundary parameter.
    cross_second: Vec3,
    normal: Vec3,
    tangent: Vec3,
}

/// Boundary point and cross-boundary derivatives of `srf` on `edge`
/// (`0=u_min, 1=u_max, 2=v_min, 3=v_max`) at fraction `t` along the edge.
fn edge_info(srf: &NurbsSurface, edge: usize, t: f64) -> NurbsResult<EdgeInfo> {
    if edge > 3 {
        return Err(surface_invalid(format!(
            "edge index {edge} out of range (expected 0..=3)"
        )));
    }
    let (u0, u1) = srf.domain_u();
    let (v0, v1) = srf.domain_v();
    let tc = t.clamp(0.0, 1.0);
    let (u, v) = match edge {
        0 => (u0, v0 + (v1 - v0) * tc),
        1 => (u1, v0 + (v1 - v0) * tc),
        2 => (u0 + (u1 - u0) * tc, v0),
        _ => (u0 + (u1 - u0) * tc, v1),
    };
    let (point, su, sv, suu, svv) = srf.second_derivatives(u, v);
    let (cross_out, cross_second, tangent) = match edge {
        0 => (su.scale(-1.0), suu, sv),
        1 => (su, suu, sv),
        2 => (sv.scale(-1.0), svv, su),
        _ => (sv, svv, su),
    };
    Ok(EdgeInfo {
        point,
        cross_out,
        cross_second,
        normal: srf.normal(u, v),
        tangent,
    })
}

#[allow(dead_code)]
struct SweepFrame {
    origin: Vec3,
    end: Vec3,
    chord_len: f64,
    e0: Vec3,
    e1: Vec3,
    e2: Vec3,
}

/// Smooth frames along two rails at fractions `ts`: `e0` along the
/// rail chord, `e1` the component of the average rail tangent
/// perpendicular to the chord (sign-continuous), `e2 = e0 x e1`.
/// Pinched (`rail1 == rail2`) stations reuse the previous chord
/// direction, so no NaNs appear.
fn sweep_frames(rail1: &NurbsCurve, rail2: &NurbsCurve, ts: &[f64]) -> Vec<SweepFrame> {
    let mut initial_e0: Option<Vec3> = None;
    for &t in ts {
        let chord = curve_point_at_fraction(rail2, t)
            .sub(curve_point_at_fraction(rail1, t));
        if chord.length() > 1e-12 {
            initial_e0 = Some(chord.normalize());
            break;
        }
    }
    let mut frames = Vec::with_capacity(ts.len());
    let mut prev_e0: Option<Vec3> = None;
    let mut prev_e1: Option<Vec3> = None;
    let mut prev_t1 = Vec3::unit_x();
    let mut prev_t2 = Vec3::unit_x();
    let mut prev_tavg = Vec3::unit_x();
    for &t in ts {
        let p1 = curve_point_at_fraction(rail1, t);
        let p2 = curve_point_at_fraction(rail2, t);
        let chord = p2.sub(p1);
        let chord_len = chord.length();

        let mut t1 = curve_derivative_at_fraction(rail1, t).normalize();
        if t1 == Vec3::zero() {
            t1 = prev_t1;
        } else {
            prev_t1 = t1;
        }
        let mut t2 = curve_derivative_at_fraction(rail2, t).normalize();
        if t2 == Vec3::zero() {
            t2 = prev_t2;
        } else {
            prev_t2 = t2;
        }
        let mut tavg = t1.add(t2).normalize();
        if tavg == Vec3::zero() {
            tavg = if t1 != Vec3::zero() {
                t1
            } else if t2 != Vec3::zero() {
                t2
            } else {
                prev_tavg
            };
        }
        prev_tavg = tavg;

        let e0 = if chord_len > 1e-12 {
            chord.normalize()
        } else if let Some(prev) = prev_e0 {
            prev
        } else if let Some(init) = initial_e0 {
            init
        } else {
            orthonormal_basis(tavg).0
        };
        let mut e1 = tavg.sub(e0.scale(tavg.dot(e0))).normalize();
        if e1 == Vec3::zero() {
            if let Some(prev) = prev_e1 {
                e1 = prev.sub(e0.scale(prev.dot(e0))).normalize();
            }
            if e1 == Vec3::zero() {
                e1 = orthonormal_basis(e0).1;
            }
        }
        if let Some(prev) = prev_e1 {
            if e1.dot(prev) < 0.0 {
                e1 = e1.scale(-1.0);
            }
        }
        let e2 = e0.cross(e1);
        prev_e0 = Some(e0);
        prev_e1 = Some(e1);
        frames.push(SweepFrame {
            origin: p1,
            end: p2,
            chord_len,
            e0,
            e1,
            e2,
        });
    }
    frames
}

/// Smooth (Catmull-Rom in position, linear in weight) interpolation
/// of normalized profile coordinates across equally spaced stations.
fn interpolate_profile_coords(
    all: &[Vec<(f64, f64, f64, f64)>],
    t: f64,
) -> Vec<(f64, f64, f64, f64)> {
    if all.is_empty() {
        return vec![(0.0, 0.0, 0.0, 1.0), (1.0, 0.0, 0.0, 1.0)];
    }
    if all.len() == 1 {
        return all[0].clone();
    }
    let m = all.len();
    let x = t.clamp(0.0, 1.0) * (m - 1) as f64;
    let k = (x.floor() as usize).min(m - 2);
    let s = x - k as f64;
    let at = |offset: i32| -> &Vec<(f64, f64, f64, f64)> {
        let j = (k as i32 + offset).clamp(0, (m - 1) as i32) as usize;
        &all[j]
    };
    let (p0, p1, p2, p3) = (at(-1), at(0), at(1), at(2));
    (0..p1.len())
        .map(|i| {
            let (a0, b0, c0, _w0) = p0[i];
            let (a1, b1, c1, w1) = p1[i];
            let (a2, b2, c2, w2) = p2[i];
            let (a3, b3, c3, _w3) = p3[i];
            if m == 2 {
                (
                    a1 + (a2 - a1) * s,
                    b1 + (b2 - b1) * s,
                    c1 + (c2 - c1) * s,
                    w1 + (w2 - w1) * s,
                )
            } else {
                let s2 = s * s;
                let s3 = s2 * s;
                let catmull = |v0: f64, v1: f64, v2: f64, v3: f64| {
                    0.5 * ((2.0 * v1)
                        + (-v0 + v2) * s
                        + (2.0 * v0 - 5.0 * v1 + 4.0 * v2 - v3) * s2
                        + (-v0 + 3.0 * v1 - 3.0 * v2 + v3) * s3)
                };
                (
                    catmull(a0, a1, a2, a3),
                    catmull(b0, b1, b2, b3),
                    catmull(c0, c1, c2, c3),
                    w1 + (w2 - w1) * s,
                )
            }
        })
        .collect()
}

/// Closest pair of points on two (`[0, 1]`-parameterized) curves,
/// searched in a window around `(a0, b0)` and refined by damped
/// Gauss-Newton. Returns the midpoint of the closest pair.
fn closest_pair_on_curves(
    c1: &NurbsCurve,
    c2: &NurbsCurve,
    a0: f64,
    b0: f64,
    window_a: f64,
    window_b: f64,
) -> Vec3 {
    let pair_distance2 = |a: f64, b: f64| -> f64 {
        let d = curve_point_at_fraction(c1, a).sub(curve_point_at_fraction(c2, b));
        d.dot(d)
    };
    let mut a = a0.clamp(0.0, 1.0);
    let mut b = b0.clamp(0.0, 1.0);
    let mut best_d2 = f64::INFINITY;
    for ia in 0..=10 {
        let aa = (a - window_a + 2.0 * window_a * ia as f64 / 10.0).clamp(0.0, 1.0);
        for ib in 0..=10 {
            let bb = (b - window_b + 2.0 * window_b * ib as f64 / 10.0).clamp(0.0, 1.0);
            let d2 = pair_distance2(aa, bb);
            if d2 < best_d2 {
                best_d2 = d2;
                a = aa;
                b = bb;
            }
        }
    }
    for _ in 0..30 {
        let p1 = curve_point_at_fraction(c1, a);
        let p2 = curve_point_at_fraction(c2, b);
        let r = p1.sub(p2);
        let cur_d2 = r.dot(r);
        if cur_d2 < 1e-28 {
            break;
        }
        let d1 = curve_derivative_at_fraction(c1, a);
        let d2v = curve_derivative_at_fraction(c2, b);
        // J = [d1, -d2]; solve (J^T J + damping) delta = -J^T r.
        let h11 = d1.dot(d1);
        let h12 = -d1.dot(d2v);
        let h22 = d2v.dot(d2v);
        let trace = h11 + h22;
        if !trace.is_finite() || trace <= 0.0 {
            break;
        }
        let damp = 1e-10 * trace + 1e-300;
        let a11 = h11 + damp;
        let a22 = h22 + damp;
        let det = a11 * a22 - h12 * h12;
        if !det.is_finite() || det.abs() < 1e-300 {
            break;
        }
        let rhs1 = -d1.dot(r);
        let rhs2 = d2v.dot(r);
        let da = ((rhs1 * a22 - h12 * rhs2) / det).clamp(-0.2, 0.2);
        let db = ((a11 * rhs2 - rhs1 * h12) / det).clamp(-0.2, 0.2);
        if !da.is_finite() || !db.is_finite() {
            break;
        }
        let mut accepted = false;
        let mut scale = 1.0f64;
        for _ in 0..8 {
            let ca = (a + da * scale).clamp(0.0, 1.0);
            let cb = (b + db * scale).clamp(0.0, 1.0);
            if (ca - a).abs() + (cb - b).abs() > 0.0 && pair_distance2(ca, cb) < cur_d2 {
                a = ca;
                b = cb;
                accepted = true;
                break;
            }
            scale *= 0.5;
        }
        if !accepted {
            break;
        }
    }
    let p1 = curve_point_at_fraction(c1, a);
    let p2 = curve_point_at_fraction(c2, b);
    p1.add(p2).scale(0.5)
}

/// Reverses a curve's parametrization: control points reversed, knots
/// mirrored about the domain midpoint.  The image is unchanged.
fn reverse_curve(curve: &NurbsCurve) -> NurbsCurve {
    let (start, end) = curve.domain();
    let sum = start + end;
    NurbsCurve {
        degree: curve.degree,
        knots: curve.knots.iter().rev().map(|k| sum - k).collect(),
        control_points: curve.control_points.iter().rev().cloned().collect(),
        closed: curve.closed,
    }
}

/// Fraction in `[0, 1]` of `curve`'s own domain at which the curve
/// passes closest to `point`: a coarse uniform scan refined by ternary
/// search on the bracketing cell.
fn closest_fraction_to_point(curve: &NurbsCurve, point: Vec3) -> f64 {
    if curve.control_points.is_empty() {
        return 0.0;
    }
    let steps = 48usize;
    let distance2 = |t: f64| {
        let d = curve_point_at_fraction(curve, t).sub(point);
        d.dot(d)
    };
    let mut best_t = 0.0f64;
    let mut best_d2 = f64::INFINITY;
    for i in 0..=steps {
        let t = i as f64 / steps as f64;
        let d2 = distance2(t);
        if d2 < best_d2 {
            best_d2 = d2;
            best_t = t;
        }
    }
    let mut lo = (best_t - 1.0 / steps as f64).max(0.0);
    let mut hi = (best_t + 1.0 / steps as f64).min(1.0);
    for _ in 0..60 {
        if hi - lo < 1e-12 {
            break;
        }
        let m1 = lo + (hi - lo) / 3.0;
        let m2 = hi - (hi - lo) / 3.0;
        if distance2(m1) <= distance2(m2) {
            hi = m2;
        } else {
            lo = m1;
        }
    }
    (lo + hi) * 0.5
}

/// B-spline interpolation of `points` at `stations`, evaluated at
/// `evals`.  Falls back to piecewise-linear interpolation when the
/// collocation system is singular.
fn interp_at_stations(stations: &[f64], points: &[Vec3], evals: &[f64]) -> Vec<Vec3> {
    let n = stations.len();
    if n == 0 || points.len() != n {
        return vec![Vec3::zero(); evals.len()];
    }
    if n == 1 {
        return vec![points[0]; evals.len()];
    }
    let degree = 3.min(n - 1).max(1);
    let knots = averaged_knots(stations, degree);
    let linear_at = |e: f64| -> Vec3 {
        let ec = e.clamp(stations[0], stations[n - 1]);
        for i in 0..n - 1 {
            if ec <= stations[i + 1] || i + 2 == n {
                let span = stations[i + 1] - stations[i];
                let t = if span > 1e-12 {
                    ((ec - stations[i]) / span).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                return points[i].add(points[i + 1].sub(points[i]).scale(t));
            }
        }
        points[n - 1]
    };
    let matrix: Vec<Vec<f64>> = stations
        .iter()
        .map(|&s| basis_at(n, degree, &knots, s))
        .collect();
    let rhs: Vec<Vec<f64>> = points.iter().map(|p| vec![p.x, p.y, p.z]).collect();
    match solve_linear_system(&matrix, &rhs) {
        Some(control) => evals
            .iter()
            .map(|&e| {
                let row = basis_at(n, degree, &knots, e);
                let mut acc = Vec3::zero();
                for c in 0..n {
                    acc = acc.add(
                        Vec3::new(control[c][0], control[c][1], control[c][2]).scale(row[c]),
                    );
                }
                acc
            })
            .collect(),
        None => evals.iter().map(|&e| linear_at(e)).collect(),
    }
}

/// Boundary curve of `srf` along `edge` (`0=u_min, 1=u_max, 2=v_min,
/// 3=v_max`): the boundary row of the control net with the matching
/// knot vector, exact by the tensor-product property.
fn boundary_curve(srf: &NurbsSurface, edge: usize) -> NurbsCurve {
    let control_points: Vec<ControlPoint> = match edge {
        0 => (0..srf.num_v)
            .map(|iv| srf.control_points[srf.index(0, iv)])
            .collect(),
        1 => (0..srf.num_v)
            .map(|iv| srf.control_points[srf.index(srf.num_u - 1, iv)])
            .collect(),
        2 => (0..srf.num_u)
            .map(|iu| srf.control_points[srf.index(iu, 0)])
            .collect(),
        _ => (0..srf.num_u)
            .map(|iu| srf.control_points[srf.index(iu, srf.num_v - 1)])
            .collect(),
    };
    let (degree, knots) = if edge < 2 {
        (srf.degree_v, srf.knots_v.clone())
    } else {
        (srf.degree_u, srf.knots_u.clone())
    };
    NurbsCurve {
        degree,
        knots,
        control_points,
        closed: false,
    }
}

impl NurbsSurface {
    /// Builds a surface from degrees, knot vectors and a row-major
    /// control net with `num_u * num_v` entries.
    pub fn new(
        degree_u: usize,
        degree_v: usize,
        knots_u: Vec<f64>,
        knots_v: Vec<f64>,
        num_u: usize,
        num_v: usize,
        control_points: Vec<ControlPoint>,
    ) -> NurbsResult<Self> {
        if num_u == 0 || num_v == 0 {
            return Err(NurbsError::Invalid(
                "surface control net must be non-empty".to_string(),
            ));
        }
        if num_u.checked_mul(num_v) != Some(control_points.len()) {
            return Err(NurbsError::Invalid(format!(
                "control point count {} does not match grid {}x{}",
                control_points.len(),
                num_u,
                num_v
            )));
        }
        validate_knots(num_u, degree_u, &knots_u)?;
        validate_knots(num_v, degree_v, &knots_v)?;
        for cp in &control_points {
            if !cp.pos.x.is_finite() || !cp.pos.y.is_finite() || !cp.pos.z.is_finite() {
                return Err(NurbsError::Invalid(
                    "control point position must be finite".to_string(),
                ));
            }
            if !cp.weight.is_finite() || cp.weight <= 0.0 {
                return Err(NurbsError::Invalid(
                    "control point weight must be positive and finite".to_string(),
                ));
            }
        }
        Ok(Self {
            degree_u,
            degree_v,
            knots_u,
            knots_v,
            num_u,
            num_v,
            control_points,
        })
    }

    /// Alias for [`NurbsSurface::new`].
    pub fn from_control_points(
        degree_u: usize,
        degree_v: usize,
        knots_u: Vec<f64>,
        knots_v: Vec<f64>,
        control_points: Vec<ControlPoint>,
        num_u: usize,
        num_v: usize,
    ) -> NurbsResult<Self> {
        Self::new(
            degree_u, degree_v, knots_u, knots_v, num_u, num_v, control_points,
        )
    }

    fn index(&self, iu: usize, iv: usize) -> usize {
        iu * self.num_v + iv
    }

    pub fn domain_u(&self) -> (f64, f64) {
        domain_of(&self.knots_u, self.degree_u, self.num_u)
    }

    pub fn domain_v(&self) -> (f64, f64) {
        domain_of(&self.knots_v, self.degree_v, self.num_v)
    }

    fn partial_derivatives(&self, u: f64, v: f64) -> (Vec3, Vec3, Vec3) {
        if self.control_points.is_empty() || self.num_u == 0 || self.num_v == 0 {
            return (Vec3::zero(), Vec3::zero(), Vec3::zero());
        }
        let uc = clamp_domain(u, &self.knots_u, self.degree_u, self.num_u);
        let vc = clamp_domain(v, &self.knots_v, self.degree_v, self.num_v);
        let span_u = span_of(self.num_u, self.degree_u, uc, &self.knots_u);
        let span_v = span_of(self.num_v, self.degree_v, vc, &self.knots_v);
        let ders_u = ders_basis_funs(span_u, uc, self.degree_u, 1, &self.knots_u);
        let ders_v = ders_basis_funs(span_v, vc, self.degree_v, 1, &self.knots_v);
        let nu = der_row(&ders_u, 0, self.degree_u);
        let nud = der_row(&ders_u, 1, self.degree_u);
        let nv = der_row(&ders_v, 0, self.degree_v);
        let nvd = der_row(&ders_v, 1, self.degree_v);
        let first_u = span_u.saturating_sub(self.degree_u);
        let first_v = span_v.saturating_sub(self.degree_v);

        let mut a = Vec3::zero();
        let mut aw = 0.0f64;
        let mut a_u = Vec3::zero();
        let mut aw_u = 0.0f64;
        let mut a_v = Vec3::zero();
        let mut aw_v = 0.0f64;
        for ai in 0..=self.degree_u {
            let iu = first_u + ai;
            if iu >= self.num_u {
                break;
            }
            for bi in 0..=self.degree_v {
                let iv = first_v + bi;
                if iv >= self.num_v {
                    break;
                }
                let cp = &self.control_points[self.index(iu, iv)];
                let pw = Vec3::new(
                    cp.pos.x * cp.weight,
                    cp.pos.y * cp.weight,
                    cp.pos.z * cp.weight,
                );
                let basis = nu[ai] * nv[bi];
                a = a.add(pw.scale(basis));
                aw += basis * cp.weight;
                let basis_u = nud[ai] * nv[bi];
                a_u = a_u.add(pw.scale(basis_u));
                aw_u += basis_u * cp.weight;
                let basis_v = nu[ai] * nvd[bi];
                a_v = a_v.add(pw.scale(basis_v));
                aw_v += basis_v * cp.weight;
            }
        }
        if aw.abs() < 1e-300 || !aw.is_finite() {
            return (Vec3::zero(), Vec3::zero(), Vec3::zero());
        }
        let point = a.scale(1.0 / aw);
        let deriv_u = a_u.sub(point.scale(aw_u)).scale(1.0 / aw);
        let deriv_v = a_v.sub(point.scale(aw_v)).scale(1.0 / aw);
        (point, deriv_u, deriv_v)
    }

    /// Exact point and first partial derivatives `S, S_u, S_v`.
    pub fn derivatives(&self, u: f64, v: f64) -> (Vec3, Vec3, Vec3) {
        self.partial_derivatives(u, v)
    }

    /// Exact point, first partials and pure second partials
    /// `S, S_u, S_v, S_uu, S_vv` by the rational quotient rule
    /// applied twice (`A'' = S'' * W + 2 * S' * W' + S * W''` in
    /// each parameter), mirroring `partial_derivatives`.
    pub fn second_derivatives(&self, u: f64, v: f64) -> (Vec3, Vec3, Vec3, Vec3, Vec3) {
        let (p, su, sv, suu, svv, _) = self.second_derivatives_with_mixed(u, v);
        (p, su, sv, suu, svv)
    }

    /// Analytic rational surface jet (point, U, V, UU, VV, UV).
    pub fn second_derivatives_with_mixed(&self, u: f64, v: f64) -> (Vec3, Vec3, Vec3, Vec3, Vec3, Vec3) {
        if self.control_points.is_empty() || self.num_u == 0 || self.num_v == 0 {
            return (
                Vec3::zero(),
                Vec3::zero(),
                Vec3::zero(),
                Vec3::zero(),
                Vec3::zero(),
                Vec3::zero(),
            );
        }
        let uc = clamp_domain(u, &self.knots_u, self.degree_u, self.num_u);
        let vc = clamp_domain(v, &self.knots_v, self.degree_v, self.num_v);
        let span_u = span_of(self.num_u, self.degree_u, uc, &self.knots_u);
        let span_v = span_of(self.num_v, self.degree_v, vc, &self.knots_v);
        let ders_u = ders_basis_funs(span_u, uc, self.degree_u, 2, &self.knots_u);
        let ders_v = ders_basis_funs(span_v, vc, self.degree_v, 2, &self.knots_v);
        let nu = der_row(&ders_u, 0, self.degree_u);
        let nud = der_row(&ders_u, 1, self.degree_u);
        let nudd = der_row(&ders_u, 2, self.degree_u);
        let nv = der_row(&ders_v, 0, self.degree_v);
        let nvd = der_row(&ders_v, 1, self.degree_v);
        let nvdd = der_row(&ders_v, 2, self.degree_v);
        let first_u = span_u.saturating_sub(self.degree_u);
        let first_v = span_v.saturating_sub(self.degree_v);

        let mut a = Vec3::zero();
        let mut aw = 0.0f64;
        let mut a_u = Vec3::zero();
        let mut aw_u = 0.0f64;
        let mut a_uu = Vec3::zero();
        let mut aw_uu = 0.0f64;
        let mut a_v = Vec3::zero();
        let mut aw_v = 0.0f64;
        let mut a_vv = Vec3::zero();
        let mut aw_vv = 0.0f64;
        let mut a_uv = Vec3::zero();
        let mut aw_uv = 0.0f64;
        for ai in 0..=self.degree_u {
            let iu = first_u + ai;
            if iu >= self.num_u {
                break;
            }
            for bi in 0..=self.degree_v {
                let iv = first_v + bi;
                if iv >= self.num_v {
                    break;
                }
                let cp = &self.control_points[self.index(iu, iv)];
                let pw = Vec3::new(
                    cp.pos.x * cp.weight,
                    cp.pos.y * cp.weight,
                    cp.pos.z * cp.weight,
                );
                let basis = nu[ai] * nv[bi];
                a = a.add(pw.scale(basis));
                aw += basis * cp.weight;
                let basis_u = nud[ai] * nv[bi];
                a_u = a_u.add(pw.scale(basis_u));
                aw_u += basis_u * cp.weight;
                let basis_uu = nudd[ai] * nv[bi];
                a_uu = a_uu.add(pw.scale(basis_uu));
                aw_uu += basis_uu * cp.weight;
                let basis_v = nu[ai] * nvd[bi];
                a_v = a_v.add(pw.scale(basis_v));
                aw_v += basis_v * cp.weight;
                let basis_vv = nu[ai] * nvdd[bi];
                a_vv = a_vv.add(pw.scale(basis_vv));
                aw_vv += basis_vv * cp.weight;
                let basis_uv = nud[ai] * nvd[bi];
                a_uv = a_uv.add(pw.scale(basis_uv));
                aw_uv += basis_uv * cp.weight;
            }
        }
        if aw.abs() < 1e-300 || !aw.is_finite() {
            return (
                Vec3::zero(),
                Vec3::zero(),
                Vec3::zero(),
                Vec3::zero(),
                Vec3::zero(),
                Vec3::zero(),
            );
        }
        let point = a.scale(1.0 / aw);
        let deriv_u = a_u.sub(point.scale(aw_u)).scale(1.0 / aw);
        let deriv_v = a_v.sub(point.scale(aw_v)).scale(1.0 / aw);
        let second_uu =
            (a_uu - deriv_u.scale(2.0 * aw_u) - point.scale(aw_uu)).scale(1.0 / aw);
        let second_vv =
            (a_vv - deriv_v.scale(2.0 * aw_v) - point.scale(aw_vv)).scale(1.0 / aw);
        let second_uv =
            (a_uv - deriv_u.scale(aw_v) - deriv_v.scale(aw_u) - point.scale(aw_uv)).scale(1.0 / aw);
        (point, deriv_u, deriv_v, second_uu, second_vv, second_uv)
    }

    /// Exact rational surface point `S(u, v)`.
    pub fn evaluate(&self, u: f64, v: f64) -> Vec3 {
        self.partial_derivatives(u, v).0
    }

    /// Analytic unit normal `normalize(S_u x S_v)`.  At singular points
    /// (poles, apexes) nearby interior parameters are probed; a fully
    /// degenerate patch falls back to `+Z`.
    pub fn normal(&self, u: f64, v: f64) -> Vec3 {
        let (_, deriv_u, deriv_v) = self.partial_derivatives(u, v);
        let normal = deriv_u.cross(deriv_v).normalize();
        if normal != Vec3::zero() {
            return normal;
        }
        let (u0, u1) = self.domain_u();
        let (v0, v1) = self.domain_v();
        for (fu, fv) in [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75), (0.5, 0.5)] {
            let uu = u0 + (u1 - u0) * fu;
            let vv = v0 + (v1 - v0) * fv;
            let (_, su, sv) = self.partial_derivatives(uu, vv);
            let probed = su.cross(sv).normalize();
            if probed != Vec3::zero() {
                return probed;
            }
        }
        Vec3::unit_z()
    }

    pub fn move_control_point(
        &mut self,
        iu: usize,
        iv: usize,
        delta: Vec3,
    ) -> NurbsResult<()> {
        if iu >= self.num_u || iv >= self.num_v {
            return Err(NurbsError::Invalid(format!(
                "control point index ({iu}, {iv}) out of range for {}x{} grid",
                self.num_u, self.num_v
            )));
        }
        let index = self.index(iu, iv);
        self.control_points[index].pos = self.control_points[index].pos.add(delta);
        Ok(())
    }

    fn param_at(domain: (f64, f64), index: usize, count: usize) -> f64 {
        if count <= 1 {
            (domain.0 + domain.1) * 0.5
        } else {
            domain.0 + (domain.1 - domain.0) * index as f64 / (count - 1) as f64
        }
    }

    /// UV wireframe structure lines sampled from the exact surface.
    /// `u_lines` lines run in the `v` direction at constant `u`;
    /// `v_lines` lines run in the `u` direction at constant `v`.
    pub fn isocurves(
        &self,
        u_lines: usize,
        v_lines: usize,
        samples: usize,
    ) -> Vec<Curve> {
        let samples = samples.max(2);
        let mut curves = Vec::new();
        for i in 0..u_lines {
            let u = Self::param_at(self.domain_u(), i, u_lines);
            let points = (0..samples)
                .map(|j| {
                    let v = Self::param_at(self.domain_v(), j, samples);
                    self.evaluate(u, v)
                })
                .collect();
            curves.push(Curve {
                points,
                closed: false,
                kind: CurveKind::Nurbs,
            });
        }
        for j in 0..v_lines {
            let v = Self::param_at(self.domain_v(), j, v_lines);
            let points = (0..samples)
                .map(|i| {
                    let u = Self::param_at(self.domain_u(), i, samples);
                    self.evaluate(u, v)
                })
                .collect();
            curves.push(Curve {
                points,
                closed: false,
                kind: CurveKind::Nurbs,
            });
        }
        curves
    }

    /// Indexed grid tessellation with analytic smooth normals and
    /// grid-line edges.  Triangle winding follows `S_u x S_v`.
    pub fn tessellate(&self, u_steps: usize, v_steps: usize, name: &str) -> TriMesh {
        let u_steps = u_steps.max(1);
        let v_steps = v_steps.max(1);
        let (u0, u1) = self.domain_u();
        let (v0, v1) = self.domain_v();
        let mut mesh = TriMesh::new(name);
        for iu in 0..=u_steps {
            let u = u0 + (u1 - u0) * iu as f64 / u_steps as f64;
            for iv in 0..=v_steps {
                let v = v0 + (v1 - v0) * iv as f64 / v_steps as f64;
                mesh.add_vertex(self.evaluate(u, v));
                mesh.normals.push(self.normal(u, v).to_f32());
            }
        }
        let stride = v_steps + 1;
        let at = |iu: usize, iv: usize| (iu * stride + iv) as u32;
        for iu in 0..u_steps {
            for iv in 0..v_steps {
                let a = at(iu, iv);
                let b = at(iu + 1, iv);
                let c = at(iu + 1, iv + 1);
                let d = at(iu, iv + 1);
                mesh.add_triangle_indices(a, b, c);
                mesh.add_triangle_indices(a, c, d);
            }
        }
        for iu in 0..=u_steps {
            for iv in 0..v_steps {
                let a = Vec3::from_f32(mesh.positions[iu * stride + iv]);
                let b = Vec3::from_f32(mesh.positions[iu * stride + iv + 1]);
                mesh.add_edge(a, b);
            }
        }
        for iv in 0..=v_steps {
            for iu in 0..u_steps {
                let a = Vec3::from_f32(mesh.positions[iu * stride + iv]);
                let b = Vec3::from_f32(mesh.positions[(iu + 1) * stride + iv]);
                mesh.add_edge(a, b);
            }
        }
        mesh
    }

    fn map_control_points(&self, transform: impl Fn(Vec3) -> Vec3) -> Self {
        Self {
            degree_u: self.degree_u,
            degree_v: self.degree_v,
            knots_u: self.knots_u.clone(),
            knots_v: self.knots_v.clone(),
            num_u: self.num_u,
            num_v: self.num_v,
            control_points: self
                .control_points
                .iter()
                .map(|cp| ControlPoint {
                    pos: transform(cp.pos),
                    weight: cp.weight,
                })
                .collect(),
        }
    }

    pub fn translate(&self, offset: Vec3) -> Self {
        self.map_control_points(|p| p.add(offset))
    }

    pub fn rotate_axis(&self, origin: Vec3, axis: Vec3, angle_deg: f64) -> Self {
        let radians = angle_deg.to_radians();
        self.map_control_points(|p| origin.add(p.sub(origin).rotate_axis(axis, radians)))
    }

    pub fn scale(&self, factor: Vec3, center: Vec3) -> Self {
        self.map_control_points(|p| {
            let d = p.sub(center);
            center.add(Vec3::new(d.x * factor.x, d.y * factor.y, d.z * factor.z))
        })
    }

    /// Reverses the `v` parametrization (with the matching knot
    /// remapping), which flips the surface normal everywhere.
    pub fn flip_normal(&self) -> Self {
        let (v0, v1) = self.domain_v();
        let sum = v0 + v1;
        let knots_v: Vec<f64> = self
            .knots_v
            .iter()
            .rev()
            .map(|k| sum - k)
            .collect();
        let mut control_points = Vec::with_capacity(self.control_points.len());
        for iu in 0..self.num_u {
            for iv in (0..self.num_v).rev() {
                control_points.push(self.control_points[self.index(iu, iv)]);
            }
        }
        Self {
            degree_u: self.degree_u,
            degree_v: self.degree_v,
            knots_u: self.knots_u.clone(),
            knots_v,
            num_u: self.num_u,
            num_v: self.num_v,
            control_points,
        }
    }

    /// Planar degree-1 patch centred on `plane.origin`, spanning
    /// `width` along `plane.x_axis` and `depth` along `plane.y_axis`.
    pub fn plane(plane: Plane, width: f64, depth: f64) -> Self {
        let hw = width * 0.5;
        let hd = depth * 0.5;
        let corners = [
            plane.point_at(-hw, -hd),
            plane.point_at(-hw, hd),
            plane.point_at(hw, -hd),
            plane.point_at(hw, hd),
        ];
        Self {
            degree_u: 1,
            degree_v: 1,
            knots_u: vec![0.0, 0.0, 1.0, 1.0],
            knots_v: vec![0.0, 0.0, 1.0, 1.0],
            num_u: 2,
            num_v: 2,
            control_points: corners
                .iter()
                .map(|p| ControlPoint {
                    pos: *p,
                    weight: 1.0,
                })
                .collect(),
        }
    }

    /// Sweeps `curve` linearly along `direction` (degree 1 in `v`).
    pub fn extrude(curve: &NurbsCurve, direction: Vec3) -> Self {
        if curve.control_points.is_empty() {
            return Self::plane(Plane::xy(), 1.0, 1.0);
        }
        let mut control_points = Vec::with_capacity(curve.control_points.len() * 2);
        for cp in &curve.control_points {
            control_points.push(*cp);
            control_points.push(ControlPoint {
                pos: cp.pos.add(direction),
                weight: cp.weight,
            });
        }
        Self {
            degree_u: curve.degree,
            degree_v: 1,
            knots_u: curve.knots.clone(),
            knots_v: vec![0.0, 0.0, 1.0, 1.0],
            num_u: curve.control_points.len(),
            num_v: 2,
            control_points,
        }
    }

    /// Exact rational revolution of `profile` about an axis.  The
    /// revolution direction uses degree-2 rational Bezier segments of
    /// at most 90 degrees each (segment weights `cos(alpha/2)`, mid
    /// control points scaled by `1/cos(alpha/2)`), so circular sections
    /// are exact.  `profile` becomes the `u` direction.
    pub fn revolve(
        profile: &NurbsCurve,
        axis_origin: Vec3,
        axis_dir: Vec3,
        angle_deg: f64,
    ) -> Self {
        if profile.control_points.is_empty() {
            return Self::plane(Plane::xy(), 1.0, 1.0);
        }
        let (axis, e1, e2) = orthonormal_basis(axis_dir);
        let total = angle_deg.to_radians();
        let magnitude = angle_deg.abs();
        let segments = if magnitude < 1e-12 {
            1usize
        } else {
            (((magnitude - 1e-12) / 90.0).ceil() as usize).max(1)
        };
        let alpha = total / segments as f64;
        let cos_half = (alpha * 0.5).cos();
        let mid_scale = if cos_half.abs() > 1e-12 {
            1.0 / cos_half
        } else {
            1.0
        };
        let mut knots_v: Vec<f64> = Vec::new();
        for _ in 0..3 {
            knots_v.push(0.0);
        }
        for k in 1..segments {
            let value = k as f64 / segments as f64;
            knots_v.push(value);
            knots_v.push(value);
        }
        for _ in 0..3 {
            knots_v.push(1.0);
        }
        let num_v = 2 * segments + 1;
        let mut control_points = Vec::with_capacity(profile.control_points.len() * num_v);
        for cp in &profile.control_points {
            let weight = if cp.weight.is_finite() { cp.weight } else { 1.0 };
            for segment in 0..segments {
                let theta0 = segment as f64 * alpha;
                if segment == 0 {
                    control_points.push(ControlPoint {
                        pos: revolve_point(cp.pos, axis_origin, axis, e1, e2, theta0, 1.0),
                        weight,
                    });
                }
                control_points.push(ControlPoint {
                    pos: revolve_point(
                        cp.pos,
                        axis_origin,
                        axis,
                        e1,
                        e2,
                        theta0 + alpha * 0.5,
                        mid_scale,
                    ),
                    weight: weight * cos_half,
                });
                control_points.push(ControlPoint {
                    pos: revolve_point(cp.pos, axis_origin, axis, e1, e2, theta0 + alpha, 1.0),
                    weight,
                });
            }
        }
        Self {
            degree_u: profile.degree,
            degree_v: 2,
            knots_u: profile.knots.clone(),
            knots_v,
            num_u: profile.control_points.len(),
            num_v,
            control_points,
        }
    }

    /// Interpolating loft through `sections`.  Sections are first
    /// brought to a common degree and union knot vector (exact knot
    /// insertion); the `v` direction is then the B-spline interpolant
    /// of the section control nets in homogeneous coordinates, so the
    /// surface passes through every section at its parameter value.
    pub fn loft(sections: &[NurbsCurve]) -> Self {
        if sections.is_empty() {
            return Self::plane(Plane::xy(), 1.0, 1.0);
        }
        if sections.len() == 1 {
            return Self::extrude(&sections[0], Vec3::zero());
        }
        let unified = unify_sections(sections);
        let params = Self::uniform_loft_stations(sections.len());
        Self::loft_control_net(&unified, &params, false)
            .unwrap_or_else(|| Self::plane(Plane::xy(), 1.0, 1.0))
    }

    pub(crate) fn uniform_loft_stations(count: usize) -> Vec<f64> {
        (0..count).map(|k| k as f64 / (count - 1) as f64).collect()
    }

    /// Sections for an exact loft already share their authored U basis.
    /// Do not refit them or substitute controls when the solve fails.
    pub(crate) fn loft_at_stations(sections: &[NurbsCurve], params: &[f64]) -> Option<Self> {
        Self::loft_control_net(sections, params, true)
    }

    fn loft_control_net(
        sections: &[NurbsCurve],
        params: &[f64],
        strict: bool,
    ) -> Option<Self> {
        let first = &sections[0];
        let num_u = first.control_points.len();
        if num_u == 0 {
            return None;
        }
        let nsec = sections.len();
        let degree_v = 3.min(nsec - 1);
        let mut knots_v = vec![0.0; nsec + degree_v + 1];
        for idx in nsec..knots_v.len() {
            knots_v[idx] = 1.0;
        }
        if degree_v > 0 {
            for idx in (degree_v + 1)..nsec {
                let start = idx - degree_v;
                let mut sum = 0.0;
                for p in params.iter().skip(start).take(degree_v) {
                    sum += p;
                }
                knots_v[idx] = sum / degree_v as f64;
            }
        }
        let matrix: Vec<Vec<f64>> = params
            .iter()
            .map(|t| basis_at(nsec, degree_v, &knots_v, *t))
            .collect();
        let rhs: Vec<Vec<f64>> = sections
            .iter()
            .map(|section| {
                let mut row = Vec::with_capacity(num_u * 4);
                for cp in &section.control_points {
                    row.extend_from_slice(&homogeneous(cp));
                }
                row
            })
            .collect();
        let solved = solve_linear_system(&matrix, &rhs);
        let mut control_points = Vec::with_capacity(num_u * nsec);
        for iu in 0..num_u {
            for iv in 0..nsec {
                let h = solved.as_ref().map(|rows| {
                    let row = &rows[iv];
                    [row[iu * 4], row[iu * 4 + 1], row[iu * 4 + 2], row[iu * 4 + 3]]
                });
                let cp = match h {
                    Some(h) if h[3].is_finite() && h[3] > 1e-12 => {
                        let cp = from_homogeneous(h);
                        if strict && ![cp.pos.x, cp.pos.y, cp.pos.z].iter().all(|x| x.is_finite()) {
                            return None;
                        }
                        cp
                    }
                    _ if strict => return None,
                    _ => sections[iv].control_points[iu],
                };
                control_points.push(cp);
            }
        }
        Some(Self {
            degree_u: first.degree,
            degree_v,
            knots_u: first.knots.clone(),
            knots_v,
            num_u,
            num_v: nsec,
            control_points,
        })
    }

    /// Sweeps `profile` along `rail` with a parallel-transport frame.
    /// Profile coordinates are taken relative to the rail start in the
    /// initial frame and transported (rotation-minimising) along the
    /// rail; the resulting sections are lofted.
    pub fn sweep1(rail: &NurbsCurve, profile: &NurbsCurve) -> Self {
        if profile.control_points.is_empty() {
            return Self::extrude(rail, Vec3::zero());
        }
        if rail.control_points.is_empty() {
            return Self::plane(Plane::xy(), 1.0, 1.0);
        }
        let (r0, r1) = rail.domain();
        let stations = (rail.control_points.len() * 2 + 1).clamp(9, 33);
        let rail_start = rail.evaluate(r0);
        let (_, e1_start, e2_start) = orthonormal_basis(Self::rail_tangent(rail, r0));
        let (t_start, _, _) = orthonormal_basis(Self::rail_tangent(rail, r0));
        let components: Vec<(f64, f64, f64)> = profile
            .control_points
            .iter()
            .map(|cp| {
                let rel = cp.pos.sub(rail_start);
                (
                    rel.dot(e1_start),
                    rel.dot(e2_start),
                    rel.dot(t_start),
                )
            })
            .collect();

        let mut sections: Vec<NurbsCurve> = Vec::with_capacity(stations);
        let mut previous_e1 = e1_start;
        let mut previous_tangent = t_start;
        for k in 0..stations {
            let fraction = k as f64 / (stations - 1) as f64;
            let u = r0 + (r1 - r0) * fraction;
            let tangent = Self::rail_tangent_or(rail, u, previous_tangent);
            previous_tangent = tangent;
            let mut e1 = previous_e1
                .sub(tangent.scale(previous_e1.dot(tangent)))
                .normalize();
            if e1 == Vec3::zero() {
                e1 = orthonormal_basis(tangent).1;
            }
            previous_e1 = e1;
            let e2 = tangent.cross(e1);
            let centre = rail.evaluate(u);
            let control_points: Vec<ControlPoint> = profile
                .control_points
                .iter()
                .zip(components.iter())
                .map(|(cp, (a, b, c))| ControlPoint {
                    pos: centre
                        .add(e1.scale(*a))
                        .add(e2.scale(*b))
                        .add(tangent.scale(*c)),
                    weight: cp.weight,
                })
                .collect();
            sections.push(NurbsCurve {
                degree: profile.degree,
                knots: profile.knots.clone(),
                control_points,
                closed: profile.closed,
            });
        }
        Self::loft(&sections)
    }

    fn rail_tangent(rail: &NurbsCurve, u: f64) -> Vec3 {
        Self::rail_tangent_or(rail, u, Vec3::unit_z())
    }

    fn rail_tangent_or(rail: &NurbsCurve, u: f64, fallback: Vec3) -> Vec3 {
        let mut tangent = rail.tangent(u);
        if tangent.length() < 1e-12 || !tangent.x.is_finite() {
            tangent = rail.derivative(u);
        }
        let unit = tangent.normalize();
        if unit == Vec3::zero() {
            fallback
        } else {
            unit
        }
    }

    /// Coons patch from four boundary curves: `u0`/`u1` run along `u`
    /// at `v = 0`/`v = 1`, `v0`/`v1` run along `v` at `u = 0`/`u = 1`.
    /// The bilinearly blended Coons formula is sampled on the Greville
    /// grid of the unified boundary knot vectors and interpolated as a
    /// tensor-product B-spline, so all four boundaries are reproduced
    /// exactly when the corners are compatible.
    pub fn coons_patch(
        u0: &NurbsCurve,
        u1: &NurbsCurve,
        v0: &NurbsCurve,
        v1: &NurbsCurve,
    ) -> Self {
        let u_sections = unify_sections(&[u0.clone(), u1.clone()]);
        let v_sections = unify_sections(&[v0.clone(), v1.clone()]);
        if u_sections.is_empty() || v_sections.is_empty() {
            return Self::plane(Plane::xy(), 1.0, 1.0);
        }
        let degree_u = u_sections[0].degree;
        let degree_v = v_sections[0].degree;
        let knots_u = u_sections[0].knots.clone();
        let knots_v = v_sections[0].knots.clone();
        let num_u = u_sections[0].control_points.len();
        let num_v = v_sections[0].control_points.len();
        if num_u == 0 || num_v == 0 {
            return Self::plane(Plane::xy(), 1.0, 1.0);
        }
        let greville_u = greville_points(&knots_u, degree_u, num_u);
        let greville_v = greville_points(&knots_v, degree_v, num_v);

        let average = |a: Vec3, b: Vec3| a.add(b).scale(0.5);
        let c00 = average(u_sections[0].evaluate(0.0), v_sections[0].evaluate(0.0));
        let c10 = average(u_sections[0].evaluate(1.0), v_sections[1].evaluate(0.0));
        let c01 = average(u_sections[1].evaluate(0.0), v_sections[0].evaluate(1.0));
        let c11 = average(u_sections[1].evaluate(1.0), v_sections[1].evaluate(1.0));

        // samples[iu][iv]
        let mut samples: Vec<Vec<Vec3>> = Vec::with_capacity(num_u);
        for gu in &greville_u {
            let mut row: Vec<Vec3> = Vec::with_capacity(num_v);
            for gv in &greville_v {
                let along_u0 = u_sections[0].evaluate(*gu).scale(1.0 - gv);
                let along_u1 = u_sections[1].evaluate(*gu).scale(*gv);
                let along_v0 = v_sections[0].evaluate(*gv).scale(1.0 - gu);
                let along_v1 = v_sections[1].evaluate(*gv).scale(*gu);
                let bilinear = c00
                    .scale((1.0 - gu) * (1.0 - gv))
                    .add(c10.scale(gu * (1.0 - gv)))
                    .add(c01.scale((1.0 - gu) * gv))
                    .add(c11.scale(gu * gv));
                row.push(
                    along_u0
                        .add(along_u1)
                        .add(along_v0)
                        .add(along_v1)
                        .sub(bilinear),
                );
            }
            samples.push(row);
        }

        let matrix_u: Vec<Vec<f64>> = greville_u
            .iter()
            .map(|g| basis_at(num_u, degree_u, &knots_u, *g))
            .collect();
        let matrix_v: Vec<Vec<f64>> = greville_v
            .iter()
            .map(|g| basis_at(num_v, degree_v, &knots_v, *g))
            .collect();
        let rhs_u: Vec<Vec<f64>> = (0..num_u)
            .map(|iu| {
                let mut row = Vec::with_capacity(num_v * 3);
                for iv in 0..num_v {
                    let p = samples[iu][iv];
                    row.extend_from_slice(&[p.x, p.y, p.z]);
                }
                row
            })
            .collect();
        let intermediate = solve_linear_system(&matrix_u, &rhs_u);
        let control_points: Vec<ControlPoint> = match intermediate {
            Some(q) => {
                // Solve along v for every u column.
                let rhs_v: Vec<Vec<f64>> = (0..num_v)
                    .map(|iv| {
                        let mut row = Vec::with_capacity(num_u * 3);
                        for iu in 0..num_u {
                            row.extend_from_slice(&[
                                q[iu][iv * 3],
                                q[iu][iv * 3 + 1],
                                q[iu][iv * 3 + 2],
                            ]);
                        }
                        row
                    })
                    .collect();
                match solve_linear_system(&matrix_v, &rhs_v) {
                    Some(p) => {
                        let mut cps = Vec::with_capacity(num_u * num_v);
                        for iu in 0..num_u {
                            for iv in 0..num_v {
                                let row = &p[iv];
                                cps.push(ControlPoint {
                                    pos: Vec3::new(
                                        row[iu * 3],
                                        row[iu * 3 + 1],
                                        row[iu * 3 + 2],
                                    ),
                                    weight: 1.0,
                                });
                            }
                        }
                        cps
                    }
                    None => samples_to_control_points(&samples, num_u, num_v),
                }
            }
            None => samples_to_control_points(&samples, num_u, num_v),
        };

        Self {
            degree_u,
            degree_v,
            knots_u,
            knots_v,
            num_u,
            num_v,
            control_points,
        }
    }

    /// Two-rail sweep.  `profiles` are shape sections strung between
    /// `rail1` and `rail2`; a profile's start should sit on `rail1`
    /// and its end on `rail2` (profiles attaching the other way are
    /// reversed automatically).  Each profile is expressed, in the
    /// sweep frame of its own station, as coordinates relative to
    /// `rail1` with the chord coordinate normalized by the chord
    /// length; stations between profiles use Catmull-Rom blends of
    /// those coordinates.  `v_samples` sections are lofted along the
    /// rails, so every profile is reproduced exactly at its station
    /// and the long edges of the surface track both rails.
    pub fn sweep2(
        rail1: &NurbsCurve,
        rail2: &NurbsCurve,
        profiles: &[NurbsCurve],
        v_samples: usize,
    ) -> NurbsResult<Self> {
        if rail1.control_points.is_empty() || rail2.control_points.is_empty() {
            return Err(surface_invalid("sweep2 rails must be non-empty"));
        }
        if profiles.is_empty() {
            return Err(surface_invalid("sweep2 requires at least one profile"));
        }
        if profiles.iter().any(|p| p.control_points.is_empty()) {
            return Err(surface_invalid("sweep2 profiles must be non-empty"));
        }
        let v_samples = v_samples.max(2);

        // Orient the profiles start -> rail1, end -> rail2.
        let mut oriented: Vec<NurbsCurve> = Vec::with_capacity(profiles.len());
        for profile in profiles {
            let start = curve_point_at_fraction(profile, 0.0);
            let end = curve_point_at_fraction(profile, 1.0);
            let a_start = closest_fraction_to_point(rail1, start);
            let a_end = closest_fraction_to_point(rail1, end);
            let d_start = curve_point_at_fraction(rail1, a_start).sub(start).length();
            let d_end = curve_point_at_fraction(rail1, a_end).sub(end).length();
            if d_end < d_start {
                oriented.push(reverse_curve(profile));
            } else {
                oriented.push(profile.clone());
            }
        }

        let unified = unify_sections(&oriented);
        let consistent = |set: &[NurbsCurve]| {
            !set.is_empty()
                && set.iter().all(|c| {
                    c.degree == set[0].degree
                        && c.control_points.len() == set[0].control_points.len()
                        && c.knots.len() == set[0].knots.len()
                })
        };
        if !consistent(&unified) || unified[0].control_points.is_empty() {
            return Err(surface_invalid(
                "sweep2 profiles could not be brought to a common structure",
            ));
        }

        // Station fraction of each profile: the mean of its measured
        // attachments on the two rails.
        let mut stations: Vec<f64> = Vec::with_capacity(unified.len());
        for curve in &unified {
            let start = curve_point_at_fraction(curve, 0.0);
            let end = curve_point_at_fraction(curve, 1.0);
            let a1 = closest_fraction_to_point(rail1, start);
            let a2 = closest_fraction_to_point(rail2, end);
            stations.push((a1 + a2) * 0.5);
        }
        let mut order: Vec<usize> = (0..unified.len()).collect();
        order.sort_by(|&x, &y| {
            stations[x]
                .partial_cmp(&stations[y])
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        let stations: Vec<f64> = order.iter().map(|&i| stations[i]).collect();
        let unified: Vec<NurbsCurve> = order.iter().map(|&i| unified[i].clone()).collect();

        // Encode every profile in the sweep frame of its station, with
        // the chord coordinate normalized by the chord length.
        let station_frames = sweep_frames(rail1, rail2, &stations);
        let mut all_coords: Vec<Vec<(f64, f64, f64, f64)>> = Vec::with_capacity(unified.len());
        for (curve, frame) in unified.iter().zip(station_frames.iter()) {
            let inv_chord = if frame.chord_len > 1e-12 {
                1.0 / frame.chord_len
            } else {
                0.0
            };
            let coords: Vec<(f64, f64, f64, f64)> = curve
                .control_points
                .iter()
                .map(|cp| {
                    let rel = cp.pos.sub(frame.origin);
                    (
                        rel.dot(frame.e1),
                        rel.dot(frame.e2),
                        rel.dot(frame.e0) * inv_chord,
                        cp.weight,
                    )
                })
                .collect();
            all_coords.push(coords);
        }

        // Output stations: rail fractions follow the profile stations
        // piecewise-linearly (the whole rails for a single profile).
        let m = stations.len();
        let ts: Vec<f64> = (0..v_samples)
            .map(|k| k as f64 / (v_samples - 1) as f64)
            .collect();
        let rail_fraction = |t: f64| -> f64 {
            if m <= 1 {
                t
            } else {
                let x = t * (m - 1) as f64;
                let k = (x.floor() as usize).min(m - 2);
                let s = x - k as f64;
                stations[k] + (stations[k + 1] - stations[k]) * s
            }
        };
        let rail_fracs: Vec<f64> = ts.iter().map(|&t| rail_fraction(t)).collect();
        let frames = sweep_frames(rail1, rail2, &rail_fracs);

        let degree_u = unified[0].degree;
        let knots_u = unified[0].knots.clone();
        let closed = unified[0].closed;
        let mut sections: Vec<NurbsCurve> = Vec::with_capacity(v_samples);
        for (k, frame) in frames.iter().enumerate() {
            let blended = interpolate_profile_coords(&all_coords, ts[k]);
            let control_points: Vec<ControlPoint> = blended
                .iter()
                .map(|&(a, b, c, w)| {
                    let pos = frame
                        .origin
                        .add(frame.e1.scale(a))
                        .add(frame.e2.scale(b))
                        .add(frame.e0.scale(c * frame.chord_len));
                    ControlPoint { pos, weight: w }
                })
                .collect();
            sections.push(NurbsCurve {
                degree: degree_u,
                knots: knots_u.clone(),
                control_points,
                closed,
            });
        }
        Ok(Self::loft(&sections))
    }

    /// Gordon-style surface through a network of curves: `u_curves`
    /// run along the surface's `u` direction (one per `v` station) and
    /// `v_curves` run along `v` (one per `u` station).  The closest
    /// pair of every u-curve / v-curve combination stands in for a
    /// network intersection; the sampled Gordon blend
    /// `A + B - T` (u-curve loft + v-curve loft - tensor
    /// interpolation of the intersections) is fitted on the Greville
    /// grid of the unified knot vectors, so a compatible network
    /// reproduces every member curve.
    pub fn network_srf(u_curves: &[NurbsCurve], v_curves: &[NurbsCurve]) -> NurbsResult<Self> {
        if u_curves.is_empty() || v_curves.is_empty() {
            return Err(surface_invalid(
                "network_srf requires curves in both directions",
            ));
        }
        if u_curves
            .iter()
            .chain(v_curves.iter())
            .any(|c| c.control_points.is_empty())
        {
            return Err(surface_invalid("network_srf curves must be non-empty"));
        }
        let mut u_unified = unify_sections(u_curves);
        let mut v_unified = unify_sections(v_curves);
        let consistent = |set: &[NurbsCurve]| {
            !set.is_empty()
                && set.iter().all(|c| {
                    c.degree == set[0].degree
                        && c.control_points.len() == set[0].control_points.len()
                        && c.knots.len() == set[0].knots.len()
                })
        };
        if !consistent(&u_unified)
            || !consistent(&v_unified)
            || u_unified[0].control_points.is_empty()
            || v_unified[0].control_points.is_empty()
        {
            return Err(surface_invalid(
                "network_srf curves could not be brought to a common structure",
            ));
        }
        let m = u_unified.len();
        let n = v_unified.len();

        // Closest-pair midpoints stand in for the network intersections.
        let mut inter: Vec<Vec<Vec3>> = vec![vec![Vec3::zero(); n]; m];
        let mut frac_on_u: Vec<Vec<f64>> = vec![vec![0.0; n]; m];
        let mut frac_on_v: Vec<Vec<f64>> = vec![vec![0.0; m]; n];
        for i in 0..m {
            for j in 0..n {
                let mid = closest_pair_on_curves(&u_unified[i], &v_unified[j], 0.5, 0.5, 0.5, 0.5);
                inter[i][j] = mid;
                frac_on_u[i][j] = closest_fraction_to_point(&u_unified[i], mid);
                frac_on_v[j][i] = closest_fraction_to_point(&v_unified[j], mid);
            }
        }

        // Orient the curves so parameters increase together across
        // the network.
        for i in 0..m {
            if n > 1 && frac_on_u[i][0] > frac_on_u[i][n - 1] {
                u_unified[i] = reverse_curve(&u_unified[i]);
                for value in frac_on_u[i].iter_mut() {
                    *value = 1.0 - *value;
                }
            }
        }
        for j in 0..n {
            if m > 1 && frac_on_v[j][0] > frac_on_v[j][m - 1] {
                v_unified[j] = reverse_curve(&v_unified[j]);
                for value in frac_on_v[j].iter_mut() {
                    *value = 1.0 - *value;
                }
            }
        }

        // Station parameters: the mean measured fraction across the
        // other direction.
        let v_station: Vec<f64> = (0..m)
            .map(|i| (0..n).map(|j| frac_on_v[j][i]).sum::<f64>() / n as f64)
            .collect();
        let u_station: Vec<f64> = (0..n)
            .map(|j| (0..m).map(|i| frac_on_u[i][j]).sum::<f64>() / m as f64)
            .collect();

        // Sort both curve families by their station, reordering the
        // intersection grid to match.
        let mut u_order: Vec<usize> = (0..m).collect();
        u_order.sort_by(|&x, &y| {
            v_station[x]
                .partial_cmp(&v_station[y])
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        let mut v_order: Vec<usize> = (0..n).collect();
        v_order.sort_by(|&x, &y| {
            u_station[x]
                .partial_cmp(&u_station[y])
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        let v_station: Vec<f64> = u_order.iter().map(|&i| v_station[i]).collect();
        let u_station: Vec<f64> = v_order.iter().map(|&i| u_station[i]).collect();
        let u_unified: Vec<NurbsCurve> = u_order.iter().map(|&i| u_unified[i].clone()).collect();
        let v_unified: Vec<NurbsCurve> = v_order.iter().map(|&i| v_unified[i].clone()).collect();
        let inter: Vec<Vec<Vec3>> = u_order
            .iter()
            .map(|&oi| v_order.iter().map(|&oj| inter[oi][oj]).collect())
            .collect();

        let degree_u = u_unified[0].degree;
        let degree_v = v_unified[0].degree;
        let knots_u = u_unified[0].knots.clone();
        let knots_v = v_unified[0].knots.clone();
        let num_u = u_unified[0].control_points.len();
        let num_v = v_unified[0].control_points.len();
        let gu = greville_points(&knots_u, degree_u, num_u);
        let gv = greville_points(&knots_v, degree_v, num_v);
        if gu.len() != num_u || gv.len() != num_v {
            return Err(surface_invalid("network_srf knot vectors are degenerate"));
        }

        // A: u-curves lofted across the v stations, sampled at gv.
        let mut a_vals: Vec<Vec<Vec3>> = Vec::with_capacity(num_u);
        for k in 0..num_u {
            let points: Vec<Vec3> = u_unified
                .iter()
                .map(|c| curve_point_at_fraction(c, gu[k]))
                .collect();
            a_vals.push(interp_at_stations(&v_station, &points, &gv));
        }
        // B: v-curves lofted across the u stations, sampled at gu.
        let mut b_vals: Vec<Vec<Vec3>> = Vec::with_capacity(num_v);
        for l in 0..num_v {
            let points: Vec<Vec3> = v_unified
                .iter()
                .map(|c| curve_point_at_fraction(c, gv[l]))
                .collect();
            b_vals.push(interp_at_stations(&u_station, &points, &gu));
        }
        // T: tensor interpolation of the intersection grid.
        let mut t_vals: Vec<Vec<Vec3>> = Vec::with_capacity(num_u);
        {
            let mut y_vals: Vec<Vec<Vec3>> = Vec::with_capacity(m);
            for i in 0..m {
                y_vals.push(interp_at_stations(&u_station, &inter[i], &gu));
            }
            for k in 0..num_u {
                let points: Vec<Vec3> = (0..m).map(|i| y_vals[i][k]).collect();
                t_vals.push(interp_at_stations(&v_station, &points, &gv));
            }
        }
        // Gordon blend on the Greville grid.
        let mut samples: Vec<Vec<Vec3>> = vec![vec![Vec3::zero(); num_v]; num_u];
        for k in 0..num_u {
            for l in 0..num_v {
                samples[k][l] = a_vals[k][l].add(b_vals[l][k]).sub(t_vals[k][l]);
            }
        }
        Ok(tensor_interpolate_samples(
            &samples, degree_u, degree_v, &knots_u, &knots_v,
        ))
    }

    /// Blend surface (fillet) between two surface edges: a single
    /// degree-3 (`g2 == false`) or degree-5 (`g2 == true`) Bezier
    /// ribbon in the cross direction whose boundary rows reproduce
    /// both edges exactly.  With `bulge == 1.0` the ribbon's
    /// cross-boundary derivative (and, for `g2`, its second
    /// derivative) matches the surfaces' own derivatives at the
    /// seams; other values scale the matched tangents.  `edge_a` /
    /// `edge_b` index 0..=3 (0=u_min, 1=u_max, 2=v_min, 3=v_max) and
    /// must face each other.
    pub fn blend_srf(
        srf_a: &NurbsSurface,
        edge_a: usize,
        srf_b: &NurbsSurface,
        edge_b: usize,
        bulge: f64,
        g2: bool,
    ) -> NurbsResult<Self> {
        // Validate the edges up front.
        edge_info(srf_a, edge_a, 0.5)?;
        edge_info(srf_b, edge_b, 0.5)?;
        let bulge = if bulge.is_finite() { bulge } else { 1.0 };

        // Both edge curves on a common along-edge structure.
        let unified = unify_sections(&[
            boundary_curve(srf_a, edge_a),
            boundary_curve(srf_b, edge_b),
        ]);
        let consistent = unified.len() == 2
            && unified.iter().all(|c| {
                c.degree == unified[0].degree
                    && c.control_points.len() == unified[0].control_points.len()
                    && c.knots.len() == unified[0].knots.len()
            });
        if !consistent || unified[0].control_points.is_empty() {
            return Err(surface_invalid(
                "blend edges could not be brought to a common structure",
            ));
        }
        let degree_u = unified[0].degree;
        let knots_u = unified[0].knots.clone();
        let num_u = unified[0].control_points.len();
        let degree_v = if g2 { 5 } else { 3 };
        let num_v = degree_v + 1;
        let mut knots_v = vec![0.0; degree_v + 1];
        knots_v.extend(vec![1.0; degree_v + 1]);
        let greville_u = greville_points(&knots_u, degree_u, num_u);
        if greville_u.len() != num_u {
            return Err(surface_invalid("blend edge knots are degenerate"));
        }

        // Edge data sampled at the Greville abscissae (edge
        // fractions).  The blend's cross derivative at the A edge
        // points out of srf_a, and at the B edge into srf_b.
        let mut m_a: Vec<Vec3> = Vec::with_capacity(num_u);
        let mut m_b: Vec<Vec3> = Vec::with_capacity(num_u);
        let mut s_a: Vec<Vec3> = Vec::with_capacity(num_u);
        let mut s_b: Vec<Vec3> = Vec::with_capacity(num_u);
        for &g in &greville_u {
            let info_a = edge_info(srf_a, edge_a, g)?;
            let info_b = edge_info(srf_b, edge_b, g)?;
            m_a.push(info_a.cross_out.scale(bulge));
            m_b.push(info_b.cross_out.scale(-bulge));
            s_a.push(info_a.cross_second);
            s_b.push(info_b.cross_second);
        }

        // Control values of a function sampled at the Greville points.
        let collocate = |samples: &[Vec3]| -> Vec<Vec3> {
            let matrix: Vec<Vec<f64>> = greville_u
                .iter()
                .map(|&g| basis_at(num_u, degree_u, &knots_u, g))
                .collect();
            let rhs: Vec<Vec<f64>> = samples.iter().map(|p| vec![p.x, p.y, p.z]).collect();
            match solve_linear_system(&matrix, &rhs) {
                Some(rows) => (0..num_u)
                    .map(|i| Vec3::new(rows[i][0], rows[i][1], rows[i][2]))
                    .collect(),
                None => samples.to_vec(),
            }
        };
        let inv_degree = 1.0 / degree_v as f64;
        // P1 - P0 control offsets (tangent match at the A edge).
        let d_a1: Vec<Vec3> =
            collocate(&m_a.iter().map(|p| p.scale(inv_degree)).collect::<Vec<_>>());
        // P_last-1 - P_last control offsets (tangent match at the B edge).
        let d_b1: Vec<Vec3> =
            collocate(&m_b.iter().map(|p| p.scale(-inv_degree)).collect::<Vec<_>>());
        // Quintic second-derivative offsets.
        let d_a2: Vec<Vec3> = collocate(
            &m_a.iter()
                .zip(s_a.iter())
                .map(|(m, s)| m.scale(2.0 / 5.0).add(s.scale(1.0 / 20.0)))
                .collect::<Vec<_>>(),
        );
        let d_b2: Vec<Vec3> = collocate(
            &m_b.iter()
                .zip(s_b.iter())
                .map(|(m, s)| m.scale(-2.0 / 5.0).add(s.scale(1.0 / 20.0)))
                .collect::<Vec<_>>(),
        );

        let a_row = &unified[0].control_points;
        let b_row = &unified[1].control_points;
        let weight_at = |i: usize, col: usize| -> f64 {
            let wa = a_row[i].weight;
            let wb = b_row[i].weight;
            wa + (wb - wa) * col as f64 / (num_v - 1) as f64
        };
        let mut control_points: Vec<ControlPoint> = Vec::with_capacity(num_u * num_v);
        for i in 0..num_u {
            let a_pos = a_row[i].pos;
            let b_pos = b_row[i].pos;
            let row: Vec<ControlPoint> = if g2 {
                vec![
                    ControlPoint {
                        pos: a_pos,
                        weight: weight_at(i, 0),
                    },
                    ControlPoint {
                        pos: a_pos.add(d_a1[i]),
                        weight: weight_at(i, 1),
                    },
                    ControlPoint {
                        pos: a_pos.add(d_a2[i]),
                        weight: weight_at(i, 2),
                    },
                    ControlPoint {
                        pos: b_pos.add(d_b2[i]),
                        weight: weight_at(i, 3),
                    },
                    ControlPoint {
                        pos: b_pos.add(d_b1[i]),
                        weight: weight_at(i, 4),
                    },
                    ControlPoint {
                        pos: b_pos,
                        weight: weight_at(i, 5),
                    },
                ]
            } else {
                vec![
                    ControlPoint {
                        pos: a_pos,
                        weight: weight_at(i, 0),
                    },
                    ControlPoint {
                        pos: a_pos.add(d_a1[i]),
                        weight: weight_at(i, 1),
                    },
                    ControlPoint {
                        pos: b_pos.add(d_b1[i]),
                        weight: weight_at(i, 2),
                    },
                    ControlPoint {
                        pos: b_pos,
                        weight: weight_at(i, 3),
                    },
                ]
            };
            control_points.extend(row);
        }
        Self::new(
            degree_u,
            degree_v,
            knots_u,
            knots_v,
            num_u,
            num_v,
            control_points,
        )
    }

    /// Closest point on the surface to `point`: a coarse grid scan
    /// collects well-separated candidate minima, each refined by
    /// damped Gauss-Newton on `|S(u, v) - point|^2`.  Returns
    /// `(u, v, surface_point, distance)`.
    pub fn closest_uv(&self, point: Vec3) -> (f64, f64, Vec3, f64) {
        if self.control_points.is_empty() || self.num_u == 0 || self.num_v == 0 {
            return (0.0, 0.0, Vec3::zero(), 0.0);
        }
        let (u0, u1) = self.domain_u();
        let (v0, v1) = self.domain_v();
        let dist2 = |u: f64, v: f64| {
            let d = self.evaluate(u, v).sub(point);
            d.dot(d)
        };
        let cu = (self.num_u * 2).clamp(12, 48);
        let cv = (self.num_v * 2).clamp(12, 48);
        let mut grid = vec![vec![0.0f64; cv + 1]; cu + 1];
        let mut best_grid = (0.0f64, 0.0f64, f64::INFINITY);
        for iu in 0..=cu {
            let u = u0 + (u1 - u0) * iu as f64 / cu as f64;
            for iv in 0..=cv {
                let v = v0 + (v1 - v0) * iv as f64 / cv as f64;
                let d2 = dist2(u, v);
                grid[iu][iv] = d2;
                if d2 < best_grid.2 {
                    best_grid = (u, v, d2);
                }
            }
        }
        // Grid cells that are minima in their (clamped) 3x3
        // neighbourhoods.
        let mut candidates: Vec<(f64, f64, f64)> = Vec::new();
        for iu in 0..=cu {
            let u = u0 + (u1 - u0) * iu as f64 / cu as f64;
            for iv in 0..=cv {
                let v = v0 + (v1 - v0) * iv as f64 / cv as f64;
                let d2 = grid[iu][iv];
                let mut is_min = true;
                for du in [-1i32, 0, 1] {
                    for dv in [-1i32, 0, 1] {
                        if du == 0 && dv == 0 {
                            continue;
                        }
                        let ni = (iu as i32 + du).clamp(0, cu as i32) as usize;
                        let nj = (iv as i32 + dv).clamp(0, cv as i32) as usize;
                        if grid[ni][nj] < d2 {
                            is_min = false;
                        }
                    }
                }
                if is_min {
                    candidates.push((u, v, d2));
                }
            }
        }
        candidates.sort_by(|a, b| a.2.partial_cmp(&b.2).unwrap_or(std::cmp::Ordering::Equal));
        let du_span = (u1 - u0).abs().max(1e-12);
        let dv_span = (v1 - v0).abs().max(1e-12);
        let mut seeds: Vec<(f64, f64)> = Vec::new();
        for &(u, v, _) in &candidates {
            if seeds.len() >= 4 {
                break;
            }
            if seeds.iter().all(|&(su, sv)| {
                let du = (u - su) / du_span;
                let dv = (v - sv) / dv_span;
                (du * du + dv * dv).sqrt() > 0.1
            }) {
                seeds.push((u, v));
            }
        }
        if seeds.is_empty() {
            seeds.push((best_grid.0, best_grid.1));
        }

        let step_u = 0.25 * (u1 - u0);
        let step_v = 0.25 * (v1 - v0);
        let mut best = (u0, v0, f64::INFINITY);
        for (u_seed, v_seed) in seeds {
            let mut u = u_seed.clamp(u0, u1);
            let mut v = v_seed.clamp(v0, v1);
            let mut best_local = (u, v, dist2(u, v));
            for _ in 0..50 {
                let (s, deriv_u, deriv_v) = self.partial_derivatives(u, v);
                let r = s.sub(point);
                let current = r.dot(r);
                if current < best_local.2 {
                    best_local = (u, v, current);
                }
                if current < 1e-28 {
                    break;
                }
                let h11 = deriv_u.dot(deriv_u);
                let h12 = deriv_u.dot(deriv_v);
                let h22 = deriv_v.dot(deriv_v);
                let trace = h11 + h22;
                if !trace.is_finite() || trace <= 0.0 {
                    break;
                }
                let damp = 1e-12 * trace + 1e-300;
                let a11 = h11 + damp;
                let a22 = h22 + damp;
                let det = a11 * a22 - h12 * h12;
                if !det.is_finite() || det.abs() < 1e-300 {
                    break;
                }
                let g1 = -deriv_u.dot(r);
                let g2 = -deriv_v.dot(r);
                let step_du = ((g1 * a22 - h12 * g2) / det).clamp(-step_u, step_u);
                let step_dv = ((a11 * g2 - g1 * h12) / det).clamp(-step_v, step_v);
                let next_u = (u + step_du).clamp(u0, u1);
                let next_v = (v + step_dv).clamp(v0, v1);
                if (next_u - u).abs() < 1e-14 && (next_v - v).abs() < 1e-14 {
                    break;
                }
                u = next_u;
                v = next_v;
                if dist2(u, v) > best_local.2 * 4.0 + 1e-30 {
                    break;
                }
            }
            let final_d2 = dist2(u, v);
            if final_d2 < best_local.2 {
                best_local = (u, v, final_d2);
            }
            if best_local.2 < best.2 {
                best = best_local;
            }
        }
        let surface_point = self.evaluate(best.0, best.1);
        let distance = surface_point.sub(point).length();
        (best.0, best.1, surface_point, distance)
    }
}

fn samples_to_control_points(
    samples: &[Vec<Vec3>],
    num_u: usize,
    num_v: usize,
) -> Vec<ControlPoint> {
    let mut control_points = Vec::with_capacity(num_u * num_v);
    for iu in 0..num_u {
        for iv in 0..num_v {
            control_points.push(ControlPoint {
                pos: samples[iu][iv],
                weight: 1.0,
            });
        }
    }
    control_points
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cp(x: f64, y: f64, z: f64) -> ControlPoint {
        ControlPoint {
            pos: Vec3::new(x, y, z),
            weight: 1.0,
        }
    }

    fn manual_line(a: Vec3, b: Vec3) -> NurbsCurve {
        NurbsCurve {
            degree: 1,
            knots: vec![0.0, 0.0, 1.0, 1.0],
            control_points: vec![
                ControlPoint { pos: a, weight: 1.0 },
                ControlPoint { pos: b, weight: 1.0 },
            ],
            closed: false,
        }
    }

    /// Exact rational 9-point circle in a plane of constant z.
    fn manual_circle(centre: Vec3, radius: f64) -> NurbsCurve {
        let cos45 = std::f64::consts::FRAC_1_SQRT_2;
        let mut control_points = Vec::new();
        for segment in 0..4 {
            let theta0 = segment as f64 * std::f64::consts::FRAC_PI_2;
            let mid = theta0 + std::f64::consts::FRAC_PI_4;
            control_points.push(ControlPoint {
                pos: centre.add(Vec3::new(
                    radius * theta0.cos(),
                    radius * theta0.sin(),
                    0.0,
                )),
                weight: 1.0,
            });
            control_points.push(ControlPoint {
                pos: centre.add(Vec3::new(
                    radius / cos45 * mid.cos(),
                    radius / cos45 * mid.sin(),
                    0.0,
                )),
                weight: cos45,
            });
        }
        control_points.push(ControlPoint {
            pos: centre.add(Vec3::new(radius, 0.0, 0.0)),
            weight: 1.0,
        });
        NurbsCurve {
            degree: 2,
            knots: vec![
                0.0, 0.0, 0.0, 0.25, 0.25, 0.5, 0.5, 0.75, 0.75, 1.0, 1.0, 1.0,
            ],
            control_points,
            closed: true,
        }
    }

    fn assert_vec_close(actual: Vec3, expected: Vec3, tol: f64) {
        assert!(
            (actual.x - expected.x).abs() < tol
                && (actual.y - expected.y).abs() < tol
                && (actual.z - expected.z).abs() < tol,
            "expected {expected:?}, got {actual:?}"
        );
    }

    #[test]
    fn plane_evaluates_corners_centre_and_normal() {
        let surface = NurbsSurface::plane(Plane::xy(), 4.0, 2.0);
        assert_eq!(surface.domain_u(), (0.0, 1.0));
        assert_eq!(surface.domain_v(), (0.0, 1.0));
        assert_vec_close(
            surface.evaluate(0.0, 0.0),
            Vec3::new(-2.0, -1.0, 0.0),
            1e-12,
        );
        assert_vec_close(
            surface.evaluate(1.0, 1.0),
            Vec3::new(2.0, 1.0, 0.0),
            1e-12,
        );
        assert_vec_close(
            surface.evaluate(0.5, 0.5),
            Vec3::zero(),
            1e-12,
        );
        assert_vec_close(surface.normal(0.5, 0.5), Vec3::unit_z(), 1e-12);
        let (_, deriv_u, deriv_v) = surface.derivatives(0.5, 0.5);
        assert_vec_close(deriv_u, Vec3::new(4.0, 0.0, 0.0), 1e-12);
        assert_vec_close(deriv_v, Vec3::new(0.0, 2.0, 0.0), 1e-12);
    }

    #[test]
    fn new_validates_grid_and_knots() {
        let valid = NurbsSurface::new(
            1,
            1,
            vec![0.0, 0.0, 1.0, 1.0],
            vec![0.0, 0.0, 1.0, 1.0],
            2,
            2,
            vec![
                cp(0.0, 0.0, 0.0),
                cp(0.0, 1.0, 0.0),
                cp(1.0, 0.0, 0.0),
                cp(1.0, 1.0, 0.0),
            ],
        );
        assert!(valid.is_ok());
        let bad_count = NurbsSurface::new(
            1,
            1,
            vec![0.0, 0.0, 1.0, 1.0],
            vec![0.0, 0.0, 1.0, 1.0],
            2,
            2,
            vec![cp(0.0, 0.0, 0.0)],
        );
        assert!(bad_count.is_err());
        let bad_knots = NurbsSurface::new(
            1,
            1,
            vec![0.0, 1.0, 0.0, 1.0],
            vec![0.0, 0.0, 1.0, 1.0],
            2,
            2,
            vec![
                cp(0.0, 0.0, 0.0),
                cp(0.0, 1.0, 0.0),
                cp(1.0, 0.0, 0.0),
                cp(1.0, 1.0, 0.0),
            ],
        );
        assert!(bad_knots.is_err());
    }

    #[test]
    fn move_control_point_and_bounds() {
        let mut surface = NurbsSurface::plane(Plane::xy(), 2.0, 2.0);
        surface
            .move_control_point(1, 1, Vec3::new(0.0, 0.0, 3.0))
            .unwrap();
        assert_vec_close(
            surface.evaluate(1.0, 1.0),
            Vec3::new(1.0, 1.0, 3.0),
            1e-12,
        );
        assert!(surface
            .move_control_point(2, 0, Vec3::unit_z())
            .is_err());
        assert!(surface
            .move_control_point(0, 5, Vec3::unit_z())
            .is_err());
    }

    #[test]
    fn extrude_line_midpoint() {
        let line = manual_line(Vec3::new(0.0, 0.0, 0.0), Vec3::new(2.0, 0.0, 0.0));
        let surface = NurbsSurface::extrude(&line, Vec3::new(0.0, 0.0, 5.0));
        assert_eq!(surface.num_u, 2);
        assert_eq!(surface.num_v, 2);
        assert_vec_close(
            surface.evaluate(0.5, 0.5),
            Vec3::new(1.0, 0.0, 2.5),
            1e-12,
        );
    }

    #[test]
    fn revolved_cylinder_radius_is_exact() {
        let profile = manual_line(Vec3::new(2.0, 0.0, 0.0), Vec3::new(2.0, 0.0, 3.0));
        let surface =
            NurbsSurface::revolve(&profile, Vec3::zero(), Vec3::unit_z(), 360.0);
        assert_eq!(surface.degree_v, 2);
        assert_eq!(surface.num_v, 9);
        for i in 0..=16 {
            for j in 0..=32 {
                let u = i as f64 / 16.0;
                let v = j as f64 / 32.0;
                let p = surface.evaluate(u, v);
                let radius = (p.x * p.x + p.y * p.y).sqrt();
                assert!(
                    (radius - 2.0).abs() < 1e-9,
                    "radius {radius} at ({u}, {v}) point {p:?}"
                );
                assert!((p.z - 3.0 * u).abs() < 1e-12);
            }
        }
        let normal = surface.normal(0.5, 0.125);
        assert!(normal.z.abs() < 1e-9);
        assert!(normal.length() > 0.999999);
    }

    #[test]
    fn revolve_partial_quarter_turn_endpoints() {
        let profile = manual_line(Vec3::new(1.0, 0.0, 0.0), Vec3::new(1.0, 0.0, 2.0));
        let surface =
            NurbsSurface::revolve(&profile, Vec3::zero(), Vec3::unit_z(), 90.0);
        assert_eq!(surface.num_v, 3);
        assert_vec_close(
            surface.evaluate(0.5, 0.0),
            Vec3::new(1.0, 0.0, 1.0),
            1e-12,
        );
        assert_vec_close(
            surface.evaluate(0.5, 1.0),
            Vec3::new(0.0, 1.0, 1.0),
            1e-9,
        );
        let midpoint = surface.evaluate(0.5, 0.5);
        let radius = (midpoint.x.powi(2) + midpoint.y.powi(2)).sqrt();
        assert!((radius - 1.0).abs() < 1e-12);
    }

    #[test]
    fn loft_passes_through_every_section() {
        let bottom = manual_circle(Vec3::new(0.0, 0.0, 0.0), 2.0);
        let middle = manual_circle(Vec3::new(0.0, 0.0, 1.5), 1.5);
        let top = manual_circle(Vec3::new(0.0, 0.0, 3.0), 1.0);
        let surface = NurbsSurface::loft(&[bottom.clone(), middle.clone(), top.clone()]);
        assert_eq!(surface.num_v, 3);
        let (u0, u1) = surface.domain_u();
        for fraction in [0.0, 0.3, 0.7, 1.0] {
            let u_surface = u0 + (u1 - u0) * fraction;
            let (s0, s1) = bottom.domain();
            let u_section = s0 + (s1 - s0) * fraction;
            let expected_bottom = bottom.evaluate(u_section);
            assert_vec_close(
                surface.evaluate(u_surface, 0.0),
                expected_bottom,
                1e-9,
            );
            let expected_top = top.evaluate(u_section);
            assert_vec_close(
                surface.evaluate(u_surface, 1.0),
                expected_top,
                1e-9,
            );
        }
        let (sm0, sm1) = middle.domain();
        for fraction in [0.0, 0.25, 0.5, 0.85] {
            let u_surface = u0 + (u1 - u0) * fraction;
            let expected_middle = middle.evaluate(sm0 + (sm1 - sm0) * fraction);
            assert_vec_close(
                surface.evaluate(u_surface, 0.5),
                expected_middle,
                1e-9,
            );
        }
    }

    #[test]
    fn loft_two_lines_is_ruled_midpoint() {
        let first = manual_line(Vec3::new(0.0, 0.0, 0.0), Vec3::new(2.0, 0.0, 0.0));
        let second = manual_line(Vec3::new(0.0, 2.0, 0.0), Vec3::new(2.0, 2.0, 0.0));
        let surface = NurbsSurface::loft(&[first, second]);
        assert_vec_close(
            surface.evaluate(0.5, 0.5),
            Vec3::new(1.0, 1.0, 0.0),
            1e-12,
        );
    }

    #[test]
    fn sweep_straight_rail_keeps_profile_radius() {
        let rail = manual_line(Vec3::zero(), Vec3::new(10.0, 0.0, 0.0));
        // Circle profile in the YZ plane centred at the rail start.
        let base = manual_circle(Vec3::zero(), 0.5);
        let mut profile_points: Vec<ControlPoint> = base.control_points.clone();
        for point in profile_points.iter_mut() {
            let (y, z) = (point.pos.x, point.pos.y);
            point.pos = Vec3::new(0.0, y, z);
        }
        let profile = NurbsCurve {
            degree: base.degree,
            knots: base.knots.clone(),
            control_points: profile_points,
            closed: true,
        };
        let surface = NurbsSurface::sweep1(&rail, &profile);
        for i in 0..=8 {
            for j in 0..=16 {
                let u = i as f64 / 8.0;
                let v = j as f64 / 16.0;
                let p = surface.evaluate(u, v);
                let radial = (p.y * p.y + p.z * p.z).sqrt();
                assert!(
                    (radial - 0.5).abs() < 1e-6,
                    "radial {radial} at ({u}, {v}) point {p:?}"
                );
                // u runs around the profile, v runs along the rail.
                assert!((p.x - 10.0 * v).abs() < 1e-9, "x {} at v {v}", p.x);
            }
        }
    }

    #[test]
    fn coons_patch_reproduces_planar_boundaries() {
        let u0 = manual_line(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.0, 0.0));
        let u1 = manual_line(Vec3::new(0.0, 1.0, 1.0), Vec3::new(1.0, 1.0, 1.0));
        let v0 = manual_line(Vec3::new(0.0, 0.0, 0.0), Vec3::new(0.0, 1.0, 1.0));
        let v1 = manual_line(Vec3::new(1.0, 0.0, 0.0), Vec3::new(1.0, 1.0, 1.0));
        let surface = NurbsSurface::coons_patch(&u0, &u1, &v0, &v1);
        for i in 0..=8 {
            for j in 0..=8 {
                let u = i as f64 / 8.0;
                let v = j as f64 / 8.0;
                let p = surface.evaluate(u, v);
                assert_vec_close(p, Vec3::new(u, v, v), 1e-9);
            }
        }
    }

    #[test]
    fn flip_normal_reverses_orientation() {
        let surface = NurbsSurface::plane(Plane::xy(), 2.0, 2.0);
        let flipped = surface.flip_normal();
        assert_vec_close(flipped.normal(0.25, 0.75), Vec3::new(0.0, 0.0, -1.0), 1e-12);
        // Same geometric points under the mirrored parameter.
        assert_vec_close(
            flipped.evaluate(0.3, 0.4),
            surface.evaluate(0.3, 0.6),
            1e-12,
        );
    }

    #[test]
    fn transforms_move_evaluated_points() {
        let surface = NurbsSurface::plane(Plane::xy(), 2.0, 2.0);
        let moved = surface.translate(Vec3::new(10.0, 0.0, 0.0));
        assert_vec_close(moved.evaluate(0.5, 0.5), Vec3::new(10.0, 0.0, 0.0), 1e-12);
        let rotated = surface.rotate_axis(Vec3::zero(), Vec3::unit_z(), 90.0);
        assert_vec_close(rotated.evaluate(1.0, 0.5), Vec3::new(0.0, 1.0, 0.0), 1e-12);
        let scaled = surface.scale(Vec3::new(2.0, 3.0, 4.0), Vec3::zero());
        assert_vec_close(scaled.evaluate(1.0, 1.0), Vec3::new(2.0, 3.0, 0.0), 1e-12);
    }

    #[test]
    fn isocurves_and_tessellate_counts() {
        let surface = NurbsSurface::plane(Plane::xy(), 2.0, 2.0);
        let lines = surface.isocurves(3, 2, 5);
        assert_eq!(lines.len(), 5);
        assert!(lines.iter().all(|line| line.points.len() == 5));
        let mesh = surface.tessellate(4, 3, "plane-test");
        assert_eq!(mesh.vertex_count(), 5 * 4);
        assert_eq!(mesh.triangle_count(), 4 * 3 * 2);
        assert_eq!(mesh.normals.len(), mesh.positions.len());
        assert!(!mesh.edges.is_empty());
        for normal in &mesh.normals {
            let length = Vec3::from_f32(*normal).length();
            assert!((length - 1.0).abs() < 1e-5);
        }
    }

    #[test]
    fn sweep2_reproduces_profiles_and_tracks_rails() {
        let rail1 = manual_line(Vec3::new(0.0, 0.0, 0.0), Vec3::new(10.0, 0.0, 0.0));
        let rail2 = manual_line(Vec3::new(0.0, 3.0, 0.0), Vec3::new(10.0, 3.0, 4.0));
        let p0 = manual_line(Vec3::new(0.0, 0.0, 0.0), Vec3::new(0.0, 3.0, 0.0));
        // Polyline with a bulge, endpoints exactly on both rails at 0.5.
        let p1 = NurbsCurve {
            degree: 1,
            knots: vec![0.0, 0.0, 0.5, 1.0, 1.0],
            control_points: vec![
                ControlPoint {
                    pos: Vec3::new(5.0, 0.0, 0.0),
                    weight: 1.0,
                },
                ControlPoint {
                    pos: Vec3::new(5.0, 1.5, 2.2),
                    weight: 1.0,
                },
                ControlPoint {
                    pos: Vec3::new(5.0, 3.0, 2.0),
                    weight: 1.0,
                },
            ],
            closed: false,
        };
        let p2 = manual_line(Vec3::new(10.0, 0.0, 0.0), Vec3::new(10.0, 3.0, 4.0));
        let surface =
            NurbsSurface::sweep2(&rail1, &rail2, &[p0.clone(), p1.clone(), p2.clone()], 3)
                .unwrap();
        for i in 0..=8 {
            let t = i as f64 / 8.0;
            assert_vec_close(surface.evaluate(t, 0.0), p0.evaluate(t), 1e-9);
            assert_vec_close(surface.evaluate(t, 0.5), p1.evaluate(t), 1e-9);
            assert_vec_close(surface.evaluate(t, 1.0), p2.evaluate(t), 1e-9);
        }
        assert_vec_close(surface.evaluate(0.5, 0.5), Vec3::new(5.0, 1.5, 2.2), 1e-9);
        // Long edges ride exactly on both rails at every station.
        for i in 0..=8 {
            let t = i as f64 / 8.0;
            assert_vec_close(surface.evaluate(0.0, t), rail1.evaluate(t), 1e-9);
            assert_vec_close(surface.evaluate(1.0, t), rail2.evaluate(t), 1e-9);
        }
        assert!(NurbsSurface::sweep2(&rail1, &rail2, &[], 8).is_err());
    }

    #[test]
    fn network_srf_bilinear_grid() {
        let u0 = manual_line(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.0, 0.0));
        let u1 = manual_line(Vec3::new(0.0, 1.0, 1.0), Vec3::new(1.0, 1.0, 1.0));
        let v0 = manual_line(Vec3::new(0.0, 0.0, 0.0), Vec3::new(0.0, 1.0, 1.0));
        let v1 = manual_line(Vec3::new(1.0, 0.0, 0.0), Vec3::new(1.0, 1.0, 1.0));
        let surface = NurbsSurface::network_srf(&[u0, u1], &[v0, v1]).unwrap();
        for i in 0..=8 {
            for j in 0..=8 {
                let u = i as f64 / 8.0;
                let v = j as f64 / 8.0;
                assert_vec_close(surface.evaluate(u, v), Vec3::new(u, v, v), 1e-9);
            }
        }
    }

    #[test]
    fn network_srf_reproduces_every_member_curve() {
        let u_curves = [
            manual_line(Vec3::new(0.0, 0.0, 0.0), Vec3::new(4.0, 0.0, 0.0)),
            manual_line(Vec3::new(0.0, 2.0, 1.0), Vec3::new(4.0, 2.0, 1.0)),
            manual_line(Vec3::new(0.0, 4.0, 0.0), Vec3::new(4.0, 4.0, 0.0)),
        ];
        let v_curve_points = [
            [
                Vec3::new(0.0, 0.0, 0.0),
                Vec3::new(0.0, 2.0, 1.0),
                Vec3::new(0.0, 4.0, 0.0),
            ],
            [
                Vec3::new(2.0, 0.0, 0.0),
                Vec3::new(2.0, 2.0, 1.0),
                Vec3::new(2.0, 4.0, 0.0),
            ],
            [
                Vec3::new(4.0, 0.0, 0.0),
                Vec3::new(4.0, 2.0, 1.0),
                Vec3::new(4.0, 4.0, 0.0),
            ],
        ];
        let v_curves: Vec<NurbsCurve> = v_curve_points
            .iter()
            .map(|pts| NurbsCurve {
                degree: 1,
                knots: vec![0.0, 0.0, 0.5, 1.0, 1.0],
                control_points: pts
                    .iter()
                    .map(|p| ControlPoint {
                        pos: *p,
                        weight: 1.0,
                    })
                    .collect(),
                closed: false,
            })
            .collect();
        let surface = NurbsSurface::network_srf(&u_curves, &v_curves).unwrap();
        let stations = [0.0, 0.5, 1.0];
        for (i, curve) in u_curves.iter().enumerate() {
            for k in 0..=8 {
                let t = k as f64 / 8.0;
                assert_vec_close(surface.evaluate(t, stations[i]), curve.evaluate(t), 1e-9);
            }
        }
        for (j, curve) in v_curves.iter().enumerate() {
            for k in 0..=8 {
                let t = k as f64 / 8.0;
                assert_vec_close(surface.evaluate(stations[j], t), curve.evaluate(t), 1e-9);
            }
        }
        assert_vec_close(surface.evaluate(0.5, 0.5), Vec3::new(2.0, 2.0, 1.0), 1e-9);
        assert!(NurbsSurface::network_srf(&u_curves, &[]).is_err());
    }

    #[test]
    fn blend_srf_g1_between_planes() {
        let srf_a = NurbsSurface::plane(Plane::xy(), 4.0, 2.0);
        let srf_b =
            NurbsSurface::plane(Plane::xy(), 4.0, 2.0).translate(Vec3::new(0.0, 3.0, 1.0));
        let blend = NurbsSurface::blend_srf(&srf_a, 3, &srf_b, 2, 1.0, false).unwrap();
        assert_eq!(blend.degree_v, 3);
        for t in [0.0, 0.25, 0.5, 0.75, 1.0] {
            assert_vec_close(blend.evaluate(t, 0.0), srf_a.evaluate(t, 1.0), 1e-9);
            assert_vec_close(blend.evaluate(t, 1.0), srf_b.evaluate(t, 0.0), 1e-9);
            // G1: cross derivatives match the surfaces' own edge
            // derivatives at both seams.
            let (_, _, sv_start) = blend.derivatives(t, 0.0);
            assert_vec_close(sv_start, Vec3::new(0.0, 2.0, 0.0), 1e-9);
            let (_, _, sv_end) = blend.derivatives(t, 1.0);
            assert_vec_close(sv_end, Vec3::new(0.0, 2.0, 0.0), 1e-9);
        }
        // bulge = 1: matched tangents bow the ribbon outward.
        assert_vec_close(
            blend.evaluate(0.5, 0.25),
            Vec3::new(0.0, 1.34375, 0.15625),
            1e-9,
        );
        // bulge = 0: straight ruling between the edges.
        let flat = NurbsSurface::blend_srf(&srf_a, 3, &srf_b, 2, 0.0, false).unwrap();
        assert_vec_close(
            flat.evaluate(0.5, 0.25),
            Vec3::new(0.0, 1.15625, 0.15625),
            1e-9,
        );
        assert_vec_close(flat.evaluate(0.5, 0.5), Vec3::new(0.0, 1.5, 0.5), 1e-9);
        // Out-of-range edge indices are rejected.
        assert!(NurbsSurface::blend_srf(&srf_a, 4, &srf_b, 2, 1.0, false).is_err());
    }

    #[test]
    fn blend_srf_g2_matches_cross_derivatives() {
        let profile = manual_line(Vec3::new(2.0, 0.0, 0.0), Vec3::new(2.0, 0.0, 3.0));
        let cyl_a = NurbsSurface::revolve(&profile, Vec3::zero(), Vec3::unit_z(), 360.0);
        let cyl_b = cyl_a.translate(Vec3::new(0.0, 3.0, 0.0));
        let blend = NurbsSurface::blend_srf(&cyl_a, 3, &cyl_b, 2, 1.0, true).unwrap();
        assert_eq!(blend.degree_v, 5);
        for t in [0.0, 0.3, 0.5, 0.8, 1.0] {
            assert_vec_close(blend.evaluate(t, 0.0), cyl_a.evaluate(t, 1.0), 1e-9);
            assert_vec_close(blend.evaluate(t, 1.0), cyl_b.evaluate(t, 0.0), 1e-9);
            // G2: first and second cross derivatives match at the seams.
            let (_, _, sv_a, _, svv_a) = cyl_a.second_derivatives(t, 1.0);
            let (_, _, sv_blend, _, svv_blend) = blend.second_derivatives(t, 0.0);
            assert_vec_close(sv_blend, sv_a, 1e-6);
            assert_vec_close(svv_blend, svv_a, 1e-5);
            let (_, _, sv_b, _, svv_b) = cyl_b.second_derivatives(t, 0.0);
            let (_, _, sv_blend_b, _, svv_blend_b) = blend.second_derivatives(t, 1.0);
            assert_vec_close(sv_blend_b, sv_b, 1e-6);
            assert_vec_close(svv_blend_b, svv_b, 1e-5);
        }
    }

    #[test]
    fn closest_uv_finds_plane_projection() {
        let surface = NurbsSurface::plane(Plane::xy(), 4.0, 2.0);
        let (u, v, point, distance) = surface.closest_uv(Vec3::new(0.3, 0.7, 5.0));
        assert!((u - 0.575).abs() < 1e-6, "u {u}");
        assert!((v - 0.85).abs() < 1e-6, "v {v}");
        assert_vec_close(point, Vec3::new(0.3, 0.7, 0.0), 1e-6);
        assert!((distance - 5.0).abs() < 1e-6);
    }

    #[test]
    fn closest_uv_on_cylinder() {
        let profile = manual_line(Vec3::new(2.0, 0.0, 0.0), Vec3::new(2.0, 0.0, 3.0));
        let cylinder = NurbsSurface::revolve(&profile, Vec3::zero(), Vec3::unit_z(), 360.0);
        // Interior point on the axis plane: closest point sits on the
        // seam at radius 2.
        let (u, _v, point, distance) = cylinder.closest_uv(Vec3::new(0.5, 0.0, 1.5));
        assert!((u - 0.5).abs() < 1e-6, "u {u}");
        assert_vec_close(point, Vec3::new(2.0, 0.0, 1.5), 1e-6);
        assert!((distance - 1.5).abs() < 1e-6);
        // A point on the surface maps back to (near) zero distance.
        let p = cylinder.evaluate(0.3, 0.6);
        let (u2, v2, point2, distance2) = cylinder.closest_uv(p);
        assert!(distance2 < 1e-9, "distance {distance2}");
        assert_vec_close(point2, p, 1e-9);
        assert!(cylinder.evaluate(u2, v2).sub(p).length() < 1e-9);
    }

    #[test]
    fn tessellate_normals_are_exact_surface_normals() {
        let profile = manual_line(Vec3::new(2.0, 0.0, 0.0), Vec3::new(2.0, 0.0, 3.0));
        let cylinder = NurbsSurface::revolve(&profile, Vec3::zero(), Vec3::unit_z(), 360.0);
        let mesh = cylinder.tessellate(4, 8, "cylinder-normals");
        assert_eq!(mesh.normals.len(), mesh.positions.len());
        let (u0, u1) = cylinder.domain_u();
        let (v0, v1) = cylinder.domain_v();
        let stride = 8 + 1;
        for iu in 0..=4 {
            for iv in 0..=8 {
                let u = u0 + (u1 - u0) * iu as f64 / 4.0;
                let v = v0 + (v1 - v0) * iv as f64 / 8.0;
                let expected = cylinder.normal(u, v);
                let got = Vec3::from_f32(mesh.normals[iu * stride + iv]);
                assert_vec_close(got, expected, 1e-6);
                // Analytic cylinder normals are radial: perpendicular
                // to the axis and unit length.
                assert!(got.z.abs() < 1e-6);
                assert!((got.length() - 1.0).abs() < 1e-5);
            }
        }
    }
}
