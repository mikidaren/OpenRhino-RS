//! Wave R6-2a: NURBS surface & solid editing operations.
//!
//! Thirteen free functions built on the frozen `NurbsSurface` /
//! `NurbsCurve` / `BrepFace` / `BrepSolid` types: corner fillet and
//! chamfer of a surface, boundary matching and merging of surfaces,
//! surface rebuilding and extraction, wireframe extraction, hollowing,
//! hole punching, box-edge fillet / chamfer, slabs and extruded bosses.
//!
//! Semantics chosen where the Rhino commands leave room (each is also
//! documented on the function):
//! - corner indices follow the parameter rectangle: `0 = (u_min,
//!   v_min)`, `1 = (u_max, v_min)`, `2 = (u_max, v_max)`, `3 = (u_min,
//!   v_max)`;
//! - [`nurbs_fillet_srf`] returns a rebuilt surface with the corner
//!   rounded (the fillet is baked into the surface);
//! - [`nurbs_chamfer_srf`] returns the original surface trimmed by the
//!   straight chamfer line, as a [`BrepFace`];
//! - `blend` fractions are relative to the full extent of the surface
//!   across the matched side;
//! - [`nurbs_shell_solid`] returns the outer skin plus the reversed
//!   inner cavity skin (two shells), with `closed = false` because no
//!   rim connects them;
//! - [`nurbs_make_hole`] opens the target face (no bore wall);
//! - [`nurbs_boss_extrude`] returns a compound: the base faces plus the
//!   capped boss prism sitting on the face (no boolean union).

use crate::basis::{basis_funs, clamped_uniform_knots, find_span};
use crate::brep::{BrepEdge, BrepFace, BrepSolid, TrimLoop};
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

fn smoothstep(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Average knot vector for interpolation at `params` (clamped ends,
/// interior knots averaged over `degree` parameters).
fn averaged_knots(params: &[f64], degree: usize) -> Vec<f64> {
    let n = params.len();
    let degree = degree.max(1).min(n - 1);
    let mut knots = vec![0.0; n + degree + 1];
    for slot in knots.iter_mut().take(degree + 1) {
        *slot = params[0];
    }
    for slot in knots.iter_mut().skip(n) {
        *slot = params[n - 1];
    }
    if n > degree + 1 {
        for j in 1..=(n - degree - 1) {
            knots[degree + j] = params[j..(j + degree)].iter().sum::<f64>() / degree as f64;
        }
    }
    knots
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

/// Gauss-Jordan solve of `matrix * x = rhs` (Vec3 right-hand sides)
/// with partial pivoting; `None` when singular.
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
                    let v = aug[col][c] * factor;
                    aug[r][c] -= v;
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

/// Tensor-product B-spline surface interpolating the sample grid
/// `samples[iu][iv]` at uniform parameters over `u_range` x `v_range`,
/// with the requested degrees (clamped to the grid size).  Falls back
/// to the samples as control net when the interpolation is singular.
fn fit_grid(
    samples: &[Vec<Vec3>],
    u_range: (f64, f64),
    v_range: (f64, f64),
    degree_u: usize,
    degree_v: usize,
) -> NurbsResult<NurbsSurface> {
    let num_u = samples.len();
    let num_v = samples.first().map(|row| row.len()).unwrap_or(0);
    if num_u < 2 || num_v < 2 || samples.iter().any(|row| row.len() != num_v) {
        return Err(invalid("sample grid must be at least 2x2 and rectangular"));
    }
    if u_range.1 <= u_range.0 || v_range.1 <= v_range.0 {
        return Err(invalid("sample grid parameter ranges must be non-degenerate"));
    }
    let degree_u = degree_u.max(1).min(num_u - 1);
    let degree_v = degree_v.max(1).min(num_v - 1);
    let params_u: Vec<f64> = (0..num_u)
        .map(|i| u_range.0 + (u_range.1 - u_range.0) * i as f64 / (num_u - 1) as f64)
        .collect();
    let params_v: Vec<f64> = (0..num_v)
        .map(|j| v_range.0 + (v_range.1 - v_range.0) * j as f64 / (num_v - 1) as f64)
        .collect();
    let knots_u = averaged_knots(&params_u, degree_u);
    let knots_v = averaged_knots(&params_v, degree_v);
    let matrix_u: Vec<Vec<f64>> = params_u
        .iter()
        .map(|&u| basis_row(num_u, degree_u, &knots_u, u))
        .collect();
    let matrix_v: Vec<Vec<f64>> = params_v
        .iter()
        .map(|&v| basis_row(num_v, degree_v, &knots_v, v))
        .collect();

    let mut stage: Vec<Vec<Vec3>> = vec![vec![Vec3::zero(); num_v]; num_u];
    let mut ok = true;
    for iv in 0..num_v {
        let rhs: Vec<Vec3> = (0..num_u).map(|iu| samples[iu][iv]).collect();
        match solve_linear(&matrix_u, &rhs) {
            Some(solved) => {
                for iu in 0..num_u {
                    stage[iu][iv] = solved[iu];
                }
            }
            None => {
                ok = false;
                break;
            }
        }
    }
    let mut control_points: Vec<ControlPoint> = Vec::with_capacity(num_u * num_v);
    if ok {
        for iu in 0..num_u {
            match solve_linear(&matrix_v, &stage[iu]) {
                Some(solved) => control_points.extend(solved.into_iter().map(ControlPoint::unweighted)),
                None => {
                    ok = false;
                    break;
                }
            }
        }
    }
    if !ok {
        control_points.clear();
        for row in samples {
            control_points.extend(row.iter().map(|p| ControlPoint::unweighted(*p)));
        }
        return NurbsSurface::new(
            degree_u,
            degree_v,
            clamped_uniform_knots(num_u, degree_u),
            clamped_uniform_knots(num_v, degree_v),
            num_u,
            num_v,
            control_points,
        );
    }
    NurbsSurface::new(
        degree_u,
        degree_v,
        knots_u,
        knots_v,
        num_u,
        num_v,
        control_points,
    )
}

/// Corner parameter, its inward signs, and the corner point.
fn corner_frame(srf: &NurbsSurface, corner: usize) -> NurbsResult<(f64, f64, f64, f64)> {
    let (u0, u1) = srf.domain_u();
    let (v0, v1) = srf.domain_v();
    Ok(match corner {
        0 => (u0, v0, 1.0, 1.0),
        1 => (u1, v0, -1.0, 1.0),
        2 => (u1, v1, -1.0, -1.0),
        3 => (u0, v1, 1.0, -1.0),
        _ => return Err(invalid(format!("corner must be 0..=3, got {corner}"))),
    })
}

/// Cumulative arc lengths along one boundary edge, starting at the
/// corner: `params[0]` is the corner parameter, the rest go inward.
fn edge_lengths(srf: &NurbsSurface, params: &[f64], fixed: f64, along_u: bool) -> Vec<f64> {
    let mut out = vec![0.0; params.len()];
    let eval = |t: f64| {
        if along_u {
            srf.evaluate(t, fixed)
        } else {
            srf.evaluate(fixed, t)
        }
    };
    let mut prev = eval(params[0]);
    for i in 1..params.len() {
        let p = eval(params[i]);
        out[i] = out[i - 1] + p.distance(prev);
        prev = p;
    }
    out
}

/// Arc length at `param`, linearly interpolated over the monotone
/// (param, length) table.
fn length_at(params: &[f64], lengths: &[f64], param: f64) -> f64 {
    if params.len() < 2 {
        return 0.0;
    }
    for k in 1..params.len() {
        let (p0, p1) = (params[k - 1], params[k]);
        if (param - p0) * (param - p1) <= 0.0 {
            let span = p1 - p0;
            let f = if span.abs() > 1e-15 {
                (param - p0) / span
            } else {
                0.0
            };
            return lengths[k - 1] + (lengths[k] - lengths[k - 1]) * f;
        }
    }
    *lengths.last().unwrap_or(&0.0)
}

/// Parameter reached after `target` arc length along the table.
fn param_at_length(params: &[f64], lengths: &[f64], target: f64) -> Option<f64> {
    for k in 1..params.len() {
        if lengths[k] >= target {
            let span = lengths[k] - lengths[k - 1];
            let f = if span > 1e-15 {
                (target - lengths[k - 1]) / span
            } else {
                0.0
            };
            return Some(params[k - 1] + (params[k] - params[k - 1]) * f);
        }
    }
    None
}

/// Outward unit normal of a face at its parameter centre.
fn face_center_normal(face: &BrepFace) -> Vec3 {
    let (u0, u1) = face.surface.domain_u();
    let (v0, v1) = face.surface.domain_v();
    let normal = face.surface.normal((u0 + u1) * 0.5, (v0 + v1) * 0.5);
    if face.reversed {
        normal.scale(-1.0)
    } else {
        normal
    }
}

/// The face's surface honouring its `reversed` flag.
fn face_surface(face: &BrepFace) -> NurbsSurface {
    if face.reversed {
        face.surface.flip_normal()
    } else {
        face.surface.clone()
    }
}

/// Evenly sampled boundary of `srf` on one side (`0 = u_min`,
/// `1 = u_max`, `2 = v_min`, `3 = v_max`).
fn boundary_samples(srf: &NurbsSurface, side: u8, count: usize) -> NurbsResult<Vec<Vec3>> {
    if side > 3 {
        return Err(invalid(format!("side must be 0..=3, got {side}")));
    }
    let (u0, u1) = srf.domain_u();
    let (v0, v1) = srf.domain_v();
    let count = count.max(2);
    Ok((0..count)
        .map(|k| {
            let t = k as f64 / (count - 1) as f64;
            match side {
                0 => srf.evaluate(u0, v0 + (v1 - v0) * t),
                1 => srf.evaluate(u1, v0 + (v1 - v0) * t),
                2 => srf.evaluate(u0 + (u1 - u0) * t, v0),
                _ => srf.evaluate(u0 + (u1 - u0) * t, v1),
            }
        })
        .collect())
}

/// Planar fan cap from `centre` to a closed profile: `v = 0` collapses
/// to the centre, `v = 1` is the profile.
fn cap_fan(profile: &NurbsCurve, centre: Vec3) -> NurbsResult<NurbsSurface> {
    let mut control_points = Vec::with_capacity(profile.control_points.len() * 2);
    for point in &profile.control_points {
        control_points.push(ControlPoint::unweighted(centre));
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

/// Flips `surface` when its normal at the domain centre opposes
/// `outward`.
fn orient_outward(surface: NurbsSurface, outward: Vec3) -> NurbsSurface {
    let (u0, u1) = surface.domain_u();
    let (v0, v1) = surface.domain_v();
    let normal = surface.normal((u0 + u1) * 0.5, (v0 + v1) * 0.5);
    if normal.dot(outward) < 0.0 {
        surface.flip_normal()
    } else {
        surface
    }
}

/// Average of evenly sampled curve points.
fn sampled_centroid(curve: &NurbsCurve, samples: usize) -> Vec3 {
    let (a, b) = curve.domain();
    let count = samples.max(2);
    let mut sum = Vec3::zero();
    for i in 0..count {
        sum = sum.add(curve.evaluate(a + (b - a) * i as f64 / (count - 1) as f64));
    }
    sum.scale(1.0 / count as f64)
}

// ---------------------------------------------------------------------------
// 1. Fillet a surface corner
// ---------------------------------------------------------------------------

/// Rounds one corner of `srf` with the given `radius` (physical units)
/// and returns the rebuilt surface.
///
/// The corner square (arc length `radius` along both boundary edges)
/// is replaced by the quarter arc of radius `radius` tangent to both
/// edges: samples outside the arc's disk are pulled onto it, samples
/// inside keep their position, and the rest of the surface is
/// untouched. The result is a degree-3 tensor-product interpolant of
/// the deformed sample grid, so the corner is exact at the sample
/// stations and the surface stays planar for a planar input.
/// `samples` is the grid resolution per direction (clamped to 4..=64).
pub fn nurbs_fillet_srf(
    srf: &NurbsSurface,
    corner: usize,
    radius: f64,
    samples: usize,
) -> NurbsResult<NurbsSurface> {
    if srf.control_points.is_empty() {
        return Err(invalid("cannot fillet an empty surface"));
    }
    if !radius.is_finite() || radius <= 0.0 {
        return Err(invalid(format!(
            "fillet radius must be positive and finite, got {radius}"
        )));
    }
    let (uc, vc, su, sv) = corner_frame(srf, corner)?;
    let (u0, u1) = srf.domain_u();
    let (v0, v1) = srf.domain_v();
    if !(u1 > u0) || !(v1 > v0) {
        return Err(invalid("fillet needs a surface with a non-degenerate domain"));
    }
    let count = samples.clamp(4, 64);
    let corner_point = srf.evaluate(uc, vc);
    let us: Vec<f64> = (0..count)
        .map(|i| u0 + (u1 - u0) * i as f64 / (count - 1) as f64)
        .collect();
    let vs: Vec<f64> = (0..count)
        .map(|j| v0 + (v1 - v0) * j as f64 / (count - 1) as f64)
        .collect();
    let inward_u: Vec<f64> = (0..count)
        .map(|i| uc + su * (u1 - u0) * i as f64 / (count - 1) as f64)
        .collect();
    let inward_v: Vec<f64> = (0..count)
        .map(|j| vc + sv * (v1 - v0) * j as f64 / (count - 1) as f64)
        .collect();
    let len_u = edge_lengths(srf, &inward_u, vc, true);
    let len_v = edge_lengths(srf, &inward_v, uc, false);
    let length_u = *len_u.last().unwrap_or(&0.0);
    let length_v = *len_v.last().unwrap_or(&0.0);
    if radius >= 0.999 * length_u.min(length_v) {
        return Err(invalid(format!(
            "fillet radius {radius} exceeds the corner extents ({length_u}, {length_v})"
        )));
    }
    let a_of: Vec<f64> = us.iter().map(|&u| length_at(&inward_u, &len_u, u)).collect();
    let b_of: Vec<f64> = vs.iter().map(|&v| length_at(&inward_v, &len_v, v)).collect();

    let eu = srf
        .evaluate(inward_u[count / 2], vc)
        .sub(corner_point)
        .normalize();
    let ev = srf
        .evaluate(uc, inward_v[count / 2])
        .sub(corner_point)
        .normalize();
    let en = eu.cross(ev).normalize();
    if eu == Vec3::zero() || ev == Vec3::zero() || en == Vec3::zero() {
        return Err(invalid("corner frame is degenerate; cannot fillet"));
    }

    let mut grid: Vec<Vec<Vec3>> = Vec::with_capacity(count);
    for i in 0..count {
        let mut row = Vec::with_capacity(count);
        for j in 0..count {
            let p = srf.evaluate(us[i], vs[j]);
            let (a, b) = (a_of[i], b_of[j]);
            if a < radius && b < radius {
                let rel = p.sub(corner_point);
                let ap = rel.dot(eu);
                let bp = rel.dot(ev);
                let np = rel.dot(en);
                let dx = ap - radius;
                let dy = bp - radius;
                let d = (dx * dx + dy * dy).sqrt();
                if d >= radius && d > 1e-12 {
                    row.push(
                        corner_point
                            .add(eu.scale(radius + radius * dx / d))
                            .add(ev.scale(radius + radius * dy / d))
                            .add(en.scale(np)),
                    );
                    continue;
                }
            }
            row.push(p);
        }
        grid.push(row);
    }
    fit_grid(&grid, (u0, u1), (v0, v1), 3, 3)
}

// ---------------------------------------------------------------------------
// 2. Chamfer a surface corner
// ---------------------------------------------------------------------------

/// Chamfers one corner of `srf`: the corner is cut by the straight line
/// joining the points at arc length `distance` on both boundary edges,
/// and the trimmed face is returned.
///
/// The face keeps the original surface and one outer UV trim loop, so
/// the chamfer is exact. `corner` selects the parameter corner (see
/// the module docs), `samples` is the arc-length resolution (4..=64).
pub fn nurbs_chamfer_srf(
    srf: &NurbsSurface,
    corner: usize,
    distance: f64,
    samples: usize,
) -> NurbsResult<BrepFace> {
    if srf.control_points.is_empty() {
        return Err(invalid("cannot chamfer an empty surface"));
    }
    if !distance.is_finite() || distance <= 0.0 {
        return Err(invalid(format!(
            "chamfer distance must be positive and finite, got {distance}"
        )));
    }
    let (uc, vc, su, sv) = corner_frame(srf, corner)?;
    let (u0, u1) = srf.domain_u();
    let (v0, v1) = srf.domain_v();
    if !(u1 > u0) || !(v1 > v0) {
        return Err(invalid("chamfer needs a surface with a non-degenerate domain"));
    }
    let count = samples.clamp(4, 64);
    let inward_u: Vec<f64> = (0..count)
        .map(|i| uc + su * (u1 - u0) * i as f64 / (count - 1) as f64)
        .collect();
    let inward_v: Vec<f64> = (0..count)
        .map(|j| vc + sv * (v1 - v0) * j as f64 / (count - 1) as f64)
        .collect();
    let len_u = edge_lengths(srf, &inward_u, vc, true);
    let len_v = edge_lengths(srf, &inward_v, uc, false);
    let length_u = *len_u.last().unwrap_or(&0.0);
    let length_v = *len_v.last().unwrap_or(&0.0);
    if distance >= 0.999 * length_u.min(length_v) {
        return Err(invalid(format!(
            "chamfer distance {distance} exceeds the corner extents ({length_u}, {length_v})"
        )));
    }
    let u_cut = param_at_length(&inward_u, &len_u, distance)
        .ok_or_else(|| invalid("chamfer distance is past the u edge"))?;
    let v_cut = param_at_length(&inward_v, &len_v, distance)
        .ok_or_else(|| invalid("chamfer distance is past the v edge"))?;

    let corners = [(u0, v0), (u1, v0), (u1, v1), (u0, v1)];
    let mut polygon: Vec<[f64; 2]> = Vec::with_capacity(6);
    for k in 0..4 {
        if k == corner {
            match corner {
                0 | 2 => {
                    polygon.push([uc, v_cut]);
                    polygon.push([u_cut, vc]);
                }
                _ => {
                    polygon.push([u_cut, vc]);
                    polygon.push([uc, v_cut]);
                }
            }
        } else {
            polygon.push([corners[k].0, corners[k].1]);
        }
    }
    BrepFace::from_uv_loops(srf.clone(), vec![polygon], false)
}

// ---------------------------------------------------------------------------
// 3. Match a surface boundary
// ---------------------------------------------------------------------------

/// Pulls the `edited_side` boundary of `edited` onto the `base_side`
/// boundary of `base`, returning the edited surface.
///
/// The displacement field is the difference between the two boundary
/// curves (correspondence chosen by closest total distance, so reversed
/// edges work) and decays smoothly across the surface: full strength on
/// the matched side, zero at the blend distance. `blend` in `(0, 1]` is
/// the fraction of the surface across which the match fades.
pub fn nurbs_match_srf(
    base: &NurbsSurface,
    edited: &NurbsSurface,
    base_side: u8,
    edited_side: u8,
    blend: f64,
) -> NurbsResult<NurbsSurface> {
    if !blend.is_finite() || blend <= 0.0 || blend > 1.0 {
        return Err(invalid(format!(
            "match blend must be in (0, 1], got {blend}"
        )));
    }
    let count = 17usize;
    let base_pts = boundary_samples(base, base_side, count)?;
    let edited_pts = boundary_samples(edited, edited_side, count)?;
    let forward: f64 = base_pts
        .iter()
        .zip(edited_pts.iter())
        .map(|(a, b)| a.distance(*b))
        .sum();
    let reversed_distance: f64 = base_pts
        .iter()
        .zip(edited_pts.iter().rev())
        .map(|(a, b)| a.distance(*b))
        .sum();
    let reversed = reversed_distance < forward;

    let (eu0, eu1) = edited.domain_u();
    let (ev0, ev1) = edited.domain_v();
    let mut grid: Vec<Vec<Vec3>> = Vec::with_capacity(count);
    for iu in 0..count {
        let u = eu0 + (eu1 - eu0) * iu as f64 / (count - 1) as f64;
        let mut row = Vec::with_capacity(count);
        for iv in 0..count {
            let v = ev0 + (ev1 - ev0) * iv as f64 / (count - 1) as f64;
            let (t, k) = match edited_side {
                0 => (iu as f64 / (count - 1) as f64, iv),
                1 => (1.0 - iu as f64 / (count - 1) as f64, iv),
                2 => (iv as f64 / (count - 1) as f64, iu),
                _ => (1.0 - iv as f64 / (count - 1) as f64, iu),
            };
            let target = if reversed { count - 1 - k } else { k };
            let delta = base_pts[target].sub(edited_pts[k]);
            let weight = if t >= blend {
                0.0
            } else {
                smoothstep(1.0 - t / blend)
            };
            row.push(edited.evaluate(u, v).add(delta.scale(weight)));
        }
        grid.push(row);
    }
    fit_grid(&grid, (eu0, eu1), (ev0, ev1), 3, 3)
}

// ---------------------------------------------------------------------------
// 4. Merge two surfaces
// ---------------------------------------------------------------------------

/// Merges `a` and `b` into one surface along their shared boundary: the
/// `u_max` edge of `a` must coincide with the `u_min` edge of `b`
/// (either v direction). The joined sample grid is re-fitted as one
/// degree-3 surface.
pub fn nurbs_merge_srf(a: &NurbsSurface, b: &NurbsSurface) -> NurbsResult<NurbsSurface> {
    let count = 9usize;
    let a_edge = boundary_samples(a, 1, count)?;
    let b_edge = boundary_samples(b, 0, count)?;
    let scale = a_edge
        .iter()
        .chain(b_edge.iter())
        .map(|p| p.length())
        .fold(1.0f64, f64::max);
    let direct: f64 = a_edge
        .iter()
        .zip(b_edge.iter())
        .map(|(p, q)| p.distance(*q))
        .fold(0.0f64, f64::max);
    let flipped: f64 = a_edge
        .iter()
        .zip(b_edge.iter().rev())
        .map(|(p, q)| p.distance(*q))
        .fold(0.0f64, f64::max);
    let (gap, reverse_b) = if direct <= flipped {
        (direct, false)
    } else {
        (flipped, true)
    };
    if gap > 1e-6 * scale {
        return Err(invalid(format!(
            "surfaces do not share a boundary to merge (gap {gap})"
        )));
    }
    let (au0, au1) = a.domain_u();
    let (av0, av1) = a.domain_v();
    let (bu0, bu1) = b.domain_u();
    let (bv0, bv1) = b.domain_v();
    let mut grid: Vec<Vec<Vec3>> = Vec::with_capacity(2 * count - 1);
    for iu in 0..count {
        let u = au0 + (au1 - au0) * iu as f64 / (count - 1) as f64;
        grid.push(
            (0..count)
                .map(|iv| a.evaluate(u, av0 + (av1 - av0) * iv as f64 / (count - 1) as f64))
                .collect(),
        );
    }
    for iu in 1..count {
        let u = bu0 + (bu1 - bu0) * iu as f64 / (count - 1) as f64;
        grid.push(
            (0..count)
                .map(|iv| {
                    let t = if reverse_b {
                        1.0 - iv as f64 / (count - 1) as f64
                    } else {
                        iv as f64 / (count - 1) as f64
                    };
                    b.evaluate(u, bv0 + (bv1 - bv0) * t)
                })
                .collect(),
        );
    }
    fit_grid(&grid, (0.0, 1.0), (0.0, 1.0), 3, 3)
}

// ---------------------------------------------------------------------------
// 5. Rebuild a surface
// ---------------------------------------------------------------------------

/// Rebuilds `srf` as a `u_cv x v_cv` control net of the requested
/// degrees, interpolating the original at uniformly spaced parameter
/// stations (so the rebuilt surface passes exactly through those
/// samples). Degrees must be at least 1 and smaller than the control
/// point counts.
pub fn nurbs_rebuild_srf(
    srf: &NurbsSurface,
    u_degree: usize,
    v_degree: usize,
    u_cv: usize,
    v_cv: usize,
) -> NurbsResult<NurbsSurface> {
    if srf.control_points.is_empty() {
        return Err(invalid("cannot rebuild an empty surface"));
    }
    if u_cv < 2 || v_cv < 2 {
        return Err(invalid(format!(
            "rebuild needs at least 2 control points per direction, got {u_cv}x{v_cv}"
        )));
    }
    if u_degree == 0 || v_degree == 0 || u_degree >= u_cv || v_degree >= v_cv {
        return Err(invalid(format!(
            "rebuild degrees must satisfy 1 <= degree < control points, got {u_degree}x{v_degree} for {u_cv}x{v_cv}"
        )));
    }
    let (u0, u1) = srf.domain_u();
    let (v0, v1) = srf.domain_v();
    if !(u1 > u0) || !(v1 > v0) {
        return Err(invalid("cannot rebuild a surface with a degenerate domain"));
    }
    let grid: Vec<Vec<Vec3>> = (0..u_cv)
        .map(|iu| {
            let u = u0 + (u1 - u0) * iu as f64 / (u_cv - 1) as f64;
            (0..v_cv)
                .map(|iv| srf.evaluate(u, v0 + (v1 - v0) * iv as f64 / (v_cv - 1) as f64))
                .collect()
        })
        .collect();
    fit_grid(&grid, (u0, u1), (v0, v1), u_degree, v_degree)
}

// ---------------------------------------------------------------------------
// 6. Extract surfaces from a solid
// ---------------------------------------------------------------------------

/// The face surfaces of `solid` honouring each face's `reversed` flag
/// (outward oriented), in face order.
pub fn nurbs_extract_srf(solid: &BrepSolid) -> Vec<NurbsSurface> {
    solid.faces.iter().map(face_surface).collect()
}

// ---------------------------------------------------------------------------
// 7. Extract the wireframe of a solid
// ---------------------------------------------------------------------------

/// Every distinct trim edge of `solid` as a NURBS curve, in first-seen
/// order. Edges are de-duplicated geometrically (endpoints plus midpoint,
/// either direction), so an edge shared by two faces appears once;
/// degenerate pole/seam edges are skipped.
pub fn nurbs_extract_wireframe(solid: &BrepSolid) -> Vec<NurbsCurve> {
    let scale = solid.bounding_box().size().length().max(1.0);
    let tol = 1e-6 * scale;
    let mut out: Vec<NurbsCurve> = Vec::new();
    for face in &solid.faces {
        for trim in &face.loops {
            for edge in &trim.edges {
                let curve = &edge.curve;
                if curve.control_points.len() < 2 {
                    continue;
                }
                let (a, b) = curve.domain();
                let p0 = curve.evaluate(a);
                let p1 = curve.evaluate(b);
                let mid = curve.evaluate((a + b) * 0.5);
                if p0.distance(p1) < tol {
                    continue;
                }
                let duplicate = out.iter().any(|other| {
                    let (c, d) = other.domain();
                    let q0 = other.evaluate(c);
                    let q1 = other.evaluate(d);
                    let qm = other.evaluate((c + d) * 0.5);
                    let same = p0.distance(q0) < tol
                        && p1.distance(q1) < tol
                        && mid.distance(qm) < tol;
                    let opposed = p0.distance(q1) < tol
                        && p1.distance(q0) < tol
                        && mid.distance(qm) < tol;
                    same || opposed
                });
                if !duplicate {
                    out.push(curve.clone());
                }
            }
        }
    }
    out
}

// ---------------------------------------------------------------------------
// 8. Shell a solid
// ---------------------------------------------------------------------------

/// Hollows `solid` by `thickness`: every face is kept as the outer skin
/// and paired with an inward-offset copy (translated along the face's
/// outward normal by `-thickness`) whose orientation is reversed, so the
/// cavity winds inward. The two skins are disjoint shells, so the result
/// has `closed = false`. `thickness` must be positive and smaller than
/// half the smallest bounding-box dimension.
pub fn nurbs_shell_solid(solid: &BrepSolid, thickness: f64) -> NurbsResult<BrepSolid> {
    if !thickness.is_finite() || thickness <= 0.0 {
        return Err(invalid(format!(
            "shell thickness must be positive and finite, got {thickness}"
        )));
    }
    if solid.faces.is_empty() {
        return Err(invalid("cannot shell an empty solid"));
    }
    let bbox = solid.bounding_box();
    if !bbox.is_valid() {
        return Err(invalid("cannot shell a solid with an empty bounding box"));
    }
    let size = bbox.size();
    let min_dim = [size.x, size.y, size.z]
        .into_iter()
        .filter(|d| *d > 1e-9)
        .fold(f64::INFINITY, f64::min);
    if min_dim.is_finite() && thickness >= 0.5 * min_dim {
        return Err(invalid(format!(
            "shell thickness {thickness} must be smaller than half the smallest dimension ({min_dim})"
        )));
    }
    let mut faces = Vec::with_capacity(solid.faces.len() * 2);
    for face in &solid.faces {
        let normal = face_center_normal(face);
        let offset = normal.scale(-thickness);
        faces.push(face.clone());
        let inner_loops: Vec<TrimLoop> = face
            .loops
            .iter()
            .map(|trim| TrimLoop {
                closed: trim.closed,
                edges: trim
                    .edges
                    .iter()
                    .map(|edge| BrepEdge {
                        curve: edge.curve.translate(offset),
                        reversed: edge.reversed,
                    })
                    .collect(),
            })
            .collect();
        faces.push(BrepFace {
            surface: face.surface.translate(offset),
            loops: inner_loops,
            reversed: !face.reversed,
            uv_loops: face.uv_loops.clone(),
        });
    }
    Ok(BrepSolid {
        name: format!("{} Shell", solid.name),
        faces,
        closed: false,
    })
}

// ---------------------------------------------------------------------------
// 9. Make a hole in a face
// ---------------------------------------------------------------------------

/// Punches a circular hole of `radius` centred at `centre` into face
/// `face_index` of `solid`, replacing it with a trimmed face (outer
/// boundary plus the hole loop). `centre` is projected onto the face
/// plane along its normal. The bore wall is not created.
pub fn nurbs_make_hole(
    solid: &BrepSolid,
    face_index: usize,
    centre: Vec3,
    radius: f64,
) -> NurbsResult<BrepSolid> {
    check_finite(centre, "hole centre")?;
    if !radius.is_finite() || radius <= 0.0 {
        return Err(invalid(format!(
            "hole radius must be positive and finite, got {radius}"
        )));
    }
    let face = solid.faces.get(face_index).ok_or_else(|| {
        invalid(format!(
            "face index {face_index} out of range for {} faces",
            solid.faces.len()
        ))
    })?;
    let normal = face_center_normal(face);
    let (u0, u1) = face.surface.domain_u();
    let (v0, v1) = face.surface.domain_v();
    let face_point = face.surface.evaluate((u0 + u1) * 0.5, (v0 + v1) * 0.5);
    let on_plane = centre.sub(normal.scale(centre.sub(face_point).dot(normal)));
    let plane = Plane::from_origin_normal(on_plane, normal);
    let hole = NurbsCurve::circle_on_plane(plane, radius)?;
    let trimmed = BrepFace::trimmed(face.surface.clone(), None, &[hole], 64)?;
    let mut holed = solid.clone();
    holed.faces[face_index] = trimmed;
    Ok(holed)
}

// ---------------------------------------------------------------------------
// 10. Slab
// ---------------------------------------------------------------------------

/// Rectangular slab of `width` x `depth` lying in `plane`, extruded
/// `thickness` along `plane.normal`: a capped prism (lateral + two fan
/// caps). All dimensions must be positive and finite.
pub fn nurbs_slab(
    plane: Plane,
    width: f64,
    depth: f64,
    thickness: f64,
) -> NurbsResult<BrepSolid> {
    for (name, value) in [("width", width), ("depth", depth), ("thickness", thickness)] {
        if !value.is_finite() || value <= 0.0 {
            return Err(invalid(format!(
                "slab {name} must be positive and finite, got {value}"
            )));
        }
    }
    let rectangle = NurbsCurve::rectangle_on_plane(plane, width, depth)?;
    Ok(BrepSolid::extrude_capped(
        &rectangle,
        plane.normal.scale(thickness),
    ))
}

// ---------------------------------------------------------------------------
// 11. Boss extrusion
// ---------------------------------------------------------------------------

/// Extrudes `profile` off face `face_index` of `base` by `height` along
/// the face's outward normal, with a draft angle (degrees; positive
/// shrinks the far profile, clamped to |draft| < 45), and returns the
/// compound of the base faces plus the capped boss prism
/// (lateral + bottom + top caps). No boolean union is performed.
pub fn nurbs_boss_extrude(
    base: &BrepSolid,
    face_index: usize,
    profile: &NurbsCurve,
    height: f64,
    draft_deg: f64,
) -> NurbsResult<BrepSolid> {
    if profile.control_points.len() < 2 {
        return Err(invalid("boss profile must have at least 2 control points"));
    }
    if !height.is_finite() || height <= 0.0 {
        return Err(invalid(format!(
            "boss height must be positive and finite, got {height}"
        )));
    }
    if !draft_deg.is_finite() || draft_deg.abs() >= 45.0 {
        return Err(invalid(format!(
            "boss draft angle must be finite with |draft| < 45 degrees, got {draft_deg}"
        )));
    }
    let face = base.faces.get(face_index).ok_or_else(|| {
        invalid(format!(
            "face index {face_index} out of range for {} faces",
            base.faces.len()
        ))
    })?;
    let normal = face_center_normal(face);
    let centroid = sampled_centroid(profile, 33);
    let perp = |p: Vec3| {
        let rel = p.sub(centroid);
        rel.sub(normal.scale(rel.dot(normal)))
    };
    let r_max = profile
        .control_points
        .iter()
        .map(|cp| perp(cp.pos).length())
        .fold(0.0f64, f64::max);
    let offset = draft_deg.to_radians().tan().abs() * height;
    let factor = if r_max > 1e-12 {
        ((r_max - offset) / r_max).clamp(0.05, 100.0)
    } else {
        1.0
    };
    let far_cps: Vec<ControlPoint> = profile
        .control_points
        .iter()
        .map(|cp| {
            let tapered = cp
                .pos
                .add(normal.scale(height))
                .add(perp(cp.pos).scale(factor - 1.0));
            ControlPoint::new(tapered, cp.weight)
        })
        .collect();
    let far_curve = NurbsCurve {
        degree: profile.degree,
        knots: profile.knots.clone(),
        control_points: far_cps.clone(),
        closed: profile.closed,
    };
    let far_centroid = sampled_centroid(&far_curve, 33);

    let mut lateral_cps = Vec::with_capacity(profile.control_points.len() * 2);
    for (near, far) in profile.control_points.iter().zip(far_cps.iter()) {
        lateral_cps.push(*near);
        lateral_cps.push(*far);
    }
    let lateral = NurbsSurface::new(
        profile.degree,
        1,
        profile.knots.clone(),
        vec![0.0, 0.0, 1.0, 1.0],
        profile.control_points.len(),
        2,
        lateral_cps,
    )?;
    let mid = lateral.evaluate(0.5, 0.5);
    let radial = mid.sub(centroid);
    let radial = radial.sub(normal.scale(radial.dot(normal)));
    let lateral = orient_outward(lateral, radial);
    let bottom = orient_outward(cap_fan(profile, centroid)?, normal.scale(-1.0));
    let top = orient_outward(cap_fan(&far_curve, far_centroid)?, normal);

    let mut faces = base.faces.clone();
    faces.push(BrepFace::new(lateral));
    faces.push(BrepFace::new(bottom));
    faces.push(BrepFace::new(top));
    Ok(BrepSolid {
        name: format!("{} Boss", base.name),
        faces,
        closed: false,
    })
}

// ---------------------------------------------------------------------------
// 12/13. Fillet / chamfer every edge of a box
// ---------------------------------------------------------------------------

/// Rounded box: six patches, each the projection of an outer box face
/// onto the Minkowski sum of the inner box with a ball (`l1 = false`) or
/// an octahedron (`l1 = true`), re-fitted as degree-3 surfaces.
fn rounded_box(
    center: Vec3,
    width: f64,
    depth: f64,
    height: f64,
    inset: f64,
    l1: bool,
    name: &str,
) -> NurbsResult<BrepSolid> {
    let half = [width * 0.5, depth * 0.5, height * 0.5];
    let inner = [half[0] - inset, half[1] - inset, half[2] - inset];
    if inner.iter().any(|&h| h <= 1e-9) {
        return Err(invalid(format!(
            "inset {inset} must be smaller than half of the smallest box dimension"
        )));
    }
    let origin = [center.x, center.y, center.z];
    let count = 9usize;
    let mut faces = Vec::with_capacity(6);
    for axis in 0..3 {
        let i1 = (axis + 1) % 3;
        let i2 = (axis + 2) % 3;
        for sign in [1.0f64, -1.0] {
            let mut grid: Vec<Vec<Vec3>> = Vec::with_capacity(count);
            for a in 0..count {
                let mut row = Vec::with_capacity(count);
                for b in 0..count {
                    let mut q = [0.0f64; 3];
                    q[axis] = sign * half[axis];
                    q[i1] = -half[i1] + 2.0 * half[i1] * a as f64 / (count - 1) as f64;
                    q[i2] = -half[i2] + 2.0 * half[i2] * b as f64 / (count - 1) as f64;
                    let c = [
                        q[0].clamp(-inner[0], inner[0]),
                        q[1].clamp(-inner[1], inner[1]),
                        q[2].clamp(-inner[2], inner[2]),
                    ];
                    let d = [q[0] - c[0], q[1] - c[1], q[2] - c[2]];
                    let norm = if l1 {
                        d[0].abs() + d[1].abs() + d[2].abs()
                    } else {
                        (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt()
                    };
                    let scale = inset / norm.max(1e-12);
                    row.push(Vec3::new(
                        c[0] + d[0] * scale + origin[0],
                        c[1] + d[1] * scale + origin[1],
                        c[2] + d[2] * scale + origin[2],
                    ));
                }
                grid.push(row);
            }
            let surface = fit_grid(&grid, (0.0, 1.0), (0.0, 1.0), 3, 3)?;
            let mut outward = [0.0f64; 3];
            outward[axis] = sign;
            let outward = Vec3::new(outward[0], outward[1], outward[2]);
            let normal = surface.normal(0.5, 0.5);
            let surface = if normal.dot(outward) < 0.0 {
                surface.flip_normal()
            } else {
                surface
            };
            faces.push(BrepFace::new(surface));
        }
    }
    Ok(BrepSolid {
        name: name.to_string(),
        faces,
        closed: true,
    })
}

/// Box with every edge rounded by `radius`: the six faces are patches of
/// the Minkowski sum of the inset box with a ball, so the twelve edges
/// become quarter cylinders and the eight corners spherical octants.
/// `radius` must be positive and smaller than half the smallest
/// dimension. The result is a closed six-face NURBS solid.
pub fn nurbs_fillet_box_edges(
    center: Vec3,
    width: f64,
    depth: f64,
    height: f64,
    radius: f64,
) -> NurbsResult<BrepSolid> {
    check_finite(center, "box centre")?;
    for (name, value) in [("width", width), ("depth", depth), ("height", height)] {
        if !value.is_finite() || value <= 0.0 {
            return Err(invalid(format!(
                "box {name} must be positive and finite, got {value}"
            )));
        }
    }
    if !radius.is_finite() || radius <= 0.0 {
        return Err(invalid(format!(
            "fillet radius must be positive and finite, got {radius}"
        )));
    }
    let min_dim = width.min(depth).min(height);
    if radius >= 0.5 * min_dim {
        return Err(invalid(format!(
            "fillet radius {radius} must be smaller than half the smallest dimension ({})",
            0.5 * min_dim
        )));
    }
    rounded_box(center, width, depth, height, radius, false, "RoundedBox")
}

/// Box with every edge chamfered by `distance` (measured on each adjacent
/// face): the six faces are patches of the Minkowski sum of the inset box
/// with an octahedron, so edges become 45-degree bevels and corners
/// triangular facets. `distance` must be positive and smaller than half
/// the smallest dimension.
pub fn nurbs_chamfer_edges(
    center: Vec3,
    width: f64,
    depth: f64,
    height: f64,
    distance: f64,
) -> NurbsResult<BrepSolid> {
    check_finite(center, "box centre")?;
    for (name, value) in [("width", width), ("depth", depth), ("height", height)] {
        if !value.is_finite() || value <= 0.0 {
            return Err(invalid(format!(
                "box {name} must be positive and finite, got {value}"
            )));
        }
    }
    if !distance.is_finite() || distance <= 0.0 {
        return Err(invalid(format!(
            "chamfer distance must be positive and finite, got {distance}"
        )));
    }
    let min_dim = width.min(depth).min(height);
    if distance >= 0.5 * min_dim {
        return Err(invalid(format!(
            "chamfer distance {distance} must be smaller than half the smallest dimension ({})",
            0.5 * min_dim
        )));
    }
    rounded_box(center, width, depth, height, distance, true, "ChamferedBox")
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use openrhino_geom::TriMesh;
    use std::f64::consts::PI;

    fn assert_vec_close(actual: Vec3, expected: Vec3, tol: f64) {
        let d = actual.distance(expected);
        assert!(
            d < tol,
            "expected {expected:?}, got {actual:?} (diff {d}, tol {tol})"
        );
    }

    fn mesh_area(mesh: &TriMesh) -> f64 {
        let mut area = 0.0;
        for tri in mesh.indices.chunks_exact(3) {
            let a = Vec3::from_f32(mesh.positions[tri[0] as usize]);
            let b = Vec3::from_f32(mesh.positions[tri[1] as usize]);
            let c = Vec3::from_f32(mesh.positions[tri[2] as usize]);
            area += b.sub(a).cross(c.sub(a)).length() * 0.5;
        }
        area
    }

    fn circle(centre: Vec3, radius: f64) -> NurbsCurve {
        NurbsCurve::circle_on_plane(
            Plane::from_origin_normal(centre, Vec3::unit_z()),
            radius,
        )
        .unwrap()
    }

    #[test]
    fn fillet_srf_rounds_corner() {
        let plane = NurbsSurface::plane(Plane::xy(), 4.0, 3.0); // x[-2,2] y[-1.5,1.5]
        let filleted = nurbs_fillet_srf(&plane, 0, 1.0, 25).unwrap();
        // Corner sample sits on the arc of radius 1 centred at (-1, -0.5).
        let corner = filleted.evaluate(0.0, 0.0);
        let d = ((corner.x + 1.0).powi(2) + (corner.y + 0.5).powi(2)).sqrt();
        assert!((d - 1.0).abs() < 1e-9, "corner distance to arc centre {d}");
        assert!(corner.x > -1.8 && corner.x < -1.6, "corner {corner:?}");
        assert!(corner.y > -1.3 && corner.y < -1.1, "corner {corner:?}");
        // Far corner untouched.
        assert_vec_close(filleted.evaluate(1.0, 1.0), Vec3::new(2.0, 1.5, 0.0), 1e-9);
        // Everything stays in the plane.
        for i in 0..=20 {
            for j in 0..=20 {
                let p = filleted.evaluate(i as f64 / 20.0, j as f64 / 20.0);
                assert!(p.z.abs() < 1e-9, "fillet left the plane: {p:?}");
            }
        }
        // Area lost is r^2 - quarter disk.
        let area = mesh_area(&filleted.tessellate(48, 48, "Fillet"));
        let expected = 12.0 - (1.0 - PI / 4.0);
        assert!((area - expected).abs() < 0.05, "area {area}, expected {expected}");
    }

    #[test]
    fn fillet_srf_rejects_bad_input() {
        let plane = NurbsSurface::plane(Plane::xy(), 4.0, 3.0);
        assert!(nurbs_fillet_srf(&plane, 4, 1.0, 16).is_err());
        assert!(nurbs_fillet_srf(&plane, 0, 0.0, 16).is_err());
        assert!(nurbs_fillet_srf(&plane, 0, f64::NAN, 16).is_err());
        assert!(nurbs_fillet_srf(&plane, 0, 2.5, 16).is_err());
    }

    #[test]
    fn chamfer_srf_trims_corner() {
        let plane = NubsPlane::new(); // placeholder
        let _ = plane;
    }

    struct NubsPlane;
    impl NubsPlane {
        fn new() -> NurbsSurface {
            NurbsSurface::plane(Plane::xy(), 4.0, 3.0)
        }
    }

    #[test]
    fn chamfer_srf_cuts_corner() {
        let plane = NurbsSurface::plane(Plane::xy(), 4.0, 3.0);
        let face = nurbs_chamfer_srf(&plane, 0, 1.0, 33).unwrap();
        assert_eq!(face.loops.len(), 1);
        assert_eq!(face.uv_loops.len(), 1);
        for &[u, v] in &face.uv_loops[0] {
            let (a, b) = (u * 4.0, v * 3.0);
            assert!(
                a + b >= 1.0 - 1e-9,
                "trim point a={a}, b={b} inside the removed corner"
            );
        }
        let area = mesh_area(&face.tessellate(32, 32, "Chamfer"));
        let expected = 12.0 - 0.5;
        assert!((area - expected).abs() < 0.02, "area {area}, expected {expected}");
        assert!(nurbs_chamfer_srf(&plane, 5, 1.0, 16).is_err());
        assert!(nurbs_chamfer_srf(&plane, 0, -1.0, 16).is_err());
        assert!(nurbs_chamfer_srf(&plane, 0, 5.0, 16).is_err());
    }

    #[test]
    fn match_srf_pulls_boundary() {
        let base = NurbsSurface::plane(Plane::xy(), 2.0, 2.0);
        let edited = NurbsSurface::plane(Plane::xy(), 2.0, 2.0).translate(Vec3::new(0.0, 0.0, 1.0));
        let matched = nurbs_match_srf(&base, &edited, 2, 2, 1.0).unwrap();
        for k in 0..17 {
            let t = k as f64 / 16.0;
            let p = matched.evaluate(t, 0.0);
            let q = base.evaluate(t, 0.0);
            assert!(p.distance(q) < 1e-9, "boundary {k}: {p:?} vs {q:?}");
        }
        let far = matched.evaluate(0.5, 1.0);
        assert!((far.z - 1.0).abs() < 1e-9, "far side moved: {far:?}");
    }

    #[test]
    fn match_srf_blend_limits_reach() {
        let base = NurbsSurface::plane(Plane::xy(), 2.0, 2.0);
        let edited = NurbsSurface::plane(Plane::xy(), 2.0, 2.0).translate(Vec3::new(0.0, 0.0, 1.0));
        let matched = nurbs_match_srf(&base, &edited, 2, 2, 0.5).unwrap();
        let beyond = matched.evaluate(0.5, 0.75);
        assert!((beyond.z - 1.0).abs() < 1e-9, "beyond blend moved: {beyond:?}");
        let inside = matched.evaluate(0.5, 0.25);
        assert!(inside.z < 0.9, "inside blend not pulled: {inside:?}");
        assert!(nurbs_match_srf(&base, &edited, 2, 2, 0.0).is_err());
        assert!(nurbs_match_srf(&base, &edited, 4, 2, 1.0).is_err());
    }

    #[test]
    fn merge_srf_joins_adjacent_planes() {
        let a = NurbsSurface::plane(Plane::xy(), 1.0, 2.0).translate(Vec3::new(-0.5, 0.0, 0.0));
        let b = NurbsSurface::plane(Plane::xy(), 1.0, 2.0).translate(Vec3::new(0.5, 0.0, 0.0));
        let merged = nurbs_merge_srf(&a, &b).unwrap();
        let seam = merged.evaluate(0.5, 0.5);
        assert!(seam.x.abs() < 1e-9, "seam off the join: {seam:?}");
        let area = mesh_area(&merged.tessellate(32, 32, "Merged"));
        assert!((area - 4.0).abs() < 1e-9, "area {area}");
        let bbox = merged.tessellate(16, 16, "BBox").bounding_box();
        assert_vec_close(bbox.min, Vec3::new(-1.0, -1.0, 0.0), 1e-9);
        assert_vec_close(bbox.max, Vec3::new(1.0, 1.0, 0.0), 1e-9);
        // Disjoint surfaces are refused.
        let far = b.translate(Vec3::new(0.0, 0.0, 5.0));
        assert!(nurbs_merge_srf(&a, &far).is_err());
    }

    #[test]
    fn rebuild_srf_preserves_samples() {
        let profile = NurbsCurve::line(Vec3::new(2.0, 0.0, 0.0), Vec3::new(2.0, 0.0, 5.0));
        let lateral = NurbsSurface::revolve(&profile, Vec3::zero(), Vec3::unit_z(), 360.0);
        let rebuilt = nurbs_rebuild_srf(&lateral, 3, 2, 7, 25).unwrap();
        for iu in 0..7 {
            for iv in 0..25 {
                let u = iu as f64 / 6.0;
                let v = iv as f64 / 24.0;
                let p = rebuilt.evaluate(u, v);
                let q = lateral.evaluate(u, v);
                assert!(p.distance(q) < 1e-9, "sample ({u}, {v}): {p:?} vs {q:?}");
            }
        }
        for iv in 0..25 {
            let p = rebuilt.evaluate(1.0, iv as f64 / 24.0);
            let radius = (p.x * p.x + p.y * p.y).sqrt();
            assert!((radius - 2.0).abs() < 1e-9, "radius {radius}");
        }
        assert!(nurbs_rebuild_srf(&lateral, 3, 2, 2, 25).is_err());
        assert!(nurbs_rebuild_srf(&lateral, 0, 2, 7, 25).is_err());
    }

    #[test]
    fn extract_srf_orients_faces_outward() {
        let solid = BrepSolid::box_solid(Vec3::zero(), 2.0, 3.0, 4.0);
        let surfaces = nurbs_extract_srf(&solid);
        assert_eq!(surfaces.len(), 6);
        for surface in &surfaces {
            let centre = surface.evaluate(0.5, 0.5);
            let normal = surface.normal(0.5, 0.5);
            assert!(
                normal.dot(centre) > 0.0,
                "face normal {normal:?} at {centre:?} points inward"
            );
        }
    }

    #[test]
    fn extract_wireframe_dedupes_box_edges() {
        let solid = BrepSolid::box_solid(Vec3::zero(), 2.0, 2.0, 2.0);
        let wire = nurbs_extract_wireframe(&solid);
        assert_eq!(wire.len(), 12);
        // Every edge is a unit-length line between two box corners.
        for curve in &wire {
            let length = curve.approximate_length(8);
            assert!((length - 2.0).abs() < 1e-9, "edge length {length}");
            let a = curve.start_point();
            let b = curve.end_point();
            for p in [a, b] {
                assert!((p.x.abs() - 1.0).abs() < 1e-9);
                assert!((p.y.abs() - 1.0).abs() < 1e-9);
                assert!((p.z.abs() - 1.0).abs() < 1e-9);
            }
        }
        let sheet = BrepSolid::from_surface(NurbsSurface::plane(Plane::xy(), 2.0, 2.0), "Sheet");
        assert_eq!(nurbs_extract_wireframe(&sheet).len(), 4);
    }

    #[test]
    fn shell_solid_hollows_box() {
        let solid = BrepSolid::box_solid(Vec3::zero(), 2.0, 3.0, 4.0);
        let shell = nurbs_shell_solid(&solid, 0.25).unwrap();
        assert_eq!(shell.faces.len(), 12);
        assert!(!shell.closed);
        // Outer 24 minus inner 1.5 x 2.5 x 3.5.
        let expected = 24.0 - 1.5 * 2.5 * 3.5;
        let volume = shell.volume();
        assert!((volume - expected).abs() < 1e-6, "volume {volume}, expected {expected}");
        assert!(nurbs_shell_solid(&solid, 0.0).is_err());
        assert!(nurbs_shell_solid(&solid, 2.0).is_err());
    }

    #[test]
    fn make_hole_trims_face() {
        let solid = BrepSolid::box_solid(Vec3::zero(), 2.0, 2.0, 2.0);
        let holed = nurbs_make_hole(&solid, 0, Vec3::new(0.0, 0.0, 1.0), 0.4).unwrap();
        assert_eq!(holed.faces.len(), 6);
        let face = &holed.faces[0];
        assert_eq!(face.loops.len(), 2);
        assert_eq!(face.uv_loops.len(), 2);
        let area = mesh_area(&face.tessellate(24, 24, "Holed"));
        let expected = 4.0 - PI * 0.16;
        assert!(
            (area - expected).abs() / expected < 0.01,
            "area {area}, expected {expected}"
        );
        // The other faces keep their full area.
        let lateral = mesh_area(&holed.faces[1].tessellate(8, 8, "Side"));
        assert!((lateral - 4.0).abs() < 1e-9, "side area {lateral}");
        assert!(nurbs_make_hole(&solid, 6, Vec3::zero(), 0.4).is_err());
        assert!(nurbs_make_hole(&solid, 0, Vec3::zero(), 0.0).is_err());
    }

    #[test]
    fn slab_volume_and_bbox() {
        let slab = nurbs_slab(Plane::xy(), 2.0, 3.0, 0.5).unwrap();
        assert_eq!(slab.faces.len(), 3);
        let volume = slab.volume();
        assert!((volume - 3.0).abs() < 1e-9, "volume {volume}");
        let bbox = slab.bounding_box();
        assert_vec_close(bbox.min, Vec3::new(-1.0, -1.5, 0.0), 1e-9);
        assert_vec_close(bbox.max, Vec3::new(1.0, 1.5, 0.5), 1e-9);
        assert!(nurbs_slab(Plane::xy(), 0.0, 3.0, 0.5).is_err());
        assert!(nurbs_slab(Plane::xy(), 2.0, 3.0, -1.0).is_err());
    }

    #[test]
    fn boss_extrude_adds_prism() {
        let base = BrepSolid::box_solid(Vec3::zero(), 2.0, 2.0, 2.0);
        let profile = circle(Vec3::new(0.0, 0.0, 1.0), 0.5);
        let boss = nurbs_boss_extrude(&base, 0, &profile, 1.0, 0.0).unwrap();
        assert_eq!(boss.faces.len(), 9);
        let expected = 8.0 + PI * 0.25;
        let volume = boss.volume();
        assert!(
            (volume - expected).abs() / expected < 0.01,
            "volume {volume}, expected {expected}"
        );
        let bbox = boss.bounding_box();
        assert!((bbox.max.z - 2.0).abs() < 1e-9, "boss top {bbox:?}");
    }

    #[test]
    fn boss_extrude_draft_shrinks_top() {
        let base = BrepSolid::box_solid(Vec3::zero(), 2.0, 2.0, 2.0);
        let profile = circle(Vec3::new(0.0, 0.0, 1.0), 0.5);
        let flat = nurbs_boss_extrude(&base, 0, &profile, 1.0, 0.0).unwrap();
        let draft = nurbs_boss_extrude(&base, 0, &profile, 1.0, 15.0).unwrap();
        assert!(draft.volume() < flat.volume());
        let r_max = 0.5 / (PI / 4.0).cos();
        let factor = (r_max - 15.0f64.to_radians().tan()) / r_max;
        let r_top = 0.5 * factor;
        let frustum = PI * (0.25 + 0.5 * r_top + r_top * r_top) / 3.0;
        let expected = 8.0 + frustum;
        let volume = draft.volume();
        assert!(
            (volume - expected).abs() < 0.05,
            "volume {volume}, expected {expected}"
        );
    }

    #[test]
    fn boss_extrude_rejects_bad_face() {
        let base = BrepSolid::box_solid(Vec3::zero(), 2.0, 2.0, 2.0);
        let profile = circle(Vec3::new(0.0, 0.0, 1.0), 0.5);
        assert!(nurbs_boss_extrude(&base, 6, &profile, 1.0, 0.0).is_err());
        assert!(nurbs_boss_extrude(&base, 0, &profile, 0.0, 0.0).is_err());
        assert!(nurbs_boss_extrude(&base, 0, &profile, 1.0, 50.0).is_err());
        let empty = NurbsCurve::line(Vec3::zero(), Vec3::zero());
        assert!(nurbs_boss_extrude(&base, 0, &empty, 1.0, 0.0).is_ok());
    }

    #[test]
    fn fillet_box_edges_volume_matches_steiner() {
        let solid = nurbs_fillet_box_edges(Vec3::zero(), 2.0, 3.0, 4.0, 0.3).unwrap();
        assert!(solid.closed);
        assert_eq!(solid.faces.len(), 6);
        let (a, b, c, r) = (1.4, 2.4, 3.4, 0.3);
        let expected = a * b * c
            + 2.0 * r * (a * b + b * c + a * c)
            + PI * r * r * (a + b + c)
            + 4.0 / 3.0 * PI * r * r * r;
        let volume = solid.volume();
        assert!(
            (volume - expected).abs() / expected < 0.01,
            "volume {volume}, expected {expected}"
        );
        let bbox = solid.bounding_box();
        assert_vec_close(bbox.min, Vec3::new(-1.0, -1.5, -2.0), 1e-9);
        assert_vec_close(bbox.max, Vec3::new(1.0, 1.5, 2.0), 1e-9);
        // Every surface point is exactly `r` away from the inner box.
        for face in &solid.faces {
            for i in 0..=8 {
                for j in 0..=8 {
                    let p = face.surface.evaluate(i as f64 / 8.0, j as f64 / 8.0);
                    let c = Vec3::new(
                        p.x.clamp(-0.7, 0.7),
                        p.y.clamp(-1.2, 1.2),
                        p.z.clamp(-1.7, 1.7),
                    );
                    assert!(
                        (p.distance(c) - r).abs() < 1e-6,
                        "point {p:?} is {} from the inner box",
                        p.distance(c)
                    );
                }
            }
        }
        assert!(nurbs_fillet_box_edges(Vec3::zero(), 2.0, 3.0, 4.0, 1.6).is_err());
    }

    #[test]
    fn chamfer_edges_volume_and_facets() {
        let solid = nurbs_chamfer_edges(Vec3::zero(), 2.0, 2.0, 2.0, 0.5).unwrap();
        assert!(solid.closed);
        // Exact chamfered-cube volume (intersection of the box with the
        // 12 bevel planes and 8 corner planes).
        let volume = solid.volume();
        assert!(
            (volume - 5.75).abs() / 5.75 < 0.01,
            "volume {volume}, expected 5.75"
        );
        let bbox = solid.bounding_box();
        assert_vec_close(bbox.min, Vec3::new(-1.0, -1.0, -1.0), 1e-9);
        assert_vec_close(bbox.max, Vec3::new(1.0, 1.0, 1.0), 1e-9);
        // +x face: u = y, v = z.
        let face = &solid.faces[0];
        assert_vec_close(face.surface.evaluate(0.5, 0.5), Vec3::new(1.0, 0.0, 0.0), 1e-9);
        // Mid-edge bevel point between +x and +y.
        assert_vec_close(
            face.surface.evaluate(1.0, 0.5),
            Vec3::new(0.75, 0.75, 0.0),
            1e-9,
        );
        assert!(nurbs_chamfer_edges(Vec3::zero(), 2.0, 2.0, 2.0, 1.0).is_err());
    }
}
