//! Wave R6-3c: NURBS solid & surface editing operations.
//!
//! Thirteen free functions built on the frozen [`NurbsSurface`],
//! [`NurbsCurve`], [`BrepFace`] and [`BrepSolid`] types:
//!
//! * surface editing: [`nurbs_fillet_srf`], [`nurbs_chamfer_srf`],
//!   [`nurbs_match_srf`] (G0 / G1 / G2), [`nurbs_merge_srf`],
//!   [`nurbs_rebuild_srf`];
//! * extraction: [`nurbs_extract_srf`], [`nurbs_extract_wireframe`];
//! * solid editing: [`nurbs_shell_solid`], [`nurbs_make_hole`],
//!   [`nurbs_fillet_box_edges`], [`nurbs_chamfer_edges`],
//!   [`nurbs_slab`], [`nurbs_boss_extrude`].
//!
//! Surface side encoding follows the rest of the crate:
//! `0 = u_min`, `1 = u_max`, `2 = v_min`, `3 = v_max`.

use crate::basis::{basis_funs, clamped_uniform_knots, find_span};
use crate::brep::{BrepEdge, BrepFace, BrepSolid};
use crate::curve::{ControlPoint, NurbsCurve};
use crate::surface::NurbsSurface;
use crate::{NurbsError, NurbsResult};
use openrhino_geom::{Plane, Vec3};

// ---------------------------------------------------------------------------
// Small helpers
// ---------------------------------------------------------------------------

fn invalid(message: impl Into<String>) -> NurbsError {
    NurbsError::Invalid(message.into())
}

fn finite_vec(v: Vec3) -> bool {
    v.x.is_finite() && v.y.is_finite() && v.z.is_finite()
}

fn check_finite(v: Vec3, what: &str) -> NurbsResult<()> {
    if finite_vec(v) {
        Ok(())
    } else {
        Err(invalid(format!("{what} must be finite, got {v:?}")))
    }
}

fn check_positive(value: f64, what: &str) -> NurbsResult<()> {
    if value.is_finite() && value > 0.0 {
        Ok(())
    } else {
        Err(invalid(format!(
            "{what} must be positive and finite, got {value}"
        )))
    }
}

fn check_edge(edge: usize, what: &str) -> NurbsResult<()> {
    if edge > 3 {
        Err(invalid(format!(
            "{what} must be 0..=3 (u_min, u_max, v_min, v_max), got {edge}"
        )))
    } else {
        Ok(())
    }
}

fn cp(pos: Vec3) -> ControlPoint {
    ControlPoint::unweighted(pos)
}

fn line_curve(a: Vec3, b: Vec3) -> NurbsCurve {
    NurbsCurve::line(a, b)
}

/// Uniform parameters over `[0, 1]` (a single sample sits at 0.5).
fn uniform_params(count: usize) -> Vec<f64> {
    (0..count)
        .map(|i| {
            if count <= 1 {
                0.5
            } else {
                i as f64 / (count - 1) as f64
            }
        })
        .collect()
}

/// Full basis row (length `num_ctrl`) at `u`.
fn basis_row(num_ctrl: usize, degree: usize, knots: &[f64], u: f64) -> Vec<f64> {
    let mut out = vec![0.0; num_ctrl];
    if num_ctrl == 0 || knots.is_empty() {
        return out;
    }
    let span = find_span(num_ctrl - 1, degree, u, knots);
    let values = basis_funs(span, u, degree, knots);
    let first = span.saturating_sub(degree);
    for (offset, value) in values.iter().enumerate() {
        let index = first + offset;
        if index < num_ctrl {
            out[index] = *value;
        }
    }
    out
}

/// Solves `matrix * x = rhs` (several Vec3 right-hand sides) by
/// Gauss-Jordan elimination with partial pivoting. `None` if singular.
fn solve_linear(matrix: &[Vec<f64>], rhs: &[Vec3]) -> Option<Vec<Vec3>> {
    let n = matrix.len();
    if n == 0 || rhs.len() != n || matrix.iter().any(|row| row.len() != n) {
        return None;
    }
    let mut aug: Vec<Vec<f64>> = (0..n)
        .map(|i| {
            let mut row = matrix[i].clone();
            row.extend_from_slice(&[rhs[i].x, rhs[i].y, rhs[i].z]);
            row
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
        if !best.is_finite() || best < 1e-14 {
            return None;
        }
        if pivot != col {
            aug.swap(pivot, col);
        }
        let pivot_value = aug[col][col];
        for c in col..(n + 3) {
            aug[col][c] /= pivot_value;
        }
        for r in 0..n {
            if r == col {
                continue;
            }
            let factor = aug[r][col];
            if factor != 0.0 {
                for c in col..(n + 3) {
                    let value = aug[col][c] * factor;
                    aug[r][c] -= value;
                }
            }
        }
    }
    Some(
        (0..n)
            .map(|i| Vec3::new(aug[i][n], aug[i][n + 1], aug[i][n + 2]))
            .collect(),
    )
}

/// Tensor-product interpolation: `samples[iu][iv]` are the surface
/// values at `params_u[iu]` / `params_v[iv]`, and the result is the
/// B-spline surface with the given degrees / knot vectors passing
/// through every sample. Falls back to using the samples as the
/// control net when a collocation system is singular.
fn tensor_interpolate(
    samples: &[Vec<Vec3>],
    params_u: &[f64],
    params_v: &[f64],
    degree_u: usize,
    degree_v: usize,
    knots_u: &[f64],
    knots_v: &[f64],
) -> NurbsResult<NurbsSurface> {
    let num_u = samples.len();
    let num_v = samples.first().map(|row| row.len()).unwrap_or(0);
    if num_u == 0 || num_v == 0 || samples.iter().any(|row| row.len() != num_v) {
        return Err(invalid("sample grid must be non-empty and rectangular"));
    }
    if params_u.len() != num_u || params_v.len() != num_v {
        return Err(invalid(
            "parameter count does not match the sample grid dimensions",
        ));
    }
    if knots_u.len() != num_u + degree_u + 1 || knots_v.len() != num_v + degree_v + 1 {
        return Err(invalid(
            "knot vector length does not match degree and sample count",
        ));
    }

    let fallback = |samples: &[Vec<Vec3>]| -> NurbsResult<NurbsSurface> {
        let control_points: Vec<ControlPoint> = samples
            .iter()
            .flat_map(|row| row.iter().map(|&p| cp(p)))
            .collect();
        NurbsSurface::new(
            degree_u,
            degree_v,
            knots_u.to_vec(),
            knots_v.to_vec(),
            num_u,
            num_v,
            control_points,
        )
    };

    let matrix_u: Vec<Vec<f64>> = params_u
        .iter()
        .map(|&u| basis_row(num_u, degree_u, knots_u, u))
        .collect();
    let matrix_v: Vec<Vec<f64>> = params_v
        .iter()
        .map(|&v| basis_row(num_v, degree_v, knots_v, v))
        .collect();

    // Stage 1: solve along u for every v column.
    let mut stage: Vec<Vec<Vec3>> = vec![vec![Vec3::zero(); num_v]; num_u];
    for iv in 0..num_v {
        let rhs: Vec<Vec3> = (0..num_u).map(|iu| samples[iu][iv]).collect();
        match solve_linear(&matrix_u, &rhs) {
            Some(solved) => {
                for iu in 0..num_u {
                    stage[iu][iv] = solved[iu];
                }
            }
            None => return fallback(samples),
        }
    }
    // Stage 2: solve along v for every u row.
    let mut control_points: Vec<ControlPoint> = Vec::with_capacity(num_u * num_v);
    for iu in 0..num_u {
        match solve_linear(&matrix_v, &stage[iu]) {
            Some(solved) => {
                for p in solved {
                    control_points.push(cp(p));
                }
            }
            None => return fallback(samples),
        }
    }
    NurbsSurface::new(
        degree_u,
        degree_v,
        knots_u.to_vec(),
        knots_v.to_vec(),
        num_u,
        num_v,
        control_points,
    )
}

/// Boundary curve of `srf` along `edge` (control-net row with the
/// matching knot vector; exact by the tensor-product property).
fn boundary_curve(srf: &NurbsSurface, edge: usize) -> NurbsCurve {
    let index = |iu: usize, iv: usize| iu * srf.num_v + iv;
    let control_points: Vec<ControlPoint> = match edge {
        0 => (0..srf.num_v)
            .map(|iv| srf.control_points[index(0, iv)])
            .collect(),
        1 => (0..srf.num_v)
            .map(|iv| srf.control_points[index(srf.num_u - 1, iv)])
            .collect(),
        2 => (0..srf.num_u)
            .map(|iu| srf.control_points[index(iu, 0)])
            .collect(),
        _ => (0..srf.num_u)
            .map(|iu| srf.control_points[index(iu, srf.num_v - 1)])
            .collect(),
    };
    let (degree, knots) = if edge <= 1 {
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

/// Parameters `(u, v)` of a point at fraction `t` along `edge`.
fn edge_params(srf: &NurbsSurface, edge: usize, t: f64) -> (f64, f64) {
    let (u0, u1) = srf.domain_u();
    let (v0, v1) = srf.domain_v();
    let t = t.clamp(0.0, 1.0);
    match edge {
        0 => (u0, v0 + (v1 - v0) * t),
        1 => (u1, v0 + (v1 - v0) * t),
        2 => (u0 + (u1 - u0) * t, v0),
        _ => (u0 + (u1 - u0) * t, v1),
    }
}

/// Boundary point and outward cross-boundary derivative at fraction
/// `t` along `edge`.
fn edge_geometry(srf: &NurbsSurface, edge: usize, t: f64) -> (Vec3, Vec3) {
    let (u, v) = edge_params(srf, edge, t);
    let (point, deriv_u, deriv_v) = srf.derivatives(u, v);
    let cross_out = match edge {
        0 => deriv_u.scale(-1.0),
        1 => deriv_u,
        2 => deriv_v.scale(-1.0),
        _ => deriv_v,
    };
    (point, cross_out)
}

/// Point slightly inside the surface from `edge` at fraction `t`.
fn inward_point(srf: &NurbsSurface, edge: usize, t: f64, fraction: f64) -> Vec3 {
    let (u0, u1) = srf.domain_u();
    let (v0, v1) = srf.domain_v();
    let t = t.clamp(0.0, 1.0);
    let f = fraction.clamp(0.0, 1.0);
    let du = (u1 - u0) * f;
    let dv = (v1 - v0) * f;
    let (u, v) = match edge {
        0 => (u0 + du, v0 + (v1 - v0) * t),
        1 => (u1 - du, v0 + (v1 - v0) * t),
        2 => (u0 + (u1 - u0) * t, v0 + dv),
        _ => (u0 + (u1 - u0) * t, v1 - dv),
    };
    srf.evaluate(u, v)
}

/// Length of the boundary knot span across `edge` (used by the G1 /
/// G2 control-point formulas for clamped surfaces).
fn edge_span(srf: &NurbsSurface, edge: usize) -> NurbsResult<f64> {
    let span = if edge <= 1 {
        let p = srf.degree_u;
        if p == 0 {
            return Err(invalid("cannot differentiate across a degree-0 direction"));
        }
        if edge == 0 {
            srf.knots_u.get(p + 1).copied().unwrap_or(0.0)
                - srf.knots_u.get(1).copied().unwrap_or(0.0)
        } else {
            let n = srf.num_u;
            srf.knots_u.get(n - 1 + p).copied().unwrap_or(0.0)
                - srf.knots_u.get(n - 1).copied().unwrap_or(0.0)
        }
    } else {
        let p = srf.degree_v;
        if p == 0 {
            return Err(invalid("cannot differentiate across a degree-0 direction"));
        }
        if edge == 2 {
            srf.knots_v.get(p + 1).copied().unwrap_or(0.0)
                - srf.knots_v.get(1).copied().unwrap_or(0.0)
        } else {
            let n = srf.num_v;
            srf.knots_v.get(n - 1 + p).copied().unwrap_or(0.0)
                - srf.knots_v.get(n - 1).copied().unwrap_or(0.0)
        }
    };
    if span.is_finite() && span > 1e-12 {
        Ok(span)
    } else {
        Err(invalid("edge knot span is degenerate"))
    }
}

/// Whether the knot vector is clamped at both ends.
fn clamped_in_direction(num: usize, degree: usize, knots: &[f64]) -> bool {
    if degree == 0 || knots.len() < num + degree + 1 {
        return false;
    }
    (knots[0] - knots[degree]).abs() < 1e-12
        && (knots[num] - knots[num + degree]).abs() < 1e-12
}

/// Planar fan cap from `centre` to a closed profile: the `v = 0` row
/// collapses to the centre, `v = 1` is the profile itself.
fn cap_fan(profile: &NurbsCurve, centre: Vec3) -> NurbsResult<NurbsSurface> {
    let mut control_points = Vec::with_capacity(profile.control_points.len() * 2);
    for point in &profile.control_points {
        control_points.push(cp(centre));
        control_points.push(*point);
    }
    NurbsSurface::new(
        profile.degree,
        1,
        profile.knots.clone(),
        vec![0.0, 0.0, 1.0, 1.0],
        profile.control_points.len(),
        2,
        control_points,
    )
}

/// The face surface, honouring the `reversed` flag.
fn face_surface(face: &BrepFace) -> NurbsSurface {
    if face.reversed {
        face.surface.flip_normal()
    } else {
        face.surface.clone()
    }
}

// ---------------------------------------------------------------------------
// 1. Fillet surface
// ---------------------------------------------------------------------------

/// Rhino *FilletSrf* ribbon between two surface edges.
///
/// Builds the `G1` blend ribbon between the boundary curves of `edge_a`
/// on `srf_a` and `edge_b` on `srf_b` (both `0..=3`, facing each other).
/// The ribbon's boundary rows reproduce both edge curves exactly; its
/// cross-boundary tangent magnitudes are scaled by
/// `bulge = min(1, 2 * radius / gap)`, where `gap` is the distance
/// between the two edges at mid-span, so a radius of about half the gap
/// gives the fullest round-over and larger radii saturate at a full
/// blend.
pub fn nurbs_fillet_srf(
    srf_a: &NurbsSurface,
    edge_a: usize,
    srf_b: &NurbsSurface,
    edge_b: usize,
    radius: f64,
) -> NurbsResult<NurbsSurface> {
    check_edge(edge_a, "edge_a")?;
    check_edge(edge_b, "edge_b")?;
    check_positive(radius, "fillet radius")?;
    if srf_a.control_points.is_empty() || srf_b.control_points.is_empty() {
        return Err(invalid("cannot fillet empty surfaces"));
    }
    let (point_a, _) = edge_geometry(srf_a, edge_a, 0.5);
    let (point_b, _) = edge_geometry(srf_b, edge_b, 0.5);
    let gap = point_a.distance(point_b).max(1e-12);
    let bulge = (2.0 * radius / gap).clamp(0.0, 1.0);
    NurbsSurface::blend_srf(srf_a, edge_a, srf_b, edge_b, bulge, false)
}

// ---------------------------------------------------------------------------
// 2. Chamfer surface
// ---------------------------------------------------------------------------

/// Rhino *ChamferSrf*: flat strip cutting the corner between two
/// surface edges.
///
/// At nine stations along the edges the chamfer section is the straight
/// line between the point `distance` inside `srf_a` from `edge_a` and
/// the point `distance` inside `srf_b` from `edge_b` (measured along the
/// in-surface direction, i.e. against the outward cross derivative).
/// The sections are lofted into one degree-1 strip.
pub fn nurbs_chamfer_srf(
    srf_a: &NurbsSurface,
    edge_a: usize,
    srf_b: &NurbsSurface,
    edge_b: usize,
    distance: f64,
) -> NurbsResult<NurbsSurface> {
    check_edge(edge_a, "edge_a")?;
    check_edge(edge_b, "edge_b")?;
    check_positive(distance, "chamfer distance")?;
    if srf_a.control_points.is_empty() || srf_b.control_points.is_empty() {
        return Err(invalid("cannot chamfer empty surfaces"));
    }
    let stations = 9usize;
    let mut sections: Vec<NurbsCurve> = Vec::with_capacity(stations);
    for k in 0..stations {
        let t = k as f64 / (stations - 1) as f64;
        let (point_a, out_a) = edge_geometry(srf_a, edge_a, t);
        let (point_b, out_b) = edge_geometry(srf_b, edge_b, t);
        let dir_a = out_a.normalize();
        let dir_b = out_b.normalize();
        if dir_a == Vec3::zero() || dir_b == Vec3::zero() {
            return Err(invalid("chamfer edges have a vanishing surface derivative"));
        }
        sections.push(line_curve(
            point_a.sub(dir_a.scale(distance)),
            point_b.sub(dir_b.scale(distance)),
        ));
    }
    let strip = NurbsSurface::loft(&sections);
    if strip.control_points.is_empty() {
        return Err(invalid("chamfer produced an empty surface"));
    }
    Ok(strip)
}

// ---------------------------------------------------------------------------
// 3. Match surface (G0 / G1 / G2)
// ---------------------------------------------------------------------------

/// Rhino *MatchSrf*: matches `edge` of `srf` to `target_edge` of
/// `target`.
///
/// `continuity` is `0` (position), `1` (tangent) or `2` (curvature).
/// The matched boundary row is replaced by the target edge curve
/// resampled into `srf`'s own along-edge knot structure; for `G1` the
/// second row is set so the cross-boundary derivative equals the
/// target's (oriented into `srf`), and for `G2` the third row is set so
/// the cross-boundary second derivative equals the target's. Tangent
/// and curvature matching require clamped knot vectors and degree >= 1
/// (>= 2 for `G2`) across the matched edge; weights are kept from the
/// original surface.
pub fn nurbs_match_srf(
    srf: &NurbsSurface,
    edge: usize,
    target: &NurbsSurface,
    target_edge: usize,
    continuity: u8,
) -> NurbsResult<NurbsSurface> {
    check_edge(edge, "edge")?;
    check_edge(target_edge, "target_edge")?;
    if continuity > 2 {
        return Err(invalid(format!(
            "continuity must be 0, 1 or 2 (G0/G1/G2), got {continuity}"
        )));
    }
    if srf.control_points.is_empty() || target.control_points.is_empty() {
        return Err(invalid("cannot match empty surfaces"));
    }
    let cross_degree = if edge <= 1 { srf.degree_u } else { srf.degree_v };
    let cross_count = if edge <= 1 { srf.num_u } else { srf.num_v };
    if continuity >= 1 {
        edge_span(srf, edge)?;
        let clamped = if edge <= 1 {
            clamped_in_direction(srf.num_u, srf.degree_u, &srf.knots_u)
        } else {
            clamped_in_direction(srf.num_v, srf.degree_v, &srf.knots_v)
        };
        if !clamped {
            return Err(invalid(
                "G1/G2 matching requires clamped knots across the matched edge",
            ));
        }
        if cross_count < 2 {
            return Err(invalid(
                "G1 matching requires at least 2 control points across the edge",
            ));
        }
    }
    if continuity >= 2 && (cross_degree < 2 || cross_count < 3) {
        return Err(invalid(
            "G2 matching requires cross degree >= 2 and at least 3 control points",
        ));
    }

    let along_count = if edge <= 1 { srf.num_v } else { srf.num_u };
    let along_degree = if edge <= 1 { srf.degree_v } else { srf.degree_u };
    let along_knots = if edge <= 1 {
        srf.knots_v.clone()
    } else {
        srf.knots_u.clone()
    };
    let (along0, along1) = if edge <= 1 {
        srf.domain_v()
    } else {
        srf.domain_u()
    };
    if !(along1 > along0) {
        return Err(invalid("matched edge has a degenerate parameter domain"));
    }
    let params = uniform_params(along_count);

    // Orientation of the target edge relative to the source edge.
    let mut direct = 0.0f64;
    let mut reversed = 0.0f64;
    for k in 0..=4 {
        let t = k as f64 / 4.0;
        let source = edge_geometry(srf, edge, t).0;
        direct += source.distance(edge_geometry(target, target_edge, t).0);
        reversed += source.distance(edge_geometry(target, target_edge, 1.0 - t).0);
    }
    let flip = reversed < direct;

    let mut target_points: Vec<Vec3> = Vec::with_capacity(along_count);
    let mut d1_samples: Vec<Vec3> = Vec::with_capacity(along_count);
    let mut d2_samples: Vec<Vec3> = Vec::with_capacity(along_count);
    for &fraction in &params {
        let target_t = if flip { 1.0 - fraction } else { fraction };
        let (point, cross_out) = edge_geometry(target, target_edge, target_t);
        let inside = inward_point(srf, edge, fraction, 0.05);
        let sign = if inside.sub(point).dot(cross_out) >= 0.0 {
            1.0
        } else {
            -1.0
        };
        let (tu, tv) = edge_params(target, target_edge, target_t);
        let (_, _, _, second_u, second_v) = target.second_derivatives(tu, tv);
        target_points.push(point);
        d1_samples.push(cross_out.scale(sign));
        d2_samples.push(if target_edge <= 1 { second_u } else { second_v });
    }

    let matrix: Vec<Vec<f64>> = params
        .iter()
        .map(|&fraction| {
            let u = along0 + (along1 - along0) * fraction;
            basis_row(along_count, along_degree, &along_knots, u)
        })
        .collect();
    let collocate = |samples: &[Vec3]| -> NurbsResult<Vec<Vec3>> {
        solve_linear(&matrix, samples)
            .ok_or_else(|| invalid("match collocation system is singular"))
    };
    let pos_cp = collocate(&target_points)?;
    let d1_cp = if continuity >= 1 {
        Some(collocate(&d1_samples)?)
    } else {
        None
    };
    let d2_cp = if continuity >= 2 {
        Some(collocate(&d2_samples)?)
    } else {
        None
    };

    let mut control_points = srf.control_points.clone();
    let index = |iu: usize, iv: usize| iu * srf.num_v + iv;
    let span = if continuity >= 1 {
        edge_span(srf, edge)?
    } else {
        1.0
    };
    let p = cross_degree as f64;
    match edge {
        0 | 1 => {
            let iu_boundary = if edge == 0 { 0 } else { srf.num_u - 1 };
            let iu_second = if edge == 0 { 1 } else { srf.num_u - 2 };
            let iu_third = if edge == 0 {
                2
            } else {
                srf.num_u.saturating_sub(3)
            };
            for iv in 0..srf.num_v {
                let p0 = pos_cp[iv];
                control_points[index(iu_boundary, iv)].pos = p0;
                if let Some(d1) = &d1_cp {
                    let p1 = p0.add(d1[iv].scale(span / p));
                    control_points[index(iu_second, iv)].pos = p1;
                    if let Some(d2) = &d2_cp {
                        let base = d2[iv].scale(span * span / (p * (p - 1.0)));
                        control_points[index(iu_third, iv)].pos =
                            base.add(p1.scale(2.0)).sub(p0);
                    }
                }
            }
        }
        _ => {
            let iv_boundary = if edge == 2 { 0 } else { srf.num_v - 1 };
            let iv_second = if edge == 2 { 1 } else { srf.num_v - 2 };
            let iv_third = if edge == 2 {
                2
            } else {
                srf.num_v.saturating_sub(3)
            };
            for iu in 0..srf.num_u {
                let p0 = pos_cp[iu];
                control_points[index(iu, iv_boundary)].pos = p0;
                if let Some(d1) = &d1_cp {
                    let p1 = p0.add(d1[iu].scale(span / p));
                    control_points[index(iu, iv_second)].pos = p1;
                    if let Some(d2) = &d2_cp {
                        let base = d2[iu].scale(span * span / (p * (p - 1.0)));
                        control_points[index(iu, iv_third)].pos =
                            base.add(p1.scale(2.0)).sub(p0);
                    }
                }
            }
        }
    }
    NurbsSurface::new(
        srf.degree_u,
        srf.degree_v,
        srf.knots_u.clone(),
        srf.knots_v.clone(),
        srf.num_u,
        srf.num_v,
        control_points,
    )
}

// ---------------------------------------------------------------------------
// 4. Merge surfaces
// ---------------------------------------------------------------------------

/// Rhino *MergeSrf*: joins two surfaces that share a boundary edge into
/// one surface.
///
/// The shared edge (same geometry, either direction) is located by
/// sampling all boundary pairs; the two surfaces must join along
/// parallel edge types (`u` to `u` or `v` to `v`). A combined sample
/// grid is built across the union of both surfaces and interpolated as
/// one B-spline, so the result spans both parameter domains and passes
/// through their boundary data.
pub fn nurbs_merge_srf(
    srf_a: &NurbsSurface,
    srf_b: &NurbsSurface,
) -> NurbsResult<NurbsSurface> {
    if srf_a.control_points.is_empty() || srf_b.control_points.is_empty() {
        return Err(invalid("cannot merge empty surfaces"));
    }
    let scale = srf_a
        .control_points
        .iter()
        .chain(srf_b.control_points.iter())
        .map(|point| point.pos.length())
        .fold(1.0f64, f64::max);
    let tol = 1e-6 * scale;

    let mut shared: Option<(usize, usize, bool)> = None;
    'search: for edge_a in 0..4 {
        let curve_a = boundary_curve(srf_a, edge_a);
        let (a0, a1) = curve_a.domain();
        for edge_b in 0..4 {
            let curve_b = boundary_curve(srf_b, edge_b);
            let (b0, b1) = curve_b.domain();
            for reversed in [false, true] {
                let mut matches = true;
                for k in 0..=8 {
                    let t = k as f64 / 8.0;
                    let point_a = curve_a.evaluate(a0 + (a1 - a0) * t);
                    let tb = if reversed { 1.0 - t } else { t };
                    let point_b = curve_b.evaluate(b0 + (b1 - b0) * tb);
                    if point_a.distance(point_b) > tol {
                        matches = false;
                        break;
                    }
                }
                if matches {
                    shared = Some((edge_a, edge_b, reversed));
                    break 'search;
                }
            }
        }
    }
    let (edge_a, edge_b, reversed) =
        shared.ok_or_else(|| invalid("surfaces do not share a boundary edge"))?;
    if (edge_a <= 1) != (edge_b <= 1) {
        return Err(invalid(
            "surfaces must join along parallel edge types (u to u or v to v)",
        ));
    }

    let rows: Vec<Vec<Vec3>> = if edge_a <= 1 {
        // Shared edge runs along v; the combined direction is u.
        let common = ((srf_a.num_v + srf_b.num_v) / 2).clamp(5, 17);
        let order_a: Vec<usize> = if edge_a == 1 {
            (0..srf_a.num_u).collect()
        } else {
            (0..srf_a.num_u).rev().collect()
        };
        let order_b: Vec<usize> = if edge_b == 0 {
            (0..srf_b.num_u).collect()
        } else {
            (0..srf_b.num_u).rev().collect()
        };
        let v_of = |srf: &NurbsSurface, j: usize, flip: bool| -> f64 {
            let (v0, v1) = srf.domain_v();
            let mut fraction = j as f64 / (common - 1) as f64;
            if flip {
                fraction = 1.0 - fraction;
            }
            v0 + (v1 - v0) * fraction
        };
        let mut all_rows: Vec<Vec<Vec3>> = Vec::new();
        for &iu in &order_a {
            let (u0, u1) = srf_a.domain_u();
            let u = u0 + (u1 - u0) * iu as f64 / (srf_a.num_u - 1).max(1) as f64;
            all_rows.push(
                (0..common)
                    .map(|j| srf_a.evaluate(u, v_of(srf_a, j, false)))
                    .collect(),
            );
        }
        for &iu in order_b.iter().skip(1) {
            let (u0, u1) = srf_b.domain_u();
            let u = u0 + (u1 - u0) * iu as f64 / (srf_b.num_u - 1).max(1) as f64;
            all_rows.push(
                (0..common)
                    .map(|j| srf_b.evaluate(u, v_of(srf_b, j, reversed)))
                    .collect(),
            );
        }
        all_rows
    } else {
        // Shared edge runs along u; the combined direction is v.
        let common = ((srf_a.num_u + srf_b.num_u) / 2).clamp(5, 17);
        let order_a: Vec<usize> = if edge_a == 3 {
            (0..srf_a.num_v).collect()
        } else {
            (0..srf_a.num_v).rev().collect()
        };
        let order_b: Vec<usize> = if edge_b == 2 {
            (0..srf_b.num_v).collect()
        } else {
            (0..srf_b.num_v).rev().collect()
        };
        let u_of = |srf: &NurbsSurface, j: usize, flip: bool| -> f64 {
            let (u0, u1) = srf.domain_u();
            let mut fraction = j as f64 / (common - 1) as f64;
            if flip {
                fraction = 1.0 - fraction;
            }
            u0 + (u1 - u0) * fraction
        };
        let mut all_rows: Vec<Vec<Vec3>> = Vec::new();
        for &iv in &order_a {
            let (v0, v1) = srf_a.domain_v();
            let v = v0 + (v1 - v0) * iv as f64 / (srf_a.num_v - 1).max(1) as f64;
            all_rows.push(
                (0..common)
                    .map(|j| srf_a.evaluate(u_of(srf_a, j, false), v))
                    .collect(),
            );
        }
        for &iv in order_b.iter().skip(1) {
            let (v0, v1) = srf_b.domain_v();
            let v = v0 + (v1 - v0) * iv as f64 / (srf_b.num_v - 1).max(1) as f64;
            all_rows.push(
                (0..common)
                    .map(|j| srf_b.evaluate(u_of(srf_b, j, reversed), v))
                    .collect(),
            );
        }
        all_rows
    };

    // For a shared v-edge the rows are combined-v x common-u: transpose.
    let samples: Vec<Vec<Vec3>> = if edge_a <= 1 {
        rows
    } else {
        let common = rows.first().map(|row| row.len()).unwrap_or(0);
        let combined = rows.len();
        (0..common)
            .map(|i| (0..combined).map(|j| rows[j][i]).collect())
            .collect()
    };
    let num_u = samples.len();
    let num_v = samples.first().map(|row| row.len()).unwrap_or(0);
    if num_u < 2 || num_v < 2 {
        return Err(invalid("merged sample grid is degenerate"));
    }
    let degree_u = 3usize.min(num_u - 1).max(1);
    let degree_v = 3usize.min(num_v - 1).max(1);
    let knots_u = clamped_uniform_knots(num_u, degree_u);
    let knots_v = clamped_uniform_knots(num_v, degree_v);
    let params_u = uniform_params(num_u);
    let params_v = uniform_params(num_v);
    tensor_interpolate(
        &samples,
        &params_u,
        &params_v,
        degree_u,
        degree_v,
        &knots_u,
        &knots_v,
    )
}

// ---------------------------------------------------------------------------
// 5. Rebuild surface
// ---------------------------------------------------------------------------

/// Rhino *Rebuild*: resamples `srf` on a `u_count x v_count` grid and
/// refits it with the requested degrees.
///
/// The grid is evaluated at uniform parameters of the original
/// surface's domain and interpolated with clamped uniform knot vectors,
/// so the result has exactly `u_count x v_count` control points of the
/// given degrees and reproduces the original at the sample stations
/// (exactly for surfaces inside the target spline space, e.g. planes).
pub fn nurbs_rebuild_srf(
    srf: &NurbsSurface,
    u_count: usize,
    v_count: usize,
    degree_u: usize,
    degree_v: usize,
) -> NurbsResult<NurbsSurface> {
    if srf.control_points.is_empty() {
        return Err(invalid("cannot rebuild an empty surface"));
    }
    if u_count < degree_u + 1 || v_count < degree_v + 1 {
        return Err(invalid(format!(
            "rebuild needs u_count >= degree_u + 1 and v_count >= degree_v + 1 \
             (got {u_count}x{v_count}, degrees {degree_u}x{degree_v})"
        )));
    }
    let (u0, u1) = srf.domain_u();
    let (v0, v1) = srf.domain_v();
    if !(u1 > u0) || !(v1 > v0) {
        return Err(invalid("cannot rebuild a surface with a degenerate domain"));
    }
    let samples: Vec<Vec<Vec3>> = (0..u_count)
        .map(|iu| {
            let u = if u_count == 1 {
                (u0 + u1) * 0.5
            } else {
                u0 + (u1 - u0) * iu as f64 / (u_count - 1) as f64
            };
            (0..v_count)
                .map(|iv| {
                    let v = if v_count == 1 {
                        (v0 + v1) * 0.5
                    } else {
                        v0 + (v1 - v0) * iv as f64 / (v_count - 1) as f64
                    };
                    srf.evaluate(u, v)
                })
                .collect()
        })
        .collect();
    let knots_u = clamped_uniform_knots(u_count, degree_u);
    let knots_v = clamped_uniform_knots(v_count, degree_v);
    let params_u = uniform_params(u_count);
    let params_v = uniform_params(v_count);
    tensor_interpolate(
        &samples,
        &params_u,
        &params_v,
        degree_u,
        degree_v,
        &knots_u,
        &knots_v,
    )
}

// ---------------------------------------------------------------------------
// 6. Extract surface
// ---------------------------------------------------------------------------

/// The surface of face `face_index` of `solid`, honouring the face's
/// `reversed` flag (so the returned surface is oriented the way the
/// solid uses it).
pub fn nurbs_extract_srf(solid: &BrepSolid, face_index: usize) -> NurbsResult<NurbsSurface> {
    let face = solid.faces.get(face_index).ok_or_else(|| {
        invalid(format!(
            "face index {face_index} out of range ({} faces)",
            solid.faces.len()
        ))
    })?;
    Ok(face_surface(face))
}

// ---------------------------------------------------------------------------
// 7. Extract wireframe
// ---------------------------------------------------------------------------

/// Every unique trim edge of `solid` as a curve in its traversal
/// direction, with duplicates (the same edge seen from both adjacent
/// faces) removed by geometry. Degenerate edges (surface poles, seams
/// collapsed to a point) are skipped. A box yields its 12 edges.
pub fn nurbs_extract_wireframe(solid: &BrepSolid) -> Vec<NurbsCurve> {
    let bbox = solid.bounding_box();
    let scale = bbox.min.length().max(bbox.max.length()).max(1.0);
    let tol = 1e-6 * scale;
    let mut seen: Vec<(Vec3, Vec3, Vec3)> = Vec::new();
    let mut out: Vec<NurbsCurve> = Vec::new();
    for face in &solid.faces {
        for trim in &face.loops {
            for edge in &trim.edges {
                let (a, b) = edge.curve.domain();
                let start = edge.curve.evaluate(if edge.reversed { b } else { a });
                let end = edge.curve.evaluate(if edge.reversed { a } else { b });
                if start.distance(end) < tol {
                    continue;
                }
                let mid = edge.curve.evaluate((a + b) * 0.5);
                let duplicate = seen.iter().any(|&(s, e, m)| {
                    ((start.distance(s) <= tol && end.distance(e) <= tol)
                        || (start.distance(e) <= tol && end.distance(s) <= tol))
                        && mid.distance(m) <= tol * 2.0
                });
                if duplicate {
                    continue;
                }
                seen.push((start, end, mid));
                out.push(if edge.reversed {
                    edge.curve.reverse()
                } else {
                    edge.curve.clone()
                });
            }
        }
    }
    out
}

// ---------------------------------------------------------------------------
// 8. Shell solid
// ---------------------------------------------------------------------------

/// Rhino *Shell*: closed NURBS shell of a trimmed face at `thickness`.
///
/// Delegates to [`BrepSolid::offset_trimmed_shell`]: the face becomes the
/// outer skin, the surface offset against its normal becomes the
/// reversed inner skin, and every trim loop gets an exact ruled side
/// wall. The face must carry UV trim loops.
pub fn nurbs_shell_solid(face: &BrepFace, thickness: f64) -> NurbsResult<BrepSolid> {
    BrepSolid::offset_trimmed_shell(face, thickness, "Shell")
}

// ---------------------------------------------------------------------------
// 9. Make hole
// ---------------------------------------------------------------------------

/// Rhino *MakeHole*: trims a circular hole into `srf`.
///
/// The circle of `radius` around `centre`, lying in the tangent plane of
/// the surface's closest point, is projected onto the surface; the
/// result is a trimmed face with the natural surface boundary as its
/// outer loop and the hole as an inner loop (with matching UV polygons).
pub fn nurbs_make_hole(
    srf: &NurbsSurface,
    centre: Vec3,
    radius: f64,
) -> NurbsResult<BrepFace> {
    check_finite(centre, "hole centre")?;
    check_positive(radius, "hole radius")?;
    if srf.control_points.is_empty() {
        return Err(invalid("cannot cut a hole in an empty surface"));
    }
    let (u, v, point, _) = srf.closest_uv(centre);
    let normal = srf.normal(u, v);
    let plane = Plane::from_origin_normal(point, normal);
    let circle = NurbsCurve::circle_on_plane(plane, radius)?;
    BrepFace::trimmed(srf.clone(), None, &[circle], 32)
}

// ---------------------------------------------------------------------------
// 10. / 11. Fillet & chamfer solid edges
// ---------------------------------------------------------------------------

/// Index `0..=3` of the surface boundary matching `edge`, if any.
fn edge_index_on_surface(srf: &NurbsSurface, edge: &BrepEdge) -> Option<usize> {
    let (a, b) = edge.curve.domain();
    let samples: Vec<Vec3> = (0..=8)
        .map(|k| edge.curve.evaluate(a + (b - a) * k as f64 / 8.0))
        .collect();
    for index in 0..4 {
        let boundary = boundary_curve(srf, index);
        let (c, d) = boundary.domain();
        let boundary_samples: Vec<Vec3> = (0..=8)
            .map(|k| boundary.evaluate(c + (d - c) * k as f64 / 8.0))
            .collect();
        let scale = boundary_samples
            .iter()
            .map(|point| point.length())
            .fold(1.0f64, f64::max);
        let tol = 1e-6 * scale;
        let direct = samples
            .iter()
            .zip(boundary_samples.iter())
            .map(|(p, q)| p.distance(*q))
            .fold(0.0f64, f64::max);
        let reversed = samples
            .iter()
            .zip(boundary_samples.iter().rev())
            .map(|(p, q)| p.distance(*q))
            .fold(0.0f64, f64::max);
        if direct.min(reversed) <= tol {
            return Some(index);
        }
    }
    None
}

fn same_edge_span(
    a: (Vec3, Vec3, Vec3),
    b: (Vec3, Vec3, Vec3),
    tol: f64,
) -> bool {
    let ((a0, a1, am), (b0, b1, bm)) = (a, b);
    ((a0.distance(b0) <= tol && a1.distance(b1) <= tol)
        || (a0.distance(b1) <= tol && a1.distance(b0) <= tol))
        && am.distance(bm) <= tol * 2.0
}

/// One geometric edge shared by two faces, with the boundary index on
/// each face.
struct SharedEdge {
    face_a: usize,
    edge_a: usize,
    face_b: usize,
    edge_b: usize,
}

/// Every edge shared by exactly two faces of `solid`.
fn shared_face_edges(solid: &BrepSolid) -> Vec<SharedEdge> {
    let bbox = solid.bounding_box();
    let scale = bbox.min.length().max(bbox.max.length()).max(1.0);
    let tol = 1e-6 * scale;
    let surfaces: Vec<NurbsSurface> = solid.faces.iter().map(face_surface).collect();
    let mut pending: Vec<(Vec3, Vec3, Vec3, usize, usize)> = Vec::new();
    let mut out: Vec<SharedEdge> = Vec::new();
    for (face_index, face) in solid.faces.iter().enumerate() {
        for trim in &face.loops {
            for edge in &trim.edges {
                let Some(boundary_index) = edge_index_on_surface(&surfaces[face_index], edge)
                else {
                    continue;
                };
                let (a, b) = edge.curve.domain();
                let start = edge.curve.evaluate(a);
                let end = edge.curve.evaluate(b);
                if start.distance(end) < tol {
                    continue;
                }
                let mid = edge.curve.evaluate((a + b) * 0.5);
                let existing = pending
                    .iter()
                    .position(|&(s, e, m, _, _)| same_edge_span((start, end, mid), (s, e, m), tol));
                match existing {
                    Some(position) => {
                        let (_, _, _, other_face, other_edge) = pending.remove(position);
                        out.push(SharedEdge {
                            face_a: other_face,
                            edge_a: other_edge,
                            face_b: face_index,
                            edge_b: boundary_index,
                        });
                    }
                    None => pending.push((start, end, mid, face_index, boundary_index)),
                }
            }
        }
    }
    out
}

/// Rhino *FilletEdge* for a solid: one fillet ribbon per shared edge.
///
/// Finds every edge shared by two faces (as a box's edges are) and adds
/// a [`nurbs_fillet_srf`] ribbon between the two adjoining faces. The
/// original faces are kept and the input solid is not modified; the
/// result is marked `closed` like the input and holds one extra face per
/// filleted edge (a box gets 12).
pub fn nurbs_fillet_box_edges(solid: &BrepSolid, radius: f64) -> NurbsResult<BrepSolid> {
    check_positive(radius, "fillet radius")?;
    let shared = shared_face_edges(solid);
    if shared.is_empty() {
        return Err(invalid("solid has no shared edges to fillet"));
    }
    let surfaces: Vec<NurbsSurface> = solid.faces.iter().map(face_surface).collect();
    let mut faces = solid.faces.clone();
    for edge in &shared {
        let ribbon = nurbs_fillet_srf(
            &surfaces[edge.face_a],
            edge.edge_a,
            &surfaces[edge.face_b],
            edge.edge_b,
            radius,
        )?;
        faces.push(BrepFace::new(ribbon));
    }
    Ok(BrepSolid {
        name: format!("{}_Filleted", solid.name),
        faces,
        closed: solid.closed,
    })
}

/// Rhino *ChamferEdge* for a solid: one chamfer strip per shared edge.
///
/// The edge counterpart of [`nurbs_fillet_box_edges`]: every edge shared
/// by two faces gets a [`nurbs_chamfer_srf`] strip, so a box gains 12
/// faces (18 total).
pub fn nurbs_chamfer_edges(solid: &BrepSolid, distance: f64) -> NurbsResult<BrepSolid> {
    check_positive(distance, "chamfer distance")?;
    let shared = shared_face_edges(solid);
    if shared.is_empty() {
        return Err(invalid("solid has no shared edges to chamfer"));
    }
    let surfaces: Vec<NurbsSurface> = solid.faces.iter().map(face_surface).collect();
    let mut faces = solid.faces.clone();
    for edge in &shared {
        let strip = nurbs_chamfer_srf(
            &surfaces[edge.face_a],
            edge.edge_a,
            &surfaces[edge.face_b],
            edge.edge_b,
            distance,
        )?;
        faces.push(BrepFace::new(strip));
    }
    Ok(BrepSolid {
        name: format!("{}_Chamfered", solid.name),
        faces,
        closed: solid.closed,
    })
}

// ---------------------------------------------------------------------------
// 12. Slab
// ---------------------------------------------------------------------------

/// Rhino *Slab*: a box centred on `plane`, `width` x `depth` in the
/// plane and `thickness` across its normal.
///
/// The box is built axis-aligned and rotated so its thickness direction
/// follows `plane.normal`, then translated to `plane.origin`, so its
/// bounding extent along the normal is exactly `thickness`.
pub fn nurbs_slab(
    plane: Plane,
    width: f64,
    depth: f64,
    thickness: f64,
) -> NurbsResult<BrepSolid> {
    check_finite(plane.origin, "plane origin")?;
    check_positive(width, "slab width")?;
    check_positive(depth, "slab depth")?;
    check_positive(thickness, "slab thickness")?;
    let normal = plane.normal.normalize();
    if normal == Vec3::zero() {
        return Err(invalid("slab plane normal must be non-zero"));
    }
    let boxed = BrepSolid::box_solid(Vec3::zero(), width, depth, thickness);
    let cosine = Vec3::unit_z().dot(normal).clamp(-1.0, 1.0);
    let rotated = if cosine > 1.0 - 1e-12 {
        boxed
    } else if cosine < -1.0 + 1e-12 {
        boxed.rotate_axis(Vec3::zero(), Vec3::unit_x(), 180.0)
    } else {
        let axis = Vec3::unit_z().cross(normal).normalize();
        boxed.rotate_axis(Vec3::zero(), axis, cosine.acos().to_degrees())
    };
    Ok(rotated.translate(plane.origin))
}

// ---------------------------------------------------------------------------
// 13. Boss extrusion
// ---------------------------------------------------------------------------

/// Rhino *Boss*: extrudes a circular boss from `base`.
///
/// Adds a capped cylinder (outward lateral surface plus bottom and top
/// fan caps) of `radius` and `height` along +Z starting at `centre` to
/// the faces of `base`. The input solid is not modified; the result is
/// marked `closed` like the input.
pub fn nurbs_boss_extrude(
    base: &BrepSolid,
    centre: Vec3,
    radius: f64,
    height: f64,
) -> NurbsResult<BrepSolid> {
    check_finite(centre, "boss centre")?;
    check_positive(radius, "boss radius")?;
    check_positive(height, "boss height")?;
    let top = centre.add(Vec3::new(0.0, 0.0, height));
    let profile = line_curve(
        centre.add(Vec3::new(radius, 0.0, 0.0)),
        top.add(Vec3::new(radius, 0.0, 0.0)),
    );
    let lateral =
        NurbsSurface::revolve(&profile, centre, Vec3::unit_z(), 360.0).flip_normal();
    let bottom_circle = NurbsCurve::circle_on_plane(
        Plane::from_origin_normal(centre, Vec3::unit_z()),
        radius,
    )?;
    let top_circle =
        NurbsCurve::circle_on_plane(Plane::from_origin_normal(top, Vec3::unit_z()), radius)?;
    let bottom_cap = cap_fan(&bottom_circle, centre)?;
    let top_cap = cap_fan(&top_circle, top)?.flip_normal();
    let mut faces = base.faces.clone();
    faces.push(BrepFace::new(lateral));
    faces.push(BrepFace::new(bottom_cap));
    faces.push(BrepFace::new(top_cap));
    Ok(BrepSolid {
        name: "Boss".to_string(),
        faces,
        closed: base.closed,
    })
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_vec_close(actual: Vec3, expected: Vec3, tol: f64) {
        assert!(
            actual.distance(expected) < tol,
            "expected {expected:?}, got {actual:?} (tol {tol})"
        );
    }

    fn plane_at(origin: Vec3, normal: Vec3, width: f64, depth: f64) -> NurbsSurface {
        NurbsSurface::plane(Plane::from_origin_normal(origin, normal), width, depth)
    }

    /// First boundary index whose curve satisfies `predicate` everywhere.
    fn edge_where(
        srf: &NurbsSurface,
        predicate: impl Fn(Vec3) -> bool,
    ) -> usize {
        (0..4)
            .find(|&edge| {
                let curve = boundary_curve(srf, edge);
                let (a, b) = curve.domain();
                (0..=8).all(|k| predicate(curve.evaluate(a + (b - a) * k as f64 / 8.0)))
            })
            .expect("no matching boundary edge")
    }

    #[test]
    fn fillet_srf_reproduces_edge_boundaries() {
        let floor = plane_at(Vec3::new(0.5, 0.0, 0.0), Vec3::unit_z(), 1.0, 2.0);
        let wall = plane_at(Vec3::new(0.0, 0.0, 1.0), Vec3::unit_x(), 2.0, 2.0);
        let floor_edge = edge_where(&floor, |p| p.x.abs() < 1e-9);
        let wall_edge = edge_where(&wall, |p| p.z.abs() < 1e-9);
        let fillet = nurbs_fillet_srf(&floor, floor_edge, &wall, wall_edge, 0.5).unwrap();

        let edge_floor = boundary_curve(&floor, floor_edge);
        let edge_wall = boundary_curve(&wall, wall_edge);
        let (f0, f1) = edge_floor.domain();
        let (w0, w1) = edge_wall.domain();
        for k in 0..=8 {
            let t = k as f64 / 8.0;
            assert_vec_close(
                fillet.evaluate(t, 0.0),
                edge_floor.evaluate(f0 + (f1 - f0) * t),
                1e-9,
            );
            assert_vec_close(
                fillet.evaluate(t, 1.0),
                edge_wall.evaluate(w0 + (w1 - w0) * t),
                1e-9,
            );
        }
        // Full blend for a radius half the gap: the mid-row bulges away
        // from the straight chord between the two edges.
        let chord_mid = edge_floor
            .evaluate((f0 + f1) * 0.5)
            .add(edge_wall.evaluate((w0 + w1) * 0.5))
            .scale(0.5);
        let blend_mid = fillet.evaluate(0.5, 0.5);
        assert!(blend_mid.distance(chord_mid) > 1e-3);
    }

    #[test]
    fn fillet_srf_rejects_invalid_input() {
        let srf = NurbsSurface::plane(Plane::xy(), 1.0, 1.0);
        assert!(nurbs_fillet_srf(&srf, 0, &srf, 1, 0.0).is_err());
        assert!(nurbs_fillet_srf(&srf, 0, &srf, 1, f64::NAN).is_err());
        assert!(nurbs_fillet_srf(&srf, 4, &srf, 1, 0.5).is_err());
    }

    #[test]
    fn chamfer_srf_offsets_both_edges() {
        let floor = plane_at(Vec3::new(0.5, 0.0, 0.0), Vec3::unit_z(), 1.0, 2.0);
        let wall = plane_at(Vec3::new(0.0, 0.0, 1.0), Vec3::unit_x(), 2.0, 2.0);
        let floor_edge = edge_where(&floor, |p| p.x.abs() < 1e-9);
        let wall_edge = edge_where(&wall, |p| p.z.abs() < 1e-9);
        let distance = 0.4;
        let chamfer =
            nurbs_chamfer_srf(&floor, floor_edge, &wall, wall_edge, distance).unwrap();

        // u = 0 tracks the offset locus on the floor, u = 1 on the wall;
        // both stay at `distance` from the shared edge line (x = z = 0).
        for k in 0..=8 {
            let t = k as f64 / 8.0;
            let on_floor = chamfer.evaluate(0.0, t);
            let on_wall = chamfer.evaluate(1.0, t);
            assert!(on_floor.z.abs() < 1e-9, "floor locus {on_floor:?}");
            assert!((on_floor.x - distance).abs() < 1e-9);
            assert!(on_wall.x.abs() < 1e-9, "wall locus {on_wall:?}");
            assert!((on_wall.z - distance).abs() < 1e-9);
        }
    }

    #[test]
    fn chamfer_srf_rejects_invalid_input() {
        let srf = NurbsSurface::plane(Plane::xy(), 1.0, 1.0);
        assert!(nurbs_chamfer_srf(&srf, 0, &srf, 1, -0.5).is_err());
        assert!(nurbs_chamfer_srf(&srf, 0, &srf, 4, 0.5).is_err());
    }

    #[test]
    fn match_srf_g0_aligns_boundary() {
        let srf = plane_at(Vec3::zero(), Vec3::unit_z(), 2.0, 2.0);
        let target = plane_at(Vec3::new(0.0, 0.0, 1.0), Vec3::unit_z(), 2.0, 2.0);
        let matched = nurbs_match_srf(&srf, 1, &target, 0, 0).unwrap();
        let (_, u1) = matched.domain_u();
        let (v0, v1) = matched.domain_v();
        let (tv0, tv1) = target.domain_v();
        for k in 0..=8 {
            let t = k as f64 / 8.0;
            assert_vec_close(
                matched.evaluate(u1, v0 + (v1 - v0) * t),
                target.evaluate(0.0, tv0 + (tv1 - tv0) * t),
                1e-9,
            );
        }
    }

    #[test]
    fn match_srf_g1_matches_tangent() {
        let srf = plane_at(Vec3::zero(), Vec3::unit_z(), 2.0, 2.0);
        let target = plane_at(Vec3::new(0.0, 0.0, 1.0), Vec3::unit_z(), 2.0, 2.0);
        let matched = nurbs_match_srf(&srf, 1, &target, 0, 1).unwrap();
        for k in 0..=4 {
            let t = k as f64 / 4.0;
            let (_, deriv_u, _) = matched.derivatives(1.0, t);
            let (_, target_u, _) = target.derivatives(0.0, t);
            assert!((deriv_u.length() - target_u.length()).abs() < 1e-9);
            let cosine = deriv_u.normalize().dot(target_u.normalize()).abs();
            assert!((cosine - 1.0).abs() < 1e-9, "cosine {cosine}");
        }
    }

    #[test]
    fn match_srf_g2_zeroes_boundary_curvature_against_plane() {
        let mut control_points = Vec::new();
        for iu in 0..3 {
            for iv in 0..3 {
                let x = iu as f64 - 1.0;
                let y = iv as f64 - 1.0;
                control_points.push(cp(Vec3::new(x, y, 0.5 * x * x)));
            }
        }
        let bump = NurbsSurface::new(
            2,
            2,
            clamped_uniform_knots(3, 2),
            clamped_uniform_knots(3, 2),
            3,
            3,
            control_points,
        )
        .unwrap();
        let target = plane_at(Vec3::new(0.0, 0.0, 2.0), Vec3::unit_z(), 2.0, 2.0);
        let matched = nurbs_match_srf(&bump, 1, &target, 0, 2).unwrap();
        for k in 0..=8 {
            let t = k as f64 / 8.0;
            let (_, _, _, second_uu, _) = matched.second_derivatives(1.0, t);
            assert!(
                second_uu.length() < 1e-8,
                "boundary curvature {} at {t}",
                second_uu.length()
            );
        }
        // G3 is not offered, and a degree-1 surface cannot G2-match.
        assert!(nurbs_match_srf(&bump, 1, &target, 0, 3).is_err());
        let flat = NurbsSurface::plane(Plane::xy(), 1.0, 1.0);
        assert!(nurbs_match_srf(&flat, 1, &target, 0, 2).is_err());
    }

    #[test]
    fn merge_srf_combines_adjacent_planes() {
        let left = plane_at(Vec3::new(-1.0, 0.0, 0.0), Vec3::unit_z(), 2.0, 2.0);
        let right = plane_at(Vec3::new(1.0, 0.0, 0.0), Vec3::unit_z(), 2.0, 2.0);
        let merged = nurbs_merge_srf(&left, &right).unwrap();
        let (u0, u1) = merged.domain_u();
        let (v0, v1) = merged.domain_v();
        assert_eq!((u0, u1), (0.0, 1.0));
        for k in 0..=8 {
            let t = k as f64 / 8.0;
            let v = v0 + (v1 - v0) * t;
            let y = -1.0 + 2.0 * t;
            assert_vec_close(merged.evaluate(0.0, v), Vec3::new(-2.0, y, 0.0), 1e-7);
            assert_vec_close(merged.evaluate(0.5, v), Vec3::new(0.0, y, 0.0), 1e-7);
            assert_vec_close(merged.evaluate(1.0, v), Vec3::new(2.0, y, 0.0), 1e-7);
        }
    }

    #[test]
    fn merge_srf_rejects_separated_surfaces() {
        let a = NurbsSurface::plane(Plane::xy(), 1.0, 1.0);
        let b = a.translate(Vec3::new(0.0, 0.0, 10.0));
        assert!(nurbs_merge_srf(&a, &b).is_err());
    }

    #[test]
    fn rebuild_srf_reproduces_plane_samples() {
        let srf = plane_at(Vec3::new(1.0, 2.0, 3.0), Vec3::unit_z(), 4.0, 2.0);
        let rebuilt = nurbs_rebuild_srf(&srf, 7, 5, 3, 2).unwrap();
        assert_eq!((rebuilt.num_u, rebuilt.num_v), (7, 5));
        assert_eq!((rebuilt.degree_u, rebuilt.degree_v), (3, 2));
        for k in 0..=6 {
            let u = k as f64 / 6.0;
            for l in 0..=4 {
                let v = l as f64 / 4.0;
                assert_vec_close(rebuilt.evaluate(u, v), srf.evaluate(u, v), 1e-9);
            }
        }
    }

    #[test]
    fn rebuild_srf_rejects_degenerate_counts() {
        let srf = NurbsSurface::plane(Plane::xy(), 2.0, 2.0);
        assert!(nurbs_rebuild_srf(&srf, 3, 5, 3, 2).is_err());
        assert!(nurbs_rebuild_srf(&srf, 7, 2, 3, 2).is_err());
    }

    #[test]
    fn extract_srf_and_wireframe_from_box() {
        let solid = BrepSolid::box_solid(Vec3::new(1.0, 2.0, 3.0), 2.0, 4.0, 2.0);
        let surface = nurbs_extract_srf(&solid, 0).unwrap();
        for (u, v) in [(0.0, 0.0), (0.5, 0.5), (1.0, 1.0)] {
            assert_vec_close(
                surface.evaluate(u, v),
                solid.faces[0].surface.evaluate(u, v),
                1e-12,
            );
        }
        assert!(nurbs_extract_srf(&solid, 99).is_err());

        let wireframe = nurbs_extract_wireframe(&solid);
        assert_eq!(wireframe.len(), 12);
        let bbox = solid.bounding_box();
        for curve in &wireframe {
            assert!(curve.approximate_length(17) > 1e-9);
            let (a, b) = curve.domain();
            for k in 0..=8 {
                let point = curve.evaluate(a + (b - a) * k as f64 / 8.0);
                assert!(point.x >= bbox.min.x - 1e-6 && point.x <= bbox.max.x + 1e-6);
                assert!(point.y >= bbox.min.y - 1e-6 && point.y <= bbox.max.y + 1e-6);
                assert!(point.z >= bbox.min.z - 1e-6 && point.z <= bbox.max.z + 1e-6);
            }
        }
    }

    #[test]
    fn shell_solid_from_trimmed_face() {
        let surface = NurbsSurface::plane(Plane::xy(), 10.0, 10.0);
        let outer = NurbsCurve::circle_on_plane(Plane::xy(), 3.0).unwrap();
        let face = BrepFace::trimmed(surface, Some(&outer), &[], 24).unwrap();
        let shell = nurbs_shell_solid(&face, 0.5).unwrap();
        assert!(shell.closed);
        // Two skins plus one wall per trim edge (the circle splits in two).
        assert_eq!(shell.faces.len(), 4);
        let bbox = shell.bounding_box();
        assert!((bbox.min.z + 0.5).abs() < 1e-9, "min z {:?}", bbox.min);
        assert!(bbox.max.z.abs() < 1e-9, "max z {:?}", bbox.max);
        assert!(nurbs_shell_solid(&face, 0.0).is_err());
    }

    #[test]
    fn make_hole_cuts_inner_loop() {
        let surface = NurbsSurface::plane(Plane::xy(), 10.0, 10.0);
        let face = nurbs_make_hole(&surface, Vec3::zero(), 2.0).unwrap();
        assert_eq!(face.loops.len(), 2);
        assert_eq!(face.uv_loops.len(), 2);
        assert_eq!(face.loops[0].edges.len(), 4, "natural outer boundary");
        assert_eq!(face.loops[1].edges.len(), 2, "circle splits in two edges");
        for &[u, v] in &face.uv_loops[1] {
            let radius = ((u - 0.5).powi(2) + (v - 0.5).powi(2)).sqrt();
            assert!((radius - 0.2).abs() < 1e-6, "hole uv radius {radius}");
        }
        // The centre may float off the surface: the hole is projected.
        let floating = nurbs_make_hole(&surface, Vec3::new(0.0, 0.0, 1.0), 2.0).unwrap();
        assert_eq!(floating.uv_loops.len(), 2);
        assert!(nurbs_make_hole(&surface, Vec3::zero(), 0.0).is_err());
    }

    #[test]
    fn fillet_box_edges_adds_twelve_ribbons() {
        let solid = BrepSolid::box_solid(Vec3::zero(), 2.0, 2.0, 2.0);
        let filleted = nurbs_fillet_box_edges(&solid, 0.25).unwrap();
        assert_eq!(filleted.faces.len(), 18);
        assert_eq!(solid.faces.len(), 6, "input solid untouched");
        for face in &filleted.faces[6..] {
            assert!(!face.surface.control_points.is_empty());
            assert!(!face.loops.is_empty());
        }
        assert!(nurbs_fillet_box_edges(&solid, -1.0).is_err());
    }

    #[test]
    fn chamfer_edges_adds_twelve_faces() {
        let solid = BrepSolid::box_solid(Vec3::zero(), 2.0, 2.0, 2.0);
        let chamfered = nurbs_chamfer_edges(&solid, 0.2).unwrap();
        assert_eq!(chamfered.faces.len(), 18);
        for face in &chamfered.faces[6..] {
            assert!(!face.surface.control_points.is_empty());
        }
        assert!(nurbs_chamfer_edges(&solid, 0.0).is_err());
    }

    #[test]
    fn slab_is_positioned_box() {
        let slab = nurbs_slab(Plane::xy(), 2.0, 3.0, 0.5).unwrap();
        let bbox = slab.bounding_box();
        assert_vec_close(bbox.min, Vec3::new(-1.0, -1.5, -0.25), 1e-9);
        assert_vec_close(bbox.max, Vec3::new(1.0, 1.5, 0.25), 1e-9);
        assert!((slab.volume() - 3.0).abs() < 1e-6);

        let turned = nurbs_slab(
            Plane::from_origin_normal(Vec3::new(1.0, 2.0, 3.0), Vec3::unit_x()),
            2.0,
            3.0,
            0.5,
        )
        .unwrap();
        let bbox = turned.bounding_box();
        assert!((bbox.min.x - 0.75).abs() < 1e-9, "min x {:?}", bbox.min);
        assert!((bbox.max.x - 1.25).abs() < 1e-9, "max x {:?}", bbox.max);
        assert!(nurbs_slab(Plane::xy(), 2.0, 3.0, 0.0).is_err());
    }

    #[test]
    fn boss_extrude_adds_capped_cylinder() {
        let solid = BrepSolid::box_solid(Vec3::zero(), 4.0, 4.0, 4.0);
        let bossed =
            nurbs_boss_extrude(&solid, Vec3::new(0.0, 0.0, 2.0), 1.0, 2.0).unwrap();
        assert_eq!(bossed.faces.len(), 9);
        assert_eq!(solid.faces.len(), 6, "input solid untouched");
        let bbox = bossed.bounding_box();
        assert!((bbox.max.z - 4.0).abs() < 1e-9, "max z {:?}", bbox.max);

        let lateral = &bossed.faces[6].surface;
        for i in 0..=8 {
            for j in 0..=16 {
                let point = lateral.evaluate(i as f64 / 8.0, j as f64 / 16.0);
                let radius = (point.x * point.x + point.y * point.y).sqrt();
                assert!((radius - 1.0).abs() < 1e-9, "boss radius {radius}");
                assert!(
                    point.z >= 2.0 - 1e-9 && point.z <= 4.0 + 1e-9,
                    "boss z {}",
                    point.z
                );
            }
        }
        assert!(nurbs_boss_extrude(&solid, Vec3::zero(), 0.0, 1.0).is_err());
    }
}
