//! Full rational NURBS curves: homogeneous evaluation
//! `C(u) = sum(N_i w_i P_i) / sum(N_i w_i)`, the exact quotient-rule
//! derivative, Boehm knot insertion, splitting, control-point
//! editing (Rhino *PointsOn*), rigid / scaling transforms, and
//! exact rational circular arcs and circles.

use crate::basis::{basis_funs, clamped_uniform_knots, ders_basis_funs, find_span, validate_knots};
use crate::{NurbsError, NurbsResult};
use tomo_geom::{BoundingBox, Curve, CurveKind, Plane, Vec3};
use serde::{Deserialize, Serialize};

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

/// A weighted control point in homogeneous form `(w * P, w)`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ControlPoint {
    pub pos: Vec3,
    pub weight: f64,
}

impl ControlPoint {
    pub fn new(pos: Vec3, weight: f64) -> Self {
        Self { pos, weight }
    }

    /// Unit-weight (non-rational) control point at `pos`.
    pub fn unweighted(pos: Vec3) -> Self {
        Self { pos, weight: 1.0 }
    }

    fn homogeneous(&self) -> [f64; 4] {
        [
            self.weight * self.pos.x,
            self.weight * self.pos.y,
            self.weight * self.pos.z,
            self.weight,
        ]
    }

    fn from_homogeneous(h: [f64; 4]) -> Self {
        if h[3] == 0.0 {
            Self {
                pos: Vec3::zero(),
                weight: 0.0,
            }
        } else {
            Self {
                pos: Vec3::new(h[0] / h[3], h[1] / h[3], h[2] / h[3]),
                weight: h[3],
            }
        }
    }
}

/// Drops a duplicated closing point (`first ~= last`) for closed loops.
fn distinct_points(points: &[Vec3], closed: bool) -> Vec<Vec3> {
    if closed && points.len() > 1 && points[0].distance(points[points.len() - 1]) < 1e-9 {
        points[..points.len() - 1].to_vec()
    } else {
        points.to_vec()
    }
}

/// Weighted analogue of [`distinct_points`].
fn distinct_weighted(points: &[ControlPoint], closed: bool) -> Vec<ControlPoint> {
    if closed
        && points.len() > 1
        && points[0].pos.distance(points[points.len() - 1].pos) < 1e-9
    {
        points[..points.len() - 1].to_vec()
    } else {
        points.to_vec()
    }
}

/// Solve `matrix * x = rhs` (several right-hand sides packed as
/// points) by Gaussian elimination with partial pivoting.
fn solve_linear_system(matrix: Vec<Vec<f64>>, rhs: &[Vec3]) -> NurbsResult<Vec<Vec3>> {
    let n = rhs.len();
    if n == 0 || matrix.len() != n || matrix.iter().any(|row| row.len() != n) {
        return Err(invalid("interpolation system is not square"));
    }
    // Augmented rows: [A | b.x b.y b.z].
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

fn knot_multiplicity(knots: &[f64], u: f64) -> usize {
    knots.iter().filter(|&&value| value == u).count()
}

/// Parameter spacing for interpolation through authored points.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InterpolationKnotStyle {
    Uniform,
    Chord,
    SqrtChord,
}

/// A direction already resolved in world space, or the adjacent chord
/// when the endpoint was not snapped to another curve.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum InterpolationTangent {
    Chord,
    Direction { vector: Vec3 },
}

/// A rational B-spline curve.
///
/// `knots.len() == control_points.len() + degree + 1`; the
/// parameter domain is `[knots[degree], knots[control_points.len()]]`.
/// Open curves built by the constructors here use clamped knots over
/// `[0, 1]`; closed curves of degree >= 2 built from a control
/// polygon use a uniform periodic knot vector (also over `[0, 1]`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NurbsCurve {
    pub degree: usize,
    pub knots: Vec<f64>,
    pub control_points: Vec<ControlPoint>,
    pub closed: bool,
}

impl NurbsCurve {
    /// Validating constructor from explicit parts. Weights must be
    /// positive and finite; positions and knots must be finite.
    pub fn new(
        degree: usize,
        knots: Vec<f64>,
        control_points: Vec<ControlPoint>,
        closed: bool,
    ) -> NurbsResult<Self> {
        validate_knots(control_points.len(), degree, &knots)?;
        for cp in &control_points {
            if !finite_vec(cp.pos) {
                return Err(invalid("control point positions must be finite"));
            }
            if !cp.weight.is_finite() || cp.weight <= 0.0 {
                return Err(invalid(format!(
                    "control point weights must be positive and finite, got {}",
                    cp.weight
                )));
            }
        }
        Ok(Self {
            degree,
            knots,
            control_points,
            closed,
        })
    }

    /// Alias for [`NurbsCurve::new`].
    pub fn try_new(
        degree: usize,
        knots: Vec<f64>,
        control_points: Vec<ControlPoint>,
        closed: bool,
    ) -> NurbsResult<Self> {
        Self::new(degree, knots, control_points, closed)
    }

    /// Alias for [`NurbsCurve::new`].
    pub fn from_parts(
        degree: usize,
        knots: Vec<f64>,
        control_points: Vec<ControlPoint>,
        closed: bool,
    ) -> NurbsResult<Self> {
        Self::new(degree, knots, control_points, closed)
    }

    /// Non-validating constructor (internal kernels / trusted data).
    pub fn unchecked(
        degree: usize,
        knots: Vec<f64>,
        control_points: Vec<ControlPoint>,
        closed: bool,
    ) -> Self {
        Self {
            degree,
            knots,
            control_points,
            closed,
        }
    }

    /// Check this curve's knot vector and control points.
    pub fn validate(&self) -> NurbsResult<()> {
        validate_knots(self.control_points.len(), self.degree, &self.knots)?;
        for cp in &self.control_points {
            if !finite_vec(cp.pos) || !cp.weight.is_finite() || cp.weight <= 0.0 {
                return Err(invalid("control points must be finite with positive weights"));
            }
        }
        Ok(())
    }

    fn build_from_weighted(
        points: &[ControlPoint],
        degree: usize,
        closed: bool,
    ) -> NurbsResult<Self> {
        let distinct = distinct_weighted(points, closed);
        if distinct.is_empty() {
            return Err(invalid("at least one control point is required"));
        }
        if distinct.len() == 1 {
            return Self::new(0, vec![0.0, 1.0], distinct, closed);
        }
        if !closed {
            let eff = degree.min(distinct.len() - 1);
            let knots = clamped_uniform_knots(distinct.len(), eff);
            return Self::new(eff, knots, distinct, false);
        }
        // Closed.
        if distinct.len() == 2 {
            let mut cps = distinct.clone();
            cps.push(distinct[0]);
            let knots = clamped_uniform_knots(cps.len(), 1);
            return Self::new(1, knots, cps, true);
        }
        let m = distinct.len();
        let eff = degree.min(m - 1);
        if eff <= 1 {
            let mut cps = distinct.clone();
            cps.push(distinct[0]);
            let knots = clamped_uniform_knots(cps.len(), eff);
            return Self::new(eff, knots, cps, true);
        }
        // Periodic uniform B-spline over [0, 1]: cyclically extended
        // control points (shifted by one) and uniform knots
        // (j - eff) / m, so the curve loops smoothly and
        // evaluate(0) == evaluate(1).
        let num_ctrl = m + eff;
        let cps: Vec<ControlPoint> = (0..num_ctrl)
            .map(|j| {
                let idx = (j as i64 - 1).rem_euclid(m as i64) as usize;
                distinct[idx]
            })
            .collect();
        let knots: Vec<f64> = (0..=(m + 2 * eff))
            .map(|j| (j as f64 - eff as f64) / m as f64)
            .collect();
        Self::new(eff, knots, cps, true)
    }

    /// Curve from (unweighted) control points of the given degree.
    /// Open curves get clamped uniform knots over `[0, 1]`; closed
    /// curves of degree >= 2 get a smooth periodic knot vector and
    /// degree-1 closed curves repeat the first point. The degree is
    /// clamped to `points.len() - 1`.
    pub fn from_control_points(
        points: &[Vec3],
        degree: usize,
        closed: bool,
    ) -> NurbsResult<Self> {
        let weighted: Vec<ControlPoint> = points.iter().map(|&pos| ControlPoint::unweighted(pos)).collect();
        Self::build_from_weighted(&weighted, degree, closed)
    }

    /// Alias for [`NurbsCurve::from_control_points`].
    pub fn from_points(points: &[Vec3], degree: usize, closed: bool) -> NurbsResult<Self> {
        Self::from_control_points(points, degree, closed)
    }

    /// Curve from rational (weighted) control points.
    pub fn from_weighted_control_points(
        points: &[ControlPoint],
        degree: usize,
        closed: bool,
    ) -> NurbsResult<Self> {
        Self::build_from_weighted(points, degree, closed)
    }

    /// Alias for [`NurbsCurve::from_weighted_control_points`].
    pub fn from_rational_control_points(
        points: &[ControlPoint],
        degree: usize,
        closed: bool,
    ) -> NurbsResult<Self> {
        Self::build_from_weighted(points, degree, closed)
    }

    /// Curve from (unweighted positions, per-point weights) of the
    /// given degree.
    ///
    /// `degree` may be any value in `1..=7`; it is clamped to that
    /// range and further clamped to `points.len() - 1` (for a
    /// closed curve, to the count after closing). Requires at
    /// least two points, exactly one weight per point, and every
    /// weight finite and strictly positive. Open curves use a
    /// clamped uniform knot vector over `[0, 1]`. A closed curve
    /// whose first and last points differ is closed cleanly by
    /// appending the first weighted point at the end (a duplicated
    /// closing point is dropped first), also with a uniform
    /// clamped knot vector, so it starts and ends at the same
    /// point.
    pub fn from_weighted_points(
        points: &[Vec3],
        weights: &[f64],
        degree: usize,
        closed: bool,
    ) -> NurbsResult<Self> {
        if points.len() < 2 {
            return Err(invalid("from_weighted_points requires at least two points"));
        }
        if weights.len() != points.len() {
            return Err(invalid(format!(
                "expected {} weights for {} points, got {}",
                points.len(),
                points.len(),
                weights.len()
            )));
        }
        for (i, (&pos, &weight)) in points.iter().zip(weights).enumerate() {
            if !finite_vec(pos) {
                return Err(invalid(format!("point {i} must be finite")));
            }
            if !weight.is_finite() || weight <= 0.0 {
                return Err(invalid(format!(
                    "weight {i} must be positive and finite, got {weight}"
                )));
            }
        }
        let mut cps: Vec<ControlPoint> = points
            .iter()
            .zip(weights)
            .map(|(&pos, &weight)| ControlPoint::new(pos, weight))
            .collect();
        if closed {
            if cps.len() > 1 && cps[0].pos.distance(cps[cps.len() - 1].pos) < 1e-9 {
                cps.pop();
            }
            let first = cps[0];
            cps.push(first);
        }
        let eff = degree.clamp(1, 7).min(cps.len() - 1);
        let knots = clamped_uniform_knots(cps.len(), eff);
        Self::new(eff, knots, cps, closed)
    }

    /// Straight line from `a` to `b` (degree 1, domain `[0, 1]`).
    pub fn line(a: Vec3, b: Vec3) -> Self {
        Self {
            degree: 1,
            knots: vec![0.0, 0.0, 1.0, 1.0],
            control_points: vec![ControlPoint::unweighted(a), ControlPoint::unweighted(b)],
            closed: false,
        }
    }

    /// Piecewise-linear curve through `points` (degree 1). A
    /// duplicated closing point is dropped for closed polylines.
    pub fn polyline(points: &[Vec3], closed: bool) -> NurbsResult<Self> {
        if points.is_empty() {
            return Err(invalid("polyline requires at least one point"));
        }
        Self::from_control_points(points, 1, closed)
    }

    /// Infallible polyline: falls back to a degenerate line at the
    /// origin for empty input.
    pub fn from_polyline(points: &[Vec3], closed: bool) -> Self {
        Self::polyline(points, closed)
            .unwrap_or_else(|_| Self::line(Vec3::zero(), Vec3::zero()))
    }

    /// Cubic curve *interpolating* `points`: the curve passes
    /// exactly through every point. Open curves use chord-length
    /// parameters with Piegl's knot averaging; closed curves use a
    /// periodic uniform cubic interpolation, cyclically extended
    /// over `[0, 1]`.
    pub fn interpolate_cubic(points: &[Vec3], closed: bool) -> NurbsResult<Self> {
        if points.is_empty() {
            return Err(invalid("interpolation requires at least one point"));
        }
        if points.iter().any(|p| !finite_vec(*p)) {
            return Err(invalid("interpolation points must be finite"));
        }
        let distinct = distinct_points(points, closed);
        if distinct.len() == 1 {
            return Self::new(
                0,
                vec![0.0, 1.0],
                vec![ControlPoint::unweighted(distinct[0])],
                closed,
            );
        }
        if distinct.len() == 2 {
            if closed {
                return Self::polyline(&distinct, true);
            }
            return Ok(Self::line(distinct[0], distinct[1]));
        }
        if closed {
            return Self::interpolate_closed_cubic(&distinct);
        }
        let n = distinct.len();
        // Chord-length parameters, uniform if any segment degenerates.
        let mut params = vec![0.0; n];
        let mut increments: Vec<f64> = distinct
            .windows(2)
            .map(|w| w[0].distance(w[1]))
            .collect();
        if increments.iter().any(|d| *d <= 0.0) {
            increments = vec![1.0; n - 1];
        }
        let total: f64 = increments.iter().sum();
        if total <= 0.0 {
            return Err(invalid("interpolation points must span a positive length"));
        }
        let mut acc = 0.0;
        for i in 1..n {
            acc += increments[i - 1];
            params[i] = acc / total;
        }
        Self::interpolate_open_cubic(&distinct, &params)
    }

    /// Open interpolation with explicit knot spacing and the exact
    /// parameter of each through-point.
    pub fn interpolate_open_cubic_with_style(
        points: &[Vec3],
        style: InterpolationKnotStyle,
    ) -> NurbsResult<(Self, Vec<f64>)> {
        if points.len() < 2 || points.iter().any(|p| !finite_vec(*p)) {
            return Err(invalid("interpolation needs finite through-points"));
        }
        let params = Self::interpolation_parameters(points, style)?;
        let curve = Self::interpolate_open_cubic(points, &params)?;
        Ok((curve, params))
    }

    /// Open cubic interpolation with directed endpoint tangents. An
    /// unspecified end uses the natural condition (zero second derivative).
    /// The directions do not set speed: the endpoint uses the speed of its
    /// adjacent chord over the authored parameter interval.
    pub fn interpolate_cubic_with_tangents(
        points: &[Vec3],
        style: InterpolationKnotStyle,
        start: Option<InterpolationTangent>,
        end: Option<InterpolationTangent>,
    ) -> NurbsResult<(Self, Vec<f64>)> {
        if start.is_none() && end.is_none() {
            return Self::interpolate_open_cubic_with_style(points, style);
        }
        if points.len() < 2 || points.iter().any(|p| !finite_vec(*p)) {
            return Err(invalid("interpolation needs finite through-points"));
        }
        let params = Self::interpolation_parameters(points, style)?;
        let degree = 3;
        let n = points.len() + 2;
        let origin = points[0];
        let end_point = points[points.len() - 1];
        let mut knots = vec![0.0; 4];
        knots.extend_from_slice(&params[1..params.len() - 1]);
        knots.extend([1.0; 4]);

        let mut poles = vec![Vec3::zero(); n];
        poles[0] = origin;
        poles[n - 1] = end_point;
        if let Some(start) = start {
            poles[1] = Self::interpolation_tangent_handle(origin, points[1] - origin, start, 1.0)?;
        }
        if let Some(end) = end {
            let chord = end_point - points[points.len() - 2];
            poles[n - 2] = Self::interpolation_tangent_handle(end_point, chord, end, -1.0)?;
        }
        let first = 1 + usize::from(start.is_some());
        let past = n - 1 - usize::from(end.is_some());
        if first < past {
            let mut matrix = Vec::with_capacity(past - first);
            let mut rhs = Vec::with_capacity(past - first);
            let mut add_row = |index: usize, weights: &[f64], mut value: Vec3| {
                let mut row = vec![0.0; past - first];
                for (i, &weight) in (index..).zip(weights) {
                    if (first..past).contains(&i) {
                        row[i - first] = weight;
                    } else if weight != 0.0 {
                        value = value - (poles[i] - origin).scale(weight);
                    }
                }
                matrix.push(row);
                rhs.push(value);
            };
            for (&u, &point) in params[1..params.len() - 1].iter().zip(&points[1..points.len() - 1]) {
                let span = find_span(n - 1, degree, u, &knots);
                add_row(span - degree, &basis_funs(span, u, degree, &knots), point - origin);
            }
            // Zero second derivative means the first two derivative poles
            // agree, and analogously at the end. These ratios keep the
            // natural-end equations on the scale of the point equations.
            if start.is_none() {
                let r = knots[4] / knots[5];
                add_row(0, &[-1.0, 1.0 + r, -r], Vec3::zero());
            }
            if end.is_none() {
                let r = (1.0 - knots[n - 1]) / (1.0 - knots[n - 2]);
                add_row(n - 3, &[-r, 1.0 + r, -1.0], Vec3::zero());
            }
            for (pole, local) in poles[first..past].iter_mut().zip(solve_linear_system(matrix, &rhs)?) {
                *pole = origin + local;
            }
        }
        let controls = poles.into_iter().map(ControlPoint::unweighted).collect();
        Ok((Self::new(degree, knots, controls, false)?, params))
    }

    fn interpolation_tangent_handle(
        endpoint: Vec3,
        chord: Vec3,
        tangent: InterpolationTangent,
        sign: f64,
    ) -> NurbsResult<Vec3> {
        let vector = match tangent {
            InterpolationTangent::Chord => chord,
            InterpolationTangent::Direction { vector } => vector,
        };
        let max = vector.x.abs().max(vector.y.abs()).max(vector.z.abs());
        if max == 0.0 || !finite_vec(vector) {
            return Err(invalid("an endpoint tangent needs a finite nonzero direction"));
        }
        let scaled = Vec3::new(vector.x / max, vector.y / max, vector.z / max);
        let dir = scaled.scale(1.0 / scaled.length());
        let pole = endpoint + dir.scale(sign * Self::interpolation_chord_length(chord) / 3.0);
        let stored = (pole - endpoint).scale(sign);
        // Test the actual world-space handle, not the pre-rounding vector.
        // Its off-axis distance is measured at the point-curve model tolerance.
        if !(stored.dot(dir) > 0.0) || stored.cross(dir).length() > 1e-9 {
            return Err(invalid("the endpoint tangent is unrepresentable at the authored point"));
        }
        Ok(pole)
    }

    fn interpolation_chord_length(d: Vec3) -> f64 {
        let scale = d.x.abs().max(d.y.abs()).max(d.z.abs());
        if scale == 0.0 {
            return 0.0;
        }
        let (x, y, z) = (d.x / scale, d.y / scale, d.z / scale);
        // The parameter knots are persisted. Avoid platform hypot
        // implementations rounding the chord differently.
        scale * ((x * x + y * y) + z * z).sqrt()
    }

    fn interpolation_parameters(
        points: &[Vec3],
        style: InterpolationKnotStyle,
    ) -> NurbsResult<Vec<f64>> {
        let spacing = |a, b| {
            if style == InterpolationKnotStyle::Uniform {
                return 1.0;
            }
            let length = Self::interpolation_chord_length(b - a);
            if style == InterpolationKnotStyle::SqrtChord {
                length.sqrt()
            } else {
                length
            }
        };
        let mut params = vec![0.0];
        let mut total = 0.0;
        for pair in points.windows(2) {
            total += spacing(pair[0], pair[1]);
            params.push(total);
        }
        params.iter_mut().for_each(|u| *u /= total);
        if !total.is_finite()
            || params.windows(2).any(|w| !(w[0] < w[1]))
        {
            return Err(invalid("interpolation distances cannot give distinct parameters"));
        }
        Ok(params)
    }

    fn interpolate_open_cubic(distinct: &[Vec3], params: &[f64]) -> NurbsResult<Self> {
        let n = distinct.len();
        let degree = 3usize.min(n - 1);
        // Clamped knots with interior knots by averaging parameters.
        let mut knots = vec![0.0; n + degree + 1];
        for slot in knots.iter_mut().skip(n) {
            *slot = 1.0;
        }
        if n > degree + 1 {
            for j in 1..=(n - degree - 1) {
                let avg: f64 = params[j..(j + degree)].iter().sum::<f64>() / degree as f64;
                knots[degree + j] = avg;
            }
        }
        let mut matrix = vec![vec![0.0; n]; n];
        for i in 0..n {
            if i == 0 {
                matrix[i][0] = 1.0;
            } else if i == n - 1 {
                matrix[i][n - 1] = 1.0;
            } else {
                let u = params[i];
                let span = find_span(n - 1, degree, u, &knots);
                let basis = basis_funs(span, u, degree, &knots);
                for (k, value) in basis.iter().enumerate() {
                    let col = span + k - degree;
                    if col < n {
                        matrix[i][col] = *value;
                    }
                }
            }
        }
        let solved = solve_linear_system(matrix, distinct)?;
        let cps: Vec<ControlPoint> = solved.iter().map(|&pos| ControlPoint::unweighted(pos)).collect();
        Self::new(degree, knots, cps, false)
    }

    fn interpolate_closed_cubic(distinct: &[Vec3]) -> NurbsResult<Self> {
        let m = distinct.len();
        let degree = 3usize;
        let num_q = m + degree;
        let knots: Vec<f64> = (0..=(m + 2 * degree))
            .map(|j| (j as f64 - degree as f64) / m as f64)
            .collect();
        let mut matrix = vec![vec![0.0; m]; m];
        for i in 0..m {
            let u = i as f64 / m as f64;
            let span = find_span(num_q - 1, degree, u, &knots);
            let basis = basis_funs(span, u, degree, &knots);
            for (k, value) in basis.iter().enumerate() {
                let q_idx = (span + k) as i64 - degree as i64;
                let c_idx = (q_idx - 1).rem_euclid(m as i64) as usize;
                matrix[i][c_idx] += *value;
            }
        }
        let solved = solve_linear_system(matrix, distinct)?;
        let cps: Vec<ControlPoint> = (0..num_q)
            .map(|j| {
                let idx = (j as i64 - 1).rem_euclid(m as i64) as usize;
                ControlPoint::unweighted(solved[idx])
            })
            .collect();
        Self::new(degree, knots, cps, true)
    }

    /// Exact circular arc of `radius` in `plane` from `start_deg` to
    /// `end_deg` (degrees, may be clockwise or exceed 360). The arc
    /// is split into rational quadratic spans of at most 90 degrees:
    /// each span has weights `(1, cos(half_span), 1)` and its middle
    /// control point on the tangent intersection
    /// `center + r / cos(half_span) * mid_direction`, so every
    /// evaluated point lies exactly on the circle.
    pub fn arc_on_plane(
        plane: Plane,
        radius: f64,
        start_deg: f64,
        end_deg: f64,
    ) -> NurbsResult<Self> {
        if !finite_plane(&plane) {
            return Err(invalid("plane frame must be finite"));
        }
        if !radius.is_finite() || radius <= 0.0 {
            return Err(invalid("arc radius must be positive and finite"));
        }
        if !start_deg.is_finite() || !end_deg.is_finite() {
            return Err(invalid("arc angles must be finite"));
        }
        let sweep_deg = end_deg - start_deg;
        if !sweep_deg.is_finite() || sweep_deg.abs() > 360_000.0 {
            return Err(invalid("arc sweep angle is too large"));
        }
        let start_rad = start_deg.to_radians();
        let on_circle = |angle_rad: f64| {
            plane.point_at(radius * angle_rad.cos(), radius * angle_rad.sin())
        };
        if sweep_deg.abs() < 1e-12 {
            let p = on_circle(start_rad);
            let cps = vec![
                ControlPoint::new(p, 1.0),
                ControlPoint::new(p, 1.0),
                ControlPoint::new(p, 1.0),
            ];
            return Self::new(2, vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0], cps, false);
        }
        let n_spans = ((sweep_deg.abs() / 90.0).ceil() as usize).max(1);
        let mut cps: Vec<ControlPoint> = Vec::with_capacity(2 * n_spans + 1);
        for s in 0..n_spans {
            let a0 = start_deg + sweep_deg * s as f64 / n_spans as f64;
            let a1 = start_deg + sweep_deg * (s + 1) as f64 / n_spans as f64;
            let mid_rad = ((a0 + a1) * 0.5).to_radians();
            let half_rad = ((a1 - a0) * 0.5).to_radians();
            let w_mid = half_rad.cos();
            let reach = if w_mid.abs() < 1e-12 {
                radius
            } else {
                radius / w_mid
            };
            let p_mid = plane.point_at(reach * mid_rad.cos(), reach * mid_rad.sin());
            let p_end = on_circle(a1.to_radians());
            if s == 0 {
                cps.push(ControlPoint::new(on_circle(a0.to_radians()), 1.0));
            }
            cps.push(ControlPoint::new(p_mid, w_mid.abs()));
            cps.push(ControlPoint::new(p_end, 1.0));
        }
        let mut knots = vec![0.0, 0.0, 0.0];
        for s in 1..n_spans {
            let t = s as f64 / n_spans as f64;
            knots.push(t);
            knots.push(t);
        }
        knots.extend([1.0, 1.0, 1.0]);
        let turns = sweep_deg / 360.0;
        let closed = turns != 0.0 && (turns - turns.round()).abs() < 1e-9;
        Self::new(2, knots, cps, closed)
    }

    /// Infallible arc: sanitizes a non-positive radius / non-finite
    /// angles to a valid arc instead of panicking.
    pub fn arc(plane: Plane, radius: f64, start_deg: f64, end_deg: f64) -> Self {
        let radius = sanitize_positive(radius, 1.0);
        let start_deg = if start_deg.is_finite() { start_deg } else { 0.0 };
        let end_deg = if end_deg.is_finite() { end_deg } else { start_deg + 90.0 };
        Self::arc_on_plane(plane, radius, start_deg, end_deg)
            .unwrap_or_else(|_| Self::line(plane.origin, plane.origin))
    }

    /// Exact full circle: degree-2 rational curve with 9 control
    /// points (four 90-degree spans), weights
    /// `[1, sqrt(2)/2, 1, sqrt(2)/2, ...]`, domain `[0, 1]`.
    pub fn circle_on_plane(plane: Plane, radius: f64) -> NurbsResult<Self> {
        if !finite_plane(&plane) {
            return Err(invalid("plane frame must be finite"));
        }
        if !radius.is_finite() || radius <= 0.0 {
            return Err(invalid("circle radius must be positive and finite"));
        }
        let w = std::f64::consts::FRAC_1_SQRT_2;
        let local = [
            (radius, 0.0),
            (radius, radius),
            (0.0, radius),
            (-radius, radius),
            (-radius, 0.0),
            (-radius, -radius),
            (0.0, -radius),
            (radius, -radius),
            (radius, 0.0),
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
        Self::new(2, knots, cps, true)
    }

    /// Infallible circle: sanitizes a non-positive radius instead of
    /// panicking.
    pub fn circle(plane: Plane, radius: f64) -> Self {
        Self::circle_on_plane(plane, sanitize_positive(radius, 1.0))
            .unwrap_or_else(|_| Self::line(plane.origin, plane.origin))
    }

    /// Axis-aligned (in `plane` axes) rectangle of `width` by
    /// `depth` centred on the plane origin: a closed degree-1 curve.
    pub fn rectangle_on_plane(plane: Plane, width: f64, depth: f64) -> NurbsResult<Self> {
        if !finite_plane(&plane) {
            return Err(invalid("plane frame must be finite"));
        }
        if !width.is_finite() || width <= 0.0 || !depth.is_finite() || depth <= 0.0 {
            return Err(invalid("rectangle width and depth must be positive and finite"));
        }
        let hw = width * 0.5;
        let hd = depth * 0.5;
        let corners = [
            plane.point_at(-hw, -hd),
            plane.point_at(hw, -hd),
            plane.point_at(hw, hd),
            plane.point_at(-hw, hd),
        ];
        Self::polyline(&corners, true)
    }

    /// Infallible rectangle: sanitizes non-positive sizes.
    pub fn rectangle(plane: Plane, width: f64, depth: f64) -> Self {
        Self::rectangle_on_plane(
            plane,
            sanitize_positive(width, 1.0),
            sanitize_positive(depth, 1.0),
        )
        .unwrap_or_else(|_| Self::line(plane.origin, plane.origin))
    }

    /// Parameter domain `(knots[degree], knots[num_control_points])`.
    pub fn domain(&self) -> (f64, f64) {
        if self.control_points.is_empty() || self.knots.is_empty() {
            return (0.0, 0.0);
        }
        let start = self
            .knots
            .get(self.degree)
            .copied()
            .unwrap_or_else(|| self.knots[0]);
        let end = self
            .knots
            .get(self.control_points.len())
            .copied()
            .unwrap_or_else(|| *self.knots.last().unwrap());
        (start, end)
    }

    fn clamp_to_domain(&self, u: f64) -> f64 {
        let (start, end) = self.domain();
        if start < end {
            u.clamp(start, end)
        } else {
            start
        }
    }

    fn span_at(&self, u: f64) -> usize {
        let n = self.control_points.len().saturating_sub(1);
        find_span(n, self.degree, u, &self.knots)
    }

    /// Exact rational point at `u` (clamped to the domain):
    /// `sum(N_i w_i P_i) / sum(N_i w_i)`.
    pub fn evaluate(&self, u: f64) -> Vec3 {
        if self.control_points.is_empty() {
            return Vec3::zero();
        }
        if self.control_points.len() == 1 {
            return self.control_points[0].pos;
        }
        let u = self.clamp_to_domain(u);
        let span = self.span_at(u);
        let basis = basis_funs(span, u, self.degree, &self.knots);
        let first = span.saturating_sub(self.degree);
        let mut numerator = Vec3::zero();
        let mut denominator = 0.0;
        for (k, value) in basis.iter().enumerate() {
            let idx = first + k;
            if idx >= self.control_points.len() || *value == 0.0 {
                continue;
            }
            let cp = &self.control_points[idx];
            let weighted = value * cp.weight;
            numerator = numerator + cp.pos.scale(weighted);
            denominator += weighted;
        }
        if denominator.abs() < 1e-300 {
            Vec3::zero()
        } else {
            numerator.scale(1.0 / denominator)
        }
    }

    /// Alias for [`NurbsCurve::evaluate`].
    pub fn point_at(&self, u: f64) -> Vec3 {
        self.evaluate(u)
    }

    /// Exact derivative `C'(u)` by the quotient rule applied to the
    /// homogeneous numerator / denominator curves.
    pub fn derivative(&self, u: f64) -> Vec3 {
        if self.control_points.len() <= 1 {
            return Vec3::zero();
        }
        let u = self.clamp_to_domain(u);
        let span = self.span_at(u);
        let ders = ders_basis_funs(span, u, self.degree, 1, &self.knots);
        let first = span.saturating_sub(self.degree);
        let mut numerator = Vec3::zero();
        let mut denominator = 0.0;
        let mut d_numerator = Vec3::zero();
        let mut d_denominator = 0.0;
        for k in 0..=self.degree {
            let idx = first + k;
            if idx >= self.control_points.len() {
                continue;
            }
            let cp = &self.control_points[idx];
            let n_val = ders[0][k];
            let dn_val = ders[1][k];
            numerator = numerator + cp.pos.scale(n_val * cp.weight);
            denominator += n_val * cp.weight;
            d_numerator = d_numerator + cp.pos.scale(dn_val * cp.weight);
            d_denominator += dn_val * cp.weight;
        }
        if denominator.abs() < 1e-300 {
            return Vec3::zero();
        }
        let point = numerator.scale(1.0 / denominator);
        (d_numerator - point.scale(d_denominator)).scale(1.0 / denominator)
    }

    /// Unit tangent at `u` (zero vector where the derivative vanishes).
    pub fn tangent(&self, u: f64) -> Vec3 {
        self.derivative(u).normalize()
    }

    /// Exact second derivative `C''(u)` (zero for a degree-0 or
    /// single-point curve). With the homogeneous curve `A(u)` and
    /// weight `W(u)` (`C = A / W`, `A = C * W`), differentiating
    /// twice gives `A'' = C'' * W + 2 * C' * W' + C * W''`, hence
    /// `C'' = (A'' - 2 * C' * W' - C * W'') / W` using the
    /// homogeneous first and second derivatives from
    /// [`ders_basis_funs`].
    pub fn second_derivative(&self, u: f64) -> Vec3 {
        if self.control_points.len() <= 1 || self.degree == 0 {
            return Vec3::zero();
        }
        let u = self.clamp_to_domain(u);
        let span = self.span_at(u);
        let ders = ders_basis_funs(span, u, self.degree, 2, &self.knots);
        let first = span.saturating_sub(self.degree);
        let mut numerator = Vec3::zero();
        let mut denominator = 0.0;
        let mut d_numerator = Vec3::zero();
        let mut d_denominator = 0.0;
        let mut dd_numerator = Vec3::zero();
        let mut dd_denominator = 0.0;
        for k in 0..=self.degree {
            let idx = first + k;
            if idx >= self.control_points.len() {
                continue;
            }
            let cp = &self.control_points[idx];
            numerator = numerator + cp.pos.scale(ders[0][k] * cp.weight);
            denominator += ders[0][k] * cp.weight;
            d_numerator = d_numerator + cp.pos.scale(ders[1][k] * cp.weight);
            d_denominator += ders[1][k] * cp.weight;
            dd_numerator = dd_numerator + cp.pos.scale(ders[2][k] * cp.weight);
            dd_denominator += ders[2][k] * cp.weight;
        }
        if denominator.abs() < 1e-300 {
            return Vec3::zero();
        }
        let point = numerator.scale(1.0 / denominator);
        let d_point = (d_numerator - point.scale(d_denominator)).scale(1.0 / denominator);
        (dd_numerator - d_point.scale(2.0 * d_denominator) - point.scale(dd_denominator))
            .scale(1.0 / denominator)
    }

    /// Boehm single knot insertion at `u` (strictly inside the
    /// domain, multiplicity below `degree`). Performed in
    /// homogeneous coordinates, so the rational shape is preserved
    /// exactly.
    pub fn insert_knot(&self, u: f64) -> NurbsResult<Self> {
        if self.control_points.is_empty() {
            return Err(invalid("cannot insert a knot into an empty curve"));
        }
        if !u.is_finite() {
            return Err(invalid("inserted knot must be finite"));
        }
        let (start, end) = self.domain();
        if !(u > start && u < end) {
            return Err(invalid(format!(
                "knot {u} must lie strictly inside the domain ({start}, {end})"
            )));
        }
        let p = self.degree;
        let s = knot_multiplicity(&self.knots, u);
        if p == 0 {
            if s >= 1 {
                return Err(invalid("knot already present in a degree-0 curve"));
            }
        } else if s >= p {
            return Err(invalid(format!(
                "knot multiplicity {s} already equals degree {p}"
            )));
        }
        let n_last = self.control_points.len() - 1;
        let k = find_span(n_last, p, u, &self.knots) as i64;
        let p_i = p as i64;
        let s_i = s as i64;

        let old_h: Vec<[f64; 4]> = self
            .control_points
            .iter()
            .map(ControlPoint::homogeneous)
            .collect();
        let mut new_h = vec![[0.0; 4]; old_h.len() + 1];

        // Left block: indices 0 ..= k - p unchanged.
        if k - p_i >= 0 {
            for i in 0..=(k - p_i) as usize {
                new_h[i] = old_h[i];
            }
        }
        // Right block: indices k - s ..= n shifted by one.
        let right_start = k - s_i;
        if right_start < 0 {
            return Err(invalid("invalid span for knot insertion"));
        }
        for i in right_start..=(n_last as i64) {
            new_h[(i + 1) as usize] = old_h[i as usize];
        }
        // Middle block: Boehm convex combinations of the originals.
        let mut i = k - p_i + 1;
        while i <= k - s_i {
            if i >= 1 && i as usize <= n_last {
                let iu = i as usize;
                let denom = if iu + p < self.knots.len() {
                    self.knots[iu + p] - self.knots[iu]
                } else {
                    0.0
                };
                let alpha = if denom == 0.0 {
                    0.0
                } else {
                    (u - self.knots[iu]) / denom
                };
                let mut blended = [0.0; 4];
                for c in 0..4 {
                    blended[c] =
                        alpha * old_h[iu][c] + (1.0 - alpha) * old_h[iu - 1][c];
                }
                new_h[iu] = blended;
            }
            i += 1;
        }

        let mut new_knots = self.knots.clone();
        let insert_at = ((k + 1) as usize).min(new_knots.len());
        new_knots.insert(insert_at, u);
        let controls: Vec<ControlPoint> = new_h
            .iter()
            .map(|&h| ControlPoint::from_homogeneous(h))
            .collect();
        Ok(Self {
            degree: self.degree,
            knots: new_knots,
            control_points: controls,
            closed: self.closed,
        })
    }

    /// Split the curve at `u` (strictly inside the domain) by
    /// inserting `u` to multiplicity `degree` and extracting the
    /// two sub-curves, which keep the original absolute parameters:
    /// the left half spans `[domain_start, u]`, the right half
    /// `[u, domain_end]`, and both halves reproduce the original
    /// curve exactly on their sub-domains.
    pub fn split(&self, u: f64) -> NurbsResult<(Self, Self)> {
        if self.control_points.is_empty() {
            return Err(invalid("cannot split an empty curve"));
        }
        if !u.is_finite() {
            return Err(invalid("split parameter must be finite"));
        }
        let (start, end) = self.domain();
        if !(u > start && u < end) {
            return Err(invalid(format!(
                "split parameter {u} must lie strictly inside the domain ({start}, {end})"
            )));
        }
        let p = self.degree;
        if p == 0 {
            return self.split_degree_zero(u);
        }
        let mut current = self.clone();
        let mut s = knot_multiplicity(&current.knots, u);
        if s > p {
            return Err(invalid("split knot multiplicity exceeds degree"));
        }
        while s < p {
            current = current.insert_knot(u)?;
            s += 1;
        }
        let k = current
            .knots
            .iter()
            .rposition(|&value| value == u)
            .ok_or_else(|| invalid("split knot missing after insertion"))?;
        if k < p {
            return Err(invalid("split span is invalid"));
        }
        let left_controls: Vec<ControlPoint> = current.control_points[..=(k - p)].to_vec();
        let mut left_knots: Vec<f64> = current.knots[..=k].to_vec();
        left_knots.push(u);
        let right_controls: Vec<ControlPoint> = current.control_points[(k - p)..].to_vec();
        let mut right_knots = vec![u; p + 1];
        right_knots.extend_from_slice(&current.knots[(k + 1)..]);
        if left_knots.len() != left_controls.len() + p + 1
            || right_knots.len() != right_controls.len() + p + 1
        {
            return Err(invalid("split produced inconsistent knot vectors"));
        }
        Ok((
            Self {
                degree: p,
                knots: left_knots,
                control_points: left_controls,
                closed: false,
            },
            Self {
                degree: p,
                knots: right_knots,
                control_points: right_controls,
                closed: false,
            },
        ))
    }

    /// Split the curve at `t`; alias for [`NurbsCurve::split`].
    pub fn split_at(&self, t: f64) -> NurbsResult<(Self, Self)> {
        self.split(t)
    }

    /// Closest point on the curve to `point`, returned as
    /// `(u, C(u), |C(u) - point|)`.
    ///
    /// A dense uniform sampling (513 parameters over the domain)
    /// brackets the global nearest sample; Newton iteration on
    /// `g(u) = (C(u) - point) . C'(u)` with
    /// `g'(u) = |C'(u)|^2 + (C(u) - point) . C''(u)` then refines
    /// the parameter inside that bracket. The best parameter seen
    /// (dense sample or any Newton iterate) wins, so the result is
    /// never worse than the dense sample.
    pub fn closest_param(&self, point: Vec3) -> (f64, Vec3, f64) {
        let (lo, hi) = self.domain();
        if self.control_points.is_empty() {
            return (lo, Vec3::zero(), point.length());
        }
        if self.control_points.len() == 1 {
            let pos = self.control_points[0].pos;
            return (0.5 * (lo + hi), pos, pos.distance(point));
        }
        if !(hi > lo) || !point.x.is_finite() || !point.y.is_finite() || !point.z.is_finite() {
            let nearest = self.evaluate(lo);
            return (lo, nearest, nearest.distance(point));
        }
        const DENSE: usize = 512;
        let mut best_i = 0usize;
        let mut best_u = lo;
        let mut best_point = self.evaluate(lo);
        let mut best_dist = best_point.distance(point);
        for i in 1..=DENSE {
            let u = lo + (hi - lo) * i as f64 / DENSE as f64;
            let candidate = self.evaluate(u);
            let dist = candidate.distance(point);
            if dist < best_dist {
                best_dist = dist;
                best_u = u;
                best_point = candidate;
                best_i = i;
            }
        }
        let bracket_lo = if best_i == 0 {
            lo
        } else {
            lo + (hi - lo) * (best_i - 1) as f64 / DENSE as f64
        };
        let bracket_hi = if best_i >= DENSE {
            hi
        } else {
            lo + (hi - lo) * (best_i + 1) as f64 / DENSE as f64
        };
        let mut u = best_u;
        for _ in 0..50 {
            let curve_point = self.evaluate(u);
            let dist = curve_point.distance(point);
            if dist < best_dist {
                best_dist = dist;
                best_u = u;
                best_point = curve_point;
            }
            let diff = curve_point - point;
            let first = self.derivative(u);
            let second = self.second_derivative(u);
            let g = diff.dot(first);
            let gp = first.dot(first) + diff.dot(second);
            if !g.is_finite() || !gp.is_finite() || gp <= 1e-300 {
                break;
            }
            let next = (u - g / gp).clamp(bracket_lo, bracket_hi);
            if !next.is_finite() || (next - u).abs() <= 1e-13 * (hi - lo) {
                u = next;
                break;
            }
            u = next;
        }
        let curve_point = self.evaluate(u);
        let dist = curve_point.distance(point);
        if dist < best_dist {
            best_u = u;
            best_point = curve_point;
            best_dist = dist;
        }
        (best_u, best_point, best_dist)
    }

    fn split_degree_zero(&self, u: f64) -> NurbsResult<(Self, Self)> {
        let n_last = self.control_points.len() - 1;
        let k = find_span(n_last, 0, u, &self.knots);
        // Left: control points 0..=k active before u.
        let left_controls: Vec<ControlPoint> = self.control_points[..=k].to_vec();
        let mut left_knots: Vec<f64> = self.knots[..=k].to_vec();
        left_knots.push(u);
        // Right: duplicated point at k, then the rest.
        let mut right_controls = vec![self.control_points[k]];
        right_controls.extend_from_slice(&self.control_points[(k + 1)..]);
        let mut right_knots = vec![u];
        right_knots.extend_from_slice(&self.knots[(k + 1)..]);
        if left_knots.len() != left_controls.len() + 1
            || right_knots.len() != right_controls.len() + 1
        {
            return Err(invalid("split produced inconsistent knot vectors"));
        }
        Ok((
            Self {
                degree: 0,
                knots: left_knots,
                control_points: left_controls,
                closed: false,
            },
            Self {
                degree: 0,
                knots: right_knots,
                control_points: right_controls,
                closed: false,
            },
        ))
    }

    /// Sub-curve over `[u0, u1]` (within the domain), keeping the
    /// original absolute parameters.
    pub fn subcurve(&self, u0: f64, u1: f64) -> NurbsResult<Self> {
        if !u0.is_finite() || !u1.is_finite() || !(u0 < u1) {
            return Err(invalid("subcurve requires finite u0 < u1"));
        }
        let (start, end) = self.domain();
        if u0 < start || u1 > end {
            return Err(invalid(format!(
                "subcurve ({u0}, {u1}) outside domain ({start}, {end})"
            )));
        }
        if u0 <= start && u1 >= end {
            return Ok(self.clone());
        }
        if u0 <= start {
            return Ok(self.split(u1)?.0);
        }
        if u1 >= end {
            return Ok(self.split(u0)?.1);
        }
        Ok(self.split(u1)?.0.split(u0)?.1)
    }

    /// Move one control point by `delta` (Rhino *PointsOn* editing).
    pub fn move_control_point(&mut self, index: usize, delta: Vec3) -> NurbsResult<()> {
        if index >= self.control_points.len() {
            return Err(invalid(format!(
                "control point index {index} out of range ({})",
                self.control_points.len()
            )));
        }
        if !finite_vec(delta) {
            return Err(invalid("control point delta must be finite"));
        }
        self.control_points[index].pos = self.control_points[index].pos + delta;
        Ok(())
    }

    /// Translate every control point by `offset`.
    pub fn translate(&self, offset: Vec3) -> Self {
        Self {
            degree: self.degree,
            knots: self.knots.clone(),
            control_points: self
                .control_points
                .iter()
                .map(|cp| ControlPoint::new(cp.pos + offset, cp.weight))
                .collect(),
            closed: self.closed,
        }
    }

    /// Rotate every control point about the axis through `origin`
    /// along `axis` by `angle_deg` degrees (right-handed; a
    /// degenerate axis is a no-op).
    pub fn rotate_axis(&self, origin: Vec3, axis: Vec3, angle_deg: f64) -> Self {
        let radians = angle_deg.to_radians();
        Self {
            degree: self.degree,
            knots: self.knots.clone(),
            control_points: self
                .control_points
                .iter()
                .map(|cp| {
                    let rotated = origin + (cp.pos - origin).rotate_axis(axis, radians);
                    ControlPoint::new(rotated, cp.weight)
                })
                .collect(),
            closed: self.closed,
        }
    }

    /// Scale about `center` by per-axis `factor`.
    pub fn scale(&self, factor: Vec3, center: Vec3) -> Self {
        Self {
            degree: self.degree,
            knots: self.knots.clone(),
            control_points: self
                .control_points
                .iter()
                .map(|cp| {
                    let d = cp.pos - center;
                    let moved = center
                        + Vec3::new(d.x * factor.x, d.y * factor.y, d.z * factor.z);
                    ControlPoint::new(moved, cp.weight)
                })
                .collect(),
            closed: self.closed,
        }
    }

    /// Reversed curve: reversed control polygon and mirrored knots.
    pub fn reverse(&self) -> Self {
        if self.control_points.is_empty() || self.knots.len() < 2 {
            return self.clone();
        }
        let (start, end) = self.domain();
        let sum = start + end;
        let len = self.knots.len();
        let knots: Vec<f64> = (0..len).map(|i| sum - self.knots[len - 1 - i]).collect();
        let mut controls = self.control_points.clone();
        controls.reverse();
        Self {
            degree: self.degree,
            knots,
            control_points: controls,
            closed: self.closed,
        }
    }

    /// Number of control points.
    pub fn num_control_points(&self) -> usize {
        self.control_points.len()
    }

    /// Point at the start of the domain.
    pub fn start_point(&self) -> Vec3 {
        self.evaluate(self.domain().0)
    }

    /// Point at the end of the domain.
    pub fn end_point(&self) -> Vec3 {
        self.evaluate(self.domain().1)
    }

    /// Bounding box of `samples` uniformly spaced evaluated points
    /// (empty box for an empty curve).
    pub fn bounding_box(&self) -> BoundingBox {
        let mut bbox = BoundingBox::empty();
        for point in self.to_polyline_curve(65).points {
            bbox.expand(point);
        }
        bbox
    }

    /// Sample `samples` points evenly over the domain (both ends
    /// included) as a polyline [`Curve`]. `samples == 0` yields no
    /// points; `samples == 1` yields the start point.
    pub fn to_polyline_curve(&self, samples: usize) -> Curve {
        if samples == 0 || self.control_points.is_empty() {
            return Curve {
                points: Vec::new(),
                closed: self.closed,
                kind: CurveKind::Polyline,
            };
        }
        let (start, end) = self.domain();
        let points = if samples == 1 {
            vec![self.evaluate(start)]
        } else {
            (0..samples)
                .map(|i| {
                    let t = i as f64 / (samples - 1) as f64;
                    self.evaluate(start + (end - start) * t)
                })
                .collect()
        };
        Curve {
            points,
            closed: self.closed,
            kind: CurveKind::Polyline,
        }
    }

    /// Arc length approximated from `samples` uniformly spaced
    /// evaluated points (summed chord lengths, plus the closing
    /// segment for closed curves whose ends do not already meet).
    pub fn approximate_length(&self, samples: usize) -> f64 {
        if samples < 2 || self.control_points.is_empty() {
            return 0.0;
        }
        let polyline = self.to_polyline_curve(samples);
        let mut total: f64 = polyline
            .points
            .windows(2)
            .map(|w| w[0].distance(w[1]))
            .sum();
        if self.closed && polyline.points.len() >= 3 {
            total += polyline
                .points
                .last()
                .unwrap()
                .distance(polyline.points[0]);
        }
        total
    }
}

fn sanitize_positive(value: f64, fallback: f64) -> f64 {
    if value.is_finite() && value > 0.0 {
        value
    } else if value.is_finite() && value < 0.0 {
        -value
    } else {
        fallback
    }
}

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

    fn sample_points(curve: &NurbsCurve, count: usize) -> Vec<Vec3> {
        curve.to_polyline_curve(count).points
    }

    #[test]
    fn line_basics() {
        let curve = NurbsCurve::line(Vec3::new(0.0, 0.0, 0.0), Vec3::new(3.0, 4.0, 0.0));
        assert_eq!(curve.degree, 1);
        assert!(!curve.closed);
        assert_eq!(curve.domain(), (0.0, 1.0));
        vec_approx(curve.evaluate(0.0), Vec3::new(0.0, 0.0, 0.0), 1e-12);
        vec_approx(curve.evaluate(0.5), Vec3::new(1.5, 2.0, 0.0), 1e-12);
        vec_approx(curve.evaluate(1.0), Vec3::new(3.0, 4.0, 0.0), 1e-12);
        // Outside the domain clamps to the ends.
        vec_approx(curve.evaluate(-2.0), Vec3::zero(), 1e-12);
        vec_approx(curve.evaluate(9.0), Vec3::new(3.0, 4.0, 0.0), 1e-12);
        vec_approx(curve.derivative(0.25), Vec3::new(3.0, 4.0, 0.0), 1e-12);
        vec_approx(curve.tangent(0.25), Vec3::new(0.6, 0.8, 0.0), 1e-12);
        approx(curve.approximate_length(2), 5.0, 1e-12);
        approx(curve.approximate_length(17), 5.0, 1e-12);
        assert_eq!(curve.approximate_length(1), 0.0);
    }

    #[test]
    fn polyline_open_and_closed() {
        let pts = [
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(2.0, 0.0, 0.0),
            Vec3::new(2.0, 1.0, 0.0),
        ];
        let open = NurbsCurve::polyline(&pts, false).unwrap();
        assert_eq!(open.degree, 1);
        assert!(!open.closed);
        vec_approx(open.evaluate(0.0), pts[0], 1e-12);
        vec_approx(open.evaluate(0.5), pts[1], 1e-12);
        vec_approx(open.evaluate(1.0), pts[2], 1e-12);
        approx(open.approximate_length(3), 3.0, 1e-12);

        let square = [
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(1.0, 0.0, 0.0),
            Vec3::new(1.0, 1.0, 0.0),
            Vec3::new(0.0, 1.0, 0.0),
        ];
        let closed = NurbsCurve::polyline(&square, true).unwrap();
        assert!(closed.closed);
        vec_approx(closed.evaluate(0.0), square[0], 1e-12);
        vec_approx(closed.evaluate(0.25), square[1], 1e-12);
        vec_approx(closed.evaluate(0.5), square[2], 1e-12);
        vec_approx(closed.evaluate(0.75), square[3], 1e-12);
        vec_approx(closed.evaluate(1.0), square[0], 1e-12);
        approx(closed.approximate_length(5), 4.0, 1e-12);
        // A duplicated closing point is dropped.
        let mut with_dup = square.to_vec();
        with_dup.push(square[0]);
        let again = NurbsCurve::polyline(&with_dup, true).unwrap();
        assert_eq!(again.control_points.len(), closed.control_points.len());
        vec_approx(again.evaluate(0.5), square[2], 1e-12);
        assert!(NurbsCurve::polyline(&[], false).is_err());
    }

    #[test]
    fn from_control_points_cubic_bezier_midpoint() {
        let pts = [
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(0.0, 1.0, 0.0),
            Vec3::new(1.0, 1.0, 0.0),
            Vec3::new(1.0, 0.0, 0.0),
        ];
        let curve = NurbsCurve::from_control_points(&pts, 3, false).unwrap();
        vec_approx(curve.evaluate(0.5), Vec3::new(0.5, 0.75, 0.0), 1e-12);
        vec_approx(curve.evaluate(0.0), pts[0], 1e-12);
        vec_approx(curve.evaluate(1.0), pts[3], 1e-12);
        // Degree is clamped when fewer points than degree + 1 are given.
        let quad = NurbsCurve::from_control_points(&pts[..3], 3, false).unwrap();
        assert_eq!(quad.degree, 2);
        // Quadratic Bezier midpoint: (P0 + 2*P1 + P2) / 4.
        vec_approx(quad.evaluate(0.5), Vec3::new(0.25, 0.75, 0.0), 1e-12);
        assert!(NurbsCurve::from_control_points(&[], 3, false).is_err());
    }

    #[test]
    fn exact_rational_circle_all_parameters() {
        let radius = 2.5;
        let center = Vec3::new(1.0, -2.0, 3.0);
        let plane = Plane::from_origin_normal(center, Vec3::unit_z());
        // from_origin_normal picks its own in-plane axes; the centre
        // is the plane origin regardless of axis choice.
        let curve = NurbsCurve::circle_on_plane(plane, radius).unwrap();
        assert_eq!(curve.degree, 2);
        assert_eq!(curve.control_points.len(), 9);
        assert!(curve.closed);
        let w = std::f64::consts::FRAC_1_SQRT_2;
        let expected_weights = [1.0, w, 1.0, w, 1.0, w, 1.0, w, 1.0];
        for (cp, ew) in curve.control_points.iter().zip(expected_weights) {
            approx(cp.weight, ew, 1e-12);
        }
        assert_eq!(curve.domain(), (0.0, 1.0));
        for step in 0..=200 {
            let u = step as f64 / 200.0;
            let point = curve.evaluate(u);
            approx(point.distance(center), radius, 1e-10);
            // Stays in the plane.
            approx((point - center).dot(plane.normal), 0.0, 1e-10);
        }
        vec_approx(curve.evaluate(0.0), curve.evaluate(1.0), 1e-12);
        approx(
            curve.approximate_length(721),
            2.0 * std::f64::consts::PI * radius,
            1e-3,
        );
    }

    #[test]
    fn exact_circle_on_xy_quarter_points() {
        let curve = NurbsCurve::circle_on_plane(Plane::xy(), 3.0).unwrap();
        vec_approx(curve.evaluate(0.0), Vec3::new(3.0, 0.0, 0.0), 1e-12);
        vec_approx(curve.evaluate(0.25), Vec3::new(0.0, 3.0, 0.0), 1e-10);
        vec_approx(curve.evaluate(0.5), Vec3::new(-3.0, 0.0, 0.0), 1e-10);
        vec_approx(curve.evaluate(0.75), Vec3::new(0.0, -3.0, 0.0), 1e-10);
        vec_approx(curve.evaluate(1.0), Vec3::new(3.0, 0.0, 0.0), 1e-12);
        let bbox = curve.bounding_box();
        vec_approx(bbox.min, Vec3::new(-3.0, -3.0, 0.0), 1e-9);
        vec_approx(bbox.max, Vec3::new(3.0, 3.0, 0.0), 1e-9);
        assert!(NurbsCurve::circle_on_plane(Plane::xy(), 0.0).is_err());
        assert!(NurbsCurve::circle_on_plane(Plane::xy(), f64::NAN).is_err());
        // Infallible alias sanitizes radius.
        let unit = NurbsCurve::circle(Plane::xy(), -2.0);
        vec_approx(unit.evaluate(0.0), Vec3::new(2.0, 0.0, 0.0), 1e-12);
    }

    #[test]
    fn exact_arc_on_vertical_xz_plane() {
        let radius = 4.0;
        let curve = NurbsCurve::arc_on_plane(Plane::xz(), radius, 0.0, 180.0).unwrap();
        assert_eq!(curve.degree, 2);
        assert!(!curve.closed);
        for step in 0..=100 {
            let u = step as f64 / 100.0;
            let p = curve.evaluate(u);
            approx(p.y, 0.0, 1e-10);
            approx((p.x * p.x + p.z * p.z).sqrt(), radius, 1e-10);
        }
        vec_approx(curve.evaluate(0.0), Vec3::new(radius, 0.0, 0.0), 1e-12);
        vec_approx(curve.evaluate(0.5), Vec3::new(0.0, 0.0, radius), 1e-10);
        vec_approx(curve.evaluate(1.0), Vec3::new(-radius, 0.0, 0.0), 1e-10);
    }

    #[test]
    fn arc_sweep_splitting_and_clockwise() {
        // 270 degrees from 30 to 300: three <=90 spans, 7 controls.
        let curve = NurbsCurve::arc_on_plane(Plane::xy(), 1.5, 30.0, 300.0).unwrap();
        assert_eq!(curve.control_points.len(), 7);
        let w = std::f64::consts::FRAC_1_SQRT_2;
        for (i, cp) in curve.control_points.iter().enumerate() {
            if i % 2 == 1 {
                approx(cp.weight, w, 1e-12);
            } else {
                approx(cp.weight, 1.0, 1e-12);
            }
        }
        for step in 0..=120 {
            let point = curve.evaluate(step as f64 / 120.0);
            approx(point.length(), 1.5, 1e-10);
        }
        let a0 = 30.0f64.to_radians();
        vec_approx(
            curve.evaluate(0.0),
            Vec3::new(1.5 * a0.cos(), 1.5 * a0.sin(), 0.0),
            1e-10,
        );
        // Clockwise arc (negative sweep) is also exact.
        let cw = NurbsCurve::arc_on_plane(Plane::xy(), 2.0, 90.0, 0.0).unwrap();
        for step in 0..=50 {
            let point = cw.evaluate(step as f64 / 50.0);
            approx(point.length(), 2.0, 1e-10);
        }
        vec_approx(cw.evaluate(0.0), Vec3::new(0.0, 2.0, 0.0), 1e-10);
        vec_approx(cw.evaluate(1.0), Vec3::new(2.0, 0.0, 0.0), 1e-10);
        // Full-turn arc closes; zero sweep degenerates to a point.
        let full = NurbsCurve::arc_on_plane(Plane::xy(), 1.0, 0.0, 360.0).unwrap();
        assert!(full.closed);
        assert_eq!(full.control_points.len(), 9);
        vec_approx(full.evaluate(0.0), full.evaluate(1.0), 1e-12);
        let dot = NurbsCurve::arc_on_plane(Plane::xy(), 1.0, 45.0, 45.0).unwrap();
        vec_approx(dot.evaluate(0.5), dot.evaluate(0.0), 1e-12);
        assert!(NurbsCurve::arc_on_plane(Plane::xy(), -1.0, 0.0, 90.0).is_err());
        assert!(NurbsCurve::arc_on_plane(Plane::xy(), 1.0, 0.0, f64::NAN).is_err());
    }

    #[test]
    fn rectangle_on_plane_corners() {
        let plane = Plane::from_origin_normal(Vec3::new(10.0, 0.0, 0.0), Vec3::unit_z());
        let rect = NurbsCurve::rectangle_on_plane(plane, 4.0, 2.0).unwrap();
        assert!(rect.closed);
        assert_eq!(rect.degree, 1);
        let corners = sample_points(&rect, 5);
        // Corners in plane-local order (axes chosen by the plane).
        let expected = [
            plane.point_at(-2.0, -1.0),
            plane.point_at(2.0, -1.0),
            plane.point_at(2.0, 1.0),
            plane.point_at(-2.0, 1.0),
            plane.point_at(-2.0, -1.0),
        ];
        for (actual, want) in corners.iter().zip(&expected) {
            vec_approx(*actual, *want, 1e-12);
        }
        approx(rect.approximate_length(5), 12.0, 1e-12);
        assert!(NurbsCurve::rectangle_on_plane(Plane::xy(), 0.0, 2.0).is_err());
        let sanitized = NurbsCurve::rectangle(Plane::xy(), -4.0, 2.0);
        approx(sanitized.approximate_length(5), 12.0, 1e-12);
    }

    #[test]
    fn derivative_matches_finite_difference_and_circle_tangent() {
        let pts: Vec<Vec3> = (0..6)
            .map(|i| Vec3::new(i as f64, (i * i) as f64 * 0.3, (i % 2) as f64))
            .collect();
        let curve = NurbsCurve::from_control_points(&pts, 3, false).unwrap();
        let h = 1e-6;
        for &u in &[0.05, 0.3, 0.5, 0.71, 0.95] {
            let numeric = (curve.evaluate(u + h) - curve.evaluate(u - h)).scale(1.0 / (2.0 * h));
            let diff = curve.derivative(u).distance(numeric);
            assert!(diff < 1e-5, "u={u} analytic vs numeric diff {diff}");
            let tangent = curve.tangent(u);
            approx(tangent.length(), 1.0, 1e-9);
            approx(tangent.dot(curve.derivative(u)), curve.derivative(u).length(), 1e-9);
        }
        // Circle at u=0 heads along +Y (in-plane). This is NOT an
        // arc-length parameterization: on the first rational
        // quadratic span (width 0.25, middle weight w = 1/sqrt(2),
        // radius r = 2) the parametric speed at u=0 is
        // 2 * w * r / 0.25 = 8 * sqrt(2) ~= 11.3137, while the
        // unit tangent is still exactly +Y.
        let circle = NurbsCurve::circle_on_plane(Plane::xy(), 2.0).unwrap();
        vec_approx(
            circle.tangent(0.0),
            Vec3::new(0.0, 1.0, 0.0),
            1e-10,
        );
        vec_approx(
            circle.derivative(0.0),
            Vec3::new(0.0, 8.0 * std::f64::consts::SQRT_2, 0.0),
            1e-9,
        );
        approx(
            circle.derivative(0.0).length(),
            8.0 * std::f64::consts::SQRT_2,
            1e-9,
        );
    }

    #[test]
    fn knot_insertion_preserves_shape() {
        let pts = [
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(1.0, 2.0, 0.0),
            Vec3::new(3.0, 2.0, 1.0),
            Vec3::new(4.0, 0.0, 1.0),
            Vec3::new(5.0, 1.0, 0.0),
        ];
        let weighted: Vec<ControlPoint> = pts
            .iter()
            .enumerate()
            .map(|(i, &pos)| ControlPoint::new(pos, 0.7 + 0.2 * i as f64))
            .collect();
        let curve = NurbsCurve::from_weighted_control_points(&weighted, 3, false).unwrap();
        let before = sample_points(&curve, 41);
        for &u in &[0.37, 0.5, 0.5, 0.13] {
            let refined = match curve.insert_knot(u) {
                Ok(r) => r,
                Err(e) => panic!("insert at {u} failed: {e}"),
            };
            assert_eq!(refined.control_points.len(), curve.control_points.len() + 1);
            assert_eq!(refined.knots.len(), curve.knots.len() + 1);
            for (actual, want) in sample_points(&refined, 41).iter().zip(&before) {
                vec_approx(*actual, *want, 1e-10);
            }
            // Original untouched.
            assert_eq!(curve.control_points.len(), 5);
        }
        // Inserting again at 0.5 (now multiplicity 2 < 3) still works.
        let twice = curve.insert_knot(0.5).unwrap().insert_knot(0.5).unwrap();
        for (actual, want) in sample_points(&twice, 41).iter().zip(&before) {
            vec_approx(*actual, *want, 1e-10);
        }
        // Boundary / out-of-domain insertions are rejected.
        assert!(curve.insert_knot(0.0).is_err());
        assert!(curve.insert_knot(1.0).is_err());
        assert!(curve.insert_knot(1.5).is_err());
        assert!(curve.insert_knot(f64::NAN).is_err());
        // Rational circle insertion preserves radii exactly.
        let circle = NurbsCurve::circle_on_plane(Plane::xy(), 2.0).unwrap();
        let refined = circle.insert_knot(0.3).unwrap();
        for step in 0..=50 {
            let p = refined.evaluate(step as f64 / 50.0);
            approx(p.length(), 2.0, 1e-10);
        }
    }

    #[test]
    fn split_at_half_and_off_knot_preserves_both_halves() {
        let pts = [
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(0.0, 2.0, 0.0),
            Vec3::new(2.0, 2.0, 0.0),
            Vec3::new(3.0, 1.0, 0.0),
            Vec3::new(4.0, 0.0, 0.0),
        ];
        let curve = NurbsCurve::from_control_points(&pts, 3, false).unwrap();
        for &u_split in &[0.5, 0.3, 0.75] {
            let (left, right) = curve.split(u_split).unwrap();
            assert_eq!(left.domain(), (0.0, u_split));
            assert_eq!(right.domain(), (u_split, 1.0));
            assert!(!left.closed && !right.closed);
            for step in 0..=20 {
                let t = step as f64 / 20.0;
                let u_left = u_split * t;
                vec_approx(left.evaluate(u_left), curve.evaluate(u_left), 1e-10);
                let u_right = u_split + (1.0 - u_split) * t;
                vec_approx(right.evaluate(u_right), curve.evaluate(u_right), 1e-10);
            }
            vec_approx(left.evaluate(u_split), curve.evaluate(u_split), 1e-10);
            vec_approx(right.evaluate(u_split), curve.evaluate(u_split), 1e-10);
        }
        assert!(curve.split(0.0).is_err());
        assert!(curve.split(1.0).is_err());
        assert!(curve.split(-0.5).is_err());
        // Rational circle split halves remain exactly circular.
        let circle = NurbsCurve::circle_on_plane(Plane::xy(), 3.0).unwrap();
        let (left, right) = circle.split(0.5).unwrap();
        for step in 0..=40 {
            let ul = 0.5 * step as f64 / 40.0;
            approx(left.evaluate(ul).length(), 3.0, 1e-10);
            let ur = 0.5 + 0.5 * step as f64 / 40.0;
            approx(right.evaluate(ur).length(), 3.0, 1e-10);
        }
    }

    #[test]
    fn subcurve_and_reverse() {
        let curve = NurbsCurve::line(Vec3::new(0.0, 0.0, 0.0), Vec3::new(4.0, 0.0, 0.0));
        let mid = curve.subcurve(0.25, 0.75).unwrap();
        vec_approx(mid.evaluate(0.25), Vec3::new(1.0, 0.0, 0.0), 1e-12);
        vec_approx(mid.evaluate(0.75), Vec3::new(3.0, 0.0, 0.0), 1e-12);
        approx(mid.approximate_length(3), 2.0, 1e-12);
        assert!(curve.subcurve(0.75, 0.25).is_err());
        assert!(curve.subcurve(-0.1, 0.5).is_err());

        let pts = [
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(1.0, 1.0, 0.0),
            Vec3::new(2.0, 0.0, 0.0),
            Vec3::new(3.0, 1.0, 0.0),
        ];
        let curve = NurbsCurve::from_control_points(&pts, 3, false).unwrap();
        let reversed = curve.reverse();
        for step in 0..=20 {
            let u = step as f64 / 20.0;
            vec_approx(
                reversed.evaluate(u),
                curve.evaluate(1.0 - u),
                1e-10,
            );
        }
    }

    #[test]
    fn move_control_point_deforms_without_panic() {
        let mut curve = NurbsCurve::from_control_points(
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
        let before_mid = curve.evaluate(0.5);
        curve
            .move_control_point(1, Vec3::new(0.0, 2.0, 0.0))
            .unwrap();
        vec_approx(
            curve.control_points[1].pos,
            Vec3::new(1.0, 2.0, 0.0),
            1e-12,
        );
        let after_mid = curve.evaluate(0.5);
        assert!(after_mid.y > before_mid.y + 0.1, "curve should bulge up");
        vec_approx(curve.evaluate(0.0), Vec3::zero(), 1e-12);
        vec_approx(curve.evaluate(1.0), Vec3::new(3.0, 0.0, 0.0), 1e-12);
        assert!(curve.move_control_point(4, Vec3::unit_x()).is_err());
        assert!(curve.move_control_point(0, Vec3::new(f64::NAN, 0.0, 0.0)).is_err());
        // Smooth deformation: neighbouring samples stay ordered/simple.
        let samples = sample_points(&curve, 21);
        for w in samples.windows(2) {
            assert!(w[1].x >= w[0].x - 1e-9);
        }
    }

    #[test]
    fn transforms_translate_rotate_scale() {
        let curve = NurbsCurve::line(Vec3::new(1.0, 0.0, 0.0), Vec3::new(2.0, 0.0, 0.0));
        let moved = curve.translate(Vec3::new(0.0, 5.0, 0.0));
        vec_approx(moved.evaluate(0.0), Vec3::new(1.0, 5.0, 0.0), 1e-12);
        vec_approx(curve.evaluate(0.0), Vec3::new(1.0, 0.0, 0.0), 1e-12);

        let rotated = curve.rotate_axis(Vec3::zero(), Vec3::unit_z(), 90.0);
        vec_approx(rotated.evaluate(0.0), Vec3::new(0.0, 1.0, 0.0), 1e-12);
        vec_approx(rotated.evaluate(1.0), Vec3::new(0.0, 2.0, 0.0), 1e-12);
        // Zero axis is a no-op.
        let same = curve.rotate_axis(Vec3::zero(), Vec3::zero(), 45.0);
        vec_approx(same.evaluate(0.0), curve.evaluate(0.0), 1e-12);

        let scaled = curve.scale(Vec3::new(3.0, 1.0, 1.0), Vec3::zero());
        vec_approx(scaled.evaluate(1.0), Vec3::new(6.0, 0.0, 0.0), 1e-12);
        let scaled_about = curve.scale(Vec3::new(2.0, 2.0, 2.0), Vec3::unit_x());
        vec_approx(scaled_about.evaluate(0.0), Vec3::unit_x(), 1e-12);
        vec_approx(scaled_about.evaluate(1.0), Vec3::new(3.0, 0.0, 0.0), 1e-12);

        // The origin-centred circle rotated 90 degrees about the Z
        // axis through (1, 1, 0) becomes centred at (2, 0, 0) with
        // the same radius.
        let circle = NurbsCurve::circle_on_plane(Plane::xy(), 2.0).unwrap();
        let spun = circle.rotate_axis(Vec3::new(1.0, 1.0, 0.0), Vec3::unit_z(), 90.0);
        for step in 0..=20 {
            let p = spun.evaluate(step as f64 / 20.0);
            approx(p.distance(Vec3::new(2.0, 0.0, 0.0)), 2.0, 1e-10);
        }
        // Weights unchanged by transforms.
        assert_eq!(spun.control_points[1].weight, circle.control_points[1].weight);
    }

    #[test]
    fn interpolate_open_passes_through_points() {
        // Equally spaced (chordal == uniform) zig-zag points.
        let pts: Vec<Vec3> = (0..5)
            .map(|i| Vec3::new(i as f64, (i % 2) as f64, 0.0))
            .collect();
        let curve = NurbsCurve::interpolate_cubic(&pts, false).unwrap();
        assert_eq!(curve.degree, 3);
        assert_eq!(curve.control_points.len(), pts.len());
        for (i, want) in pts.iter().enumerate() {
            let u = i as f64 / (pts.len() - 1) as f64;
            vec_approx(curve.evaluate(u), *want, 1e-9);
        }
        // Uneven spacing still interpolates at chordal parameters:
        // endpoints and a mid check via dense sampling proximity to
        // the polyline corners is covered by construction; assert
        // endpoints plus exactness at the middle data parameter by
        // recomputing chordal parameter for the central point.
        let pts2 = [
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(3.0, 0.0, 0.0),
            Vec3::new(4.0, 1.0, 0.0),
            Vec3::new(7.0, 1.0, 0.0),
        ];
        let curve2 = NurbsCurve::interpolate_cubic(&pts2, false).unwrap();
        vec_approx(curve2.evaluate(0.0), pts2[0], 1e-10);
        vec_approx(curve2.evaluate(1.0), pts2[3], 1e-10);
        let lens: Vec<f64> = pts2.windows(2).map(|w| w[0].distance(w[1])).collect();
        let total: f64 = lens.iter().sum();
        let u1 = lens[0] / total;
        let u2 = (lens[0] + lens[1]) / total;
        vec_approx(curve2.evaluate(u1), pts2[1], 1e-9);
        vec_approx(curve2.evaluate(u2), pts2[2], 1e-9);
        assert!(NurbsCurve::interpolate_cubic(&[], false).is_err());
    }

    #[test]
    fn interpolate_closed_passes_through_every_point() {
        let square = [
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(1.0, 0.0, 0.0),
            Vec3::new(1.0, 1.0, 0.0),
            Vec3::new(0.0, 1.0, 0.0),
        ];
        let curve = NurbsCurve::interpolate_cubic(&square, true).unwrap();
        assert!(curve.closed);
        assert_eq!(curve.degree, 3);
        for (i, want) in square.iter().enumerate() {
            vec_approx(curve.evaluate(i as f64 / 4.0), *want, 1e-9);
        }
        vec_approx(curve.evaluate(0.0), curve.evaluate(1.0), 1e-12);
        // Smooth loop around the square: length between the square
        // perimeter (4, corners cut) and a generous bound.
        let len = curve.approximate_length(400);
        assert!(len > 3.0 && len < 4.5, "closed length {len}");
        // Six-point closed interpolation.
        let hex: Vec<Vec3> = (0..6)
            .map(|i| {
                let a = std::f64::consts::TAU * i as f64 / 6.0;
                Vec3::new(a.cos(), a.sin(), 0.0)
            })
            .collect();
        let closed_hex = NurbsCurve::interpolate_cubic(&hex, true).unwrap();
        for (i, want) in hex.iter().enumerate() {
            vec_approx(closed_hex.evaluate(i as f64 / 6.0), *want, 1e-9);
        }
    }

    #[test]
    fn closed_control_polygon_loops_smoothly() {
        let square = [
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(1.0, 0.0, 0.0),
            Vec3::new(1.0, 1.0, 0.0),
            Vec3::new(0.0, 1.0, 0.0),
        ];
        let curve = NurbsCurve::from_control_points(&square, 3, true).unwrap();
        assert!(curve.closed);
        vec_approx(curve.evaluate(0.0), curve.evaluate(1.0), 1e-10);
        // Midpoint of each parametric quarter is near a side centre
        // pulled slightly inward by the B-spline smoothing.
        let mid = curve.evaluate(0.125);
        assert!(mid.x > 0.3 && mid.x < 0.7 && mid.y < 0.3, "{mid:?}");
        // Tangent continuity across the seam (periodic): derivative
        // at both ends agree.
        vec_approx(curve.derivative(0.0), curve.derivative(1.0), 1e-9);
    }

    #[test]
    fn new_validation_and_unchecked() {
        let good_knots = vec![0.0, 0.0, 1.0, 1.0];
        let good = NurbsCurve::new(
            1,
            good_knots.clone(),
            vec![
                ControlPoint::unweighted(Vec3::zero()),
                ControlPoint::unweighted(Vec3::unit_x()),
            ],
            false,
        )
        .unwrap();
        assert!(good.validate().is_ok());
        // Zero weight rejected.
        assert!(NurbsCurve::new(
            1,
            good_knots.clone(),
            vec![
                ControlPoint::new(Vec3::zero(), 0.0),
                ControlPoint::unweighted(Vec3::unit_x()),
            ],
            false,
        )
        .is_err());
        // Bad knot length rejected.
        assert!(NurbsCurve::new(
            1,
            vec![0.0, 1.0],
            vec![
                ControlPoint::unweighted(Vec3::zero()),
                ControlPoint::unweighted(Vec3::unit_x()),
            ],
            false,
        )
        .is_err());
        // Non-finite position rejected.
        assert!(NurbsCurve::new(
            1,
            good_knots,
            vec![
                ControlPoint::unweighted(Vec3::new(f64::NAN, 0.0, 0.0)),
                ControlPoint::unweighted(Vec3::unit_x()),
            ],
            false,
        )
        .is_err());
        let raw = NurbsCurve::unchecked(
            1,
            vec![0.0, 0.0, 1.0, 1.0],
            vec![
                ControlPoint::unweighted(Vec3::zero()),
                ControlPoint::unweighted(Vec3::unit_x()),
            ],
            false,
        );
        vec_approx(raw.evaluate(0.5), Vec3::new(0.5, 0.0, 0.0), 1e-12);
    }

    #[test]
    fn to_polyline_curve_shape_and_counts() {
        let curve = NurbsCurve::circle_on_plane(Plane::xy(), 1.0).unwrap();
        let poly = curve.to_polyline_curve(17);
        assert_eq!(poly.points.len(), 17);
        assert!(poly.closed);
        assert_eq!(poly.kind, CurveKind::Polyline);
        vec_approx(poly.points[0], poly.points[16], 1e-12);
        for p in &poly.points {
            approx(p.length(), 1.0, 1e-10);
        }
        assert!(curve.to_polyline_curve(0).points.is_empty());
        assert_eq!(curve.to_polyline_curve(1).points.len(), 1);
        let line = NurbsCurve::line(Vec3::zero(), Vec3::unit_x());
        let lp = line.to_polyline_curve(5);
        assert!(!lp.closed);
        vec_approx(lp.points[2], Vec3::new(0.5, 0.0, 0.0), 1e-12);
        approx(lp.length(), 1.0, 1e-12);
    }

    #[test]
    fn single_point_and_degree_zero_curves() {
        let curve = NurbsCurve::from_control_points(&[Vec3::new(5.0, 6.0, 7.0)], 3, false).unwrap();
        assert_eq!(curve.degree, 0);
        vec_approx(curve.evaluate(0.5), Vec3::new(5.0, 6.0, 7.0), 1e-12);
        vec_approx(curve.derivative(0.5), Vec3::zero(), 1e-12);
        approx(curve.approximate_length(10), 0.0, 1e-12);

        let step = NurbsCurve::from_control_points(
            &[Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.0, 0.0)],
            0,
            false,
        )
        .unwrap();
        vec_approx(step.evaluate(0.25), Vec3::zero(), 1e-12);
        vec_approx(step.evaluate(0.75), Vec3::unit_x(), 1e-12);
        let (left, right) = step.split(0.5).unwrap();
        vec_approx(left.evaluate(0.25), Vec3::zero(), 1e-12);
        vec_approx(right.evaluate(0.75), Vec3::unit_x(), 1e-12);
    }

    #[test]
    fn bounding_box_and_start_end() {
        let curve = NurbsCurve::line(Vec3::new(-1.0, 2.0, 0.0), Vec3::new(3.0, -4.0, 5.0));
        vec_approx(curve.start_point(), Vec3::new(-1.0, 2.0, 0.0), 1e-12);
        vec_approx(curve.end_point(), Vec3::new(3.0, -4.0, 5.0), 1e-12);
        let bbox = curve.bounding_box();
        vec_approx(bbox.min, Vec3::new(-1.0, -4.0, 0.0), 1e-12);
        vec_approx(bbox.max, Vec3::new(3.0, 2.0, 5.0), 1e-12);
        assert_eq!(curve.num_control_points(), 2);
    }

    #[test]
    fn from_weighted_points_degree5_and_7_rational() {
        // Degree-5 Bezier (6 points): midpoint uses Bernstein
        // coefficients (1, 5, 10, 10, 5, 1) / 32 with the weights.
        let pts5 = [
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(1.0, 2.0, 0.0),
            Vec3::new(2.0, 0.0, 1.0),
            Vec3::new(3.0, 2.0, 0.0),
            Vec3::new(4.0, 0.0, 1.0),
            Vec3::new(5.0, 2.0, 0.0),
        ];
        let w5 = [1.0, 2.0, 1.0, 0.5, 1.0, 3.0];
        let curve5 = NurbsCurve::from_weighted_points(&pts5, &w5, 5, false).unwrap();
        assert_eq!(curve5.degree, 5);
        assert_eq!(curve5.control_points.len(), 6);
        assert!(!curve5.closed);
        for (cp, &w) in curve5.control_points.iter().zip(&w5) {
            approx(cp.weight, w, 1e-12);
        }
        let bern5 = [1.0, 5.0, 10.0, 10.0, 5.0, 1.0];
        let mut num = Vec3::zero();
        let mut den = 0.0;
        for (i, p) in pts5.iter().enumerate() {
            num = num + p.scale(bern5[i] * w5[i]);
            den += bern5[i] * w5[i];
        }
        vec_approx(curve5.evaluate(0.5), num.scale(1.0 / den), 1e-12);
        vec_approx(curve5.evaluate(0.0), pts5[0], 1e-12);
        vec_approx(curve5.evaluate(1.0), pts5[5], 1e-12);
        // The rational (weighted) midpoint differs from the
        // unweighted degree-5 curve at the same points.
        let plain5 = NurbsCurve::from_control_points(&pts5, 5, false).unwrap();
        assert!(
            curve5.evaluate(0.5).distance(plain5.evaluate(0.5)) > 1e-3,
            "weights must affect the rational shape"
        );

        // Degree-7 Bezier (8 points) with varying weights.
        let pts7: Vec<Vec3> = (0..8)
            .map(|i| {
                Vec3::new(
                    i as f64,
                    ((i * i) % 3) as f64,
                    (i % 2) as f64 * 0.5,
                )
            })
            .collect();
        let w7 = [1.0, 0.5, 2.0, 1.0, 1.5, 0.75, 1.0, 2.5];
        let curve7 = NurbsCurve::from_weighted_points(&pts7, &w7, 7, false).unwrap();
        assert_eq!(curve7.degree, 7);
        assert_eq!(curve7.knots.len(), 8 + 7 + 1);
        assert!(curve7.knots[..8].iter().all(|&k| k == 0.0));
        assert!(curve7.knots[8..].iter().all(|&k| k == 1.0));
        let bern7 = [1.0, 7.0, 21.0, 35.0, 35.0, 21.0, 7.0, 1.0];
        let mut num = Vec3::zero();
        let mut den = 0.0;
        for (i, p) in pts7.iter().enumerate() {
            num = num + p.scale(bern7[i] * w7[i]);
            den += bern7[i] * w7[i];
        }
        vec_approx(curve7.evaluate(0.5), num.scale(1.0 / den), 1e-11);
        vec_approx(curve7.evaluate(0.0), pts7[0], 1e-12);
        vec_approx(curve7.evaluate(1.0), pts7[7], 1e-12);

        // Degree 5 with more points than degree + 1 (not Bezier):
        // weights and count are preserved, ends interpolate the
        // first / last control points.
        let pts9: Vec<Vec3> = (0..9)
            .map(|i| Vec3::new(i as f64 * 0.5, (i % 3) as f64, 0.0))
            .collect();
        let w9: Vec<f64> = (0..9).map(|i| 0.5 + 0.25 * i as f64).collect();
        let curve9 = NurbsCurve::from_weighted_points(&pts9, &w9, 5, false).unwrap();
        assert_eq!(curve9.degree, 5);
        assert_eq!(curve9.control_points.len(), 9);
        for (cp, &w) in curve9.control_points.iter().zip(&w9) {
            approx(cp.weight, w, 1e-12);
        }
        vec_approx(curve9.evaluate(0.0), pts9[0], 1e-12);
        vec_approx(curve9.evaluate(1.0), pts9[8], 1e-12);
    }

    #[test]
    fn from_weighted_points_validation_closed_and_degree_clamp() {
        let pts = [
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(1.0, 1.0, 0.0),
            Vec3::new(2.0, 0.0, 0.0),
        ];
        // Degree clamped to points.len() - 1.
        let clamped = NurbsCurve::from_weighted_points(&pts, &[1.0, 2.0, 1.0], 7, false).unwrap();
        assert_eq!(clamped.degree, 2);
        let clamped5 = NurbsCurve::from_weighted_points(&pts, &[1.0, 1.0, 1.0], 5, false).unwrap();
        assert_eq!(clamped5.degree, 2);
        // Validation failures.
        assert!(NurbsCurve::from_weighted_points(&pts[..1], &[1.0], 1, false).is_err());
        assert!(NurbsCurve::from_weighted_points(&pts, &[1.0, 1.0], 1, false).is_err());
        assert!(NurbsCurve::from_weighted_points(&pts, &[1.0, 0.0, 1.0], 1, false).is_err());
        assert!(NurbsCurve::from_weighted_points(&pts, &[1.0, -1.0, 1.0], 1, false).is_err());
        assert!(NurbsCurve::from_weighted_points(&pts, &[1.0, f64::NAN, 1.0], 1, false).is_err());
        assert!(NurbsCurve::from_weighted_points(&pts, &[1.0, f64::INFINITY, 1.0], 1, false)
            .is_err());
        let bad_pt = [pts[0], Vec3::new(f64::NAN, 0.0, 0.0), pts[2]];
        assert!(NurbsCurve::from_weighted_points(&bad_pt, &[1.0, 1.0, 1.0], 1, false).is_err());

        // Closed without a duplicated closing point: appended
        // start point, uniform clamped knots, ends meet.
        let square = [
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(1.0, 0.0, 0.0),
            Vec3::new(1.0, 1.0, 0.0),
            Vec3::new(0.0, 1.0, 0.0),
        ];
        let weights = [1.0, 2.0, 1.0, 0.5];
        let closed = NurbsCurve::from_weighted_points(&square, &weights, 3, true).unwrap();
        assert!(closed.closed);
        assert_eq!(closed.degree, 3);
        assert_eq!(closed.control_points.len(), 5);
        approx(closed.control_points[4].weight, weights[0], 1e-12);
        vec_approx(closed.evaluate(0.0), square[0], 1e-12);
        vec_approx(closed.evaluate(1.0), square[0], 1e-12);
        vec_approx(closed.evaluate(0.0), closed.evaluate(1.0), 1e-12);
        assert!(closed.knots[..4].iter().all(|&k| k == 0.0));
        assert!(closed.knots[5..].iter().all(|&k| k == 1.0));
        // With an explicit duplicated closing point the result is
        // the same closed curve (duplicate dropped, start appended).
        let mut dup_pts = square.to_vec();
        dup_pts.push(square[0]);
        let dup_weights = [1.0, 2.0, 1.0, 0.5, 9.0];
        let closed_dup =
            NurbsCurve::from_weighted_points(&dup_pts, &dup_weights, 3, true).unwrap();
        assert_eq!(closed_dup.control_points.len(), 5);
        approx(closed_dup.control_points[4].weight, 1.0, 1e-12);
        vec_approx(closed_dup.evaluate(0.5), closed.evaluate(0.5), 1e-12);
    }

    #[test]
    fn closest_param_finds_on_curve_and_offset_points() {
        let pts = [
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(0.0, 2.0, 0.0),
            Vec3::new(2.0, 2.0, 0.0),
            Vec3::new(3.0, 1.0, 0.0),
            Vec3::new(4.0, 0.0, 0.0),
        ];
        let curve = NurbsCurve::from_control_points(&pts, 3, false).unwrap();
        // A point exactly on the curve.
        for &u_true in &[0.13, 0.37, 0.5, 0.62, 0.91] {
            let on_curve = curve.evaluate(u_true);
            let (u, nearest, dist) = curve.closest_param(on_curve);
            approx(u, u_true, 1e-7);
            vec_approx(nearest, on_curve, 1e-9);
            approx(dist, 0.0, 1e-9);
        }
        // Offset along the in-plane normal: the nearest parameter
        // is unchanged and the distance is the offset length.
        let u_true = 0.62;
        let tangent = curve.tangent(u_true);
        let normal = tangent.cross(Vec3::unit_z()).normalize();
        let offset_point = curve.evaluate(u_true) + normal.scale(0.3);
        let (u, nearest, dist) = curve.closest_param(offset_point);
        approx(u, u_true, 1e-6);
        vec_approx(nearest, curve.evaluate(u_true), 1e-9);
        approx(dist, 0.3, 1e-9);
        // Beyond the end along the end tangent: closest is the end.
        let beyond = curve.end_point() + curve.derivative(1.0);
        let (u, nearest, dist) = curve.closest_param(beyond);
        approx(u, 1.0, 1e-12);
        vec_approx(nearest, curve.end_point(), 1e-12);
        approx(dist, curve.derivative(1.0).length(), 1e-12);
        // Before the start likewise.
        let before = curve.start_point() - curve.derivative(0.0);
        let (u, _, _) = curve.closest_param(before);
        approx(u, 0.0, 1e-12);
        // Second derivative matches finite differences of the first
        // (away from the interior knot at 0.5, where C''') jumps).
        let h = 1e-6;
        for &u0 in &[0.2, 0.37, 0.8] {
            let numeric = (curve.derivative(u0 + h) - curve.derivative(u0 - h))
                .scale(1.0 / (2.0 * h));
            assert!(
                curve.second_derivative(u0).distance(numeric) < 1e-5,
                "u={u0} analytic {:?} vs numeric {numeric:?}",
                curve.second_derivative(u0)
            );
        }
        // Empty curve: origin with the parameter domain start.
        let empty = NurbsCurve::unchecked(0, vec![0.0, 1.0], Vec::new(), false);
        let (u, nearest, dist) = empty.closest_param(Vec3::new(3.0, 4.0, 0.0));
        approx(u, 0.0, 1e-12);
        vec_approx(nearest, Vec3::zero(), 1e-12);
        approx(dist, 5.0, 1e-12);
    }

    #[test]
    fn split_at_alias_preserves_halves() {
        let pts = [
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(1.0, 2.0, 0.0),
            Vec3::new(3.0, 2.0, 1.0),
            Vec3::new(4.0, 0.0, 1.0),
            Vec3::new(5.0, 0.0, 0.0),
        ];
        let curve = NurbsCurve::from_control_points(&pts, 3, false).unwrap();
        let (left, right) = curve.split_at(0.4).unwrap();
        let (left2, right2) = curve.split(0.4).unwrap();
        assert_eq!(left, left2);
        assert_eq!(right, right2);
        assert_eq!(left.domain(), (0.0, 0.4));
        assert_eq!(right.domain(), (0.4, 1.0));
        vec_approx(left.end_point(), curve.evaluate(0.4), 1e-12);
        vec_approx(right.start_point(), curve.evaluate(0.4), 1e-12);
        for step in 0..=10 {
            let t = step as f64 / 10.0;
            vec_approx(left.evaluate(0.4 * t), curve.evaluate(0.4 * t), 1e-10);
            vec_approx(
                right.evaluate(0.4 + 0.6 * t),
                curve.evaluate(0.4 + 0.6 * t),
                1e-10,
            );
        }
        assert!(curve.split_at(0.0).is_err());
        assert!(curve.split_at(1.0).is_err());
    }
}
