//! Rhino 9 operations (wave R9-1A): global edge-continuity analysis
//! across the faces of one or more solids, the `Elmo` regularized
//! least-squares curve rebuilder, `InflateCrv`, `StretchCrv`, and a
//! soft (falloff-weighted) transform of a NURBS surface.
//!
//! Semantics chosen where the Rhino commands leave room (each is
//! also documented on the item itself):
//! - [`global_edge_continuity`] pairs faces whose boundary curves
//!   share both endpoints (in either orientation). `G0` is the
//!   sampled point gap along the shared edge, `G1` is the angle
//!   between the two (orientation-corrected) surface normals along
//!   it, and `G2` is the sampled jump of the normal curvature in
//!   the cross-edge parameter direction (falling back to the edge
//!   curves' curvature jump for interior trim edges).
//! - [`elmo_rebuild_curve`] fits a fresh clamped B-spline by
//!   regularized least squares over dense samples of the input,
//!   with the end points pinned exactly.
//! - [`inflate_curve_2d`] offsets a planar curve in its own plane:
//!   outward for closed curves (sign-aware, so a negative amount
//!   shrinks), to the left of travel for open curves.
//! - [`stretch_curve`] keeps one end anchored, displaces the other
//!   end along its end tangent, blends the displacement linearly
//!   (in Greville fraction) through the control polygon, and
//!   iterates the displacement until the arc length matches the
//!   target.
//! - [`nurbs_soft_transform`] moves each control point by `delta`
//!   times a cosine falloff of its distance to `center` (full
//!   weight at the centre, zero at and beyond `radius`).

use crate::basis::{basis_funs, clamped_uniform_knots, find_span};
use crate::brep::BrepSolid;
use crate::curve::{ControlPoint, NurbsCurve};
use crate::{NurbsError, NurbsResult, NurbsSurface};
use openrhino_geom::Vec3;

fn invalid(message: impl Into<String>) -> NurbsError {
    NurbsError::Invalid(message.into())
}

fn finite_vec(v: Vec3) -> bool {
    v.x.is_finite() && v.y.is_finite() && v.z.is_finite()
}

// ---------------------------------------------------------------------------
// Shared little helpers
// ---------------------------------------------------------------------------

/// Greville abscissa of control point `index`.
fn greville_abscissa(knots: &[f64], degree: usize, index: usize) -> f64 {
    if degree == 0 || knots.is_empty() {
        return knots.get(index).copied().unwrap_or(0.0);
    }
    let mut sum = 0.0;
    let mut count = 0usize;
    for k in 1..=degree {
        if let Some(&value) = knots.get(index + k) {
            sum += value;
            count += 1;
        }
    }
    if count == 0 {
        knots.get(index).copied().unwrap_or(0.0)
    } else {
        sum / count as f64
    }
}

/// Full-length B-spline basis row at `u` for `num` control points.
fn basis_row_full(num: usize, degree: usize, knots: &[f64], u: f64) -> Vec<f64> {
    let mut out = vec![0.0; num];
    if num == 0 || knots.is_empty() {
        return out;
    }
    let span = find_span(num - 1, degree, u, knots);
    let values = basis_funs(span, u, degree, knots);
    let first = span.saturating_sub(degree);
    for (offset, value) in values.iter().enumerate() {
        let index = first + offset;
        if index < num {
            out[index] = *value;
        }
    }
    out
}

/// Solve `matrix * x = rhs` (several right-hand sides packed per
/// row) by Gauss-Jordan elimination with partial pivoting.
fn solve_multi(matrix: &[Vec<f64>], rhs: &[Vec<f64>]) -> NurbsResult<Vec<Vec<f64>>> {
    let n = matrix.len();
    if n == 0 || rhs.len() != n || matrix.iter().any(|row| row.len() != n) {
        return Err(invalid("least-squares system is not square"));
    }
    let channels = rhs[0].len();
    if rhs.iter().any(|row| row.len() != channels) {
        return Err(invalid("least-squares right-hand sides are ragged"));
    }
    let scale = matrix
        .iter()
        .flat_map(|row| row.iter())
        .fold(0.0f64, |best, value| best.max(value.abs()));
    let tol = if scale.is_finite() && scale > 0.0 {
        scale * 1e-12
    } else {
        1e-300
    };
    let width = n + channels;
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
        if !pivot_abs.is_finite() || pivot_abs <= tol {
            return Err(invalid("least-squares system is singular"));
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
    Ok(aug.iter().map(|row| row[n..].to_vec()).collect())
}

/// Dense arc-length estimate of a curve (chord sum over `samples`
/// uniform parameters; the closing chord is counted for closed
/// curves by [`NurbsCurve::approximate_length`]).
fn dense_length(curve: &NurbsCurve, samples: usize) -> f64 {
    let length = curve.approximate_length(samples.max(2));
    if length.is_finite() {
        length
    } else {
        0.0
    }
}

// ---------------------------------------------------------------------------
// 1-3. Global edge continuity
// ---------------------------------------------------------------------------

/// Continuity measured across one shared edge between two faces
/// (`face_a < face_b`, indices into the flattened face list of all
/// solids passed to [`global_edge_continuity`]).
#[derive(Debug, Clone, PartialEq)]
pub struct EdgePairContinuity {
    pub face_a: usize,
    pub face_b: usize,
    /// Largest sampled distance between the two faces' points along
    /// the shared edge.
    pub max_g0_gap: f64,
    /// Largest sampled angle (degrees) between the two faces'
    /// surface normals along the shared edge.
    pub max_g1_angle_deg: f64,
    /// Largest sampled jump of the cross-edge normal curvature.
    pub max_g2_curvature_delta: f64,
    /// `max_g0_gap <= g0_tol`.
    pub passes_g0: bool,
    /// `max_g1_angle_deg <= g1_tol_deg`.
    pub passes_g1: bool,
    /// Cross-edge normal curvatures agree at every sample to within
    /// 5% (relative to the larger magnitude, plus a tiny absolute
    /// floor). There is no G2 tolerance parameter, so this uses a
    /// fixed relative criterion.
    pub passes_g2: bool,
}

/// Aggregate result of [`global_edge_continuity`].
#[derive(Debug, Clone, PartialEq)]
pub struct GlobalEdgeContinuityReport {
    /// One entry per shared edge (faces sharing two edges produce
    /// two entries).
    pub pairs: Vec<EdgePairContinuity>,
    pub worst_g0_gap: f64,
    pub worst_g1_angle_deg: f64,
    pub worst_g2_delta: f64,
    pub all_pass_g0: bool,
    pub all_pass_g1: bool,
}

struct FaceInfo {
    surface: NurbsSurface,
    reversed: bool,
    candidates: Vec<NurbsCurve>,
}

fn curve_endpoints(curve: &NurbsCurve) -> (Vec3, Vec3) {
    let (lo, hi) = curve.domain();
    (curve.evaluate(lo), curve.evaluate(hi))
}

fn curve_is_degenerate(curve: &NurbsCurve) -> bool {
    if curve.control_points.len() < 2 {
        return true;
    }
    let (a, b) = curve_endpoints(curve);
    let span = a.distance(b);
    !(span.is_finite() && span > 1e-12)
}

/// Whether two curves join the same endpoint pair (either
/// orientation), to a small absolute tolerance.
fn same_endpoint_pair(a: &NurbsCurve, b: &NurbsCurve) -> bool {
    let (a0, a1) = curve_endpoints(a);
    let (b0, b1) = curve_endpoints(b);
    let same = a0.distance(b0) + a1.distance(b1);
    let swapped = a0.distance(b1) + a1.distance(b0);
    same.min(swapped) < 1e-7
}

fn push_candidate(list: &mut Vec<NurbsCurve>, curve: NurbsCurve) {
    if curve_is_degenerate(&curve) {
        return;
    }
    if list.iter().any(|existing| same_endpoint_pair(existing, &curve)) {
        return;
    }
    list.push(curve);
}

/// Boundary curves of a surface (degenerate poles/seams dropped).
fn surface_boundary_curves(surface: &NurbsSurface) -> Vec<NurbsCurve> {
    let mut out = Vec::new();
    if surface.num_u == 0 || surface.num_v == 0 {
        return out;
    }
    let index = |iu: usize, iv: usize| iu * surface.num_v + iv;
    let make = |cps: Vec<ControlPoint>, degree: usize, knots: &[f64]| {
        NurbsCurve::new(degree, knots.to_vec(), cps, false).ok()
    };
    let last_u = surface.num_u - 1;
    let last_v = surface.num_v - 1;
    for iu in [0usize, last_u] {
        let cps: Vec<ControlPoint> = (0..surface.num_v)
            .map(|iv| surface.control_points[index(iu, iv)])
            .collect();
        if let Some(curve) = make(cps, surface.degree_v, &surface.knots_v) {
            push_candidate(&mut out, curve);
        }
    }
    for iv in [0usize, last_v] {
        let cps: Vec<ControlPoint> = (0..surface.num_u)
            .map(|iu| surface.control_points[index(iu, iv)])
            .collect();
        if let Some(curve) = make(cps, surface.degree_u, &surface.knots_u) {
            push_candidate(&mut out, curve);
        }
    }
    out
}

/// Edge curves of a face: its trim-loop edges when it has any,
/// otherwise the natural surface boundaries.
fn face_candidates(face: &crate::brep::BrepFace) -> Vec<NurbsCurve> {
    let mut out: Vec<NurbsCurve> = Vec::new();
    for trim in &face.loops {
        for edge in &trim.edges {
            push_candidate(&mut out, edge.curve.clone());
        }
    }
    if out.is_empty() {
        surface_boundary_curves(&face.surface)
    } else {
        out
    }
}

fn effective_normal(face: &FaceInfo, u: f64, v: f64) -> Vec3 {
    let normal = face.surface.normal(u, v);
    if face.reversed {
        normal.scale(-1.0)
    } else {
        normal
    }
}

/// Normal curvature in the cross-edge parameter direction at a
/// surface-boundary point, or `None` for interior (trim) points.
fn cross_normal_curvature(face: &FaceInfo, u: f64, v: f64) -> Option<f64> {
    let surface = &face.surface;
    let (u0, u1) = surface.domain_u();
    let (v0, v1) = surface.domain_v();
    let span_u = u1 - u0;
    let span_v = v1 - v0;
    if !(span_u > 0.0) || !(span_v > 0.0) {
        return None;
    }
    // (normalised distance to bound, is_u_bound)
    let options = [
        ((u - u0).abs() / span_u, true),
        ((u1 - u).abs() / span_u, true),
        ((v - v0).abs() / span_v, false),
        ((v1 - v).abs() / span_v, false),
    ];
    let mut best = options[0];
    for option in options.iter().skip(1) {
        if option.0 < best.0 {
            best = *option;
        }
    }
    if !best.0.is_finite() || best.0 > 1e-4 {
        return None;
    }
    let (_, su, sv, suu, svv) = surface.second_derivatives(u, v);
    let (first, second) = if best.1 { (su, suu) } else { (sv, svv) };
    let denom = first.dot(first);
    if !denom.is_finite() || denom <= 1e-18 {
        return None;
    }
    let kappa = second.dot(effective_normal(face, u, v)) / denom;
    if kappa.is_finite() {
        Some(kappa)
    } else {
        None
    }
}

/// Unsigned curvature `|C' x C''| / |C'|^3` of a curve at `u`.
fn curve_curvature(curve: &NurbsCurve, u: f64) -> f64 {
    let d1 = curve.derivative(u);
    let d2 = curve.second_derivative(u);
    let speed = d1.length();
    if !speed.is_finite() || speed <= 1e-14 {
        return 0.0;
    }
    let kappa = d1.cross(d2).length() / (speed * speed * speed);
    if kappa.is_finite() {
        kappa
    } else {
        0.0
    }
}

/// Rhino 9 *GlobalEdgeContinuity*: measure G0/G1/G2 continuity
/// across every edge shared by two faces, over all `solids`.
///
/// Faces are flattened across the solids in order (indices in the
/// report refer to that flattened list). Two faces share an edge
/// when a boundary curve of one and a boundary curve of the other
/// join the same endpoints (within 10% of the shorter edge length,
/// endpoints summed) and their midpoints are close — trim-loop
/// edges are used when a face has any, otherwise the surface
/// boundaries. Each shared edge is sampled at `samples` parameters
/// (at least 2) from one face's edge to the matched point on the
/// other: `G0` is the point gap, `G1` the angle between the
/// orientation-corrected surface normals, and `G2` the jump in
/// cross-edge normal curvature (edge-curve curvature jump for
/// interior trim edges). `passes_g2` uses a fixed relative 5%
/// criterion (there is no G2 tolerance parameter). Non-finite or
/// negative tolerances are treated as zero.
pub fn global_edge_continuity(
    solids: &[BrepSolid],
    g0_tol: f64,
    g1_tol_deg: f64,
    samples: usize,
) -> GlobalEdgeContinuityReport {
    let g0_tol = if g0_tol.is_finite() && g0_tol > 0.0 { g0_tol } else { 0.0 };
    let g1_tol_deg = if g1_tol_deg.is_finite() && g1_tol_deg > 0.0 {
        g1_tol_deg
    } else {
        0.0
    };
    let n = samples.max(2);

    let mut faces: Vec<FaceInfo> = Vec::new();
    for solid in solids {
        for face in &solid.faces {
            faces.push(FaceInfo {
                surface: face.surface.clone(),
                reversed: face.reversed,
                candidates: face_candidates(face),
            });
        }
    }

    let mut pairs: Vec<EdgePairContinuity> = Vec::new();
    for face_a in 0..faces.len() {
        for face_b in (face_a + 1)..faces.len() {
            for curve_a in faces[face_a].candidates.clone() {
                let (a0, a1) = curve_endpoints(&curve_a);
                let len_a = dense_length(&curve_a, 17).max(a0.distance(a1));
                for curve_b in faces[face_b].candidates.clone() {
                    let (b0, b1) = curve_endpoints(&curve_b);
                    let len_b = dense_length(&curve_b, 17).max(b0.distance(b1));
                    let len_min = len_a.min(len_b);
                    if !len_min.is_finite() || len_min <= 1e-12 {
                        continue;
                    }
                    let d_same = a0.distance(b0) + a1.distance(b1);
                    let d_rev = a0.distance(b1) + a1.distance(b0);
                    let reversed = d_rev < d_same;
                    let best = d_same.min(d_rev);
                    let match_tol = (0.1 * len_min).max(1e-4);
                    if !best.is_finite() || best > 2.0 * match_tol {
                        continue;
                    }
                    // Midpoints must also lie close together (the
                    // closest point on B to A's midpoint), so two
                    // different curves merely sharing endpoints do
                    // not count as a shared edge.
                    let (da, db) = curve_a.domain();
                    let mid_a = curve_a.evaluate(da + (db - da) * 0.5);
                    let (_, _, mid_dist) = curve_b.closest_param(mid_a);
                    if !mid_dist.is_finite()
                        || mid_dist > match_tol.max(0.25 * len_min)
                    {
                        continue;
                    }

                    let (da, db) = curve_a.domain();
                    let (ea, eb) = curve_b.domain();
                    let mut max_gap = 0.0f64;
                    let mut max_angle = 0.0f64;
                    let mut max_g2 = 0.0f64;
                    let mut passes_g2 = true;
                    for s in 0..n {
                        let t = s as f64 / (n - 1) as f64;
                        let ua = da + (db - da) * t;
                        let ub_fraction = if reversed { 1.0 - t } else { t };
                        let ub = ea + (eb - ea) * ub_fraction;
                        let pa = curve_a.evaluate(ua);
                        let pb = curve_b.evaluate(ub);
                        let gap = pa.distance(pb);
                        if gap.is_finite() {
                            max_gap = max_gap.max(gap);
                        }
                        let (ufa, vfa, _, _) = faces[face_a].surface.closest_uv(pa);
                        let (ufb, vfb, _, _) = faces[face_b].surface.closest_uv(pb);
                        let na = effective_normal(&faces[face_a], ufa, vfa);
                        let nb = effective_normal(&faces[face_b], ufb, vfb);
                        let dot = na.dot(nb).clamp(-1.0, 1.0);
                        if dot.is_finite() {
                            let angle = dot.acos().to_degrees();
                            max_angle = max_angle.max(angle);
                        }
                        let (delta, pass) = match (
                            cross_normal_curvature(&faces[face_a], ufa, vfa),
                            cross_normal_curvature(&faces[face_b], ufb, vfb),
                        ) {
                            (Some(ka), Some(kb)) => {
                                let delta = (ka - kb).abs();
                                let tol = 1e-9 + 0.05 * ka.abs().max(kb.abs());
                                (delta, delta <= tol)
                            }
                            _ => {
                                let ka = curve_curvature(&curve_a, ua);
                                let kb = curve_curvature(&curve_b, ub);
                                let delta = (ka - kb).abs();
                                let tol = 1e-9 + 0.05 * ka.abs().max(kb.abs());
                                (delta, delta <= tol)
                            }
                        };
                        if delta.is_finite() {
                            max_g2 = max_g2.max(delta);
                        }
                        passes_g2 = passes_g2 && pass;
                    }
                    pairs.push(EdgePairContinuity {
                        face_a,
                        face_b,
                        max_g0_gap: max_gap,
                        max_g1_angle_deg: max_angle,
                        max_g2_curvature_delta: max_g2,
                        passes_g0: max_gap <= g0_tol + 1e-12,
                        passes_g1: max_angle <= g1_tol_deg + 1e-12,
                        passes_g2,
                    });
                }
            }
        }
    }

    let worst = |pick: &dyn Fn(&EdgePairContinuity) -> f64| -> f64 {
        pairs.iter().map(pick).fold(0.0f64, f64::max)
    };
    GlobalEdgeContinuityReport {
        worst_g0_gap: worst(&|pair| pair.max_g0_gap),
        worst_g1_angle_deg: worst(&|pair| pair.max_g1_angle_deg),
        worst_g2_delta: worst(&|pair| pair.max_g2_curvature_delta),
        all_pass_g0: pairs.iter().all(|pair| pair.passes_g0),
        all_pass_g1: pairs.iter().all(|pair| pair.passes_g1),
        pairs,
    }
}

// ---------------------------------------------------------------------------
// 4. Elmo: regularized least-squares rebuild
// ---------------------------------------------------------------------------

/// Homogeneous point `(w*x, w*y, w*z, w)` of `curve` at `u` under
/// its own basis.
fn homogeneous_at(curve: &NurbsCurve, u: f64) -> [f64; 4] {
    let row = basis_row_full(
        curve.control_points.len(),
        curve.degree,
        &curve.knots,
        u,
    );
    let mut acc = [0.0f64; 4];
    for (index, value) in row.iter().enumerate() {
        if *value == 0.0 {
            continue;
        }
        let cp = &curve.control_points[index];
        acc[0] += value * cp.weight * cp.pos.x;
        acc[1] += value * cp.weight * cp.pos.y;
        acc[2] += value * cp.weight * cp.pos.z;
        acc[3] += value * cp.weight;
    }
    acc
}

/// Least-squares fit of control-point channels for fixed basis
/// rows, with both end control points pinned to `start`/`end` and
/// a second-difference smoothing penalty of relative weight
/// `smooth_weight` (scaled by the mean diagonal of `A^T A`, so the
/// balance is independent of the sample count).
fn fit_channels(
    rows: &[Vec<f64>],
    values: &[Vec<f64>],
    start: &[f64],
    end: &[f64],
    smooth_weight: f64,
) -> NurbsResult<Vec<Vec<f64>>> {
    let n = rows.first().map(|row| row.len()).unwrap_or(0);
    if n < 2 || rows.len() != values.len() || rows.is_empty() {
        return Err(invalid("Elmo fit needs at least two control points"));
    }
    let channels = start.len();
    if end.len() != channels || values.iter().any(|value| value.len() != channels) {
        return Err(invalid("Elmo fit channel mismatch"));
    }
    if n == 2 {
        return Ok(vec![start.to_vec(), end.to_vec()]);
    }
    // Normal equations A^T A and A^T b.
    let mut ata = vec![vec![0.0; n]; n];
    for row in rows {
        for i in 0..n {
            if row[i] == 0.0 {
                continue;
            }
            for j in i..n {
                ata[i][j] += row[i] * row[j];
            }
        }
    }
    for i in 0..n {
        for j in 0..i {
            ata[i][j] = ata[j][i];
        }
    }
    let mean_diag = (0..n).map(|i| ata[i][i]).sum::<f64>() / n as f64;
    let scale = if mean_diag.is_finite() && mean_diag > 0.0 {
        mean_diag
    } else {
        1.0
    };
    let lambda = smooth_weight * scale;
    // Second-difference penalty D^T D over the full sequence.
    let mut dtd = vec![vec![0.0; n]; n];
    if n >= 3 {
        for i in 0..(n - 2) {
            let coeffs = [(i, 1.0), (i + 1, -2.0), (i + 2, 1.0)];
            for &(ri, ci) in coeffs.iter() {
                for &(rj, cj) in coeffs.iter() {
                    dtd[ri][rj] += ci * cj;
                }
            }
        }
    }
    let interior: Vec<usize> = (1..n - 1).collect();
    let m = interior.len();
    let mut matrix = vec![vec![0.0; m]; m];
    let mut rhs = vec![vec![0.0; channels]; m];
    for (ii, &gi) in interior.iter().enumerate() {
        for (jj, &gj) in interior.iter().enumerate() {
            matrix[ii][jj] = ata[gi][gj] + lambda * dtd[gi][gj];
        }
    }
    for (sample, row) in rows.iter().enumerate() {
        for c in 0..channels {
            let residual =
                values[sample][c] - row[0] * start[c] - row[n - 1] * end[c];
            for (ii, &gi) in interior.iter().enumerate() {
                rhs[ii][c] += row[gi] * residual;
            }
        }
    }
    // Fixed-end contribution of the smoothing term. The data term's
    // fixed-end contribution is already accounted for above via the
    // residual (`value - row[0]*start - row[n-1]*end`), so it must
    // not be subtracted a second time here.
    for (ii, &gi) in interior.iter().enumerate() {
        for c in 0..channels {
            rhs[ii][c] -=
                lambda * (dtd[gi][0] * start[c] + dtd[gi][n - 1] * end[c]);
        }
    }
    let solved = solve_multi(&matrix, &rhs)?;
    let mut out = Vec::with_capacity(n);
    out.push(start.to_vec());
    out.extend(solved);
    out.push(end.to_vec());
    Ok(out)
}

fn mean_square_deviation(
    candidate: &NurbsCurve,
    samples: &[(f64, Vec3)],
) -> f64 {
    if samples.is_empty() {
        return f64::INFINITY;
    }
    let mut total = 0.0;
    for &(t, point) in samples {
        let diff = candidate.evaluate(t).distance(point);
        if !diff.is_finite() {
            return f64::INFINITY;
        }
        total += diff * diff;
    }
    total / samples.len() as f64
}

/// *Elmo*: rebuild `curve` as a clamped B-spline with
/// `target_cps` control points of the requested `degree` (clamped
/// to `1..=7` and to `target_cps - 1`, following this crate's
/// rebuild convention), minimizing a regularized least-squares
/// objective over dense samples of the input curve:
///
/// `sum |C(t_i) - Q_i|^2 + smooth_weight * mean_diag(A^T A) *
/// sum |P_{i-1} - 2 P_i + P_{i+1}|^2`
///
/// The end points are pinned exactly to the input's ends. Two
/// fits are computed — in Euclidean positions and in homogeneous
/// coordinates (the latter can reproduce rational shapes such as
/// circular arcs) — and the one with the smaller sampled mean
/// squared deviation is returned; the homogeneous fit is discarded
/// when it produces any non-positive or non-finite weight.
/// `target_cps` must be at least 2 and `smooth_weight` finite and
/// non-negative.
pub fn elmo_rebuild_curve(
    curve: &NurbsCurve,
    target_cps: usize,
    degree: usize,
    smooth_weight: f64,
) -> NurbsResult<NurbsCurve> {
    curve.validate()?;
    if target_cps < 2 {
        return Err(invalid(format!(
            "Elmo requires at least two control points, got {target_cps}"
        )));
    }
    if target_cps > 2048 {
        return Err(invalid(format!(
            "Elmo target control point count {target_cps} is unreasonably large"
        )));
    }
    if !smooth_weight.is_finite() || smooth_weight < 0.0 {
        return Err(invalid(format!(
            "Elmo smooth weight must be finite and non-negative, got {smooth_weight}"
        )));
    }
    let p = degree.clamp(1, 7).min(target_cps - 1);
    let knots = clamped_uniform_knots(target_cps, p);
    let (lo, hi) = curve.domain();
    if !(hi > lo) || !lo.is_finite() || !hi.is_finite() {
        return Err(invalid("Elmo requires a curve with a positive-length domain"));
    }

    let sample_count = (target_cps * 10).clamp(64, 512);
    let mut rows: Vec<Vec<f64>> = Vec::with_capacity(sample_count);
    let mut points: Vec<Vec3> = Vec::with_capacity(sample_count);
    let mut homogeneous: Vec<Vec<f64>> = Vec::with_capacity(sample_count);
    let mut samples: Vec<(f64, Vec3)> = Vec::with_capacity(sample_count);
    for i in 0..sample_count {
        let t = i as f64 / (sample_count - 1) as f64;
        let u = lo + (hi - lo) * t;
        let point = curve.evaluate(u);
        if !finite_vec(point) {
            return Err(invalid("Elmo sampled a non-finite curve point"));
        }
        rows.push(basis_row_full(target_cps, p, &knots, t));
        points.push(point);
        let h = homogeneous_at(curve, u);
        homogeneous.push(h.to_vec());
        samples.push((t, point));
    }

    let start_point = curve.evaluate(lo);
    let end_point = curve.evaluate(hi);

    // Euclidean candidate.
    let euclid_values: Vec<Vec<f64>> = points
        .iter()
        .map(|point| vec![point.x, point.y, point.z])
        .collect();
    let euclid_channels = fit_channels(
        &rows,
        &euclid_values,
        &[start_point.x, start_point.y, start_point.z],
        &[end_point.x, end_point.y, end_point.z],
        smooth_weight,
    )?;
    let euclid_cps: Vec<ControlPoint> = euclid_channels
        .iter()
        .map(|row| {
            ControlPoint::unweighted(Vec3::new(row[0], row[1], row[2]))
        })
        .collect();
    let euclid_curve =
        NurbsCurve::new(p, knots.clone(), euclid_cps, curve.closed)?;
    let mut best = euclid_curve;
    let mut best_ms = mean_square_deviation(&best, &samples);

    // Homogeneous candidate (reproduces rational shapes).
    let h_start = homogeneous_at(curve, lo);
    let h_end = homogeneous_at(curve, hi);
    if h_start.iter().all(|v| v.is_finite())
        && h_end.iter().all(|v| v.is_finite())
        && h_start[3] > 0.0
        && h_end[3] > 0.0
    {
        if let Ok(h_channels) = fit_channels(
            &rows,
            &homogeneous,
            &h_start,
            &h_end,
            smooth_weight,
        ) {
            let mut h_cps: Vec<ControlPoint> = Vec::with_capacity(target_cps);
            let mut valid = true;
            for row in &h_channels {
                let weight = row[3];
                if !weight.is_finite() || weight <= 1e-12 {
                    valid = false;
                    break;
                }
                let pos = Vec3::new(row[0] / weight, row[1] / weight, row[2] / weight);
                if !finite_vec(pos) {
                    valid = false;
                    break;
                }
                h_cps.push(ControlPoint::new(pos, weight));
            }
            if valid {
                if let Ok(candidate) =
                    NurbsCurve::new(p, knots, h_cps, curve.closed)
                {
                    let ms = mean_square_deviation(&candidate, &samples);
                    if ms < best_ms {
                        best = candidate;
                        best_ms = ms;
                    }
                }
            }
        }
    }
    let _ = best_ms;
    Ok(best)
}

// ---------------------------------------------------------------------------
// 5. InflateCrv
// ---------------------------------------------------------------------------

fn power_direction(matrix: &[[f64; 3]; 3], start: Vec3) -> Vec3 {
    let mut v = start.normalize();
    if v == Vec3::zero() {
        return Vec3::zero();
    }
    for _ in 0..200 {
        let w = Vec3::new(
            matrix[0][0] * v.x + matrix[0][1] * v.y + matrix[0][2] * v.z,
            matrix[1][0] * v.x + matrix[1][1] * v.y + matrix[1][2] * v.z,
            matrix[2][0] * v.x + matrix[2][1] * v.y + matrix[2][2] * v.z,
        );
        let length = w.length();
        if !length.is_finite() || length <= 1e-300 {
            return Vec3::zero();
        }
        let mut next = w.scale(1.0 / length);
        if next.dot(v) < 0.0 {
            next = next.scale(-1.0);
        }
        let converged = next.distance(v) < 1e-14;
        v = next;
        if converged {
            break;
        }
    }
    v
}

/// Smallest-axis normal of a point set from its covariance
/// (cross product of the two principal axes), with a fallback
/// perpendicular for (near-)straight point sets, which have no
/// intrinsic plane. Returns `(normal, second_eigenvalue_ratio)`.
fn covariance_normal(points: &[Vec3], centroid: Vec3) -> (Vec3, f64) {
    let mut cov = [[0.0f64; 3]; 3];
    for point in points {
        let d = *point - centroid;
        let coords = [d.x, d.y, d.z];
        for i in 0..3 {
            for j in 0..3 {
                cov[i][j] += coords[i] * coords[j];
            }
        }
    }
    let axes = [Vec3::unit_x(), Vec3::unit_y(), Vec3::unit_z()];
    let quad = |m: &[[f64; 3]; 3], v: Vec3| -> f64 {
        v.x * (m[0][0] * v.x + m[0][1] * v.y + m[0][2] * v.z)
            + v.y * (m[1][0] * v.x + m[1][1] * v.y + m[1][2] * v.z)
            + v.z * (m[2][0] * v.x + m[2][1] * v.y + m[2][2] * v.z)
    };
    let biggest_diag_axis = |m: &[[f64; 3]; 3]| -> usize {
        let mut best = 0usize;
        for i in 1..3 {
            if m[i][i] > m[best][best] {
                best = i;
            }
        }
        best
    };
    let first = power_direction(&cov, axes[biggest_diag_axis(&cov)]);
    if first == Vec3::zero() {
        return (Vec3::unit_z(), 0.0);
    }
    let lambda_first = quad(&cov, first).max(0.0);
    let mut deflated = cov;
    let fc = [first.x, first.y, first.z];
    for i in 0..3 {
        for j in 0..3 {
            deflated[i][j] -= lambda_first * fc[i] * fc[j];
        }
    }
    // Start the second power iteration from the axis with the
    // largest component perpendicular to `first`.
    let mut start = Vec3::zero();
    let mut best_component = -1.0f64;
    for axis in axes {
        let perp = axis - first.scale(axis.dot(first));
        let magnitude = perp.length();
        if magnitude > best_component {
            best_component = magnitude;
            start = perp;
        }
    }
    let second_raw = power_direction(&deflated, start);
    let second = (second_raw - first.scale(second_raw.dot(first))).normalize();
    let lambda_second = if second == Vec3::zero() {
        0.0
    } else {
        quad(&cov, second).max(0.0)
    };
    let ratio = if lambda_first > 0.0 {
        lambda_second / lambda_first
    } else {
        0.0
    };
    if second == Vec3::zero() || ratio <= 1e-12 {
        // Straight set: no intrinsic plane. Fall back to the XY
        // plane unless the set runs along Z.
        let normal = if first.z.abs() < 0.9 {
            Vec3::unit_z()
        } else {
            Vec3::unit_x()
        };
        return (normal, ratio);
    }
    let normal = first.cross(second).normalize();
    if normal == Vec3::zero() {
        (Vec3::unit_z(), ratio)
    } else {
        (normal, ratio)
    }
}

fn plane_basis(normal: Vec3) -> (Vec3, Vec3) {
    let n = normal.normalize();
    let axes = [Vec3::unit_x(), Vec3::unit_y(), Vec3::unit_z()];
    let mut best = axes[0];
    let mut best_dot = f64::INFINITY;
    for axis in axes {
        let dot = axis.dot(n).abs();
        if dot < best_dot - 1e-12 {
            best_dot = dot;
            best = axis;
        }
    }
    let e1 = (best - n.scale(best.dot(n))).normalize();
    let e2 = n.cross(e1);
    (e1, e2)
}

/// Intersection of two 2D offset lines: line 1 through `p1` with
/// direction `d1`, line 2 through `p2` with direction `d2`.
fn intersect_lines_2d(p1: [f64; 2], d1: [f64; 2], p2: [f64; 2], d2: [f64; 2]) -> [f64; 2] {
    let denom = d1[0] * d2[1] - d1[1] * d2[0];
    if !denom.is_finite() || denom.abs() <= 1e-300 {
        return [(p1[0] + p2[0]) * 0.5, (p1[1] + p2[1]) * 0.5];
    }
    let rx = p2[0] - p1[0];
    let ry = p2[1] - p1[1];
    let s = (rx * d2[1] - ry * d2[0]) / denom;
    [p1[0] + d1[0] * s, p1[1] + d1[1] * s]
}

/// *InflateCrv*: offset a planar curve in its own plane by
/// `amount`. Closed curves move outward (a negative amount moves
/// inward), using the winding-aware outward side of travel; open
/// curves move to the left of travel. The plane is the curve's
/// best-fit plane (the XY plane for a straight curve, which has
/// no intrinsic plane). Degree-1 curves keep their exact mitred
/// corners; smooth curves are rebuilt by cubic interpolation
/// through densely offset samples, so e.g. a circle inflates to a
/// circle of radius `r + amount` to sampling accuracy.
/// `amount` must be finite.
pub fn inflate_curve_2d(curve: &NurbsCurve, amount: f64) -> NurbsResult<NurbsCurve> {
    curve.validate()?;
    if !amount.is_finite() {
        return Err(invalid(format!(
            "inflate amount must be finite, got {amount}"
        )));
    }
    if amount == 0.0 {
        return Ok(curve.clone());
    }
    let closed = curve.closed;
    let (lo, hi) = curve.domain();
    if !(hi > lo) {
        return Err(invalid("cannot inflate a curve with an empty domain"));
    }

    // Samples (points and parameters).
    let (params, points): (Vec<f64>, Vec<Vec3>) = if closed {
        let count = 128usize;
        let params: Vec<f64> = (0..count)
            .map(|i| lo + (hi - lo) * i as f64 / count as f64)
            .collect();
        let points: Vec<Vec3> = params.iter().map(|&u| curve.evaluate(u)).collect();
        (params, points)
    } else {
        let count = 65usize;
        let params: Vec<f64> = (0..count)
            .map(|i| lo + (hi - lo) * i as f64 / (count - 1) as f64)
            .collect();
        let points: Vec<Vec3> = params.iter().map(|&u| curve.evaluate(u)).collect();
        (params, points)
    };
    if points.iter().any(|point| !finite_vec(*point)) {
        return Err(invalid("cannot inflate a curve with non-finite points"));
    }
    let mut centroid = Vec3::zero();
    for point in &points {
        centroid = centroid.add(*point);
    }
    centroid = centroid.scale(1.0 / points.len() as f64);

    // Plane normal and basis.
    let mut normal = covariance_normal(&points, centroid).0;
    if closed {
        let mut newell = Vec3::zero();
        for i in 0..points.len() {
            newell = newell.add(points[i].cross(points[(i + 1) % points.len()]));
        }
        if newell.length() > 1e-12 && normal.dot(newell) < 0.0 {
            normal = normal.scale(-1.0);
        }
    } else {
        // Align the largest-magnitude component positive, so an
        // XY-planar curve offsets to its left as seen from +Z.
        let components = [normal.x, normal.y, normal.z];
        let mut biggest = 0usize;
        for i in 1..3 {
            if components[i].abs() > components[biggest].abs() {
                biggest = i;
            }
        }
        if components[biggest] < 0.0 {
            normal = normal.scale(-1.0);
        }
    }
    let (e1, e2) = plane_basis(normal);
    let to2d = |point: Vec3| -> [f64; 2] {
        let d = point - centroid;
        [d.dot(e1), d.dot(e2)]
    };
    let from2d = |xy: [f64; 2]| -> Vec3 { centroid + e1.scale(xy[0]) + e2.scale(xy[1]) };
    let coords: Vec<[f64; 2]> = points.iter().map(|&p| to2d(p)).collect();

    // Signed area (closed curves): positive means counter-
    // clockwise in the (e1, e2) frame.
    let signed_area = if closed {
        let mut sum = 0.0;
        for i in 0..coords.len() {
            let a = coords[i];
            let b = coords[(i + 1) % coords.len()];
            sum += a[0] * b[1] - b[0] * a[1];
        }
        0.5 * sum
    } else {
        0.0
    };

    // Unit 2D tangents at the samples.
    let tangent2d = |i: usize| -> [f64; 2] {
        let d = curve.derivative(params[i]);
        let mut tx = d.dot(e1);
        let mut ty = d.dot(e2);
        let length = tx.hypot(ty);
        if length.is_finite() && length > 1e-14 {
            return [tx / length, ty / length];
        }
        let prev = if closed {
            coords[(i + coords.len() - 1) % coords.len()]
        } else {
            coords[i.saturating_sub(1)]
        };
        let next = if closed {
            coords[(i + 1) % coords.len()]
        } else {
            coords[(i + 1).min(coords.len() - 1)]
        };
        tx = next[0] - prev[0];
        ty = next[1] - prev[1];
        let length = tx.hypot(ty);
        if length.is_finite() && length > 1e-14 {
            [tx / length, ty / length]
        } else {
            [1.0, 0.0]
        }
    };

    // Exact mitred offset for degree-1 (polyline) curves.
    if curve.degree == 1 {
        let mut vertices: Vec<Vec3> = Vec::new();
        for cp in &curve.control_points {
            if vertices.last().map_or(true, |last: &Vec3| last.distance(cp.pos) > 1e-12) {
                vertices.push(cp.pos);
            }
        }
        if closed
            && vertices.len() > 1
            && vertices[0].distance(*vertices.last().unwrap()) <= 1e-9
        {
            vertices.pop();
        }
        if vertices.len() >= 2 {
            let vcoords: Vec<[f64; 2]> = vertices.iter().map(|&p| to2d(p)).collect();
            let edge_count = if closed {
                vcoords.len()
            } else {
                vcoords.len() - 1
            };
            let mut tangents: Vec<[f64; 2]> = Vec::with_capacity(edge_count);
            let mut normals: Vec<[f64; 2]> = Vec::with_capacity(edge_count);
            for i in 0..edge_count {
                let a = vcoords[i];
                let b = vcoords[(i + 1) % vcoords.len()];
                let mut tx = b[0] - a[0];
                let mut ty = b[1] - a[1];
                let length = tx.hypot(ty).max(1e-300);
                tx /= length;
                ty /= length;
                tangents.push([tx, ty]);
                normals.push(if closed {
                    if signed_area >= 0.0 {
                        [ty, -tx]
                    } else {
                        [-ty, tx]
                    }
                } else {
                    [-ty, tx]
                });
            }
            let offset_point = |vertex: [f64; 2], edge: usize| -> [f64; 2] {
                [
                    vertex[0] + normals[edge][0] * amount,
                    vertex[1] + normals[edge][1] * amount,
                ]
            };
            let mitre = |vertex: [f64; 2], prev_edge: usize, next_edge: usize| -> [f64; 2] {
                intersect_lines_2d(
                    offset_point(vertex, prev_edge),
                    tangents[prev_edge],
                    offset_point(vertex, next_edge),
                    tangents[next_edge],
                )
            };
            let mut out_coords: Vec<[f64; 2]> = Vec::with_capacity(vcoords.len());
            if closed {
                for i in 0..vcoords.len() {
                    let prev_edge = (i + edge_count - 1) % edge_count;
                    out_coords.push(mitre(vcoords[i], prev_edge, i));
                }
            } else {
                out_coords.push(offset_point(vcoords[0], 0));
                for i in 1..vcoords.len() - 1 {
                    out_coords.push(mitre(vcoords[i], i - 1, i));
                }
                out_coords.push(offset_point(
                    vcoords[vcoords.len() - 1],
                    edge_count - 1,
                ));
            }
            let out_points: Vec<Vec3> = out_coords.iter().map(|&xy| from2d(xy)).collect();
            return NurbsCurve::polyline(&out_points, closed);
        }
    }

    // Smooth curves: offset dense samples and rebuild.
    let mut offset_points: Vec<Vec3> = Vec::with_capacity(points.len());
    for i in 0..points.len() {
        let t = tangent2d(i);
        let dir = if closed {
            if signed_area >= 0.0 {
                [t[1], -t[0]]
            } else {
                [-t[1], t[0]]
            }
        } else {
            [-t[1], t[0]]
        };
        offset_points.push(points[i] + e1.scale(dir[0] * amount) + e2.scale(dir[1] * amount));
    }
    // Drop consecutive duplicates (and the closing repeat).
    let mut distinct: Vec<Vec3> = Vec::with_capacity(offset_points.len());
    for point in offset_points {
        if distinct
            .last()
            .map_or(true, |last: &Vec3| last.distance(point) > 1e-12)
        {
            distinct.push(point);
        }
    }
    if closed
        && distinct.len() > 1
        && distinct[0].distance(*distinct.last().unwrap()) <= 1e-9
    {
        distinct.pop();
    }
    if distinct.len() < 2 {
        return Err(invalid("inflating the curve produced a degenerate curve"));
    }
    match NurbsCurve::interpolate_cubic(&distinct, closed) {
        Ok(rebuilt) => Ok(rebuilt),
        Err(_) => NurbsCurve::polyline(&distinct, closed),
    }
}

// ---------------------------------------------------------------------------
// 6. StretchCrv
// ---------------------------------------------------------------------------

/// Unit tangent at a domain end, with chord fallbacks for a
/// vanishing derivative.
fn end_tangent_unit(curve: &NurbsCurve, at_end: bool) -> NurbsResult<Vec3> {
    let (lo, hi) = curve.domain();
    let u = if at_end { hi } else { lo };
    let d = curve.derivative(u);
    if d.length().is_finite() && d.length() > 1e-14 {
        return Ok(d.normalize());
    }
    let eps = ((hi - lo) * 1e-6).max(1e-12);
    let chord = if at_end {
        curve.evaluate(hi) - curve.evaluate((hi - eps).max(lo))
    } else {
        curve.evaluate((lo + eps).min(hi)) - curve.evaluate(lo)
    };
    if chord.length().is_finite() && chord.length() > 1e-14 {
        return Ok(chord.normalize());
    }
    let endpoints = curve.evaluate(hi) - curve.evaluate(lo);
    if endpoints.length().is_finite() && endpoints.length() > 1e-14 {
        let unit = endpoints.normalize();
        return Ok(if at_end { unit } else { unit.scale(-1.0) });
    }
    Err(invalid("curve end tangent is undefined"))
}

/// *StretchCrv*: change the arc length of an open curve to
/// `target_len`. When `from_end` is true the end point moves
/// (along the end tangent) and the start stays anchored; otherwise
/// the start moves (opposite its tangent) and the end stays
/// anchored. Control points are displaced by the moving-end
/// displacement times their (Greville) fraction measured from the
/// anchor, so the anchored end is left exactly in place for
/// clamped curves; the displacement magnitude is iterated
/// (secant) until the dense-sampled arc length matches the target
/// as closely as the iteration reaches. `target_len` must be
/// positive and finite; closed curves are rejected.
pub fn stretch_curve(
    curve: &NurbsCurve,
    from_end: bool,
    target_len: f64,
) -> NurbsResult<NurbsCurve> {
    curve.validate()?;
    if !target_len.is_finite() || target_len <= 0.0 {
        return Err(invalid(format!(
            "stretch target length must be positive and finite, got {target_len}"
        )));
    }
    if curve.closed {
        return Err(invalid("cannot stretch a closed curve"));
    }
    let length0 = dense_length(curve, 257);
    if !length0.is_finite() || length0 <= 1e-12 {
        return Err(invalid("cannot stretch a degenerate (zero-length) curve"));
    }
    let move_unit = if from_end {
        end_tangent_unit(curve, true)?
    } else {
        end_tangent_unit(curve, false)?.scale(-1.0)
    };
    let (lo, hi) = curve.domain();
    let fractions: Vec<f64> = curve
        .control_points
        .iter()
        .enumerate()
        .map(|(index, _)| {
            let g = greville_abscissa(&curve.knots, curve.degree, index);
            let frac = if hi > lo { (g - lo) / (hi - lo) } else { 0.0 };
            let frac = frac.clamp(0.0, 1.0);
            if from_end { frac } else { 1.0 - frac }
        })
        .collect();

    let build = |delta: f64| -> NurbsResult<NurbsCurve> {
        let cps: Vec<ControlPoint> = curve
            .control_points
            .iter()
            .zip(fractions.iter())
            .map(|(cp, &frac)| {
                ControlPoint::new(cp.pos + move_unit.scale(delta * frac), cp.weight)
            })
            .collect();
        NurbsCurve::new(curve.degree, curve.knots.clone(), cps, false)
    };

    let tol = 1e-9 * target_len.max(1.0);
    let mut prev_delta = 0.0f64;
    let mut prev_length = length0;
    let mut delta = target_len - length0;
    let mut best: Option<(f64, NurbsCurve)> = None;
    for _ in 0..24 {
        let candidate = build(delta)?;
        let length = dense_length(&candidate, 257);
        let error = (length - target_len).abs();
        let replace = match &best {
            None => true,
            Some((best_error, _)) => error < *best_error,
        };
        if replace {
            best = Some((error, candidate));
        }
        if error <= tol {
            break;
        }
        let next_delta = if (length - prev_length).abs() > 1e-300
            && (delta - prev_delta).abs() > 0.0
        {
            delta + (target_len - length) * (delta - prev_delta)
                / (length - prev_length)
        } else {
            delta + (target_len - length)
        };
        if !next_delta.is_finite() {
            break;
        }
        prev_delta = delta;
        prev_length = length;
        delta = next_delta;
        if (delta - prev_delta).abs() <= 1e-15 * (1.0 + delta.abs()) && prev_delta != 0.0 {
            // Secant has stalled; one more candidate at most.
            // (Loop guard above bounds the work regardless.)
        }
    }
    match best {
        Some((_, candidate)) => Ok(candidate),
        None => build(target_len - length0),
    }
}

// ---------------------------------------------------------------------------
// 7. Soft transform
// ---------------------------------------------------------------------------

/// Soft-transform a surface: every control point moves by
/// `delta` times a cosine falloff of its distance to `center`,
/// `0.5 * (1 + cos(pi * d / radius))` for `d < radius` and zero
/// at and beyond `radius` (full weight at the centre, smooth at
/// both ends of the falloff). Degrees, knots and weights are
/// preserved. A non-positive or non-finite radius, or a
/// non-finite centre/delta, leaves the surface unchanged.
pub fn nurbs_soft_transform(
    surface: &NurbsSurface,
    center: Vec3,
    radius: f64,
    delta: Vec3,
) -> NurbsSurface {
    if !radius.is_finite() || radius <= 0.0 || !finite_vec(center) || !finite_vec(delta) {
        return surface.clone();
    }
    let control_points = surface
        .control_points
        .iter()
        .map(|cp| {
            let distance = cp.pos.distance(center);
            let factor = if !distance.is_finite() || distance >= radius {
                0.0
            } else {
                0.5 * (1.0 + (std::f64::consts::PI * distance / radius).cos())
            };
            ControlPoint::new(cp.pos + delta.scale(factor), cp.weight)
        })
        .collect();
    NurbsSurface {
        degree_u: surface.degree_u,
        degree_v: surface.degree_v,
        knots_u: surface.knots_u.clone(),
        knots_v: surface.knots_v.clone(),
        num_u: surface.num_u,
        num_v: surface.num_v,
        control_points,
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brep::BrepFace;
    use openrhino_geom::Plane;

    fn approx(actual: f64, expected: f64, tol: f64) {
        assert!(
            (actual - expected).abs() <= tol,
            "expected {actual} ~= {expected} (tol {tol})"
        );
    }

    fn vec_approx(actual: Vec3, expected: Vec3, tol: f64) {
        let diff = actual.distance(expected);
        assert!(
            diff <= tol,
            "expected {actual:?} ~= {expected:?} (diff {diff}, tol {tol})"
        );
    }

    fn plane_at(center: Vec3, width: f64, depth: f64) -> NurbsSurface {
        NurbsSurface::plane(
            Plane::from_origin_normal(center, Vec3::unit_z()),
            width,
            depth,
        )
    }

    fn solid_from(surfaces: Vec<NurbsSurface>) -> BrepSolid {
        BrepSolid {
            name: "test".to_string(),
            faces: surfaces.into_iter().map(BrepFace::new).collect(),
            closed: false,
        }
    }

    fn cubic_curve() -> NurbsCurve {
        NurbsCurve::from_control_points(
            &[
                Vec3::new(0.0, 0.0, 0.0),
                Vec3::new(1.0, 2.0, 0.0),
                Vec3::new(3.0, 2.0, 0.0),
                Vec3::new(4.0, 0.0, 0.0),
            ],
            3,
            false,
        )
        .unwrap()
    }

    // -- GlobalEdgeContinuity -------------------------------------------

    #[test]
    fn global_coplanar_faces_pass_all() {
        // Two 2x2 planes side by side sharing the edge x=2.
        let solid = solid_from(vec![
            plane_at(Vec3::new(1.0, 0.0, 0.0), 2.0, 2.0),
            plane_at(Vec3::new(3.0, 0.0, 0.0), 2.0, 2.0),
        ]);
        let report = global_edge_continuity(&[solid], 1e-6, 1.0, 9);
        assert_eq!(report.pairs.len(), 1, "pairs: {:?}", report.pairs);
        let pair = &report.pairs[0];
        assert_eq!(pair.face_a, 0);
        assert_eq!(pair.face_b, 1);
        approx(pair.max_g0_gap, 0.0, 1e-9);
        approx(pair.max_g1_angle_deg, 0.0, 1e-9);
        approx(pair.max_g2_curvature_delta, 0.0, 1e-9);
        assert!(pair.passes_g0 && pair.passes_g1 && pair.passes_g2);
        assert!(report.all_pass_g0 && report.all_pass_g1);
        approx(report.worst_g0_gap, 0.0, 1e-9);
        approx(report.worst_g1_angle_deg, 0.0, 1e-9);
        approx(report.worst_g2_delta, 0.0, 1e-9);
    }

    #[test]
    fn global_box_corner_is_g0_but_not_g1() {
        let solid = BrepSolid::box_solid(Vec3::zero(), 2.0, 2.0, 2.0);
        let report = global_edge_continuity(&[solid], 1e-6, 5.0, 7);
        assert_eq!(report.pairs.len(), 12, "pairs: {:?}", report.pairs);
        assert!(report.all_pass_g0);
        approx(report.worst_g0_gap, 0.0, 1e-9);
        approx(report.worst_g1_angle_deg, 90.0, 1e-9);
        assert!(!report.all_pass_g1);
        for pair in &report.pairs {
            assert!(pair.passes_g0);
            assert!(!pair.passes_g1);
            approx(pair.max_g1_angle_deg, 90.0, 1e-9);
        }
        // With a permissive G1 tolerance the same box passes.
        let solid = BrepSolid::box_solid(Vec3::zero(), 2.0, 2.0, 2.0);
        let loose = global_edge_continuity(&[solid], 1e-6, 95.0, 7);
        assert!(loose.all_pass_g1);
    }

    #[test]
    fn global_offset_faces_fail_g0() {
        let solid = solid_from(vec![
            plane_at(Vec3::new(1.0, 0.0, 0.0), 2.0, 2.0),
            plane_at(Vec3::new(3.0, 0.0, 0.1), 2.0, 2.0),
        ]);
        let report = global_edge_continuity(&[solid], 0.01, 1.0, 9);
        assert_eq!(report.pairs.len(), 1, "pairs: {:?}", report.pairs);
        approx(report.pairs[0].max_g0_gap, 0.1, 1e-9);
        assert!(!report.pairs[0].passes_g0);
        assert!(!report.all_pass_g0);
        approx(report.worst_g0_gap, 0.1, 1e-9);
        // Normals are still parallel.
        assert!(report.all_pass_g1);
    }

    #[test]
    fn global_empty_and_single_face_reports() {
        let empty = global_edge_continuity(&[], 1e-6, 1.0, 5);
        assert!(empty.pairs.is_empty());
        approx(empty.worst_g0_gap, 0.0, 0.0);
        approx(empty.worst_g1_angle_deg, 0.0, 0.0);
        approx(empty.worst_g2_delta, 0.0, 0.0);
        assert!(empty.all_pass_g0 && empty.all_pass_g1);

        let single = solid_from(vec![plane_at(Vec3::zero(), 2.0, 2.0)]);
        let report = global_edge_continuity(&[single], 1e-6, 1.0, 5);
        assert!(report.pairs.is_empty());
        assert!(report.all_pass_g0 && report.all_pass_g1);
    }

    #[test]
    fn global_across_two_solids_flattens_face_indices() {
        let a = solid_from(vec![plane_at(Vec3::new(1.0, 0.0, 0.0), 2.0, 2.0)]);
        let b = solid_from(vec![plane_at(Vec3::new(3.0, 0.0, 0.0), 2.0, 2.0)]);
        let report = global_edge_continuity(&[a, b], 1e-6, 1.0, 5);
        assert_eq!(report.pairs.len(), 1);
        assert_eq!(report.pairs[0].face_a, 0);
        assert_eq!(report.pairs[0].face_b, 1);
        assert!(report.all_pass_g0 && report.all_pass_g1);
    }

    // -- Elmo ------------------------------------------------------------

    #[test]
    fn elmo_rebuilds_cubic_low_deviation_with_counts() {
        let curve = cubic_curve();
        // Unsmoothed: a cubic Bezier is exactly representable with
        // six degree-3 control points, so the fit must reproduce it
        // to numerical precision.
        let exact = elmo_rebuild_curve(&curve, 6, 3, 0.0).unwrap();
        assert_eq!(exact.degree, 3);
        assert_eq!(exact.control_points.len(), 6);
        vec_approx(exact.evaluate(0.0), curve.evaluate(0.0), 1e-9);
        vec_approx(exact.evaluate(1.0), curve.evaluate(1.0), 1e-9);
        for step in 0..=40 {
            let t = step as f64 / 40.0;
            let diff = exact.evaluate(t).distance(curve.evaluate(t));
            assert!(diff < 1e-6, "t={t} deviation {diff}");
        }
        // Lightly smoothed: endpoints stay pinned, but the
        // second-difference penalty necessarily biases the fit away
        // from the exact curve (its control polygon has nonzero
        // second differences), by roughly 1e-2 at weight 0.01.
        let rebuilt = elmo_rebuild_curve(&curve, 6, 3, 0.01).unwrap();
        assert_eq!(rebuilt.degree, 3);
        assert_eq!(rebuilt.control_points.len(), 6);
        vec_approx(rebuilt.evaluate(0.0), curve.evaluate(0.0), 1e-9);
        vec_approx(rebuilt.evaluate(1.0), curve.evaluate(1.0), 1e-9);
        let mut max_deviation = 0.0f64;
        for step in 0..=40 {
            let t = step as f64 / 40.0;
            let diff = rebuilt.evaluate(t).distance(curve.evaluate(t));
            max_deviation = max_deviation.max(diff);
        }
        assert!(
            max_deviation < 0.02,
            "smoothed max deviation {max_deviation}"
        );
    }

    #[test]
    fn elmo_reproduces_rational_arc() {
        let arc = NurbsCurve::arc_on_plane(Plane::xy(), 3.0, 0.0, 90.0).unwrap();
        let rebuilt = elmo_rebuild_curve(&arc, 3, 2, 0.0).unwrap();
        assert_eq!(rebuilt.degree, 2);
        assert_eq!(rebuilt.control_points.len(), 3);
        vec_approx(rebuilt.evaluate(0.0), Vec3::new(3.0, 0.0, 0.0), 1e-9);
        vec_approx(rebuilt.evaluate(1.0), Vec3::new(0.0, 3.0, 0.0), 1e-9);
        for step in 0..=40 {
            let t = step as f64 / 40.0;
            approx(rebuilt.evaluate(t).length(), 3.0, 1e-6);
            approx(rebuilt.evaluate(t).z, 0.0, 1e-12);
        }
    }

    #[test]
    fn elmo_more_smoothing_reduces_control_second_differences() {
        let mut pts = Vec::new();
        for i in 0..=12 {
            let x = i as f64;
            let y = if i % 2 == 0 { 0.35 } else { -0.35 };
            pts.push(Vec3::new(x, y, 0.0));
        }
        let curve = NurbsCurve::from_control_points(&pts, 3, false).unwrap();
        let rough = elmo_rebuild_curve(&curve, 9, 3, 0.0).unwrap();
        let smooth = elmo_rebuild_curve(&curve, 9, 3, 50.0).unwrap();
        let bending = |c: &NurbsCurve| -> f64 {
            c.control_points
                .windows(3)
                .map(|w| {
                    (w[0].pos - w[1].pos.scale(2.0) + w[2].pos)
                        .length()
                })
                .sum()
        };
        assert!(
            bending(&smooth) < bending(&rough),
            "smooth {} !< rough {}",
            bending(&smooth),
            bending(&rough)
        );
        // Endpoints stay pinned under both weights.
        for rebuilt in [&rough, &smooth] {
            vec_approx(rebuilt.evaluate(0.0), curve.evaluate(0.0), 1e-9);
            vec_approx(rebuilt.evaluate(1.0), curve.evaluate(1.0), 1e-9);
        }
    }

    #[test]
    fn elmo_rejects_invalid_arguments() {
        let curve = cubic_curve();
        assert!(elmo_rebuild_curve(&curve, 1, 3, 0.1).is_err());
        assert!(elmo_rebuild_curve(&curve, 0, 3, 0.1).is_err());
        assert!(elmo_rebuild_curve(&curve, 6, 3, -1.0).is_err());
        assert!(elmo_rebuild_curve(&curve, 6, 3, f64::NAN).is_err());
        assert!(elmo_rebuild_curve(&curve, 6, 3, f64::INFINITY).is_err());
        // Degree is clamped to target_cps - 1 (crate convention).
        let rebuilt = elmo_rebuild_curve(&curve, 3, 5, 0.0).unwrap();
        assert_eq!(rebuilt.degree, 2);
        assert_eq!(rebuilt.control_points.len(), 3);
    }

    // -- InflateCrv -------------------------------------------------------

    #[test]
    fn inflate_circle_grows_and_shrinks_radius() {
        let circle = NurbsCurve::circle_on_plane(Plane::xy(), 2.0).unwrap();
        let grown = inflate_curve_2d(&circle, 0.5).unwrap();
        assert!(grown.closed);
        for step in 0..=40 {
            let p = grown.evaluate(step as f64 / 40.0);
            approx(p.length(), 2.5, 2e-3);
            approx(p.z, 0.0, 1e-9);
        }
        let shrunk = inflate_curve_2d(&circle, -0.5).unwrap();
        for step in 0..=40 {
            let p = shrunk.evaluate(step as f64 / 40.0);
            approx(p.length(), 1.5, 2e-3);
        }
        let same = inflate_curve_2d(&circle, 0.0).unwrap();
        vec_approx(same.evaluate(0.0), circle.evaluate(0.0), 1e-12);
    }

    #[test]
    fn inflate_square_polyline_expands_exactly() {
        let square = [
            Vec3::new(-1.0, -1.0, 0.0),
            Vec3::new(1.0, -1.0, 0.0),
            Vec3::new(1.0, 1.0, 0.0),
            Vec3::new(-1.0, 1.0, 0.0),
        ];
        let poly = NurbsCurve::polyline(&square, true).unwrap();
        let inflated = inflate_curve_2d(&poly, 0.5).unwrap();
        assert!(inflated.closed);
        assert_eq!(inflated.degree, 1);
        vec_approx(inflated.evaluate(0.0), Vec3::new(-1.5, -1.5, 0.0), 1e-12);
        vec_approx(inflated.evaluate(0.25), Vec3::new(1.5, -1.5, 0.0), 1e-12);
        vec_approx(inflated.evaluate(0.5), Vec3::new(1.5, 1.5, 0.0), 1e-12);
        vec_approx(inflated.evaluate(0.75), Vec3::new(-1.5, 1.5, 0.0), 1e-12);
        approx(inflated.approximate_length(65), 12.0, 1e-9);
        // Clockwise winding inflates outward too.
        let reversed: Vec<Vec3> = square.iter().rev().copied().collect();
        let poly_cw = NurbsCurve::polyline(&reversed, true).unwrap();
        let inflated_cw = inflate_curve_2d(&poly_cw, 0.5).unwrap();
        approx(inflated_cw.approximate_length(65), 12.0, 1e-9);
    }

    #[test]
    fn inflate_open_line_offsets_left() {
        let line = NurbsCurve::line(Vec3::new(0.0, 0.0, 0.0), Vec3::new(10.0, 0.0, 0.0));
        let inflated = inflate_curve_2d(&line, 2.0).unwrap();
        vec_approx(inflated.evaluate(0.0), Vec3::new(0.0, 2.0, 0.0), 1e-9);
        vec_approx(inflated.evaluate(0.5), Vec3::new(5.0, 2.0, 0.0), 1e-9);
        vec_approx(inflated.evaluate(1.0), Vec3::new(10.0, 2.0, 0.0), 1e-9);
        let down = inflate_curve_2d(&line, -2.0).unwrap();
        vec_approx(down.evaluate(0.5), Vec3::new(5.0, -2.0, 0.0), 1e-9);
    }

    #[test]
    fn inflate_rejects_non_finite_amount() {
        let line = NurbsCurve::line(Vec3::zero(), Vec3::unit_x());
        assert!(inflate_curve_2d(&line, f64::NAN).is_err());
        assert!(inflate_curve_2d(&line, f64::INFINITY).is_err());
    }

    // -- StretchCrv -------------------------------------------------------

    #[test]
    fn stretch_line_from_end_and_from_start() {
        let line = NurbsCurve::line(Vec3::zero(), Vec3::new(10.0, 0.0, 0.0));
        let stretched = stretch_curve(&line, true, 15.0).unwrap();
        vec_approx(stretched.evaluate(0.0), Vec3::zero(), 1e-12);
        vec_approx(stretched.evaluate(1.0), Vec3::new(15.0, 0.0, 0.0), 1e-12);
        approx(stretched.approximate_length(33), 15.0, 1e-9);

        let stretched = stretch_curve(&line, false, 15.0).unwrap();
        vec_approx(stretched.evaluate(1.0), Vec3::new(10.0, 0.0, 0.0), 1e-12);
        vec_approx(stretched.evaluate(0.0), Vec3::new(-5.0, 0.0, 0.0), 1e-12);
        approx(stretched.approximate_length(33), 15.0, 1e-9);

        let shrunk = stretch_curve(&line, true, 4.0).unwrap();
        vec_approx(shrunk.evaluate(1.0), Vec3::new(4.0, 0.0, 0.0), 1e-12);
        approx(shrunk.approximate_length(33), 4.0, 1e-9);
    }

    #[test]
    fn stretch_curved_curve_hits_target_length_and_anchors() {
        let curve = cubic_curve();
        let target = 9.0;
        let stretched = stretch_curve(&curve, true, target).unwrap();
        // Start anchored exactly; length matches the target.
        vec_approx(stretched.evaluate(0.0), curve.evaluate(0.0), 1e-12);
        let length = stretched.approximate_length(257);
        approx(length, target, 1e-6);
        // The end moved along the end tangent (to the right, since
        // the end tangent of this curve points +X at the end).
        assert!(stretched.evaluate(1.0).x > curve.evaluate(1.0).x + 1.0);

        let stretched_start = stretch_curve(&curve, false, target).unwrap();
        vec_approx(
            stretched_start.evaluate(1.0),
            curve.evaluate(1.0),
            1e-12,
        );
        approx(stretched_start.approximate_length(257), target, 1e-6);
        assert!(stretched_start.evaluate(0.0).x < curve.evaluate(0.0).x - 1.0);
    }

    #[test]
    fn stretch_rejects_invalid_targets_and_closed_curves() {
        let line = NurbsCurve::line(Vec3::zero(), Vec3::unit_x());
        assert!(stretch_curve(&line, true, 0.0).is_err());
        assert!(stretch_curve(&line, true, -3.0).is_err());
        assert!(stretch_curve(&line, true, f64::NAN).is_err());
        assert!(stretch_curve(&line, false, f64::INFINITY).is_err());
        let circle = NurbsCurve::circle_on_plane(Plane::xy(), 2.0).unwrap();
        assert!(stretch_curve(&circle, true, 20.0).is_err());
    }

    // -- Soft transform ----------------------------------------------------

    fn grid_surface() -> NurbsSurface {
        let mut cps = Vec::new();
        for iu in 0..3 {
            for iv in 0..3 {
                cps.push(ControlPoint::unweighted(Vec3::new(
                    iu as f64,
                    iv as f64,
                    0.0,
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
        .unwrap()
    }

    #[test]
    fn soft_transform_moves_centre_fully_and_edge_not_at_all() {
        let surface = grid_surface();
        let center = Vec3::new(1.0, 1.0, 0.0);
        let delta = Vec3::new(0.0, 0.0, 2.0);
        let moved = nurbs_soft_transform(&surface, center, 1.0, delta);
        // Centre control point (index 1*3+1) takes the full delta.
        vec_approx(moved.control_points[4].pos, center + delta, 1e-12);
        // Edge-centre points sit exactly at the radius: no motion.
        for &index in &[1usize, 3, 5, 7] {
            vec_approx(
                moved.control_points[index].pos,
                surface.control_points[index].pos,
                1e-12,
            );
        }
        // Corners are beyond the radius: no motion.
        for &index in &[0usize, 2, 6, 8] {
            vec_approx(
                moved.control_points[index].pos,
                surface.control_points[index].pos,
                1e-12,
            );
        }
        // Structure is preserved.
        assert_eq!(moved.degree_u, surface.degree_u);
        assert_eq!(moved.degree_v, surface.degree_v);
        assert_eq!(moved.knots_u, surface.knots_u);
        assert_eq!(moved.num_u, surface.num_u);
        assert_eq!(moved.num_v, surface.num_v);
    }

    #[test]
    fn soft_transform_half_radius_moves_halfway() {
        let surface = NurbsSurface::new(
            1,
            0,
            vec![0.0, 0.0, 1.0, 1.0],
            vec![0.0, 1.0],
            2,
            1,
            vec![
                ControlPoint::unweighted(Vec3::new(0.0, 0.0, 0.0)),
                ControlPoint::unweighted(Vec3::new(1.0, 0.0, 0.0)),
            ],
        )
        .unwrap();
        let moved = nurbs_soft_transform(
            &surface,
            Vec3::zero(),
            2.0,
            Vec3::new(0.0, 4.0, 0.0),
        );
        vec_approx(moved.control_points[0].pos, Vec3::new(0.0, 4.0, 0.0), 1e-12);
        vec_approx(
            moved.control_points[1].pos,
            Vec3::new(1.0, 2.0, 0.0),
            1e-12,
        );
        // Degenerate radius / non-finite inputs are a no-op.
        for radius in [0.0, -1.0, f64::NAN] {
            let same = nurbs_soft_transform(&surface, Vec3::zero(), radius, Vec3::unit_z());
            assert_eq!(same.control_points, surface.control_points);
        }
    }
}
