//! Wave R6-1c: Rhino 6.0 core NURBS surface & solid operations.
//!
//! Fifteen free functions built on the frozen `NurbsSurface` /
//! `NurbsCurve` / `BrepFace` / `BrepSolid` types: corner-point and
//! edge surfaces, tapered / to-point extrusions, rail revolve, point
//! grid patches, surface extension, trim utilities
//! (untrim / shrink), developable unrolling, and the primitive
//! solids ellipsoid, truncated cone, pyramid, tube and planar hole
//! capping.
//!
//! Side encoding for [`nurbs_extend_srf`] follows the surface
//! convention used elsewhere in this crate: `0 = u_min`,
//! `1 = u_max`, `2 = v_min`, `3 = v_max`.

use crate::basis::{basis_funs, clamped_uniform_knots, find_span};
use crate::brep::{BrepEdge, BrepFace, BrepSolid, TrimLoop};
use crate::curve::{ControlPoint, NurbsCurve};
use crate::surface::NurbsSurface;
use crate::{NurbsError, NurbsResult};
use openrhino_geom::{TriMesh, Vec3};
#[cfg(test)]
use openrhino_geom::Plane;
use std::f64::consts::{FRAC_PI_2, FRAC_PI_4};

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

fn check_curve(curve: &NurbsCurve, what: &str) -> NurbsResult<()> {
    if curve.control_points.is_empty() {
        return Err(invalid(format!("{what} must be non-empty")));
    }
    for cp in &curve.control_points {
        if !finite_vec(cp.pos) || !cp.weight.is_finite() || cp.weight <= 0.0 {
            return Err(invalid(format!(
                "{what} has a non-finite or non-positive-weight control point"
            )));
        }
    }
    Ok(())
}

fn cp(pos: Vec3) -> ControlPoint {
    ControlPoint::unweighted(pos)
}

fn cpw(pos: Vec3, weight: f64) -> ControlPoint {
    ControlPoint::new(pos, weight)
}

/// Bilinear (degree 1 x 1) patch through four corners.
/// `c00` at (u0,v0), `c01` at (u0,v1), `c10` at (u1,v0), `c11` at (u1,v1).
fn bilinear(c00: Vec3, c01: Vec3, c10: Vec3, c11: Vec3) -> NurbsResult<NurbsSurface> {
    NurbsSurface::new(
        1,
        1,
        vec![0.0, 0.0, 1.0, 1.0],
        vec![0.0, 0.0, 1.0, 1.0],
        2,
        2,
        vec![cp(c00), cp(c01), cp(c10), cp(c11)],
    )
}

/// Uniformly sampled points on a curve. Closed curves omit the
/// duplicated seam point (samples wrap over the domain).
fn sample_curve(curve: &NurbsCurve, count: usize) -> Vec<Vec3> {
    let count = count.max(2);
    let (a, b) = curve.domain();
    (0..count)
        .map(|i| {
            let t = if curve.closed {
                i as f64 / count as f64
            } else {
                i as f64 / (count - 1) as f64
            };
            curve.evaluate(a + (b - a) * t)
        })
        .collect()
}

fn curve_centroid(curve: &NurbsCurve) -> Vec3 {
    let pts = sample_curve(curve, 17);
    let mut sum = Vec3::zero();
    for p in &pts {
        sum = sum.add(*p);
    }
    sum.scale(1.0 / pts.len().max(1) as f64)
}

/// Average knot vector for interpolation at parameters `params`
/// (clamped ends, interior knots averaged over `degree` parameters).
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
/// `samples[iu][iv]` at uniform parameters over `u_range` x `v_range`.
/// Falls back to using the samples as the control net when an
/// interpolation system is singular.
fn interpolate_grid(
    samples: &[Vec<Vec3>],
    u_range: (f64, f64),
    v_range: (f64, f64),
) -> NurbsResult<NurbsSurface> {
    let num_u = samples.len();
    let num_v = samples.first().map(|r| r.len()).unwrap_or(0);
    if num_u < 2 || num_v < 2 || samples.iter().any(|r| r.len() != num_v) {
        return Err(invalid("sample grid must be at least 2x2 and rectangular"));
    }
    let degree_u = 3usize.min(num_u - 1).max(1);
    let degree_v = 3usize.min(num_v - 1).max(1);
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

    // Stage 1: solve along u for every v column -> x[iu][iv].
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
    // Stage 2: solve along v for every u row -> control net.
    let mut control_points: Vec<ControlPoint> = Vec::with_capacity(num_u * num_v);
    if ok {
        for iu in 0..num_u {
            match solve_linear(&matrix_v, &stage[iu]) {
                Some(solved) => {
                    for p in solved {
                        control_points.push(cp(p));
                    }
                }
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
            for p in row {
                control_points.push(cp(*p));
            }
        }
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

/// Orthonormal frame `(axis, e1, e2)` with `e2 = axis x e1`.
fn orthonormal_basis(axis_in: Vec3) -> (Vec3, Vec3, Vec3) {
    let axis = axis_in.normalize();
    let helper = if axis.dot(Vec3::unit_x()).abs() < 0.9 {
        Vec3::unit_x()
    } else {
        Vec3::unit_y()
    };
    let e1 = helper.cross(axis).normalize();
    let e1 = if e1 == Vec3::zero() {
        Vec3::unit_y()
    } else {
        e1
    };
    let e2 = axis.cross(e1);
    (axis, e1, e2)
}

/// Exact rational circle (9 control points) in the XY plane at `centre`.
fn circle_curve_xy(centre: Vec3, radius: f64) -> NurbsCurve {
    let cos45 = std::f64::consts::FRAC_1_SQRT_2;
    let mut control_points = Vec::with_capacity(9);
    for segment in 0..4 {
        let theta0 = segment as f64 * FRAC_PI_2;
        let mid = theta0 + FRAC_PI_4;
        let point = |theta: f64, scale: f64| {
            centre.add(Vec3::new(
                radius * scale * theta.cos(),
                radius * scale * theta.sin(),
                0.0,
            ))
        };
        control_points.push(cpw(point(theta0, 1.0), 1.0));
        control_points.push(cpw(point(mid, 1.0 / cos45), cos45));
    }
    control_points.push(cpw(
        centre.add(Vec3::new(radius, 0.0, 0.0)),
        1.0,
    ));
    NurbsCurve {
        degree: 2,
        knots: vec![0.0, 0.0, 0.0, 0.25, 0.25, 0.5, 0.5, 0.75, 0.75, 1.0, 1.0, 1.0],
        control_points,
        closed: true,
    }
}

/// Planar fan cap from `centre` to a closed profile in the plane
/// z = const: the v=0 row collapses to the centre, v=1 is the profile.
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

fn line_curve(a: Vec3, b: Vec3) -> NurbsCurve {
    NurbsCurve::line(a, b)
}

// ---------------------------------------------------------------------------
// 1. Corner-point surface
// ---------------------------------------------------------------------------

/// Rhino *SrfPt*: bilinear patch through three corner points, or four
/// when `p01` is given. Without `p01` the fourth corner completes the
/// parallelogram `p00 + (p11 - p10)`.
///
/// Corners: `p00` at (u0,v0), `p10` at (u1,v0), `p11` at (u1,v1),
/// `p01` at (u0,v1).
pub fn nurbs_srf_pt(
    p00: Vec3,
    p10: Vec3,
    p11: Vec3,
    p01: Option<Vec3>,
) -> NurbsResult<NurbsSurface> {
    check_finite(p00, "p00")?;
    check_finite(p10, "p10")?;
    check_finite(p11, "p11")?;
    let p01 = match p01 {
        Some(p) => {
            check_finite(p, "p01")?;
            p
        }
        None => p00.add(p11.sub(p10)),
    };
    bilinear(p00, p01, p10, p11)
}

// ---------------------------------------------------------------------------
// 2. Edge surface
// ---------------------------------------------------------------------------

fn curve_start(c: &NurbsCurve) -> Vec3 {
    c.start_point()
}

fn curve_end(c: &NurbsCurve) -> Vec3 {
    c.end_point()
}

/// Orders edges into a directed cycle by greedy endpoint chaining.
/// Returns `None` if the chain cannot be closed.
fn order_edge_cycle(edges: &[NurbsCurve]) -> Option<Vec<NurbsCurve>> {
    let n = edges.len();
    let mut used = vec![false; n];
    let mut chain: Vec<NurbsCurve> = vec![edges[0].clone()];
    used[0] = true;
    while chain.len() < n {
        let cur_end = curve_end(chain.last().unwrap());
        let mut best: Option<(usize, f64, bool)> = None;
        for (i, edge) in edges.iter().enumerate() {
            if used[i] {
                continue;
            }
            let d_start = cur_end.distance(curve_start(edge));
            let d_end = cur_end.distance(curve_end(edge));
            let (d, rev) = if d_start <= d_end {
                (d_start, false)
            } else {
                (d_end, true)
            };
            if best.is_none() || d < best.unwrap().1 {
                best = Some((i, d, rev));
            }
        }
        let (idx, _, rev) = best?;
        used[idx] = true;
        chain.push(if rev { edges[idx].reverse() } else { edges[idx].clone() });
    }
    let gap = curve_end(chain.last().unwrap()).distance(curve_start(&chain[0]));
    let scale = chain
        .iter()
        .flat_map(|c| [curve_start(c), curve_end(c)])
        .fold(0.0f64, |m, p| m.max(p.length()))
        .max(1.0);
    if gap > 1e-4 * scale + 1e-6 {
        return None;
    }
    Some(chain)
}

/// Rhino *EdgeSrf*: surface through 2, 3 or 4 boundary curves.
///
/// * 2 curves: ruled (lofted) surface between them, oriented so
///   corresponding ends meet.
/// * 4 curves: Coons patch through the four edges (input order and
///   directions do not matter; the edges are chained into a cycle).
/// * 3 curves: triangular patch — Coons patch with the edge opposite
///   the apex as base and a degenerate point edge at the apex.
pub fn nurbs_edge_srf(edges: &[NurbsCurve]) -> NurbsResult<NurbsSurface> {
    if !(2..=4).contains(&edges.len()) {
        return Err(invalid(format!(
            "nurbs_edge_srf requires 2, 3 or 4 boundary curves, got {}",
            edges.len()
        )));
    }
    for (i, edge) in edges.iter().enumerate() {
        check_curve(edge, &format!("boundary curve {i}"))?;
    }
    match edges.len() {
        2 => {
            let (a, b) = (&edges[0], &edges[1]);
            let direct = curve_start(a).distance(curve_start(b))
                + curve_end(a).distance(curve_end(b));
            let reversed = curve_start(a).distance(curve_end(b))
                + curve_end(a).distance(curve_start(b));
            let second = if reversed < direct {
                b.reverse()
            } else {
                b.clone()
            };
            let srf = NurbsSurface::loft(&[a.clone(), second]);
            if srf.control_points.is_empty() {
                return Err(invalid("ruled edge surface is empty"));
            }
            Ok(srf)
        }
        4 => {
            let chain = order_edge_cycle(edges)
                .ok_or_else(|| invalid("four boundary curves do not form a closed loop"))?;
            // c0 bottom L->R, c1 right B->T, c2 top R->L, c3 left T->B.
            let u0 = chain[0].clone();
            let u1 = chain[2].reverse();
            let v0 = chain[3].reverse();
            let v1 = chain[1].clone();
            Ok(NurbsSurface::coons_patch(&u0, &u1, &v0, &v1))
        }
        _ => {
            // 3 edges.
            let chain = order_edge_cycle(edges)
                .ok_or_else(|| invalid("three boundary curves do not form a closed loop"))?;
            // c0: apex->B, c1: base B->C, c2: C->apex.
            let apex = curve_start(&chain[0]);
            let degenerate = line_curve(apex, apex);
            let v0 = chain[0].reverse(); // B -> apex
            let v1 = chain[2].clone(); // C -> apex
            Ok(NurbsSurface::coons_patch(
                &chain[1],
                &degenerate,
                &v0,
                &v1,
            ))
        }
    }
}

// ---------------------------------------------------------------------------
// 3. Tapered extrusion
// ---------------------------------------------------------------------------

/// Extrudes `curve` along `dir` with a draft (taper) angle in degrees.
/// The far profile is the curve translated by `dir` and scaled in the
/// plane perpendicular to `dir` about the curve centroid by the
/// factor `(r_max - tan(angle) * |dir|) / r_max`, where `r_max` is the
/// largest perpendicular distance of a control point from the
/// centroid. A positive angle drafts inward (shrinks), a negative
/// angle expands. The result is the ruled surface between the two
/// profiles.
pub fn nurbs_extrude_crv_tapered(
    curve: &NurbsCurve,
    dir: Vec3,
    draft_angle_deg: f64,
) -> NurbsResult<NurbsSurface> {
    check_curve(curve, "extrusion curve")?;
    check_finite(dir, "extrusion direction")?;
    if !draft_angle_deg.is_finite() || draft_angle_deg.abs() >= 90.0 {
        return Err(invalid(format!(
            "draft angle must be finite with |angle| < 90 degrees, got {draft_angle_deg}"
        )));
    }
    let dir_len = dir.length();
    if dir_len < 1e-12 {
        return Err(invalid("extrusion direction must be non-zero"));
    }
    let axis = dir.normalize();
    let offset = draft_angle_deg.to_radians().tan() * dir_len;
    let centroid = curve_centroid(curve);
    let perp = |p: Vec3| -> Vec3 {
        let rel = p.sub(centroid);
        rel.sub(axis.scale(rel.dot(axis)))
    };
    let r_max = curve
        .control_points
        .iter()
        .map(|cp| perp(cp.pos).length())
        .fold(0.0f64, f64::max);
    let factor = if r_max > 1e-12 {
        ((r_max - offset) / r_max).clamp(0.0, 100.0)
    } else {
        1.0
    };
    let mut control_points = Vec::with_capacity(curve.control_points.len() * 2);
    for cp in &curve.control_points {
        control_points.push(*cp);
        let tapered = cp.pos.add(perp(cp.pos).scale(factor - 1.0)).add(dir);
        control_points.push(cpw(tapered, cp.weight));
    }
    NurbsSurface::new(
        curve.degree,
        1,
        curve.knots.clone(),
        vec![0.0, 0.0, 1.0, 1.0],
        curve.control_points.len(),
        2,
        control_points,
    )
}

// ---------------------------------------------------------------------------
// 4. Extrusion to a point
// ---------------------------------------------------------------------------

/// Ruled surface from `curve` to a single apex point (a generalized
/// cone / fan): v=0 is the curve, v=1 collapses to `apex`.
pub fn nurbs_extrude_crv_to_point(
    curve: &NurbsCurve,
    apex: Vec3,
) -> NurbsResult<NurbsSurface> {
    check_curve(curve, "extrusion curve")?;
    check_finite(apex, "apex")?;
    let mut control_points = Vec::with_capacity(curve.control_points.len() * 2);
    for cp in &curve.control_points {
        control_points.push(*cp);
        control_points.push(cpw(apex, cp.weight));
    }
    NurbsSurface::new(
        curve.degree,
        1,
        curve.knots.clone(),
        vec![0.0, 0.0, 1.0, 1.0],
        curve.control_points.len(),
        2,
        control_points,
    )
}

// ---------------------------------------------------------------------------
// 5. Rail revolve
// ---------------------------------------------------------------------------

/// Rhino *RailRevolve*: the `profile` is carried around `axis_origin` /
/// `axis_dir` while its reference point (the profile point nearest the
/// rail start) tracks the `rail`. At each rail station the profile is
/// rigidly rotated about the axis by the (unwrapped) change in the
/// rail point's angle around the axis and translated so the reference
/// point lands exactly on the rail point. The stations are lofted, so
/// the surface reproduces the profile at the rail start and the rail
/// itself as the locus of the reference point.
pub fn nurbs_rail_revolve(
    profile: &NurbsCurve,
    rail: &NurbsCurve,
    axis_origin: Vec3,
    axis_dir: Vec3,
) -> NurbsResult<NurbsSurface> {
    check_curve(profile, "profile curve")?;
    check_curve(rail, "rail curve")?;
    check_finite(axis_origin, "axis origin")?;
    check_finite(axis_dir, "axis direction")?;
    if axis_dir.length() < 1e-12 {
        return Err(invalid("revolution axis direction must be non-zero"));
    }
    let (axis, e1, e2) = orthonormal_basis(axis_dir);

    // Profile reference point: its point closest to the rail start.
    let rail_start = curve_start(rail);
    let reference = sample_curve(profile, 33)
        .into_iter()
        .min_by(|a, b| {
            a.distance(rail_start)
                .partial_cmp(&b.distance(rail_start))
                .unwrap_or(std::cmp::Ordering::Equal)
        })
        .unwrap_or_else(|| curve_start(profile));

    let stations = 21usize;
    let rail_pts = sample_curve(rail, stations);

    // Unwrapped angle of each rail point around the axis.
    let mut angles: Vec<f64> = Vec::with_capacity(stations);
    let mut cumulative = 0.0f64;
    let mut prev_raw: Option<f64> = None;
    for p in &rail_pts {
        let rel = p.sub(axis_origin);
        let radial = rel.dot(e1).powi(2) + rel.dot(e2).powi(2);
        let raw = (rel.dot(e2)).atan2(rel.dot(e1));
        if radial.sqrt() < 1e-9 {
            angles.push(cumulative);
            continue;
        }
        match prev_raw {
            None => {
                cumulative = raw;
            }
            Some(prev) => {
                let mut d = raw - prev;
                while d > std::f64::consts::PI {
                    d -= 2.0 * std::f64::consts::PI;
                }
                while d <= -std::f64::consts::PI {
                    d += 2.0 * std::f64::consts::PI;
                }
                cumulative += d;
            }
        }
        prev_raw = Some(raw);
        angles.push(cumulative);
    }
    let base_angle = angles.first().copied().unwrap_or(0.0);

    let mut sections: Vec<NurbsCurve> = Vec::with_capacity(stations);
    for (k, rail_point) in rail_pts.iter().enumerate() {
        let delta = angles[k] - base_angle;
        let rotate = |p: Vec3, axis: Vec3, angle: f64, origin: Vec3| -> Vec3 {
            origin.add(p.sub(origin).rotate_axis(axis, angle))
        };
        let rotated_ref = rotate(reference, axis, delta, axis_origin);
        let shift = rail_point.sub(rotated_ref);
        let control_points: Vec<ControlPoint> = profile
            .control_points
            .iter()
            .map(|cp| {
                let rotated = rotate(cp.pos, axis, delta, axis_origin);
                cpw(rotated.add(shift), cp.weight)
            })
            .collect();
        sections.push(NurbsCurve {
            degree: profile.degree,
            knots: profile.knots.clone(),
            control_points,
            closed: profile.closed,
        });
    }
    let srf = NurbsSurface::loft(&sections);
    if srf.control_points.is_empty() {
        return Err(invalid("rail revolve produced an empty surface"));
    }
    Ok(srf)
}

// ---------------------------------------------------------------------------
// 6. Patch from a point grid
// ---------------------------------------------------------------------------

/// Rhino *Patch*: tensor-product B-spline patch through a rectangular
/// point grid. `points` is row-major with `(u_spans + 1) * (v_spans + 1)`
/// entries: `points[iu * (v_spans+1) + iv]`.
///
/// `stiffness` is clamped to `[0, 1]`: `1` interpolates every grid
/// point exactly, `0` uses the points directly as the control net
/// (a smoothed approximation), intermediate values blend the two
/// control nets. Corners always coincide with the grid corners.
pub fn nurbs_patch_from_points(
    points: &[Vec3],
    u_spans: usize,
    v_spans: usize,
    stiffness: f64,
) -> NurbsResult<NurbsSurface> {
    if u_spans == 0 || v_spans == 0 {
        return Err(invalid("patch requires at least one span in each direction"));
    }
    if !stiffness.is_finite() {
        return Err(invalid(format!("stiffness must be finite, got {stiffness}")));
    }
    let num_u = u_spans + 1;
    let num_v = v_spans + 1;
    if points.len() != num_u * num_v {
        return Err(invalid(format!(
            "point grid has {} points but {}x{} spans require {}",
            points.len(),
            u_spans,
            v_spans,
            num_u * num_v
        )));
    }
    for (i, p) in points.iter().enumerate() {
        check_finite(*p, &format!("grid point {i}"))?;
    }
    let grid: Vec<Vec<Vec3>> = (0..num_u)
        .map(|iu| points[iu * num_v..(iu + 1) * num_v].to_vec())
        .collect();
    let interpolated = interpolate_grid(&grid, (0.0, 1.0), (0.0, 1.0))?;
    let t = stiffness.clamp(0.0, 1.0);
    if t >= 1.0 {
        return Ok(interpolated);
    }
    if t <= 0.0 {
        let degree_u = interpolated.degree_u;
        let degree_v = interpolated.degree_v;
        return NurbsSurface::new(
            degree_u,
            degree_v,
            clamped_uniform_knots(num_u, degree_u),
            clamped_uniform_knots(num_v, degree_v),
            num_u,
            num_v,
            points.iter().map(|&p| cp(p)).collect(),
        );
    }
    let control_points: Vec<ControlPoint> = interpolated
        .control_points
        .iter()
        .zip(points.iter())
        .map(|(icp, &p)| cpw(icp.pos.scale(t).add(p.scale(1.0 - t)), icp.weight))
        .collect();
    NurbsSurface::new(
        interpolated.degree_u,
        interpolated.degree_v,
        interpolated.knots_u.clone(),
        interpolated.knots_v.clone(),
        interpolated.num_u,
        interpolated.num_v,
        control_points,
    )
}

// ---------------------------------------------------------------------------
// 7. Extend surface
// ---------------------------------------------------------------------------

/// Extends `srf` on one side by a physical `length`. `side`:
/// `0 = u_min`, `1 = u_max`, `2 = v_min`, `3 = v_max`. The extension
/// is the linear (tangent-plane) extension of the boundary strip;
/// the rebuilt surface interpolates samples of the original surface
/// plus the extrapolated strip, so the original region is preserved
/// at the sample stations.
pub fn nurbs_extend_srf(
    srf: &NurbsSurface,
    side: u8,
    length: f64,
) -> NurbsResult<NurbsSurface> {
    if side > 3 {
        return Err(invalid(format!(
            "side must be 0..=3 (u_min, u_max, v_min, v_max), got {side}"
        )));
    }
    if !length.is_finite() || length < 0.0 {
        return Err(invalid(format!(
            "extension length must be finite and non-negative, got {length}"
        )));
    }
    if srf.control_points.is_empty() || srf.num_u == 0 || srf.num_v == 0 {
        return Err(invalid("cannot extend an empty surface"));
    }
    if length == 0.0 {
        return Ok(srf.clone());
    }
    let (u0, u1) = srf.domain_u();
    let (v0, v1) = srf.domain_v();
    if !(u1 > u0) || !(v1 > v0) {
        return Err(invalid("cannot extend a surface with a degenerate domain"));
    }
    let nu = (srf.num_u * 2).clamp(7, 17);
    let nv = (srf.num_v * 2).clamp(7, 17);
    let lerp = |a: f64, b: f64, t: f64| a + (b - a) * t;

    // Outward unit direction and boundary point at a station.
    let edge_point = |side: u8, t: f64| -> (Vec3, Vec3) {
        let (u, v) = match side {
            0 => (u0, lerp(v0, v1, t)),
            1 => (u1, lerp(v0, v1, t)),
            2 => (lerp(u0, u1, t), v0),
            _ => (lerp(u0, u1, t), v1),
        };
        let (point, du, dv) = srf.derivatives(u, v);
        let raw = match side {
            0 => du.scale(-1.0),
            1 => du,
            2 => dv.scale(-1.0),
            _ => dv,
        };
        let outward = raw.normalize();
        let outward = if outward == Vec3::zero() {
            // Fall back to the in-plane direction away from the centre.
            let centre = srf.evaluate((u0 + u1) * 0.5, (v0 + v1) * 0.5);
            point.sub(centre).normalize()
        } else {
            outward
        };
        (point, outward)
    };

    let mut grid: Vec<Vec<Vec3>> = Vec::new();
    if side <= 1 {
        // Rows along u (extended), columns along v.
        let interior: Vec<Vec<Vec3>> = (0..nu)
            .map(|iu| {
                let u = lerp(u0, u1, iu as f64 / (nu - 1) as f64);
                (0..nv)
                    .map(|iv| srf.evaluate(u, lerp(v0, v1, iv as f64 / (nv - 1) as f64)))
                    .collect()
            })
            .collect();
        let ext_row = |frac: f64| -> Vec<Vec3> {
            (0..nv)
                .map(|iv| {
                    let t = iv as f64 / (nv - 1) as f64;
                    let (p, out) = edge_point(side, t);
                    p.add(out.scale(length * frac))
                })
                .collect()
        };
        if side == 0 {
            grid.push(ext_row(1.0));
            grid.push(ext_row(0.5));
            grid.extend(interior);
        } else {
            grid.extend(interior);
            grid.push(ext_row(0.5));
            grid.push(ext_row(1.0));
        }
    } else {
        // Rows along u interior, columns along v (extended).
        for iu in 0..nu {
            let u = lerp(u0, u1, iu as f64 / (nu - 1) as f64);
            let mut row: Vec<Vec3> = (0..nv)
                .map(|iv| srf.evaluate(u, lerp(v0, v1, iv as f64 / (nv - 1) as f64)))
                .collect();
            if side == 2 {
                let mut ext: Vec<Vec3> = Vec::with_capacity(2);
                for frac in [1.0f64, 0.5] {
                    let t = iu as f64 / (nu - 1) as f64;
                    let (p, out) = edge_point(side, t);
                    ext.push(p.add(out.scale(length * frac)));
                }
                ext.extend(row);
                row = ext;
            } else {
                for frac in [0.5f64, 1.0] {
                    let t = iu as f64 / (nu - 1) as f64;
                    let (p, out) = edge_point(side, t);
                    row.push(p.add(out.scale(length * frac)));
                }
            }
            grid.push(row);
        }
    }
    interpolate_grid(&grid, (0.0, 1.0), (0.0, 1.0))
}

// ---------------------------------------------------------------------------
// 8. Untrim face
// ---------------------------------------------------------------------------

/// Removes all trims from `face`: the result carries the natural
/// (full-domain) boundary loops of the underlying surface and no UV
/// trim polygons. The `reversed` flag is preserved.
pub fn nurbs_untrim_face(face: &BrepFace) -> BrepFace {
    let mut result = BrepFace::new(face.surface.clone());
    result.reversed = face.reversed;
    result.uv_loops = Vec::new();
    result
}

// ---------------------------------------------------------------------------
// 9. Shrink trimmed surface
// ---------------------------------------------------------------------------

/// Rhino *ShrinkTrimmedSrf*: rebuilds the underlying surface of a
/// trimmed face so its parameter rectangle is the bounding box of the
/// outer trim loop (no excess surface beyond the trim). UV trim
/// polygons are remapped into the new `[0, 1] x [0, 1]` domain. The
/// rebuilt surface interpolates samples of the original surface over
/// the trim bounding box, so it coincides with the original at every
/// sample station (exactly for planes and low-degree patches).
pub fn nurbs_shrink_trimmed_srf(face: &BrepFace) -> NurbsResult<BrepFace> {
    let surface = &face.surface;
    if surface.control_points.is_empty() {
        return Err(invalid("cannot shrink an empty surface"));
    }
    // Outer UV polygon: stored trim if present, else projected loops.
    let outer_uv: Vec<[f64; 2]> = if !face.uv_loops.is_empty()
        && face.uv_loops[0].len() >= 3
    {
        face.uv_loops[0].clone()
    } else if !face.loops.is_empty() {
        face.loops[0]
            .points()
            .iter()
            .map(|&p| {
                let (u, v, _, _) = surface.closest_uv(p);
                [u, v]
            })
            .collect()
    } else {
        return Err(invalid("face has no trim loop to shrink to"));
    };
    if outer_uv.len() < 3 {
        return Err(invalid("outer trim loop has fewer than 3 points"));
    }
    let mut umin = f64::INFINITY;
    let mut umax = f64::NEG_INFINITY;
    let mut vmin = f64::INFINITY;
    let mut vmax = f64::NEG_INFINITY;
    for &[u, v] in &outer_uv {
        if !u.is_finite() || !v.is_finite() {
            return Err(invalid("trim loop contains a non-finite UV point"));
        }
        umin = umin.min(u);
        umax = umax.max(u);
        vmin = vmin.min(v);
        vmax = vmax.max(v);
    }
    let uspan = umax - umin;
    let vspan = vmax - vmin;
    if !(uspan > 1e-12) || !(vspan > 1e-12) {
        return Err(invalid("outer trim loop bounds a degenerate UV rectangle"));
    }
    let nu = (surface.num_u * 2).clamp(7, 17);
    let nv = (surface.num_v * 2).clamp(7, 17);
    let samples: Vec<Vec<Vec3>> = (0..nu)
        .map(|iu| {
            let u = umin + uspan * iu as f64 / (nu - 1) as f64;
            (0..nv)
                .map(|iv| surface.evaluate(u, vmin + vspan * iv as f64 / (nv - 1) as f64))
                .collect()
        })
        .collect();
    let new_surface = interpolate_grid(&samples, (0.0, 1.0), (0.0, 1.0))?;

    let remap = |loops: &[[f64; 2]]| -> Vec<[f64; 2]> {
        loops
            .iter()
            .map(|&[u, v]| [(u - umin) / uspan, (v - vmin) / vspan])
            .collect()
    };
    let uv_loops: Vec<Vec<[f64; 2]>> = if !face.uv_loops.is_empty()
        && face.uv_loops.iter().all(|l| l.len() >= 3)
    {
        face.uv_loops.iter().map(|l| remap(l)).collect()
    } else {
        vec![remap(&outer_uv)]
    };
    BrepFace::from_uv_loops(new_surface, uv_loops, face.reversed)
}

// ---------------------------------------------------------------------------
// 10. Unroll developable surface
// ---------------------------------------------------------------------------

/// Unrolls a (developable) surface into the plane z = 0 as a
/// [`TriMesh`]. The grid is laid out cell by cell: each new vertex is
/// placed at the intersection of the two circles of radius equal to
/// its 3D edge lengths to its already-placed u/v neighbours, choosing
/// the intersection on the opposite side of the neighbour diagonal
/// from the shared corner. Neighbour edge lengths are therefore
/// preserved exactly; for developable surfaces (planes, cylinders,
/// cones, tangent-continuous extrusions) the layout is isometric.
pub fn nurbs_unroll_developable(
    srf: &NurbsSurface,
    u_steps: usize,
    v_steps: usize,
) -> NurbsResult<TriMesh> {
    if u_steps == 0 || v_steps == 0 {
        return Err(invalid("unroll requires at least one step in each direction"));
    }
    if srf.control_points.is_empty() {
        return Err(invalid("cannot unroll an empty surface"));
    }
    let (u0, u1) = srf.domain_u();
    let (v0, v1) = srf.domain_v();
    if !(u1 > u0) || !(v1 > v0) {
        return Err(invalid("cannot unroll a surface with a degenerate domain"));
    }
    let nu = u_steps + 1;
    let nv = v_steps + 1;
    let pts: Vec<Vec<Vec3>> = (0..nu)
        .map(|iu| {
            let u = u0 + (u1 - u0) * iu as f64 / u_steps as f64;
            (0..nv)
                .map(|iv| srf.evaluate(u, v0 + (v1 - v0) * iv as f64 / v_steps as f64))
                .collect()
        })
        .collect();

    let mut flat: Vec<Vec<[f64; 2]>> = vec![vec![[0.0, 0.0]; nv]; nu];
    for iu in 1..nu {
        let d = pts[iu][0].distance(pts[iu - 1][0]);
        flat[iu][0] = [flat[iu - 1][0][0] + d, 0.0];
    }
    for iv in 1..nv {
        let d = pts[0][iv].distance(pts[0][iv - 1]);
        flat[0][iv] = [0.0, flat[0][iv - 1][1] + d];
    }
    for iu in 1..nu {
        for iv in 1..nv {
            let a = flat[iu - 1][iv]; // u-neighbour (placed)
            let b = flat[iu][iv - 1]; // v-neighbour (placed)
            let diag = flat[iu - 1][iv - 1];
            let da = pts[iu][iv].distance(pts[iu - 1][iv]);
            let db = pts[iu][iv].distance(pts[iu][iv - 1]);
            let ex = b[0] - a[0];
            let ey = b[1] - a[1];
            let lab = (ex * ex + ey * ey).sqrt();
            let point = if lab < 1e-14 {
                [a[0] + da, b[1] + db]
            } else {
                let along = (da * da - db * db + lab * lab) / (2.0 * lab);
                let h = (da * da - along * along).max(0.0).sqrt();
                let mx = a[0] + ex * (along / lab);
                let my = a[1] + ey * (along / lab);
                let px = -ey / lab;
                let py = ex / lab;
                let c1 = [mx + px * h, my + py * h];
                let c2 = [mx - px * h, my - py * h];
                let d1 = (c1[0] - diag[0]).powi(2) + (c1[1] - diag[1]).powi(2);
                let d2 = (c2[0] - diag[0]).powi(2) + (c2[1] - diag[1]).powi(2);
                if d1 >= d2 {
                    c1
                } else {
                    c2
                }
            };
            flat[iu][iv] = point;
        }
    }

    let mut mesh = TriMesh::new("Unrolled");
    for iu in 0..nu {
        for iv in 0..nv {
            mesh.add_vertex(Vec3::new(flat[iu][iv][0], flat[iu][iv][1], 0.0));
            mesh.normals.push([0.0, 0.0, 1.0]);
        }
    }
    let stride = nv as u32;
    let at = |iu: usize, iv: usize| -> u32 { (iu as u32) * stride + iv as u32 };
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
    // Boundary edges.
    let flat3 = |iu: usize, iv: usize| Vec3::new(flat[iu][iv][0], flat[iu][iv][1], 0.0);
    for iu in 0..u_steps {
        mesh.add_edge(flat3(iu, 0), flat3(iu + 1, 0));
        mesh.add_edge(flat3(iu, v_steps), flat3(iu + 1, v_steps));
    }
    for iv in 0..v_steps {
        mesh.add_edge(flat3(0, iv), flat3(0, iv + 1));
        mesh.add_edge(flat3(u_steps, iv), flat3(u_steps, iv + 1));
    }
    Ok(mesh)
}

// ---------------------------------------------------------------------------
// 11. Ellipsoid
// ---------------------------------------------------------------------------

/// Axis-aligned ellipsoid centred at `center` with semi-axes
/// `rx, ry, rz`: an exact rational surface of revolution (elliptical
/// profile) scaled in Y, wound outward.
pub fn nurbs_ellipsoid(
    center: Vec3,
    rx: f64,
    ry: f64,
    rz: f64,
) -> NurbsResult<BrepSolid> {
    check_finite(center, "center")?;
    for (name, r) in [("rx", rx), ("ry", ry), ("rz", rz)] {
        if !r.is_finite() || r <= 0.0 {
            return Err(invalid(format!(
                "ellipsoid semi-axis {name} must be positive and finite, got {r}"
            )));
        }
    }
    let cos45 = std::f64::consts::FRAC_1_SQRT_2;
    let at = |x: f64, z: f64| center.add(Vec3::new(x, 0.0, z));
    let profile = NurbsCurve {
        degree: 2,
        knots: vec![0.0, 0.0, 0.0, 0.5, 0.5, 1.0, 1.0, 1.0],
        control_points: vec![
            cpw(at(0.0, -rz), 1.0),
            cpw(at(rx, -rz), cos45),
            cpw(at(rx, 0.0), 1.0),
            cpw(at(rx, rz), cos45),
            cpw(at(0.0, rz), 1.0),
        ],
        closed: false,
    };
    let revolved = NurbsSurface::revolve(&profile, center, Vec3::unit_z(), 360.0).flip_normal();
    let surface = revolved.scale(Vec3::new(1.0, ry / rx, 1.0), center);
    Ok(BrepSolid {
        name: "Ellipsoid".to_string(),
        faces: vec![BrepFace::new(surface)],
        closed: true,
    })
}

// ---------------------------------------------------------------------------
// 12. Truncated cone
// ---------------------------------------------------------------------------

/// Right circular frustum along +Z: base centre `base` (z = base.z),
/// bottom radius `r_bottom`, top radius `r_top` at `base.z + height`.
/// `r_top = 0` gives a cone. Outward-oriented lateral surface plus
/// planar fan caps (top cap omitted for a cone apex).
pub fn nurbs_truncated_cone(
    base: Vec3,
    r_bottom: f64,
    r_top: f64,
    height: f64,
) -> NurbsResult<BrepSolid> {
    check_finite(base, "base")?;
    if !r_bottom.is_finite() || r_bottom <= 0.0 {
        return Err(invalid(format!(
            "bottom radius must be positive and finite, got {r_bottom}"
        )));
    }
    if !r_top.is_finite() || r_top < 0.0 {
        return Err(invalid(format!(
            "top radius must be non-negative and finite, got {r_top}"
        )));
    }
    if !height.is_finite() || height <= 0.0 {
        return Err(invalid(format!(
            "height must be positive and finite, got {height}"
        )));
    }
    let top = base.add(Vec3::new(0.0, 0.0, height));
    let profile = line_curve(
        base.add(Vec3::new(r_bottom, 0.0, 0.0)),
        top.add(Vec3::new(r_top, 0.0, 0.0)),
    );
    let lateral = NurbsSurface::revolve(&profile, base, Vec3::unit_z(), 360.0).flip_normal();
    let bottom_cap = cap_fan(&circle_curve_xy(base, r_bottom), base)?;
    let mut faces = vec![BrepFace::new(lateral), BrepFace::new(bottom_cap)];
    if r_top > 0.0 {
        let top_cap =
            cap_fan(&circle_curve_xy(top, r_top), top)?.flip_normal();
        faces.push(BrepFace::new(top_cap));
    }
    Ok(BrepSolid {
        name: "TruncatedCone".to_string(),
        faces,
        closed: true,
    })
}

// ---------------------------------------------------------------------------
// 13. Pyramid / frustum
// ---------------------------------------------------------------------------

/// Regular polygonal pyramid/frustum along +Z: base centre `base`,
/// `sides` faces, base circumradius `radius` at z = base.z, top
/// circumradius `top_radius` at z = base.z + height (`0` = apex).
/// Vertices sit at angles `2*pi*i/sides` (vertex 0 on +X). Lateral
/// faces are bilinear patches wound outward; caps are planar fans.
pub fn nurbs_pyramid(
    base: Vec3,
    sides: usize,
    radius: f64,
    height: f64,
    top_radius: f64,
) -> NurbsResult<BrepSolid> {
    check_finite(base, "base")?;
    if sides < 3 {
        return Err(invalid(format!(
            "pyramid requires at least 3 sides, got {sides}"
        )));
    }
    if !radius.is_finite() || radius <= 0.0 {
        return Err(invalid(format!(
            "pyramid radius must be positive and finite, got {radius}"
        )));
    }
    if !height.is_finite() || height <= 0.0 {
        return Err(invalid(format!(
            "pyramid height must be positive and finite, got {height}"
        )));
    }
    if !top_radius.is_finite() || top_radius < 0.0 {
        return Err(invalid(format!(
            "top radius must be non-negative and finite, got {top_radius}"
        )));
    }
    let top_centre = base.add(Vec3::new(0.0, 0.0, height));
    let vertex = |i: usize, centre: Vec3, r: f64| -> Vec3 {
        let theta = 2.0 * std::f64::consts::PI * i as f64 / sides as f64;
        centre.add(Vec3::new(r * theta.cos(), r * theta.sin(), 0.0))
    };
    let mut faces: Vec<BrepFace> = Vec::with_capacity(sides + 2);
    for i in 0..sides {
        let j = (i + 1) % sides;
        let b0 = vertex(i, base, radius);
        let b1 = vertex(j, base, radius);
        let t0 = vertex(i, top_centre, top_radius);
        let t1 = vertex(j, top_centre, top_radius);
        faces.push(BrepFace::new(bilinear(b0, t0, b1, t1)?));
    }
    // Bottom cap (normal -Z): fan over the CCW base polygon already
    // winds -Z (tangential x radial), so no flip.
    let base_pts: Vec<Vec3> = (0..sides).map(|i| vertex(i, base, radius)).collect();
    let base_curve = NurbsCurve::polyline(&base_pts, true)?;
    faces.push(BrepFace::new(cap_fan(&base_curve, base)?));
    // Top cap (normal +Z) when frustum: flip the fan.
    if top_radius > 0.0 {
        let top_pts: Vec<Vec3> = (0..sides)
            .map(|i| vertex(i, top_centre, top_radius))
            .collect();
        let top_curve = NurbsCurve::polyline(&top_pts, true)?;
        faces.push(BrepFace::new(cap_fan(&top_curve, top_centre)?.flip_normal()));
    }
    Ok(BrepSolid {
        name: "Pyramid".to_string(),
        faces,
        closed: true,
    })
}

// ---------------------------------------------------------------------------
// 14. Tube (hollow cylinder)
// ---------------------------------------------------------------------------

/// Hollow cylinder (annular prism) along +Z from `base`:
/// outer radius `outer_r`, inner radius `inner_r`, given `height`.
/// Four faces: outer lateral (outward), inner lateral (normal into
/// the bore), and planar annulus caps at both ends.
pub fn nurbs_tube(
    base: Vec3,
    outer_r: f64,
    inner_r: f64,
    height: f64,
) -> NurbsResult<BrepSolid> {
    check_finite(base, "base")?;
    if !outer_r.is_finite() || !inner_r.is_finite() || inner_r <= 0.0 || outer_r <= inner_r {
        return Err(invalid(format!(
            "tube radii must satisfy 0 < inner_r < outer_r, got inner {inner_r}, outer {outer_r}"
        )));
    }
    if !height.is_finite() || height <= 0.0 {
        return Err(invalid(format!(
            "tube height must be positive and finite, got {height}"
        )));
    }
    let top = base.add(Vec3::new(0.0, 0.0, height));
    let lateral = |r: f64, flip: bool| -> NurbsResult<NurbsSurface> {
        let profile = line_curve(
            base.add(Vec3::new(r, 0.0, 0.0)),
            top.add(Vec3::new(r, 0.0, 0.0)),
        );
        let srf = NurbsSurface::revolve(&profile, base, Vec3::unit_z(), 360.0);
        Ok(if flip { srf.flip_normal() } else { srf })
    };
    // Annulus cap: inner circle (v=0) -> outer circle (v=1) at height z.
    let annulus = |centre: Vec3, flip: bool| -> NurbsResult<NurbsSurface> {
        let inner = circle_curve_xy(centre, inner_r);
        let outer = circle_curve_xy(centre, outer_r);
        let mut control_points = Vec::with_capacity(inner.control_points.len() * 2);
        for (a, b) in inner
            .control_points
            .iter()
            .zip(outer.control_points.iter())
        {
            control_points.push(*a);
            control_points.push(*b);
        }
        let srf = NurbsSurface::new(
            2,
            1,
            inner.knots.clone(),
            vec![0.0, 0.0, 1.0, 1.0],
            inner.control_points.len(),
            2,
            control_points,
        )?;
        Ok(if flip { srf.flip_normal() } else { srf })
    };
    Ok(BrepSolid {
        name: "Tube".to_string(),
        faces: vec![
            BrepFace::new(lateral(outer_r, true)?),
            BrepFace::new(lateral(inner_r, false)?),
            BrepFace::new(annulus(base, false)?),
            BrepFace::new(annulus(top, true)?),
        ],
        closed: true,
    })
}

// ---------------------------------------------------------------------------
// 15. Cap planar holes
// ---------------------------------------------------------------------------

fn points_close(a: Vec3, b: Vec3, tol: f64) -> bool {
    a.distance(b) <= tol
}

/// Two edges are the same geometric edge traversed either way.
fn same_edge(a: &BrepEdge, b: &BrepEdge, tol: f64) -> bool {
    let (a0, a1) = (a.start(), a.end());
    let (b0, b1) = (b.start(), b.end());
    let mids_close = {
        let ma = a.curve.evaluate(a.curve.domain().0 * 0.5 + a.curve.domain().1 * 0.5);
        let mb = b.curve.evaluate(b.curve.domain().0 * 0.5 + b.curve.domain().1 * 0.5);
        ma.distance(mb) <= tol * 4.0 + 1e-9
    };
    ((points_close(a0, b0, tol) && points_close(a1, b1, tol))
        || (points_close(a0, b1, tol) && points_close(a1, b0, tol)))
        && mids_close
}

/// Sampled points of an edge in its traversal direction.
fn edge_points(edge: &BrepEdge, samples: usize) -> Vec<Vec3> {
    let (a, b) = edge.curve.domain();
    (0..samples)
        .map(|i| {
            let t = i as f64 / (samples - 1).max(1) as f64;
            let u = if edge.reversed {
                b + (a - b) * t
            } else {
                a + (b - a) * t
            };
            edge.curve.evaluate(u)
        })
        .collect()
}

/// Least-squares plane through `points`: returns (centroid, unit
/// normal) using Newell's method; `None` if the normal degenerates.
fn fit_plane_newell(points: &[Vec3]) -> Option<(Vec3, Vec3)> {
    if points.len() < 3 {
        return None;
    }
    let mut centroid = Vec3::zero();
    for p in points {
        centroid = centroid.add(*p);
    }
    centroid = centroid.scale(1.0 / points.len() as f64);
    let mut normal = Vec3::zero();
    let n = points.len();
    for i in 0..n {
        normal = normal.add(points[i].cross(points[(i + 1) % n]));
    }
    let normal = normal.normalize();
    if normal == Vec3::zero() {
        None
    } else {
        Some((centroid, normal))
    }
}

/// Caps planar holes of `solid`: boundary edges that are not shared
/// (in reverse) by another face are chained into loops; every loop
/// lying in a plane is capped with a planar face wound opposite to
/// the loop's traversal in the existing faces (so shared edges run
/// in opposite directions across the shell, as in a closed solid).
/// Non-planar boundary loops are left open and the result stays
/// `closed = false`; when every hole is capped the result is closed.
/// An already-closed solid is returned unchanged.
pub fn nurbs_cap_planar_holes(solid: &BrepSolid) -> NurbsResult<BrepSolid> {
    // Collect every edge with its face.
    let mut all_edges: Vec<BrepEdge> = Vec::new();
    for face in &solid.faces {
        for trim in &face.loops {
            for edge in &trim.edges {
                // Skip degenerate (point) edges, e.g. sphere poles.
                if edge.start().distance(edge.end()) > 1e-12 {
                    all_edges.push(edge.clone());
                }
            }
        }
    }
    if all_edges.is_empty() {
        return Ok(solid.clone());
    }
    // Boundary edges: no coincident counterpart in another face.
    let mut boundary_keys: Vec<usize> = Vec::new();
    for i in 0..all_edges.len() {
        let mut shared = false;
        for j in 0..all_edges.len() {
            if i != j && same_edge(&all_edges[i], &all_edges[j], 1e-6) {
                shared = true;
                break;
            }
        }
        if !shared {
            boundary_keys.push(i);
        }
    }
    if boundary_keys.is_empty() {
        return Ok(solid.clone());
    }

    // Chain boundary edges (in face traversal direction) into loops.
    let mut remaining: Vec<BrepEdge> = boundary_keys
        .iter()
        .map(|&i| all_edges[i].clone())
        .collect();
    let mut loops: Vec<Vec<BrepEdge>> = Vec::new();
    while !remaining.is_empty() {
        let mut chain: Vec<BrepEdge> = vec![remaining.remove(0)];
        loop {
            let cur_end = chain.last().unwrap().end();
            if points_close(cur_end, chain.first().unwrap().start(), 1e-6) {
                break;
            }
            let next = remaining
                .iter()
                .position(|e| points_close(e.start(), cur_end, 1e-6));
            match next {
                Some(idx) => chain.push(remaining.remove(idx)),
                None => break,
            }
        }
        loops.push(chain);
    }

    let mut faces = solid.faces.clone();
    let mut all_capped = true;
    for chain in &loops {
        // Sampled loop points (joints de-duplicated), traversal order.
        let mut pts: Vec<Vec3> = Vec::new();
        let mut closed_loop = points_close(
            chain.last().unwrap().end(),
            chain.first().unwrap().start(),
            1e-6,
        );
        for edge in chain {
            let sampled = edge_points(edge, 5);
            for (k, p) in sampled.iter().enumerate() {
                if k == 0 && !pts.is_empty() {
                    continue;
                }
                pts.push(*p);
            }
        }
        if pts.len() > 1 && points_close(*pts.first().unwrap(), *pts.last().unwrap(), 1e-9) {
            pts.pop();
        }
        if chain.len() < 2 || pts.len() < 3 {
            closed_loop = false;
        }
        if !closed_loop {
            all_capped = false;
            continue;
        }
        let Some((centroid, normal)) = fit_plane_newell(&pts) else {
            all_capped = false;
            continue;
        };
        let scale = pts
            .iter()
            .map(|p| p.sub(centroid).length())
            .fold(0.0f64, f64::max)
            .max(1.0);
        let max_dev = pts
            .iter()
            .map(|p| p.sub(centroid).dot(normal).abs())
            .fold(0.0f64, f64::max);
        if max_dev > 1e-5 * scale + 1e-7 {
            all_capped = false;
            continue;
        }
        // Cap wound opposite to the existing faces' traversal.
        let mut cap_pts = pts.clone();
        cap_pts.reverse();
        let curve = NurbsCurve::polyline(&cap_pts, true)?;
        match BrepFace::planar_trimmed(&curve, &[], 32) {
            Ok(mut face) => {
                // Give the cap the hole's exact edges (reversed), so
                // the capped shell reads as shared-edge closed.
                let rev_edges: Vec<BrepEdge> = chain
                    .iter()
                    .rev()
                    .map(|e| BrepEdge {
                        curve: e.curve.clone(),
                        reversed: !e.reversed,
                    })
                    .collect();
                face.loops[0] = TrimLoop {
                    edges: rev_edges,
                    closed: true,
                };
                faces.push(face);
            }
            Err(_) => all_capped = false,
        }
    }

    Ok(BrepSolid {
        name: solid.name.clone(),
        faces,
        closed: all_capped,
    })
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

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

    fn line(a: Vec3, b: Vec3) -> NurbsCurve {
        NurbsCurve::line(a, b)
    }

    #[test]
    fn srf_pt_four_corners() {
        let p00 = Vec3::new(0.0, 0.0, 0.0);
        let p10 = Vec3::new(2.0, 0.0, 0.0);
        let p11 = Vec3::new(2.0, 3.0, 1.0);
        let p01 = Vec3::new(0.0, 3.0, 0.0);
        let srf = nurbs_srf_pt(p00, p10, p11, Some(p01)).unwrap();
        assert_vec_close(srf.evaluate(0.0, 0.0), p00, 1e-12);
        assert_vec_close(srf.evaluate(1.0, 0.0), p10, 1e-12);
        assert_vec_close(srf.evaluate(1.0, 1.0), p11, 1e-12);
        assert_vec_close(srf.evaluate(0.0, 1.0), p01, 1e-12);
        let centre = p00.add(p10).add(p11).add(p01).scale(0.25);
        assert_vec_close(srf.evaluate(0.5, 0.5), centre, 1e-12);
    }

    #[test]
    fn srf_pt_three_corners_parallelogram() {
        let p00 = Vec3::new(1.0, 0.0, 0.0);
        let p10 = Vec3::new(3.0, 0.0, 0.0);
        let p11 = Vec3::new(4.0, 2.0, 0.0);
        let srf = nurbs_srf_pt(p00, p10, p11, None).unwrap();
        // Fourth corner completes the parallelogram: p01 = (2,2,0).
        assert_vec_close(srf.evaluate(0.0, 1.0), Vec3::new(2.0, 2.0, 0.0), 1e-12);
        assert_vec_close(srf.evaluate(0.5, 0.5), Vec3::new(2.5, 1.0, 0.0), 1e-12);
        assert!(nurbs_srf_pt(
            Vec3::new(f64::NAN, 0.0, 0.0),
            p10,
            p11,
            None
        )
        .is_err());
    }

    #[test]
    fn edge_srf_two_curves_ruled() {
        let e0 = line(Vec3::new(0.0, 0.0, 0.0), Vec3::new(4.0, 0.0, 0.0));
        let e1 = line(Vec3::new(4.0, 0.0, 3.0), Vec3::new(0.0, 0.0, 3.0)); // reversed
        let srf = nurbs_edge_srf(&[e0, e1]).unwrap();
        assert_vec_close(srf.evaluate(0.0, 0.0), Vec3::new(0.0, 0.0, 0.0), 1e-9);
        assert_vec_close(srf.evaluate(1.0, 0.0), Vec3::new(4.0, 0.0, 0.0), 1e-9);
        assert_vec_close(srf.evaluate(0.0, 1.0), Vec3::new(0.0, 0.0, 3.0), 1e-9);
        assert_vec_close(srf.evaluate(0.5, 0.5), Vec3::new(2.0, 0.0, 1.5), 1e-9);
    }

    #[test]
    fn edge_srf_four_square() {
        let a = Vec3::new(0.0, 0.0, 0.0);
        let b = Vec3::new(2.0, 0.0, 0.0);
        let c = Vec3::new(2.0, 2.0, 0.0);
        let d = Vec3::new(0.0, 2.0, 0.0);
        // Deliberately unordered input.
        let edges = vec![
            line(c, b),
            line(d, c),
            line(a, b),
            line(d, a),
        ];
        let srf = nurbs_edge_srf(&edges).unwrap();
        for corner in [a, b, c, d] {
            let mut best = f64::INFINITY;
            for &(u, v) in &[(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)] {
                best = best.min(srf.evaluate(u, v).distance(corner));
            }
            assert!(best < 1e-6, "corner {corner:?} missing, best {best}");
        }
        assert_vec_close(srf.evaluate(0.5, 0.5), Vec3::new(1.0, 1.0, 0.0), 1e-6);
    }

    #[test]
    fn edge_srf_three_triangle() {
        let a = Vec3::new(0.0, 0.0, 0.0);
        let b = Vec3::new(3.0, 0.0, 0.0);
        let c = Vec3::new(0.0, 3.0, 1.0);
        let edges = vec![line(a, b), line(b, c), line(c, a)];
        let srf = nurbs_edge_srf(&edges).unwrap();
        assert!(!srf.control_points.is_empty());
        for corner in [a, b, c] {
            let mut best = f64::INFINITY;
            for &(u, v) in &[(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)] {
                best = best.min(srf.evaluate(u, v).distance(corner));
            }
            assert!(best < 1e-5, "triangle corner {corner:?} missing, best {best}");
        }
        // Centre of the patch stays near the triangle interior.
        let centre = srf.evaluate(0.5, 0.5);
        assert!(centre.distance(a.add(b).add(c).scale(1.0 / 3.0)) < 1.5);
    }

    #[test]
    fn extrude_tapered_shrinks_top() {
        let curve = line(Vec3::new(-1.0, 0.0, 0.0), Vec3::new(1.0, 0.0, 0.0));
        let dir = Vec3::new(0.0, 0.0, 2.0);
        // tan(angle)*|dir| = 0.5  =>  top half-length 0.5.
        let angle = (0.5f64 / 2.0).atan().to_degrees();
        let srf = nurbs_extrude_crv_tapered(&curve, dir, angle).unwrap();
        assert_vec_close(srf.evaluate(0.0, 0.0), Vec3::new(-1.0, 0.0, 0.0), 1e-12);
        assert_vec_close(srf.evaluate(0.0, 1.0), Vec3::new(-0.5, 0.0, 2.0), 1e-9);
        assert_vec_close(srf.evaluate(1.0, 1.0), Vec3::new(0.5, 0.0, 2.0), 1e-9);
        // Zero draft is a plain extrusion.
        let flat = nurbs_extrude_crv_tapered(&curve, dir, 0.0).unwrap();
        assert_vec_close(flat.evaluate(0.0, 1.0), Vec3::new(-1.0, 0.0, 2.0), 1e-12);
        assert!(nurbs_extrude_crv_tapered(&curve, dir, 90.0).is_err());
        assert!(nurbs_extrude_crv_tapered(&curve, Vec3::zero(), 5.0).is_err());
    }

    #[test]
    fn extrude_to_point_apex() {
        let curve = line(Vec3::new(-1.0, 0.0, 0.0), Vec3::new(1.0, 0.0, 0.0));
        let apex = Vec3::new(0.0, 0.0, 3.0);
        let srf = nurbs_extrude_crv_to_point(&curve, apex).unwrap();
        assert_vec_close(srf.evaluate(0.0, 1.0), apex, 1e-12);
        assert_vec_close(srf.evaluate(1.0, 1.0), apex, 1e-12);
        assert_vec_close(srf.evaluate(0.5, 0.0), Vec3::zero(), 1e-12);
        assert_vec_close(srf.evaluate(0.5, 0.5), Vec3::new(0.0, 0.0, 1.5), 1e-12);
        assert_vec_close(srf.evaluate(0.0, 0.5), Vec3::new(-0.5, 0.0, 1.5), 1e-12);
    }

    #[test]
    fn rail_revolve_tracks_rail_and_profile() {
        let profile = line(Vec3::new(2.0, 0.0, 0.0), Vec3::new(2.0, 0.0, 2.0));
        let rail = line(Vec3::new(2.0, 0.0, 0.0), Vec3::new(0.0, 2.0, 0.0));
        let srf = nurbs_rail_revolve(
            &profile,
            &rail,
            Vec3::zero(),
            Vec3::unit_z(),
        )
        .unwrap();
        // Profile reproduced at the rail start; rail end tracked at v=1.
        assert_vec_close(srf.evaluate(0.0, 0.0), Vec3::new(2.0, 0.0, 0.0), 1e-9);
        assert_vec_close(srf.evaluate(1.0, 0.0), Vec3::new(2.0, 0.0, 2.0), 1e-9);
        assert_vec_close(srf.evaluate(0.0, 1.0), Vec3::new(0.0, 2.0, 0.0), 1e-6);
        for iu in 0..=8 {
            for iv in 0..=8 {
                let p = srf.evaluate(iu as f64 / 8.0, iv as f64 / 8.0);
                assert!(finite_vec(p), "non-finite point {p:?}");
            }
        }
        assert!(nurbs_rail_revolve(&profile, &rail, Vec3::zero(), Vec3::zero()).is_err());
    }

    #[test]
    fn patch_from_points_interpolates_grid() {
        // 3x3 grid on [-1,1]^2, centre raised by 1.
        let mut points = Vec::new();
        for iy in 0..3 {
            for ix in 0..3 {
                let x = -1.0 + ix as f64;
                let y = -1.0 + iy as f64;
                let z = if ix == 1 && iy == 1 { 1.0 } else { 0.0 };
                points.push(Vec3::new(x, y, z));
            }
        }
        // points are row-major in (iu, iv): index iu*3+iv. Our grid
        // above lists iy outer; rebuild so iu=x-index, iv=y-index.
        let mut grid_points = vec![Vec3::zero(); 9];
        for (idx, p) in points.iter().enumerate() {
            let ix = idx % 3;
            let iy = idx / 3;
            grid_points[ix * 3 + iy] = *p;
        }
        let srf = nurbs_patch_from_points(&grid_points, 2, 2, 1.0).unwrap();
        assert_vec_close(srf.evaluate(0.0, 0.0), Vec3::new(-1.0, -1.0, 0.0), 1e-9);
        assert_vec_close(srf.evaluate(1.0, 1.0), Vec3::new(1.0, 1.0, 0.0), 1e-9);
        assert_vec_close(srf.evaluate(0.5, 0.5), Vec3::new(0.0, 0.0, 1.0), 1e-9);
        // Stiffness 0 still keeps the corners.
        let soft = nurbs_patch_from_points(&grid_points, 2, 2, 0.0).unwrap();
        assert_vec_close(soft.evaluate(0.0, 0.0), Vec3::new(-1.0, -1.0, 0.0), 1e-9);
        assert!(nurbs_patch_from_points(&grid_points, 3, 2, 1.0).is_err());
        assert!(nurbs_patch_from_points(&grid_points, 2, 2, f64::NAN).is_err());
    }

    #[test]
    fn patch_from_planar_grid_is_flat() {
        let mut points = Vec::new();
        for iu in 0..4 {
            for iv in 0..3 {
                points.push(Vec3::new(iu as f64, iv as f64 * 2.0, 0.0));
            }
        }
        let srf = nurbs_patch_from_points(&points, 3, 2, 0.7).unwrap();
        for iu in 0..=10 {
            for iv in 0..=10 {
                let p = srf.evaluate(iu as f64 / 10.0, iv as f64 / 10.0);
                assert!(p.z.abs() < 1e-9, "patch left the plane: {p:?}");
            }
        }
    }

    #[test]
    fn extend_srf_grows_each_side() {
        let plane = NurbsSurface::plane(Plane::xy(), 2.0, 2.0); // x,y in [-1,1]
        let ext = nurbs_extend_srf(&plane, 1, 1.0).unwrap(); // u_max: +x
        let mut max_x = f64::NEG_INFINITY;
        let mut min_x = f64::INFINITY;
        for iu in 0..=10 {
            for iv in 0..=10 {
                let p = ext.evaluate(iu as f64 / 10.0, iv as f64 / 10.0);
                max_x = max_x.max(p.x);
                min_x = min_x.min(p.x);
            }
        }
        assert!((max_x - 2.0).abs() < 1e-6, "max_x {max_x}");
        assert!((min_x + 1.0).abs() < 1e-6, "min_x {min_x}");

        let ext_v = nurbs_extend_srf(&plane, 2, 0.5).unwrap(); // v_min: -y
        let mut min_y = f64::INFINITY;
        for iu in 0..=10 {
            for iv in 0..=10 {
                let p = ext_v.evaluate(iu as f64 / 10.0, iv as f64 / 10.0);
                min_y = min_y.min(p.y);
            }
        }
        assert!((min_y + 1.5).abs() < 1e-6, "min_y {min_y}");

        assert!(nurbs_extend_srf(&plane, 4, 1.0).is_err());
        assert!(nurbs_extend_srf(&plane, 0, -1.0).is_err());
        let same = nurbs_extend_srf(&plane, 0, 0.0).unwrap();
        assert_vec_close(same.evaluate(0.0, 0.0), plane.evaluate(0.0, 0.0), 1e-12);
    }

    #[test]
    fn untrim_face_restores_full_surface() {
        let surface = NurbsSurface::plane(Plane::xy(), 10.0, 10.0);
        let hole = circle_curve_xy(Vec3::zero(), 1.0);
        let face = BrepFace::trimmed(surface, None, &[hole], 24).unwrap();
        assert_eq!(face.loops.len(), 2);
        assert!(!face.uv_loops.is_empty());
        let untrimmed = nurbs_untrim_face(&face);
        assert_eq!(untrimmed.loops.len(), 1);
        assert!(untrimmed.uv_loops.is_empty());
        let mesh = untrimmed.tessellate(4, 4, "Untrimmed");
        let area = mesh_area(&mesh);
        assert!((area - 100.0).abs() / 100.0 < 0.01, "area {area}");
    }

    #[test]
    fn shrink_trimmed_srf_fits_trim() {
        let surface = NurbsSurface::plane(Plane::xy(), 10.0, 10.0);
        let outer = circle_curve_xy(Vec3::zero(), 2.0);
        let face = BrepFace::trimmed(surface, Some(&outer), &[], 32).unwrap();
        let shrunk = nurbs_shrink_trimmed_srf(&face).unwrap();
        // New corners sit near (±2, ±2), not (±5, ±5).
        for &(u, v) in &[(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)] {
            let p = shrunk.surface.evaluate(u, v);
            assert!(p.x.abs() < 2.01 && p.y.abs() < 2.01, "corner {p:?}");
            assert!(p.x.abs() > 1.9 && p.y.abs() > 1.9, "corner {p:?}");
        }
        assert_eq!(shrunk.loops.len(), 1);
        for trim in &shrunk.uv_loops {
            for &[u, v] in trim {
                assert!(u >= -1e-9 && u <= 1.0 + 1e-9);
                assert!(v >= -1e-9 && v <= 1.0 + 1e-9);
            }
        }
        // Trim points stay on the original circle.
        for p in shrunk.loops[0].points() {
            let r = (p.x.powi(2) + p.y.powi(2)).sqrt();
            assert!((r - 2.0).abs() < 0.05, "trim radius {r}");
        }
    }

    #[test]
    fn unroll_plane_is_exact() {
        let plane = NurbsSurface::plane(Plane::xy(), 4.0, 3.0);
        let mesh = nurbs_unroll_developable(&plane, 8, 6).unwrap();
        assert_eq!(mesh.triangle_count(), 8 * 6 * 2);
        let mut min = Vec3::new(f64::INFINITY, f64::INFINITY, f64::INFINITY);
        let mut max = Vec3::new(f64::NEG_INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
        for pos in &mesh.positions {
            let p = Vec3::from_f32(*pos);
            assert!(p.z.abs() < 1e-6, "unrolled point off plane: {p:?}");
            min.x = min.x.min(p.x);
            min.y = min.y.min(p.y);
            max.x = max.x.max(p.x);
            max.y = max.y.max(p.y);
        }
        assert!((max.x - min.x - 4.0).abs() < 1e-4);
        assert!((max.y - min.y - 3.0).abs() < 1e-4);
        assert!((mesh_area(&mesh) - 12.0).abs() < 1e-3);
        assert!(nurbs_unroll_developable(&plane, 0, 4).is_err());
    }

    #[test]
    fn unroll_cylinder_width_is_circumference() {
        let profile = line(Vec3::new(2.0, 0.0, 0.0), Vec3::new(2.0, 0.0, 5.0));
        let lateral = NurbsSurface::revolve(&profile, Vec3::zero(), Vec3::unit_z(), 360.0);
        // Revolved lateral: u is the profile (height 5), v goes
        // around the circumference; unroll maps u -> x, v -> y.
        let mesh = nurbs_unroll_developable(&lateral, 4, 48).unwrap();
        let mut min = Vec3::new(f64::INFINITY, f64::INFINITY, 0.0);
        let mut max = Vec3::new(f64::NEG_INFINITY, f64::NEG_INFINITY, 0.0);
        for pos in &mesh.positions {
            let p = Vec3::from_f32(*pos);
            min.x = min.x.min(p.x);
            min.y = min.y.min(p.y);
            max.x = max.x.max(p.x);
            max.y = max.y.max(p.y);
        }
        // u (profile/height) maps to x, v (circumference) maps to y.
        let height = max.x - min.x;
        let expected = 2.0 * std::f64::consts::PI * 2.0;
        assert!((height - 5.0).abs() < 1e-3, "height {height}, expected 5");
        let circ = max.y - min.y;
        assert!(
            (circ - expected).abs() / expected < 0.005,
            "circumference {circ}, expected {expected}"
        );
        let area = mesh_area(&mesh);
        assert!((area - expected * 5.0).abs() / (expected * 5.0) < 0.01);
    }

    #[test]
    fn ellipsoid_equation_and_volume() {
        let centre = Vec3::new(1.0, 2.0, 3.0);
        let solid = nurbs_ellipsoid(centre, 2.0, 3.0, 1.0).unwrap();
        assert!(solid.closed);
        assert_eq!(solid.faces.len(), 1);
        let srf = &solid.faces[0].surface;
        for iu in 0..=16 {
            for iv in 0..=24 {
                let p = srf.evaluate(iu as f64 / 16.0, iv as f64 / 24.0);
                let q = ((p.x - centre.x) / 2.0).powi(2)
                    + ((p.y - centre.y) / 3.0).powi(2)
                    + ((p.z - centre.z) / 1.0).powi(2);
                assert!((q - 1.0).abs() < 1e-9, "ellipsoid equation {q} at {p:?}");
            }
        }
        let expected = 4.0 / 3.0 * std::f64::consts::PI * 2.0 * 3.0 * 1.0;
        let volume = solid.volume();
        assert!(
            (volume - expected).abs() / expected < 0.03,
            "volume {volume}, expected {expected}"
        );
        assert!(volume > 0.0);
    }

    #[test]
    fn truncated_cone_frustum_and_cone() {
        let solid = nurbs_truncated_cone(Vec3::zero(), 2.0, 1.0, 3.0).unwrap();
        assert!(solid.closed);
        assert_eq!(solid.faces.len(), 3);
        let lateral = &solid.faces[0].surface;
        for v in [0.0, 0.37, 1.0] {
            let p = lateral.evaluate(0.0, v);
            let r = (p.x.powi(2) + p.y.powi(2)).sqrt();
            assert!((r - 2.0).abs() < 1e-9, "bottom radius {r}");
            let p = lateral.evaluate(1.0, v);
            let r = (p.x.powi(2) + p.y.powi(2)).sqrt();
            assert!((r - 1.0).abs() < 1e-9, "top radius {r}");
            assert!((p.z - 3.0).abs() < 1e-9);
        }
        let expected = std::f64::consts::PI * 3.0 / 3.0 * (4.0 + 2.0 + 1.0);
        let volume = solid.volume();
        assert!(
            (volume - expected).abs() / expected < 0.02,
            "volume {volume}, expected {expected}"
        );

        let cone = nurbs_truncated_cone(Vec3::zero(), 2.0, 0.0, 3.0).unwrap();
        assert_eq!(cone.faces.len(), 2);
        let apex = cone.faces[0].surface.evaluate(1.0, 0.25);
        assert_vec_close(apex, Vec3::new(0.0, 0.0, 3.0), 1e-12);
    }

    #[test]
    fn pyramid_frustum_and_apex() {
        // Square frustum: base circumradius sqrt(2) => side 2 (area 4),
        // top circumradius sqrt(2)/2 => side 1 (area 1), height 3.
        let r = std::f64::consts::SQRT_2;
        let solid = nurbs_pyramid(Vec3::zero(), 4, r, 3.0, r * 0.5).unwrap();
        assert!(solid.closed);
        assert_eq!(solid.faces.len(), 6); // 4 sides + bottom + top
        let expected = 3.0 / 3.0 * (4.0 + 1.0 + 2.0);
        let volume = solid.volume();
        assert!(
            (volume - expected).abs() / expected < 0.02,
            "volume {volume}, expected {expected}"
        );
        assert!(volume > 0.0);

        let apex_solid = nurbs_pyramid(Vec3::zero(), 4, r, 3.0, 0.0).unwrap();
        assert_eq!(apex_solid.faces.len(), 5); // 4 sides + bottom
        let expected_apex = 4.0 * 3.0 / 3.0;
        let volume = apex_solid.volume();
        assert!(
            (volume - expected_apex).abs() / expected_apex < 0.02,
            "volume {volume}, expected {expected_apex}"
        );
        assert!(nurbs_pyramid(Vec3::zero(), 2, r, 3.0, 0.0).is_err());
    }

    #[test]
    fn tube_is_annular_prism() {
        let solid = nurbs_tube(Vec3::zero(), 2.0, 1.0, 4.0).unwrap();
        assert!(solid.closed);
        assert_eq!(solid.faces.len(), 4);
        // Outer lateral radius 2, inner lateral radius 1.
        let (u0, u1) = solid.faces[0].surface.domain_u();
        let p = solid.faces[0].surface.evaluate(u0, (u0 + u1) * 0.5);
        let r = (p.x.powi(2) + p.y.powi(2)).sqrt();
        assert!((r - 2.0).abs() < 1e-9, "outer radius {r}");
        let p = solid.faces[1].surface.evaluate(u0, (u0 + u1) * 0.5);
        let r = (p.x.powi(2) + p.y.powi(2)).sqrt();
        assert!((r - 1.0).abs() < 1e-9, "inner radius {r}");
        // Annulus cap points have radii between 1 and 2.
        let cap = &solid.faces[2].surface;
        for iv in 0..=4 {
            let p = cap.evaluate(0.0, iv as f64 / 4.0);
            let r = (p.x.powi(2) + p.y.powi(2)).sqrt();
            assert!(r >= 1.0 - 1e-9 && r <= 2.0 + 1e-9, "cap radius {r}");
        }
        let expected = std::f64::consts::PI * (4.0 - 1.0) * 4.0;
        let volume = solid.volume();
        assert!(
            (volume - expected).abs() / expected < 0.02,
            "volume {volume}, expected {expected}"
        );
        assert!(volume > 0.0);
    }

    #[test]
    fn cap_planar_holes_closes_open_box() {
        let boxed = BrepSolid::box_solid(Vec3::zero(), 2.0, 3.0, 4.0);
        // faces[0] is the top (+Z) face in box_solid's construction.
        let mut faces = boxed.faces.clone();
        faces.remove(0);
        let open = BrepSolid {
            name: "OpenBox".to_string(),
            faces,
            closed: false,
        };
        let capped = nurbs_cap_planar_holes(&open).unwrap();
        assert!(capped.closed);
        assert_eq!(capped.faces.len(), 6);
        let volume = capped.volume();
        assert!(
            (volume - 24.0).abs() / 24.0 < 0.02,
            "volume {volume}, expected 24"
        );
        assert!(volume > 0.0);
        // Capping again is a no-op (already closed).
        let again = nurbs_cap_planar_holes(&capped).unwrap();
        assert_eq!(again.faces.len(), 6);
        assert!(again.closed);
    }

    #[test]
    fn cap_planar_holes_leaves_closed_solid_unchanged() {
        let solid = BrepSolid::box_solid(Vec3::zero(), 1.0, 2.0, 3.0);
        let capped = nurbs_cap_planar_holes(&solid).unwrap();
        assert_eq!(capped.faces.len(), solid.faces.len());
        assert!(capped.closed);
    }

    #[test]
    fn invalid_inputs_error() {
        assert!(nurbs_edge_srf(&[]).is_err());
        assert!(nurbs_edge_srf(&[line(
            Vec3::zero(),
            Vec3::unit_x()
        )])
        .is_err());
        assert!(nurbs_ellipsoid(Vec3::zero(), -1.0, 1.0, 1.0).is_err());
        assert!(nurbs_ellipsoid(Vec3::zero(), 1.0, 0.0, 1.0).is_err());
        assert!(nurbs_truncated_cone(Vec3::zero(), 0.0, 1.0, 1.0).is_err());
        assert!(nurbs_truncated_cone(Vec3::zero(), 1.0, -0.5, 1.0).is_err());
        assert!(nurbs_truncated_cone(Vec3::zero(), 1.0, 0.5, 0.0).is_err());
        assert!(nurbs_pyramid(Vec3::zero(), 4, 1.0, 1.0, -1.0).is_err());
        assert!(nurbs_tube(Vec3::zero(), 1.0, 1.0, 1.0).is_err());
        assert!(nurbs_tube(Vec3::zero(), 1.0, 2.0, 1.0).is_err());
        assert!(nurbs_tube(Vec3::zero(), 2.0, 1.0, -1.0).is_err());
    }
}
