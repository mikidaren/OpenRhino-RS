//! Rational tensor-product NURBS surfaces.
//!
//! Control points are stored row-major with index `iu * num_v + iv`, so
//! `control_points.len() == num_u * num_v`.  Evaluation is performed in
//! homogeneous coordinates using the frozen [`crate::basis`] API, which
//! gives exact partial derivatives and therefore an analytic unit normal.

use crate::basis::{basis_funs, clamped_uniform_knots, ders_basis_funs, validate_knots};
use crate::curve::{ControlPoint, NurbsCurve};
use crate::{NurbsError, NurbsResult};
use openrhino_geom::{Curve, CurveKind, Plane, TriMesh, Vec3};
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
        if control_points.len() != num_u * num_v {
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
        let num_u = unified[0].control_points.len();
        if num_u == 0 {
            return Self::plane(Plane::xy(), 1.0, 1.0);
        }
        let degree_u = unified[0].degree;
        let knots_u = unified[0].knots.clone();
        let nsec = unified.len();
        let degree_v = if nsec == 2 { 1 } else { 3.min(nsec - 1) };
        let params: Vec<f64> = (0..nsec)
            .map(|k| k as f64 / (nsec - 1) as f64)
            .collect();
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
        let rhs: Vec<Vec<f64>> = unified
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
                let cp = match &solved {
                    Some(rows) => {
                        let row = &rows[iv];
                        let h = [row[iu * 4], row[iu * 4 + 1], row[iu * 4 + 2], row[iu * 4 + 3]];
                        if h[3].is_finite() && h[3] > 1e-12 {
                            from_homogeneous(h)
                        } else {
                            unified[iv].control_points[iu]
                        }
                    }
                    None => unified[iv].control_points[iu],
                };
                control_points.push(cp);
            }
        }
        Self {
            degree_u,
            degree_v,
            knots_u,
            knots_v,
            num_u,
            num_v: nsec,
            control_points,
        }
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
}
