//! B-spline basis functions: Piegl & Tiller, *The NURBS Book*,
//! Algorithms A2.1 (`find_span`), A2.2 (`basis_funs`) and A2.3
//! (`ders_basis_funs`), plus knot-vector helpers.
//!
//! All functions are defensive about out-of-range indices: the
//! boundary parameter `u == knots[n + 1]` and any degenerate input
//! return a well-defined span / basis instead of panicking.

use crate::{NurbsError, NurbsResult};

fn invalid(message: impl Into<String>) -> NurbsError {
    NurbsError::Invalid(message.into())
}

/// Knot value at a signed index, or `None` outside `knots`.
fn knot_opt(knots: &[f64], idx: i64) -> Option<f64> {
    if idx < 0 {
        None
    } else {
        knots.get(idx as usize).copied()
    }
}

/// Knot value at a signed index, clamped to the knot range.
fn knot_at(knots: &[f64], idx: i64) -> f64 {
    knot_opt(knots, idx).unwrap_or_else(|| {
        if idx < 0 {
            knots.first().copied().unwrap_or(0.0)
        } else {
            knots.last().copied().unwrap_or(0.0)
        }
    })
}

/// Algorithm A2.1: find the knot span containing `u`.
///
/// `n` is the index of the last control point (`num_ctrl - 1`), so
/// the domain is `[knots[degree], knots[n + 1]]`. The right-hand
/// boundary `u >= knots[n + 1]` returns `n`; the left-hand boundary
/// `u <= knots[degree]` returns `degree`.
pub fn find_span(n: usize, degree: usize, u: f64, knots: &[f64]) -> usize {
    if knots.is_empty() || n == 0 {
        return degree.min(n);
    }
    if u.is_nan() {
        return degree.min(n);
    }
    let end_idx = (n + 1).min(knots.len() - 1);
    if u >= knots[end_idx] {
        return n;
    }
    let start_idx = degree.min(knots.len() - 1);
    if u <= knots[start_idx] {
        return degree;
    }
    // Invariant: knots[low] <= u < knots[high], span in [low, high).
    let mut low = degree;
    let mut high = (n + 1).min(knots.len() - 1);
    if high <= low {
        return low.min(n);
    }
    while low + 1 < high {
        let mid = (low + high) / 2;
        if u < knots[mid] {
            high = mid;
        } else if u >= knots[mid + 1] {
            low = mid + 1;
        } else {
            return mid;
        }
    }
    low.min(n)
}

/// Algorithm A2.2: the `degree + 1` nonvanishing basis functions at
/// `u` for the given `span`, in index order `span - degree ..= span`.
pub fn basis_funs(span: usize, u: f64, degree: usize, knots: &[f64]) -> Vec<f64> {
    if degree == 0 {
        return vec![1.0];
    }
    let p = degree;
    let span_i = span as i64;
    let mut values = vec![0.0; p + 1];
    let mut left = vec![0.0; p + 1];
    let mut right = vec![0.0; p + 1];
    values[0] = 1.0;
    for j in 1..=p {
        left[j] = u - knot_at(knots, span_i + 1 - j as i64);
        right[j] = knot_at(knots, span_i + j as i64) - u;
        let mut saved = 0.0;
        for r in 0..j {
            let denom = right[r + 1] + left[j - r];
            let temp = if denom == 0.0 { 0.0 } else { values[r] / denom };
            values[r] = saved + right[r + 1] * temp;
            saved = left[j - r] * temp;
        }
        values[j] = saved;
    }
    values
}

/// Algorithm A2.3: basis functions and their first `n_ders`
/// derivatives at `u`.
///
/// Returns `(n_ders + 1) x (degree + 1)`: entry `[k][j]` is the
/// `k`-th derivative of the `j`-th nonvanishing basis function
/// (for indices `span - degree ..= span`) at `u`. Entry `[0]` is
/// identical to [`basis_funs`].
///
/// The derivatives are built degree-by-degree with the Cox--de Boor
/// recurrence and its differentiated form
/// `N'_{i,p} = p * (N_{i,p-1} / (U[i+p]-U[i]) - N_{i+1,p-1} / (U[i+p+1]-U[i+1]))`,
/// treating `0 / 0` terms as zero. Starting the recurrence from the
/// degree-0 indicator of the given span makes the result correct
/// at clamped ends as well as in the interior.
pub fn ders_basis_funs(
    span: usize,
    u: f64,
    degree: usize,
    n_ders: usize,
    knots: &[f64],
) -> Vec<Vec<f64>> {
    if degree == 0 {
        let mut out = vec![vec![0.0]; n_ders + 1];
        out[0][0] = 1.0;
        return out;
    }
    let p = degree;
    let start_idx = span as i64 - p as i64;
    // Degree-0 level: indices start_idx ..= start_idx + 2p, with the
    // single active basis function at the span itself.
    let level0_size = 2 * p + 1;
    let mut prev = vec![vec![0.0; level0_size]; n_ders + 1];
    prev[0][p] = 1.0;

    for d in 1..=p {
        let d_i = d as i64;
        let cur_size = level0_size - d;
        let mut cur = vec![vec![0.0; cur_size]; n_ders + 1];
        for j in 0..cur_size {
            let i = start_idx + j as i64;
            let denom1 = match (knot_opt(knots, i + d_i), knot_opt(knots, i)) {
                (Some(a), Some(b)) => a - b,
                _ => 0.0,
            };
            let denom2 = match (knot_opt(knots, i + d_i + 1), knot_opt(knots, i + 1)) {
                (Some(a), Some(b)) => a - b,
                _ => 0.0,
            };
            // Value: Cox--de Boor recurrence.
            let coef1 = if denom1 == 0.0 {
                0.0
            } else {
                (u - knot_at(knots, i)) / denom1
            };
            let coef2 = if denom2 == 0.0 {
                0.0
            } else {
                (knot_at(knots, i + d_i + 1) - u) / denom2
            };
            cur[0][j] = coef1 * prev[0][j] + coef2 * prev[0][j + 1];
            // Derivatives: differentiate the recurrence.
            for k in 1..=n_ders {
                let term1 = if denom1 == 0.0 {
                    0.0
                } else {
                    prev[k - 1][j] / denom1
                };
                let term2 = if denom2 == 0.0 {
                    0.0
                } else {
                    prev[k - 1][j + 1] / denom2
                };
                cur[k][j] = d as f64 * (term1 - term2);
            }
        }
        prev = cur;
    }
    prev
}

/// Clamped uniform knot vector over `[0, 1]` for `num_ctrl` control
/// points of the given `degree`: `degree + 1` knots at each end and
/// evenly spaced interior knots. The length is always
/// `num_ctrl + degree + 1` (for `num_ctrl == 0`, `degree + 1` zeros).
pub fn clamped_uniform_knots(num_ctrl: usize, degree: usize) -> Vec<f64> {
    if num_ctrl == 0 {
        return vec![0.0; degree + 1];
    }
    let total = num_ctrl + degree + 1;
    let mut knots = vec![0.0; total];
    if num_ctrl > degree {
        for i in (degree + 1)..num_ctrl {
            knots[i] = (i - degree) as f64 / (num_ctrl - degree) as f64;
        }
    }
    for slot in knots.iter_mut().skip(num_ctrl) {
        *slot = 1.0;
    }
    knots
}

/// Validate a knot vector for `num_ctrl` control points of
/// `degree`: correct length, finite, non-decreasing, positive-length
/// domain, and no knot multiplicity above `degree + 1`.
pub fn validate_knots(num_ctrl: usize, degree: usize, knots: &[f64]) -> NurbsResult<()> {
    if num_ctrl == 0 {
        return Err(invalid("at least one control point is required"));
    }
    if degree >= num_ctrl {
        return Err(invalid(format!(
            "degree {degree} must be less than control point count {num_ctrl}"
        )));
    }
    let expected = num_ctrl
        .checked_add(degree + 1)
        .ok_or_else(|| invalid("knot count is not representable"))?;
    if knots.len() != expected {
        return Err(invalid(format!(
            "expected {expected} knots for {num_ctrl} control points of degree {degree}, got {}",
            knots.len()
        )));
    }
    if knots.iter().any(|value| !value.is_finite()) {
        return Err(invalid("knot values must be finite"));
    }
    for pair in knots.windows(2) {
        if pair[1] < pair[0] {
            return Err(invalid("knot vector must be non-decreasing"));
        }
    }
    if knots[degree] >= knots[num_ctrl] {
        return Err(invalid("knot domain must have positive length"));
    }
    let mut run = 1usize;
    for pair in knots.windows(2) {
        if pair[1] == pair[0] {
            run += 1;
            if run > degree + 1 {
                return Err(invalid(format!(
                    "knot multiplicity {run} exceeds degree + 1 ({})",
                    degree + 1
                )));
            }
        } else {
            run = 1;
        }
    }
    Ok(())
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

    fn vec_approx(actual: &[f64], expected: &[f64], tol: f64) {
        assert_eq!(actual.len(), expected.len(), "length mismatch");
        for (a, e) in actual.iter().zip(expected) {
            approx(*a, *e, tol);
        }
    }

    #[test]
    fn clamped_knots_values_and_lengths() {
        vec_approx(
            &clamped_uniform_knots(4, 3),
            &[0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0],
            1e-12,
        );
        vec_approx(
            &clamped_uniform_knots(2, 1),
            &[0.0, 0.0, 1.0, 1.0],
            1e-12,
        );
        vec_approx(
            &clamped_uniform_knots(7, 3),
            &[0.0, 0.0, 0.0, 0.0, 0.25, 0.5, 0.75, 1.0, 1.0, 1.0, 1.0],
            1e-12,
        );
        let knots = clamped_uniform_knots(9, 2);
        assert_eq!(knots.len(), 12);
        assert_eq!(&knots[..3], &[0.0, 0.0, 0.0]);
        assert_eq!(&knots[9..], &[1.0, 1.0, 1.0]);
        for pair in knots.windows(2) {
            assert!(pair[1] >= pair[0]);
        }
        assert_eq!(clamped_uniform_knots(1, 0), vec![0.0, 1.0]);
        assert_eq!(clamped_uniform_knots(0, 3).len(), 4);
        // Every generated vector (with degree < num_ctrl) validates.
        for (num_ctrl, degree) in [(2, 1), (4, 3), (8, 2), (10, 3), (5, 1)] {
            let knots = clamped_uniform_knots(num_ctrl, degree);
            validate_knots(num_ctrl, degree, &knots).unwrap();
        }
    }

    #[test]
    fn validate_knots_rejects_bad_vectors() {
        // Wrong length.
        assert!(validate_knots(4, 3, &[0.0, 0.0, 1.0, 1.0]).is_err());
        // Degree not below the control-point count.
        assert!(validate_knots(2, 2, &[0.0, 0.0, 0.0, 1.0, 1.0]).is_err());
        assert!(validate_knots(0, 0, &[0.0, 1.0]).is_err());
        // Non-monotonic.
        assert!(validate_knots(4, 1, &[0.0, 0.0, 0.75, 0.25, 1.0, 1.0]).is_err());
        // Non-finite.
        assert!(validate_knots(4, 1, &[0.0, 0.0, f64::NAN, 0.5, 1.0, 1.0]).is_err());
        assert!(validate_knots(4, 1, &[0.0, 0.0, 0.5, 0.5, f64::INFINITY, 1.0]).is_err());
        // Zero-length domain.
        assert!(validate_knots(3, 1, &[0.5, 0.5, 0.5, 0.5, 0.5]).is_err());
        // Multiplicity above degree + 1.
        assert!(validate_knots(3, 1, &[0.0, 0.0, 0.0, 1.0, 1.0]).is_err());
        assert!(validate_knots(6, 2, &[0.0, 0.0, 0.0, 0.0, 0.5, 1.0, 1.0, 1.0, 1.0]).is_err());
        // Message mentions the problem.
        let err = validate_knots(4, 3, &[0.0]).unwrap_err();
        assert!(err.to_string().contains("expected 8 knots"), "{err}");
    }

    #[test]
    fn find_span_boundaries_and_interior() {
        let knots = clamped_uniform_knots(7, 3); // 0x4, .25, .5, .75, 1x4
        assert_eq!(find_span(6, 3, 0.0, &knots), 3);
        assert_eq!(find_span(6, 3, -1.0, &knots), 3);
        assert_eq!(find_span(6, 3, 1.0, &knots), 6);
        assert_eq!(find_span(6, 3, 2.0, &knots), 6);
        assert_eq!(find_span(6, 3, 0.1, &knots), 3);
        assert_eq!(find_span(6, 3, 0.25, &knots), 4);
        assert_eq!(find_span(6, 3, 0.4, &knots), 4);
        assert_eq!(find_span(6, 3, 0.99, &knots), 6);
        // Repeated interior knot: span is its last occurrence.
        let repeated = [0.0, 0.0, 0.0, 1.0, 1.0, 2.0, 2.0, 2.0];
        assert_eq!(find_span(5, 2, 1.0, &repeated), 4);
        // Degenerate inputs never panic.
        assert_eq!(find_span(0, 0, 0.5, &[0.0, 1.0]), 0);
        assert_eq!(find_span(3, 3, f64::NAN, &knots), 3);
        assert_eq!(find_span(6, 3, 0.5, &[]), 3);
    }

    #[test]
    fn partition_of_unity_degrees_1_to_3() {
        for degree in 1..=3usize {
            let num_ctrl = degree + 5;
            let n = num_ctrl - 1;
            let knots = clamped_uniform_knots(num_ctrl, degree);
            for step in 0..=40 {
                let u = step as f64 / 40.0;
                let span = find_span(n, degree, u, &knots);
                let basis = basis_funs(span, u, degree, &knots);
                assert_eq!(basis.len(), degree + 1);
                approx(basis.iter().sum::<f64>(), 1.0, 1e-12);
                for value in &basis {
                    assert!(*value >= -1e-12, "basis {value} negative at u={u}");
                    assert!(*value <= 1.0 + 1e-12);
                }
            }
        }
    }

    #[test]
    fn basis_at_bezier_segment_midpoint() {
        // Cubic Bezier basis at u = 0.5 is (1, 3, 3, 1) / 8.
        let knots = clamped_uniform_knots(4, 3);
        let span = find_span(3, 3, 0.5, &knots);
        vec_approx(
            &basis_funs(span, 0.5, 3, &knots),
            &[0.125, 0.375, 0.375, 0.125],
            1e-12,
        );
        vec_approx(
            &basis_funs(find_span(3, 3, 0.0, &knots), 0.0, 3, &knots),
            &[1.0, 0.0, 0.0, 0.0],
            1e-12,
        );
        vec_approx(
            &basis_funs(find_span(3, 3, 1.0, &knots), 1.0, 3, &knots),
            &[0.0, 0.0, 0.0, 1.0],
            1e-12,
        );
    }

    #[test]
    fn ders_matches_basis_and_sums_to_zero() {
        for degree in 1..=3usize {
            let num_ctrl = degree + 5;
            let n = num_ctrl - 1;
            let knots = clamped_uniform_knots(num_ctrl, degree);
            for step in 0..=20 {
                let u = step as f64 / 20.0;
                let span = find_span(n, degree, u, &knots);
                let ders = ders_basis_funs(span, u, degree, 3, &knots);
                assert_eq!(ders.len(), 4);
                for row in &ders {
                    assert_eq!(row.len(), degree + 1);
                }
                vec_approx(&ders[0], &basis_funs(span, u, degree, &knots), 1e-12);
                // Partition of unity differentiated: every derivative
                // order >= 1 sums to zero.
                for k in 1..=3 {
                    approx(ders[k].iter().sum::<f64>(), 0.0, 1e-10);
                }
            }
        }
    }

    #[test]
    fn ders_first_derivative_matches_finite_difference() {
        let degree = 3;
        let num_ctrl = 9;
        let n = num_ctrl - 1;
        let knots = clamped_uniform_knots(num_ctrl, degree);
        let h = 1e-6;
        // Probe points are span midpoints (knots at 0, 1/6, ..., 1),
        // so u +/- h stay in the same span and index the same basis
        // functions. (At a knot the span shifts by one and a naive
        // index-wise difference would compare different functions.)
        for &u in &[0.08, 0.25, 0.42, 0.58, 0.75, 0.92] {
            let span = find_span(n, degree, u, &knots);
            assert_eq!(find_span(n, degree, u + h, &knots), span);
            assert_eq!(find_span(n, degree, u - h, &knots), span);
            let ders = ders_basis_funs(span, u, degree, 2, &knots);
            let span_hi = span;
            let span_lo = span;
            let hi = basis_funs(span_hi, u + h, degree, &knots);
            let lo = basis_funs(span_lo, u - h, degree, &knots);
            for j in 0..=degree {
                approx(ders[1][j], (hi[j] - lo[j]) / (2.0 * h), 1e-5);
            }
        }
    }

    #[test]
    fn ders_bezier_endpoint_derivatives_are_exact() {
        let knots = clamped_uniform_knots(4, 3);
        let at_start = ders_basis_funs(find_span(3, 3, 0.0, &knots), 0.0, 3, 2, &knots);
        vec_approx(&at_start[1], &[-3.0, 3.0, 0.0, 0.0], 1e-12);
        let at_end = ders_basis_funs(find_span(3, 3, 1.0, &knots), 1.0, 3, 2, &knots);
        vec_approx(&at_end[1], &[0.0, 0.0, -3.0, 3.0], 1e-12);
        // Quadratic Bezier endpoint derivatives.
        let quad = clamped_uniform_knots(3, 2);
        let d0 = ders_basis_funs(find_span(2, 2, 0.0, &quad), 0.0, 2, 1, &quad);
        vec_approx(&d0[1], &[-2.0, 2.0, 0.0], 1e-12);
        let d1 = ders_basis_funs(find_span(2, 2, 1.0, &quad), 1.0, 2, 1, &quad);
        vec_approx(&d1[1], &[0.0, -2.0, 2.0], 1e-12);
    }

    #[test]
    fn ders_second_derivative_matches_finite_difference() {
        let degree = 3;
        let num_ctrl = 8;
        let n = num_ctrl - 1;
        let knots = clamped_uniform_knots(num_ctrl, degree);
        let h = 1e-5;
        // Span midpoints (knots at 0, 0.2, 0.4, ...): u +/- h stay in
        // one span, so index j denotes the same basis function in
        // every probe. u = 0.2 would sit exactly on a knot, where
        // the span (and hence the index mapping) shifts.
        for &u in &[0.1, 0.3, 0.5, 0.7, 0.9] {
            let span = find_span(n, degree, u, &knots);
            assert_eq!(find_span(n, degree, u + h, &knots), span);
            assert_eq!(find_span(n, degree, u - h, &knots), span);
            let ders = ders_basis_funs(span, u, degree, 2, &knots);
            let f = |x: f64| basis_funs(find_span(n, degree, x, &knots), x, degree, &knots);
            let (hi, lo, mid) = (f(u + h), f(u - h), f(u));
            for j in 0..=degree {
                approx(ders[2][j], (hi[j] - 2.0 * mid[j] + lo[j]) / (h * h), 1e-3);
            }
        }
    }

    #[test]
    fn degree_zero_and_zero_deriv_requests() {
        assert_eq!(basis_funs(0, 0.5, 0, &[0.0, 1.0]), vec![1.0]);
        let ders = ders_basis_funs(0, 0.5, 0, 2, &[0.0, 1.0]);
        assert_eq!(ders, vec![vec![1.0], vec![0.0], vec![0.0]]);
        // n_ders = 0 returns just the basis row.
        let knots = clamped_uniform_knots(5, 2);
        let span = find_span(4, 2, 0.3, &knots);
        let ders = ders_basis_funs(span, 0.3, 2, 0, &knots);
        assert_eq!(ders.len(), 1);
        vec_approx(&ders[0], &basis_funs(span, 0.3, 2, &knots), 1e-12);
    }

    #[test]
    fn uniform_unclamped_knots_also_partition() {
        // Periodic-style uniform knots (domain strictly inside):
        // basis still sums to one at every interior parameter.
        let knots: Vec<f64> = (-2..=9).map(|i| i as f64 / 4.0).collect();
        let degree = 3;
        for step in 0..=20 {
            // Domain is [knots[3], knots[8]] = [0.25, 2.0].
            let u = 0.25 + 1.75 * step as f64 / 20.0;
            let span = find_span(7, degree, u, &knots);
            let basis = basis_funs(span, u, degree, &knots);
            approx(basis.iter().sum::<f64>(), 1.0, 1e-12);
            let ders = ders_basis_funs(span, u, degree, 1, &knots);
            vec_approx(&ders[0], &basis, 1e-12);
            approx(ders[1].iter().sum::<f64>(), 0.0, 1e-10);
        }
    }
}
