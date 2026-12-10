//! Wave R6-11A gap-fill: variable-radius fillet / blend / chamfer /
//! offset surfaces, surface tweening, seam / UV rebuild utilities,
//! trim refitting, multi-knot removal, non-uniform curve rebuild,
//! corner fillets, sub-curves, curve offsets (in space and on a
//! surface), curve extension / fitting on a surface, cross-sections,
//! symmetry, surface-tangent setting and crease division.
//!
//! Conventions kept from the rest of the crate: Z-up right-handed
//! coordinates, clamped knot vectors over `[0, 1]` for newly built
//! open curves/surfaces, fractions in `[0, 1]` for parameters that
//! are documented as fractions, and `NurbsError::Invalid` for
//! degenerate input (non-finite geometry, non-positive radii where a
//! radius is required, too few samples, out-of-range fractions).
//!
//! Each Rhino command is exposed as a `nurbs_*` free function taking
//! a parameter bundle named after the command (e.g.
//! [`VariableFilletSrf`]).

use crate::basis::{basis_funs, clamped_uniform_knots, find_span};
use crate::curve::{ControlPoint, NurbsCurve};
use crate::surface::NurbsSurface;
use crate::{NurbsError, NurbsResult};
use openrhino_geom::{Plane, Vec3};

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn invalid(message: impl Into<String>) -> NurbsError {
    NurbsError::Invalid(message.into())
}

fn finite_vec(v: Vec3) -> bool {
    v.x.is_finite() && v.y.is_finite() && v.z.is_finite()
}

fn check_curve(curve: &NurbsCurve, what: &str) -> NurbsResult<()> {
    if curve.control_points.is_empty() {
        return Err(invalid(format!("{what} curve is empty")));
    }
    if curve
        .control_points
        .iter()
        .any(|cp| !finite_vec(cp.pos) || !cp.weight.is_finite() || cp.weight <= 0.0)
    {
        return Err(invalid(format!("{what} curve has invalid control points")));
    }
    Ok(())
}

fn check_surface(srf: &NurbsSurface, what: &str) -> NurbsResult<()> {
    if srf.control_points.is_empty() || srf.num_u == 0 || srf.num_v == 0 {
        return Err(invalid(format!("{what} surface is empty")));
    }
    if srf
        .control_points
        .iter()
        .any(|cp| !finite_vec(cp.pos) || !cp.weight.is_finite() || cp.weight <= 0.0)
    {
        return Err(invalid(format!("{what} surface has invalid control points")));
    }
    Ok(())
}

fn idx(srf: &NurbsSurface, iu: usize, iv: usize) -> usize {
    iu * srf.num_v + iv
}

fn check_finite_list(values: &[f64], what: &str) -> NurbsResult<()> {
    if values.is_empty() {
        return Err(invalid(format!("{what} list must not be empty")));
    }
    if values.iter().any(|v| !v.is_finite()) {
        return Err(invalid(format!("{what} values must be finite")));
    }
    Ok(())
}

/// Piecewise-linear interpolation of a profile list at `t` in `[0, 1]`
/// (a single value is constant).
fn profile_at(values: &[f64], t: f64) -> f64 {
    if values.len() == 1 {
        return values[0];
    }
    let x = t.clamp(0.0, 1.0) * (values.len() - 1) as f64;
    let i = (x.floor() as usize).min(values.len() - 2);
    let f = x - i as f64;
    values[i] + (values[i + 1] - values[i]) * f
}

fn solve_system(matrix: &[Vec<f64>], rhs: &[Vec<f64>]) -> Option<Vec<Vec<f64>>> {
    let n = matrix.len();
    if n == 0 || rhs.len() != n || matrix.iter().any(|r| r.len() != n) {
        return None;
    }
    let m = rhs[0].len();
    if m == 0 || rhs.iter().any(|r| r.len() != m) {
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
            let cand = aug[row][col].abs();
            if cand > pivot_abs {
                pivot_abs = cand;
                pivot_row = row;
            }
        }
        if !(pivot_abs > 1e-12) || !pivot_abs.is_finite() {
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
                    let v = aug[col][j] * factor;
                    aug[row][j] -= v;
                }
            }
        }
    }
    Some(aug.iter().map(|row| row[n..].to_vec()).collect())
}

fn basis_row(count: usize, degree: usize, knots: &[f64], u: f64) -> Vec<f64> {
    let mut out = vec![0.0; count];
    if count == 0 || knots.is_empty() {
        return out;
    }
    let span = find_span(count - 1, degree, u, knots);
    let values = basis_funs(span, u, degree, knots);
    let first = span.saturating_sub(degree);
    for (k, v) in values.iter().enumerate() {
        let id = first + k;
        if id < count {
            out[id] = *v;
        }
    }
    out
}

fn greville(knots: &[f64], degree: usize, count: usize) -> Vec<f64> {
    if count == 0 || knots.is_empty() {
        return Vec::new();
    }
    if degree == 0 {
        return (0..count)
            .map(|i| knots[i.min(knots.len() - 1)])
            .collect();
    }
    (0..count)
        .map(|i| {
            let mut sum = 0.0;
            for k in 1..=degree {
                sum += knots[(i + k).min(knots.len() - 1)];
            }
            sum / degree as f64
        })
        .collect()
}

fn clamp_degree(degree: usize, count: usize) -> usize {
    if count <= 1 {
        1
    } else {
        degree.clamp(1, count - 1)
    }
}

/// Tensor-product surface whose control net interpolates `samples`
/// (taken at the Greville points of the target knot vectors).
/// Falls back to using the samples as control points when the
/// collocation system is singular.
fn surface_from_samples(
    samples: &[Vec<Vec3>],
    degree_u_in: usize,
    degree_v_in: usize,
) -> NurbsResult<NurbsSurface> {
    let num_u = samples.len();
    if num_u < 2 {
        return Err(invalid("surface sample grid needs at least two rows"));
    }
    let num_v = samples[0].len();
    if num_v < 2 || samples.iter().any(|r| r.len() != num_v) {
        return Err(invalid("surface sample grid needs at least two columns"));
    }
    if samples.iter().flatten().any(|p| !finite_vec(*p)) {
        return Err(invalid("surface sample points must be finite"));
    }
    let degree_u = clamp_degree(degree_u_in, num_u);
    let degree_v = clamp_degree(degree_v_in, num_v);
    let knots_u = clamped_uniform_knots(num_u, degree_u);
    let knots_v = clamped_uniform_knots(num_v, degree_v);
    let grev_u = greville(&knots_u, degree_u, num_u);
    let grev_v = greville(&knots_v, degree_v, num_v);
    let fallback = |samples: &[Vec<Vec3>]| -> NurbsResult<NurbsSurface> {
        let cps: Vec<ControlPoint> = samples
            .iter()
            .flatten()
            .map(|&p| ControlPoint::unweighted(p))
            .collect();
        NurbsSurface::new(degree_u, degree_v, knots_u.clone(), knots_v.clone(), num_u, num_v, cps)
    };
    let mat_u: Vec<Vec<f64>> = grev_u.iter().map(|&g| basis_row(num_u, degree_u, &knots_u, g)).collect();
    let mat_v: Vec<Vec<f64>> = grev_v.iter().map(|&g| basis_row(num_v, degree_v, &knots_v, g)).collect();
    let rhs_u: Vec<Vec<f64>> = (0..num_u)
        .map(|iu| {
            let mut row = Vec::with_capacity(num_v * 3);
            for p in &samples[iu] {
                row.extend_from_slice(&[p.x, p.y, p.z]);
            }
            row
        })
        .collect();
    let Some(inter) = solve_system(&mat_u, &rhs_u) else {
        return fallback(samples);
    };
    let mut cps: Vec<ControlPoint> = Vec::with_capacity(num_u * num_v);
    for iu in 0..num_u {
        let rhs_v: Vec<Vec<f64>> = (0..num_v)
            .map(|iv| vec![inter[iu][iv * 3], inter[iu][iv * 3 + 1], inter[iu][iv * 3 + 2]])
            .collect();
        match solve_system(&mat_v, &rhs_v) {
            Some(rows) => {
                for row in &rows {
                    cps.push(ControlPoint::unweighted(Vec3::new(row[0], row[1], row[2])));
                }
            }
            None => return fallback(samples),
        }
    }
    NurbsSurface::new(degree_u, degree_v, knots_u, knots_v, num_u, num_v, cps)
}

fn check_fractions(a: f64, b: f64, what: &str) -> NurbsResult<()> {
    if !a.is_finite() || !b.is_finite() || a < 0.0 || b > 1.0 || !(a < b) {
        return Err(invalid(format!(
            "{what} fractions must satisfy 0 <= start < end <= 1, got ({a}, {b})"
        )));
    }
    Ok(())
}

/// Refit the sub-rectangle of `srf` given by parameter fractions
/// `[fu0, fu1] x [fv0, fv1]` onto a fresh `[0, 1] x [0, 1]` surface
/// with `num_u x num_v` control points.
fn refit_region(
    srf: &NurbsSurface,
    fu0: f64,
    fu1: f64,
    fv0: f64,
    fv1: f64,
    num_u: usize,
    num_v: usize,
    degree_u_in: usize,
    degree_v_in: usize,
) -> NurbsResult<NurbsSurface> {
    check_surface(srf, "refit")?;
    check_fractions(fu0, fu1, "u")?;
    check_fractions(fv0, fv1, "v")?;
    if num_u < 2 || num_v < 2 {
        return Err(invalid("refit surface needs at least 2x2 control points"));
    }
    let degree_u = clamp_degree(degree_u_in, num_u);
    let degree_v = clamp_degree(degree_v_in, num_v);
    let knots_u = clamped_uniform_knots(num_u, degree_u);
    let knots_v = clamped_uniform_knots(num_v, degree_v);
    let grev_u = greville(&knots_u, degree_u, num_u);
    let grev_v = greville(&knots_v, degree_v, num_v);
    let (u0, u1) = srf.domain_u();
    let (v0, v1) = srf.domain_v();
    let samples: Vec<Vec<Vec3>> = grev_u
        .iter()
        .map(|&g| {
            let fu = fu0 + (fu1 - fu0) * g;
            let u = u0 + (u1 - u0) * fu;
            grev_v
                .iter()
                .map(|&gv| {
                    let fv = fv0 + (fv1 - fv0) * gv;
                    srf.evaluate(u, v0 + (v1 - v0) * fv)
                })
                .collect()
        })
        .collect();
    surface_from_samples(&samples, degree_u, degree_v)
}

fn point_at_fraction(curve: &NurbsCurve, t: f64) -> Vec3 {
    let (a, b) = curve.domain();
    if !(b > a) {
        return curve.evaluate(a);
    }
    curve.evaluate(a + (b - a) * t.clamp(0.0, 1.0))
}

/// Interpolating curve through sampled points (cubic when possible,
/// arbitrary requested degree for open curves).
fn build_curve(pts: &[Vec3], closed: bool, degree: usize) -> NurbsResult<NurbsCurve> {
    if pts.len() < 2 {
        return Err(invalid("a curve needs at least two points"));
    }
    if pts.iter().any(|p| !finite_vec(*p)) {
        return Err(invalid("curve points must be finite"));
    }
    if pts.len() == 2 && !closed {
        return Ok(NurbsCurve::line(pts[0], pts[1]));
    }
    if closed || degree == 3 {
        if let Ok(c) = NurbsCurve::interpolate_cubic(pts, closed) {
            return Ok(c);
        }
    }
    if degree == 1 {
        return NurbsCurve::polyline(pts, closed);
    }
    // Open chord-length interpolation at an arbitrary degree.
    if !closed {
        let n = pts.len();
        let p = clamp_degree(degree, n);
        if let Ok(c) = interpolate_open(pts, p) {
            return Ok(c);
        }
    }
    if let Ok(c) = NurbsCurve::interpolate_cubic(pts, closed) {
        return Ok(c);
    }
    let deg = 3usize.min(pts.len() - 1).max(1);
    NurbsCurve::from_control_points(pts, deg, closed)
}

fn interpolate_open(pts: &[Vec3], degree: usize) -> NurbsResult<NurbsCurve> {
    let n = pts.len();
    let p = degree.clamp(1, n - 1);
    let mut params = vec![0.0f64; n];
    let mut incs: Vec<f64> = pts.windows(2).map(|w| w[0].distance(w[1])).collect();
    if incs.iter().any(|d| *d <= 0.0) {
        incs = vec![1.0; n - 1];
    }
    let total: f64 = incs.iter().sum();
    if !(total > 0.0) {
        return Err(invalid("points must span a positive length"));
    }
    let mut acc = 0.0;
    for i in 1..n {
        acc += incs[i - 1];
        params[i] = acc / total;
    }
    // Averaged (non-uniform) knots.
    let mut knots = vec![0.0; n + p + 1];
    for slot in knots.iter_mut().skip(n) {
        *slot = 1.0;
    }
    if p > 0 {
        for j in 1..=(n - p - 1).min(n.saturating_sub(1)) {
            if j + p <= n {
                knots[p + j] = params[j..j + p].iter().sum::<f64>() / p as f64;
            }
        }
    }
    if n > p + 1 {
        for j in 1..=(n - p - 1) {
            knots[p + j] = params[j..j + p].iter().sum::<f64>() / p as f64;
        }
    }
    let matrix: Vec<Vec<f64>> = params.iter().map(|&u| basis_row(n, p, &knots, u)).collect();
    let rhs: Vec<Vec<f64>> = pts.iter().map(|q| vec![q.x, q.y, q.z]).collect();
    match solve_system(&matrix, &rhs) {
        Some(rows) => {
            let cps: Vec<ControlPoint> = rows
                .iter()
                .map(|r| ControlPoint::unweighted(Vec3::new(r[0], r[1], r[2])))
                .collect();
            NurbsCurve::new(p, knots, cps, false)
        }
        None => Err(invalid("interpolation system is singular")),
    }
}

/// Edge parameterisation: edges 0/1 run along `v` at `u_min`/`u_max`,
/// edges 2/3 run along `u` at `v_min`/`v_max`.
fn edge_uv(srf: &NurbsSurface, edge: usize, t: f64) -> (f64, f64) {
    let (u0, u1) = srf.domain_u();
    let (v0, v1) = srf.domain_v();
    let tc = t.clamp(0.0, 1.0);
    match edge {
        0 => (u0, v0 + (v1 - v0) * tc),
        1 => (u1, v0 + (v1 - v0) * tc),
        2 => (u0 + (u1 - u0) * tc, v0),
        _ => (u0 + (u1 - u0) * tc, v1),
    }
}

fn edge_point(srf: &NurbsSurface, edge: usize, t: f64) -> Vec3 {
    let (u, v) = edge_uv(srf, edge, t);
    srf.evaluate(u, v)
}

/// Unit direction pointing from the edge into the surface, estimated
/// from a point slightly inside the surface.
fn edge_interior_dir(srf: &NurbsSurface, edge: usize, t: f64) -> Vec3 {
    let (u0, u1) = srf.domain_u();
    let (v0, v1) = srf.domain_v();
    let tc = t.clamp(0.0, 1.0);
    let eps = 0.05;
    let (u_edge, v_edge, u_in, v_in) = match edge {
        0 => (u0, v0 + (v1 - v0) * tc, u0 + (u1 - u0) * eps, v0 + (v1 - v0) * tc),
        1 => (u1, v0 + (v1 - v0) * tc, u1 - (u1 - u0) * eps, v0 + (v1 - v0) * tc),
        2 => (u0 + (u1 - u0) * tc, v0, u0 + (u1 - u0) * tc, v0 + (v1 - v0) * eps),
        _ => (u0 + (u1 - u0) * tc, v1, u0 + (u1 - u0) * tc, v1 - (v1 - v0) * eps),
    };
    let dir = srf.evaluate(u_in, v_in) - srf.evaluate(u_edge, v_edge);
    dir.normalize()
}

/// Best-matching edge of `s2` for `edge` of `s1`: returns
/// `(edge, reversed)` minimising the total endpoint gap.
fn matched_edge(s1: &NurbsSurface, s2: &NurbsSurface, edge: usize) -> (usize, bool) {
    let a0 = edge_point(s1, edge, 0.0);
    let a1 = edge_point(s1, edge, 1.0);
    let mut best = (0usize, false);
    let mut best_gap = f64::INFINITY;
    for e in 0..4 {
        let b0 = edge_point(s2, e, 0.0);
        let b1 = edge_point(s2, e, 1.0);
        let direct = a0.distance(b0) + a1.distance(b1);
        let rev = a0.distance(b1) + a1.distance(b0);
        if direct < best_gap {
            best_gap = direct;
            best = (e, false);
        }
        if rev < best_gap {
            best_gap = rev;
            best = (e, true);
        }
    }
    best
}

/// Shared builder for the variable strip surfaces between two
/// surfaces sharing an edge. `profile` maps `(common_point, in1,
/// in2, t)` to the profile control points across the strip.
fn variable_strip<F>(
    s1: &NurbsSurface,
    s2: &NurbsSurface,
    edge: usize,
    samples: usize,
    profile: F,
) -> NurbsResult<NurbsSurface>
where
    F: Fn(Vec3, Vec3, Vec3, f64) -> Vec<Vec3>,
{
    check_surface(s1, "first")?;
    check_surface(s2, "second")?;
    if edge > 3 {
        return Err(invalid(format!("edge index {edge} out of range (expected 0..=3)")));
    }
    if samples < 2 {
        return Err(invalid("variable strip needs at least two stations"));
    }
    let (edge2, reversed) = matched_edge(s1, s2, edge);
    let mut rows: Vec<Vec<Vec3>> = Vec::with_capacity(samples);
    for i in 0..samples {
        let t = i as f64 / (samples - 1) as f64;
        let t2 = if reversed { 1.0 - t } else { t };
        let p1 = edge_point(s1, edge, t);
        let p2 = edge_point(s2, edge2, t2);
        let point = (p1 + p2).scale(0.5);
        let in1 = edge_interior_dir(s1, edge, t);
        let in2 = edge_interior_dir(s2, edge2, t2);
        rows.push(profile(point, in1, in2, t));
    }
    let num_v = rows[0].len();
    let degree_v = clamp_degree(num_v - 1, num_v).max(1).min(num_v - 1);
    let degree_u = clamp_degree(3, samples);
    let knots_u = clamped_uniform_knots(samples, degree_u);
    let knots_v = clamped_uniform_knots(num_v, degree_v);
    let cps: Vec<ControlPoint> = rows
        .iter()
        .flatten()
        .map(|&p| ControlPoint::unweighted(p))
        .collect();
    NurbsSurface::new(degree_u, degree_v, knots_u, knots_v, samples, num_v, cps)
}

// ---------------------------------------------------------------------------
// Parameter bundles (named after the Rhino commands)
// ---------------------------------------------------------------------------

/// Parameters for [`nurbs_variable_fillet_srf`] (`VariableFilletSrf`):
/// fillet radii along the shared edge (interpolated piecewise
/// linearly; a single value is constant) and the number of stations.
#[derive(Debug, Clone, PartialEq)]
pub struct VariableFilletSrf {
    pub radii: Vec<f64>,
    pub samples: usize,
}

impl VariableFilletSrf {
    pub fn new(radii: Vec<f64>, samples: usize) -> Self {
        Self { radii, samples }
    }

    /// Constant radius.
    pub fn constant(radius: f64, samples: usize) -> Self {
        Self {
            radii: vec![radius],
            samples,
        }
    }
}

/// Parameters for [`nurbs_variable_blend_srf`] (`VariableBlendSrf`).
#[derive(Debug, Clone, PartialEq)]
pub struct VariableBlendSrf {
    pub radii: Vec<f64>,
    pub samples: usize,
}

impl VariableBlendSrf {
    pub fn new(radii: Vec<f64>, samples: usize) -> Self {
        Self { radii, samples }
    }

    pub fn constant(radius: f64, samples: usize) -> Self {
        Self {
            radii: vec![radius],
            samples,
        }
    }
}

/// Parameters for [`nurbs_variable_chamfer_srf`] (`VariableChamferSrf`):
/// chamfer distances along the shared edge on each face.
#[derive(Debug, Clone, PartialEq)]
pub struct VariableChamferSrf {
    pub dist1: Vec<f64>,
    pub dist2: Vec<f64>,
    pub samples: usize,
}

impl VariableChamferSrf {
    pub fn new(dist1: Vec<f64>, dist2: Vec<f64>, samples: usize) -> Self {
        Self {
            dist1,
            dist2,
            samples,
        }
    }

    pub fn constant(dist1: f64, dist2: f64, samples: usize) -> Self {
        Self {
            dist1: vec![dist1],
            dist2: vec![dist2],
            samples,
        }
    }
}

/// Parameters for [`nurbs_variable_offset_srf`] (`VariableOffsetSrf`):
/// offset distances along `u` (interpolated piecewise linearly).
#[derive(Debug, Clone, PartialEq)]
pub struct VariableOffsetSrf {
    pub distances: Vec<f64>,
}

impl VariableOffsetSrf {
    pub fn new(distances: Vec<f64>) -> Self {
        Self { distances }
    }

    pub fn constant(distance: f64) -> Self {
        Self {
            distances: vec![distance],
        }
    }
}

/// Parameters for [`nurbs_tween_surfaces`] (`TweenSurfaces`):
/// `count` intermediate surfaces between the two inputs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TweenSurfaces {
    pub count: usize,
}

impl TweenSurfaces {
    pub fn new(count: usize) -> Self {
        Self { count }
    }
}

/// Parameters for [`nurbs_srf_seam`] (`SrfSeam`): seam position as a
/// fraction of the `u` domain.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SrfSeam {
    pub u: f64,
}

impl SrfSeam {
    pub fn new(u: f64) -> Self {
        Self { u }
    }
}

/// Parameters for [`nurbs_rebuild_uv`] (`RebuildUV`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RebuildUV {
    pub num_u: usize,
    pub num_v: usize,
    pub degree_u: usize,
    pub degree_v: usize,
}

impl RebuildUV {
    pub fn new(num_u: usize, num_v: usize, degree_u: usize, degree_v: usize) -> Self {
        Self {
            num_u,
            num_v,
            degree_u,
            degree_v,
        }
    }
}

/// Parameters for [`nurbs_make_uniform_uv`] (`MakeUniformUV`): new
/// control-point counts; degrees are kept from the input surface.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MakeUniformUV {
    pub num_u: usize,
    pub num_v: usize,
}

impl MakeUniformUV {
    pub fn new(num_u: usize, num_v: usize) -> Self {
        Self { num_u, num_v }
    }
}

/// Parameters for [`nurbs_refit_trim`] (`RefitTrim`): the retained
/// sub-rectangle as domain fractions, refit onto `[0, 1]^2`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RefitTrim {
    pub u0: f64,
    pub u1: f64,
    pub v0: f64,
    pub v1: f64,
    pub num_u: usize,
    pub num_v: usize,
}

impl RefitTrim {
    pub fn new(u0: f64, u1: f64, v0: f64, v1: f64, num_u: usize, num_v: usize) -> Self {
        Self {
            u0,
            u1,
            v0,
            v1,
            num_u,
            num_v,
        }
    }
}

/// Parameters for [`nurbs_split_refit_surface`] (`SplitRefitSurface`):
/// split at fraction `u` of the `u` domain; zero counts keep the
/// input counts.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SplitRefitSurface {
    pub u: f64,
    pub num_u: usize,
    pub num_v: usize,
}

impl SplitRefitSurface {
    pub fn new(u: f64, num_u: usize, num_v: usize) -> Self {
        Self { u, num_u, num_v }
    }
}

/// Parameters for [`nurbs_remove_multi_knot`] (`RemoveMultiKnot`):
/// remove one occurrence of the interior knot `value` (absolute
/// parameter) from the `u` (`along_u`) or `v` knot vector.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RemoveMultiKnot {
    pub along_u: bool,
    pub value: f64,
}

impl RemoveMultiKnot {
    pub fn new(along_u: bool, value: f64) -> Self {
        Self { along_u, value }
    }
}

/// Parameters for [`nurbs_rebuild_crv_non_uniform`]
/// (`RebuildCrvNonUniform`): rebuilt control-point count and degree;
/// interior knots follow chord-length (non-uniform) spacing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RebuildCrvNonUniform {
    pub num_cps: usize,
    pub degree: usize,
}

impl RebuildCrvNonUniform {
    pub fn new(num_cps: usize, degree: usize) -> Self {
        Self { num_cps, degree }
    }
}

/// Parameters for [`nurbs_fillet_corners`] (`FilletCorners`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FilletCorners {
    pub radius: f64,
}

impl FilletCorners {
    pub fn new(radius: f64) -> Self {
        Self { radius }
    }
}

/// Parameters for [`nurbs_sub_crv`] (`SubCrv`): sub-curve parameter
/// range as domain fractions.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SubCrv {
    pub t0: f64,
    pub t1: f64,
}

impl SubCrv {
    pub fn new(t0: f64, t1: f64) -> Self {
        Self { t0, t1 }
    }
}

/// Parameters for [`nurbs_offset_multiple`] (`OffsetMultiple`):
/// one offset curve per distance.
#[derive(Debug, Clone, PartialEq)]
pub struct OffsetMultiple {
    pub distances: Vec<f64>,
}

impl OffsetMultiple {
    pub fn new(distances: Vec<f64>) -> Self {
        Self { distances }
    }
}

/// Parameters for [`nurbs_offset_normal`] (`OffsetNormal`): single
/// offset along the curve normal (in-plane for planar curves).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OffsetNormal {
    pub distance: f64,
}

impl OffsetNormal {
    pub fn new(distance: f64) -> Self {
        Self { distance }
    }
}

/// Parameters for [`nurbs_offset_crv_on_srf`] (`OffsetCrvOnSrf`):
/// in-surface offset distance.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OffsetCrvOnSrf {
    pub distance: f64,
}

impl OffsetCrvOnSrf {
    pub fn new(distance: f64) -> Self {
        Self { distance }
    }
}

/// Parameters for [`nurbs_extend_crv_on_srf`] (`ExtendCrvOnSrf`):
/// extension lengths at the start/end as fractions of the surface
/// parameter spans (clamped to the surface domain).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ExtendCrvOnSrf {
    pub start: f64,
    pub end: f64,
}

impl ExtendCrvOnSrf {
    pub fn new(start: f64, end: f64) -> Self {
        Self { start, end }
    }
}

/// Parameters for [`nurbs_fit_curve_to_surface`]
/// (`FitCurveToSurface`): number of samples projected; zero selects
/// a default based on the input curve.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FitCurveToSurface {
    pub samples: usize,
}

impl FitCurveToSurface {
    pub fn new(samples: usize) -> Self {
        Self { samples }
    }
}

/// Parameters for [`nurbs_csec`] (`CSec`): the section plane.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CSec {
    pub plane: Plane,
}

impl CSec {
    pub fn new(plane: Plane) -> Self {
        Self { plane }
    }
}

/// Parameters for [`nurbs_symmetry`] (`Symmetry`): the mirror plane.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Symmetry {
    pub plane: Plane,
}

impl Symmetry {
    pub fn new(plane: Plane) -> Self {
        Self { plane }
    }
}

/// Parameters for [`nurbs_set_surface_tangent`] (`SetSurfaceTangent`):
/// the point (domain fractions `u`, `v`) whose `u`-tangent is driven
/// toward `tangent`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SetSurfaceTangent {
    pub u: f64,
    pub v: f64,
    pub tangent: Vec3,
}

impl SetSurfaceTangent {
    pub fn new(u: f64, v: f64, tangent: Vec3) -> Self {
        Self { u, v, tangent }
    }
}

/// Parameters for [`nurbs_divide_along_creases`]
/// (`DivideAlongCreases`): dihedral angle threshold in degrees.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DivideAlongCreases {
    pub angle_deg: f64,
}

impl DivideAlongCreases {
    pub fn new(angle_deg: f64) -> Self {
        Self { angle_deg }
    }
}

// ---------------------------------------------------------------------------
// Variable fillet / blend / chamfer / offset surfaces
// ---------------------------------------------------------------------------

/// Variable fillet surface (`VariableFilletSrf`): a quadratic-arc
/// strip between the tangent points on the two faces,
/// `P + in_i * r(t)`, along the shared edge (best-matching edge of
/// the second surface; `edge` is on the first surface, 0..=3). The
/// profile control point is `P + in_1 r + in_2 r`, so for a
/// right-angle corner the strip is the exact tangent arc's
/// quadratic representation. Radii must be positive.
pub fn nurbs_variable_fillet_srf(
    s1: &NurbsSurface,
    s2: &NurbsSurface,
    edge: usize,
    params: &VariableFilletSrf,
) -> NurbsResult<NurbsSurface> {
    check_finite_list(&params.radii, "fillet radius")?;
    if params.radii.iter().any(|&r| r <= 0.0) {
        return Err(invalid("fillet radii must be positive"));
    }
    let radii = params.radii.clone();
    variable_strip(s1, s2, edge, params.samples, move |p, in1, in2, t| {
        let r = profile_at(&radii, t);
        vec![
            p + in1.scale(r),
            p + in1.scale(r) + in2.scale(r),
            p + in2.scale(r),
        ]
    })
}

/// Variable blend surface (`VariableBlendSrf`): like the variable
/// fillet but with a cubic profile whose interior control points sit
/// halfway from the tangent points toward the edge, giving a
/// smoother (larger) blend. Radii may be zero (the strip then
/// collapses onto the edge) but must not be negative.
pub fn nurbs_variable_blend_srf(
    s1: &NurbsSurface,
    s2: &NurbsSurface,
    edge: usize,
    params: &VariableBlendSrf,
) -> NurbsResult<NurbsSurface> {
    check_finite_list(&params.radii, "blend radius")?;
    if params.radii.iter().any(|&r| r < 0.0) {
        return Err(invalid("blend radii must be non-negative"));
    }
    let radii = params.radii.clone();
    variable_strip(s1, s2, edge, params.samples, move |p, in1, in2, t| {
        let r = profile_at(&radii, t);
        let a = p + in1.scale(r);
        let b = p + in2.scale(r);
        vec![
            a,
            a.lerp(p, 0.5) + in1.scale(r * 0.25),
            b.lerp(p, 0.5) + in2.scale(r * 0.25),
            b,
        ]
    })
}

/// Variable chamfer surface (`VariableChamferSrf`): a flat strip
/// between `P + in_1 * d1(t)` and `P + in_2 * d2(t)` (degree 1
/// across). Distances must be non-negative.
pub fn nurbs_variable_chamfer_srf(
    s1: &NurbsSurface,
    s2: &NurbsSurface,
    edge: usize,
    params: &VariableChamferSrf,
) -> NurbsResult<NurbsSurface> {
    check_finite_list(&params.dist1, "chamfer distance 1")?;
    check_finite_list(&params.dist2, "chamfer distance 2")?;
    if params.dist1.iter().chain(params.dist2.iter()).any(|&d| d < 0.0) {
        return Err(invalid("chamfer distances must be non-negative"));
    }
    let d1 = params.dist1.clone();
    let d2 = params.dist2.clone();
    variable_strip(s1, s2, edge, params.samples, move |p, in1, in2, t| {
        vec![
            p + in1.scale(profile_at(&d1, t)),
            p + in2.scale(profile_at(&d2, t)),
        ]
    })
}

/// Variable offset surface (`VariableOffsetSrf`): every control
/// point moves along the surface normal (evaluated at its Greville
/// parameters) by the distance interpolated along `u`. Exact for
/// planes with a constant distance.
pub fn nurbs_variable_offset_srf(
    srf: &NurbsSurface,
    params: &VariableOffsetSrf,
) -> NurbsResult<NurbsSurface> {
    check_surface(srf, "variable-offset")?;
    check_finite_list(&params.distances, "offset distance")?;
    let grev_u = greville(&srf.knots_u, srf.degree_u, srf.num_u);
    let grev_v = greville(&srf.knots_v, srf.degree_v, srf.num_v);
    let mut cps = Vec::with_capacity(srf.control_points.len());
    for iu in 0..srf.num_u {
        let fu = if srf.num_u > 1 {
            iu as f64 / (srf.num_u - 1) as f64
        } else {
            0.0
        };
        let dist = profile_at(&params.distances, fu);
        for iv in 0..srf.num_v {
            let cp = srf.control_points[idx(srf, iu, iv)];
            let n = srf.normal(grev_u[iu], grev_v[iv]);
            cps.push(ControlPoint::new(cp.pos + n.scale(dist), cp.weight));
        }
    }
    NurbsSurface::new(
        srf.degree_u,
        srf.degree_v,
        srf.knots_u.clone(),
        srf.knots_v.clone(),
        srf.num_u,
        srf.num_v,
        cps,
    )
}

// ---------------------------------------------------------------------------
// Tween surfaces
// ---------------------------------------------------------------------------

/// Tween surfaces (`TweenSurfaces`): `count` evenly interpolated
/// surfaces between `s1` and `s2` (linear interpolation of sampled
/// points, refit on a common grid). `count == 0` yields an empty
/// vector.
pub fn nurbs_tween_surfaces(
    s1: &NurbsSurface,
    s2: &NurbsSurface,
    params: &TweenSurfaces,
) -> NurbsResult<Vec<NurbsSurface>> {
    check_surface(s1, "tween first")?;
    check_surface(s2, "tween second")?;
    if params.count == 0 {
        return Ok(Vec::new());
    }
    let num_u = s1.num_u.max(s2.num_u).max(2);
    let num_v = s1.num_v.max(s2.num_v).max(2);
    let degree_u = clamp_degree(s1.degree_u.max(s2.degree_u), num_u);
    let degree_v = clamp_degree(s1.degree_v.max(s2.degree_v), num_v);
    let knots_u = clamped_uniform_knots(num_u, degree_u);
    let knots_v = clamped_uniform_knots(num_v, degree_v);
    let grev_u = greville(&knots_u, degree_u, num_u);
    let grev_v = greville(&knots_v, degree_v, num_v);
    let (a_u0, a_u1) = s1.domain_u();
    let (a_v0, a_v1) = s1.domain_v();
    let (b_u0, b_u1) = s2.domain_u();
    let (b_v0, b_v1) = s2.domain_v();
    let grid = |srf: &NurbsSurface, u0: f64, u1: f64, v0: f64, v1: f64| -> Vec<Vec<Vec3>> {
        grev_u
            .iter()
            .map(|&g| {
                grev_v
                    .iter()
                    .map(|&gv| srf.evaluate(u0 + (u1 - u0) * g, v0 + (v1 - v0) * gv))
                    .collect()
            })
            .collect()
    };
    let ga = grid(s1, a_u0, a_u1, a_v0, a_v1);
    let gb = grid(s2, b_u0, b_u1, b_v0, b_v1);
    let mut out = Vec::with_capacity(params.count);
    for k in 0..params.count {
        let t = (k + 1) as f64 / (params.count + 1) as f64;
        let samples: Vec<Vec<Vec3>> = (0..num_u)
            .map(|iu| (0..num_v).map(|iv| ga[iu][iv].lerp(gb[iu][iv], t)).collect())
            .collect();
        out.push(surface_from_samples(&samples, degree_u, degree_v)?);
    }
    Ok(out)
}

// ---------------------------------------------------------------------------
// Seam / UV rebuild utilities
// ---------------------------------------------------------------------------

/// Surface seam (`SrfSeam`): move the `u` seam to fraction
/// `params.u` of the domain. The wrapped parameterisation is refit
/// on a grid with a duplicated seam row, so the surface starts at
/// the old seam position and wraps around.
pub fn nurbs_srf_seam(srf: &NurbsSurface, params: &SrfSeam) -> NurbsResult<NurbsSurface> {
    check_surface(srf, "seam")?;
    if !params.u.is_finite() || params.u < 0.0 || params.u >= 1.0 {
        return Err(invalid(format!(
            "seam fraction must lie in [0, 1), got {}",
            params.u
        )));
    }
    if params.u == 0.0 {
        return Ok(srf.clone());
    }
    let num_u = srf.num_u + 1;
    let num_v = srf.num_v;
    let degree_u = clamp_degree(srf.degree_u, num_u);
    let degree_v = clamp_degree(srf.degree_v, num_v);
    let knots_u = clamped_uniform_knots(num_u, degree_u);
    let knots_v = clamped_uniform_knots(num_v, degree_v);
    let grev_u = greville(&knots_u, degree_u, num_u);
    let grev_v = greville(&knots_v, degree_v, num_v);
    let (u0, u1) = srf.domain_u();
    let (v0, v1) = srf.domain_v();
    let samples: Vec<Vec<Vec3>> = grev_u
        .iter()
        .map(|&g| {
            let wrapped = (params.u + g).fract();
            let u = u0 + (u1 - u0) * wrapped;
            grev_v
                .iter()
                .map(|&gv| srf.evaluate(u, v0 + (v1 - v0) * gv))
                .collect()
        })
        .collect();
    surface_from_samples(&samples, degree_u, degree_v)
}

/// Rebuild UV (`RebuildUV`): refit the whole surface with the given
/// control-point counts and degrees (uniform interior knots over
/// `[0, 1]`), sampling the original surface at the new Greville
/// parameters.
pub fn nurbs_rebuild_uv(srf: &NurbsSurface, params: &RebuildUV) -> NurbsResult<NurbsSurface> {
    if params.degree_u == 0 || params.degree_v == 0 {
        return Err(invalid("rebuild degrees must be at least 1"));
    }
    refit_region(
        srf,
        0.0,
        1.0,
        0.0,
        1.0,
        params.num_u,
        params.num_v,
        params.degree_u,
        params.degree_v,
    )
}

/// Make uniform UV (`MakeUniformUV`): like [`nurbs_rebuild_uv`] but
/// keeping the input degrees, so the parameterisation becomes
/// uniform over `[0, 1]^2` with the requested resolution.
pub fn nurbs_make_uniform_uv(srf: &NurbsSurface, params: &MakeUniformUV) -> NurbsResult<NurbsSurface> {
    check_surface(srf, "make-uniform-uv")?;
    refit_region(
        srf,
        0.0,
        1.0,
        0.0,
        1.0,
        params.num_u,
        params.num_v,
        srf.degree_u,
        srf.degree_v,
    )
}

/// Refit trim (`RefitTrim`): refit the retained sub-rectangle
/// `[u0, u1] x [v0, v1]` (domain fractions) as a standalone surface
/// over `[0, 1]^2`, keeping the input degrees.
pub fn nurbs_refit_trim(srf: &NurbsSurface, params: &RefitTrim) -> NurbsResult<NurbsSurface> {
    check_surface(srf, "refit-trim")?;
    refit_region(
        srf,
        params.u0,
        params.u1,
        params.v0,
        params.v1,
        params.num_u,
        params.num_v,
        srf.degree_u,
        srf.degree_v,
    )
}

/// Split refit surface (`SplitRefitSurface`): split at fraction
/// `params.u` of the `u` domain and refit both halves over
/// `[0, 1]` parameter domains. Zero counts keep the input counts.
pub fn nurbs_split_refit_surface(
    srf: &NurbsSurface,
    params: &SplitRefitSurface,
) -> NurbsResult<(NurbsSurface, NurbsSurface)> {
    check_surface(srf, "split-refit")?;
    if !params.u.is_finite() || params.u <= 0.0 || params.u >= 1.0 {
        return Err(invalid(format!(
            "split fraction must lie in (0, 1), got {}",
            params.u
        )));
    }
    let num_u = if params.num_u == 0 { srf.num_u } else { params.num_u };
    let num_v = if params.num_v == 0 { srf.num_v } else { params.num_v };
    let left = refit_region(srf, 0.0, params.u, 0.0, 1.0, num_u, num_v, srf.degree_u, srf.degree_v)?;
    let right = refit_region(
        srf,
        params.u,
        1.0,
        0.0,
        1.0,
        num_u,
        num_v,
        srf.degree_u,
        srf.degree_v,
    )?;
    Ok((left, right))
}

/// Remove multi-knot (`RemoveMultiKnot`): remove one occurrence of
/// the interior knot `value` from the `u`/`v` knot vector and refit
/// the control net (one fewer control point in that direction) by
/// sampling the original surface at the reduced Greville points.
/// Exact for planes and for surfaces whose shape the reduced basis
/// still spans.
pub fn nurbs_remove_multi_knot(
    srf: &NurbsSurface,
    params: &RemoveMultiKnot,
) -> NurbsResult<NurbsSurface> {
    check_surface(srf, "remove-multi-knot")?;
    if !params.value.is_finite() {
        return Err(invalid("knot value must be finite"));
    }
    let (knots, degree, count, along_u) = if params.along_u {
        (srf.knots_u.clone(), srf.degree_u, srf.num_u, true)
    } else {
        (srf.knots_v.clone(), srf.degree_v, srf.num_v, false)
    };
    if degree == 0 {
        return Err(invalid("cannot remove a knot from a degree-0 direction"));
    }
    if count <= degree + 1 {
        return Err(invalid("removing this knot would leave too few control points"));
    }
    // Interior knot slots: indices (degree+1) .. len-(degree+1).
    let lo = degree + 1;
    let hi = knots.len().saturating_sub(degree + 1);
    let mut found: Option<usize> = None;
    for i in lo..hi {
        if (knots[i] - params.value).abs() <= 1e-9 {
            found = Some(i);
            break;
        }
    }
    let Some(slot) = found else {
        return Err(invalid(format!(
            "knot {} is not an interior knot of the selected knot vector",
            params.value
        )));
    };
    let mut new_knots = knots.clone();
    new_knots.remove(slot);
    let new_count = count - 1;
    let grev_new = greville(&new_knots, degree, new_count);
    let grev_other = if along_u {
        greville(&srf.knots_v, srf.degree_v, srf.num_v)
    } else {
        greville(&srf.knots_u, srf.degree_u, srf.num_u)
    };
    let samples: Vec<Vec<Vec3>> = (0..new_count)
        .map(|i| {
            (0..srf.num_v.max(srf.num_u).min(if along_u { srf.num_v } else { srf.num_u }))
                .map(|j| {
                    if along_u {
                        srf.evaluate(grev_new[i], grev_other[j])
                    } else {
                        srf.evaluate(grev_other[j], grev_new[i])
                    }
                })
                .collect()
        })
        .collect();
    // surface_from_samples expects rows along u; transpose when the
    // removed knot was in v so rows follow the original indexing.
    let (num_u, num_v, samples) = if along_u {
        (new_count, srf.num_v, samples)
    } else {
        let transposed: Vec<Vec<Vec3>> = (0..srf.num_u)
            .map(|iu| samples.iter().map(|row| row[iu]).collect())
            .collect();
        (srf.num_u, new_count, transposed)
    };
    let out = surface_from_samples(&samples, srf.degree_u, srf.degree_v)?;
    // Restore the exact reduced knot vector along the edited axis
    // (surface_from_samples built uniform knots); control points
    // interpolate the original at the reduced Greville points.
    let cps = out.control_points.clone();
    let (knots_u, knots_v) = if along_u {
        (new_knots, out.knots_v.clone())
    } else {
        (out.knots_u.clone(), new_knots)
    };
    NurbsSurface::new(out.degree_u, out.degree_v, knots_u, knots_v, num_u, num_v, cps)
}

// ---------------------------------------------------------------------------
// Curve operations
// ---------------------------------------------------------------------------

/// Rebuild curve non-uniform (`RebuildCrvNonUniform`): resample the
/// curve at equal arc lengths and interpolate with chord-length
/// (non-uniform) knots, yielding `num_cps` control points of the
/// requested degree.
pub fn nurbs_rebuild_crv_non_uniform(
    curve: &NurbsCurve,
    params: &RebuildCrvNonUniform,
) -> NurbsResult<NurbsCurve> {
    check_curve(curve, "rebuild-non-uniform")?;
    if params.num_cps < 2 {
        return Err(invalid("rebuild needs at least two control points"));
    }
    if params.degree == 0 {
        return Err(invalid("rebuild degree must be at least 1"));
    }
    if params.num_cps == 2 && !curve.closed {
        return Ok(NurbsCurve::line(curve.start_point(), curve.end_point()));
    }
    // Dense samples, then equal-arc-length selection.
    let dense = 257usize;
    let dense_pts: Vec<Vec3> = (0..dense)
        .map(|i| point_at_fraction(curve, i as f64 / (dense - 1) as f64))
        .collect();
    let mut cum = vec![0.0f64; dense];
    for i in 1..dense {
        cum[i] = cum[i - 1] + dense_pts[i].distance(dense_pts[i - 1]);
    }
    if curve.closed {
        cum[0] = 0.0;
    }
    let total = cum[dense - 1] + if curve.closed && dense > 1 {
        dense_pts[dense - 1].distance(dense_pts[0])
    } else {
        0.0
    };
    if !(total > 0.0) {
        return Err(invalid("curve has zero length"));
    }
    let target_count = if curve.closed { params.num_cps } else { params.num_cps };
    let mut pts: Vec<Vec3> = Vec::with_capacity(target_count);
    for k in 0..target_count {
        let target = if curve.closed {
            total * k as f64 / target_count as f64
        } else {
            total * k as f64 / (target_count - 1) as f64
        };
        // Find dense segment containing `target` arc length.
        let mut seg = dense - 2;
        for i in 1..dense {
            if cum[i] >= target {
                seg = i - 1;
                break;
            }
        }
        let seg_len = (cum[seg + 1] - cum[seg]).max(1e-300);
        let f = ((target - cum[seg]) / seg_len).clamp(0.0, 1.0);
        pts.push(dense_pts[seg].lerp(dense_pts[seg + 1], f));
    }
    build_curve(&pts, curve.closed, params.degree)
}

/// Fillet corners (`FilletCorners`): replace each interior corner
/// of the (polyline/sampled) curve by a quadratic arc cutting back
/// `min(radius, 0.45 * shorter adjacent segment)` along both sides.
/// Open-curve endpoints are preserved.
pub fn nurbs_fillet_corners(
    curve: &NurbsCurve,
    params: &FilletCorners,
) -> NurbsResult<NurbsCurve> {
    check_curve(curve, "fillet-corners")?;
    if !params.radius.is_finite() || params.radius <= 0.0 {
        return Err(invalid("fillet radius must be positive and finite"));
    }
    let mut verts: Vec<Vec3> = curve.control_points.iter().map(|cp| cp.pos).collect();
    if curve.degree != 1 {
        verts = (0..33).map(|i| point_at_fraction(curve, i as f64 / 32.0)).collect();
    }
    if curve.closed && verts.len() > 1 && verts[0].distance(*verts.last().unwrap()) < 1e-9 {
        verts.pop();
    }
    if verts.len() < 3 {
        return Ok(curve.clone());
    }
    let n = verts.len();
    let corner_indices: Vec<usize> = if curve.closed {
        (0..n).collect()
    } else {
        (1..n - 1).collect()
    };
    let mut out: Vec<Vec3> = Vec::new();
    if !curve.closed {
        out.push(verts[0]);
    }
    for &i in &corner_indices {
        let prev = verts[(i + n - 1) % n];
        let corner = verts[i];
        let next = verts[(i + 1) % n];
        let in_len = corner.distance(prev);
        let out_len = next.distance(corner);
        let d = params.radius.min(0.45 * in_len.min(out_len));
        if d <= 1e-12 || in_len < 1e-300 || out_len < 1e-300 {
            if !curve.closed {
                out.push(corner);
            }
            continue;
        }
        let dir_in = (corner - prev).scale(1.0 / in_len);
        let dir_out = (next - corner).scale(1.0 / out_len);
        let cut1 = corner - dir_in.scale(d);
        let cut2 = corner + dir_out.scale(d);
        if out.last().map_or(true, |&last| last.distance(cut1) > 1e-12) {
            out.push(cut1);
        }
        // Quadratic Bezier arc (cut1, corner, cut2), interior samples.
        for k in 1..4 {
            let t = k as f64 / 4.0;
            let a = cut1.lerp(corner, t);
            let b = corner.lerp(cut2, t);
            out.push(a.lerp(b, t));
        }
        out.push(cut2);
    }
    if !curve.closed {
        out.push(verts[n - 1]);
    }
    build_curve(&out, curve.closed, 2)
}

/// Sub-curve (`SubCrv`): the portion between parameter fractions
/// `t0` and `t1` of the domain, keeping absolute parameters.
pub fn nurbs_sub_crv(curve: &NurbsCurve, params: &SubCrv) -> NurbsResult<NurbsCurve> {
    check_curve(curve, "sub-curve")?;
    check_fractions(params.t0, params.t1, "sub-curve")?;
    let (a, b) = curve.domain();
    curve.subcurve(a + (b - a) * params.t0, a + (b - a) * params.t1)
}

/// In-plane normal direction at `u` along the curve: the component
/// of `Z x T` (falling back to `X x T` for vertical tangents).
fn curve_normal_dir(curve: &NurbsCurve, u: f64) -> Vec3 {
    let t = curve.tangent(u);
    let mut n = Vec3::unit_z().cross(t);
    if n.length() < 1e-9 {
        n = Vec3::unit_x().cross(t);
    }
    if n.length() < 1e-9 {
        n = Vec3::unit_y();
    }
    n.normalize()
}

fn offset_curve_normal(curve: &NurbsCurve, distance: f64) -> NurbsResult<NurbsCurve> {
    let samples = (curve.control_points.len() * 4 + 1).clamp(9, 65);
    let (a, b) = curve.domain();
    let pts: Vec<Vec3> = (0..samples)
        .map(|i| {
            let t = if curve.closed {
                i as f64 / samples as f64
            } else {
                i as f64 / (samples - 1) as f64
            };
            let u = a + (b - a) * t;
            curve.evaluate(u) + curve_normal_dir(curve, u).scale(distance)
        })
        .collect();
    build_curve(&pts, curve.closed, 3)
}

/// Offset multiple (`OffsetMultiple`): one offset curve per
/// distance, along the curve normal (`Z x T`, falling back to
/// `X x T`).
pub fn nurbs_offset_multiple(
    curve: &NurbsCurve,
    params: &OffsetMultiple,
) -> NurbsResult<Vec<NurbsCurve>> {
    check_curve(curve, "offset-multiple")?;
    check_finite_list(&params.distances, "offset distance")?;
    params
        .distances
        .iter()
        .map(|&d| offset_curve_normal(curve, d))
        .collect()
}

/// Offset normal (`OffsetNormal`): a single curve offset by
/// `distance` along the curve normal.
pub fn nurbs_offset_normal(curve: &NurbsCurve, params: &OffsetNormal) -> NurbsResult<NurbsCurve> {
    check_curve(curve, "offset-normal")?;
    if !params.distance.is_finite() {
        return Err(invalid("offset distance must be finite"));
    }
    offset_curve_normal(curve, params.distance)
}

// ---------------------------------------------------------------------------
// Curve-on-surface operations
// ---------------------------------------------------------------------------

/// Closest `(u, v)` on `srf` to `point` by coarse grid search plus
/// pattern-search refinement.
fn closest_uv(srf: &NurbsSurface, point: Vec3) -> (f64, f64) {
    let (u0, u1) = srf.domain_u();
    let (v0, v1) = srf.domain_v();
    let grid = 20usize;
    let mut best = (u0, v0);
    let mut best_d = f64::INFINITY;
    for i in 0..=grid {
        let u = u0 + (u1 - u0) * i as f64 / grid as f64;
        for j in 0..=grid {
            let v = v0 + (v1 - v0) * j as f64 / grid as f64;
            let d = srf.evaluate(u, v).distance(point);
            if d < best_d {
                best_d = d;
                best = (u, v);
            }
        }
    }
    let (mut bu, mut bv) = best;
    let mut step_u = (u1 - u0) / grid as f64;
    let mut step_v = (v1 - v0) / grid as f64;
    for _ in 0..80 {
        let mut improved = false;
        for &(du, dv) in &[
            (step_u, 0.0),
            (-step_u, 0.0),
            (0.0, step_v),
            (0.0, -step_v),
            (step_u, step_v),
            (-step_u, -step_v),
            (step_u, -step_v),
            (-step_u, step_v),
        ] {
            let u = (bu + du).clamp(u0, u1);
            let v = (bv + dv).clamp(v0, v1);
            let d = srf.evaluate(u, v).distance(point);
            if d < best_d - 1e-15 {
                best_d = d;
                bu = u;
                bv = v;
                improved = true;
            }
        }
        if !improved {
            step_u *= 0.5;
            step_v *= 0.5;
            if step_u.abs() < 1e-12 * (u1 - u0).abs().max(1.0)
                && step_v.abs() < 1e-12 * (v1 - v0).abs().max(1.0)
            {
                break;
            }
        }
    }
    (bu, bv)
}

fn curve_uv_samples(
    curve: &NurbsCurve,
    srf: &NurbsSurface,
    samples: usize,
) -> Vec<(f64, f64, Vec3)> {
    let (a, b) = curve.domain();
    (0..samples)
        .map(|i| {
            let t = if curve.closed {
                i as f64 / samples as f64
            } else {
                i as f64 / (samples - 1).max(1) as f64
            };
            let u_curve = a + (b - a) * t;
            let p = curve.evaluate(u_curve);
            let (u, v) = closest_uv(srf, p);
            (u, v, p)
        })
        .collect()
}

/// Offset curve on surface (`OffsetCrvOnSrf`): project the curve to
/// the surface, offset each sample in-surface along
/// `normal x tangent` by `distance`, reproject, and interpolate.
pub fn nurbs_offset_crv_on_srf(
    curve: &NurbsCurve,
    srf: &NurbsSurface,
    params: &OffsetCrvOnSrf,
) -> NurbsResult<NurbsCurve> {
    check_curve(curve, "curve-on-surface offset")?;
    check_surface(srf, "offset target")?;
    if !params.distance.is_finite() {
        return Err(invalid("offset distance must be finite"));
    }
    let samples = ((curve.control_points.len() * 4) + 1).clamp(17, 65);
    let (a, b) = curve.domain();
    let mut pts: Vec<Vec3> = Vec::with_capacity(samples);
    for i in 0..samples {
        let t = if curve.closed {
            i as f64 / samples as f64
        } else {
            i as f64 / (samples - 1) as f64
        };
        let uc = a + (b - a) * t;
        let p = curve.evaluate(uc);
        let (u, v) = closest_uv(srf, p);
        let sp = srf.evaluate(u, v);
        let n = srf.normal(u, v);
        let mut tangent = curve.tangent(uc);
        tangent = if tangent.length() < 1e-12 {
            srf.derivatives(u, v).1
        } else {
            tangent
        };
        // Project tangent onto the tangent plane, then rotate 90°
        // within the plane: m = n x t_proj.
        let t_proj = tangent - n.scale(tangent.dot(n));
        let mut m = n.cross(t_proj);
        if m.length() < 1e-12 {
            m = Vec3::unit_y();
        }
        m = m.normalize();
        let candidate = sp + m.scale(params.distance);
        let (u2, v2) = closest_uv(srf, candidate);
        pts.push(srf.evaluate(u2, v2));
    }
    build_curve(&pts, curve.closed, 3)
}

/// Extend curve on surface (`ExtendCrvOnSrf`): extend the projected
/// curve beyond both ends along its UV direction by `start`/`end`
/// (fractions of the surface parameter spans), clamped to the
/// surface domain, evaluating extension points on the surface.
pub fn nurbs_extend_crv_on_srf(
    curve: &NurbsCurve,
    srf: &NurbsSurface,
    params: &ExtendCrvOnSrf,
) -> NurbsResult<NurbsCurve> {
    check_curve(curve, "extend-on-surface")?;
    check_surface(srf, "extend target")?;
    if !params.start.is_finite() || !params.end.is_finite() || params.start < 0.0 || params.end < 0.0 {
        return Err(invalid("extension lengths must be finite and non-negative"));
    }
    let samples = ((curve.control_points.len() * 4) + 1).clamp(17, 65);
    let uvs = curve_uv_samples(curve, srf, samples);
    let (u0, u1) = srf.domain_u();
    let (v0, v1) = srf.domain_v();
    let frac = |u: f64, v: f64| -> (f64, f64) {
        (
            if (u1 - u0).abs() > 0.0 { (u - u0) / (u1 - u0) } else { 0.0 },
            if (v1 - v0).abs() > 0.0 { (v - v0) / (v1 - v0) } else { 0.0 },
        )
    };
    let eval_frac = |fu: f64, fv: f64| -> Vec3 {
        srf.evaluate(u0 + (u1 - u0) * fu.clamp(0.0, 1.0), v0 + (v1 - v0) * fv.clamp(0.0, 1.0))
    };
    let first = frac(uvs[0].0, uvs[0].1);
    let second = frac(uvs[1.min(samples - 1)].0, uvs[1.min(samples - 1)].1);
    let last = frac(uvs[samples - 1].0, uvs[samples - 1].1);
    let prev = frac(uvs[samples - 2].0, uvs[samples - 2].1);
    let dir2 = |a: (f64, f64), b: (f64, f64)| -> (f64, f64) {
        let d = (a.0 - b.0, a.1 - b.1);
        let len = (d.0 * d.0 + d.1 * d.1).sqrt();
        if len < 1e-15 {
            (0.0, 0.0)
        } else {
            (d.0 / len, d.1 / len)
        }
    };
    let ds = dir2(first, second);
    let de = dir2(last, prev);
    let mut pts: Vec<Vec3> = Vec::new();
    // Start extension (reversed so it precedes the curve).
    let steps = 5usize;
    for k in (1..=steps).rev() {
        let f = k as f64 / steps as f64;
        pts.push(eval_frac(first.0 + ds.0 * params.start * f, first.1 + ds.1 * params.start * f));
    }
    for &(u, v, _) in &uvs {
        pts.push(srf.evaluate(u, v));
    }
    for k in 1..=steps {
        let f = k as f64 / steps as f64;
        pts.push(eval_frac(last.0 + de.0 * params.end * f, last.1 + de.1 * params.end * f));
    }
    build_curve(&pts, false, 3)
}

/// Fit curve to surface (`FitCurveToSurface`): project sampled
/// points of the curve onto the surface (closest UV) and build an
/// interpolating curve through the projected points.
pub fn nurbs_fit_curve_to_surface(
    curve: &NurbsCurve,
    srf: &NurbsSurface,
    params: &FitCurveToSurface,
) -> NurbsResult<NurbsCurve> {
    check_curve(curve, "fit-to-surface")?;
    check_surface(srf, "fit target")?;
    let samples = if params.samples == 0 {
        ((curve.control_points.len() * 4) + 1).clamp(17, 65)
    } else if params.samples < 2 {
        return Err(invalid("fit samples must be at least 2 (or 0 for default)"));
    } else {
        params.samples
    };
    let (a, b) = curve.domain();
    let pts: Vec<Vec3> = (0..samples)
        .map(|i| {
            let t = if curve.closed {
                i as f64 / samples as f64
            } else {
                i as f64 / (samples - 1) as f64
            };
            let p = curve.evaluate(a + (b - a) * t);
            let (u, v) = closest_uv(srf, p);
            srf.evaluate(u, v)
        })
        .collect();
    build_curve(&pts, curve.closed, 3)
}

// ---------------------------------------------------------------------------
// Cross-section, symmetry, tangent, creases
// ---------------------------------------------------------------------------

fn check_plane(plane: &Plane, what: &str) -> NurbsResult<Vec3> {
    if !finite_vec(plane.origin) || !finite_vec(plane.normal) || plane.normal.length() < 1e-300 {
        return Err(invalid(format!("{what} plane must be finite with a non-zero normal")));
    }
    Ok(plane.normal.normalize())
}

/// Cross-section (`CSec`): intersection curve(s) of the surface
/// with a plane, extracted by marching squares over a sampled grid
/// and chaining the segments; each chain with at least two points
/// becomes an interpolating curve.
pub fn nurbs_csec(srf: &NurbsSurface, params: &CSec) -> NurbsResult<Vec<NurbsCurve>> {
    check_surface(srf, "cross-section")?;
    let normal = check_plane(&params.plane, "cross-section")?;
    let plane = params.plane;
    let grid = 33usize;
    let (u0, u1) = srf.domain_u();
    let (v0, v1) = srf.domain_v();
    let mut pts_grid: Vec<Vec<Vec3>> = Vec::with_capacity(grid);
    let mut vals: Vec<Vec<f64>> = Vec::with_capacity(grid);
    for i in 0..grid {
        let u = u0 + (u1 - u0) * i as f64 / (grid - 1) as f64;
        let mut prow = Vec::with_capacity(grid);
        let mut vrow = Vec::with_capacity(grid);
        for j in 0..grid {
            let v = v0 + (v1 - v0) * j as f64 / (grid - 1) as f64;
            let p = srf.evaluate(u, v);
            vrow.push((p - plane.origin).dot(normal));
            prow.push(p);
        }
        pts_grid.push(prow);
        vals.push(vrow);
    }
    let interp = |a: Vec3, fa: f64, b: Vec3, fb: f64| -> Option<Vec3> {
        if (fa - fb).abs() < 1e-300 {
            return None;
        }
        let t = fa / (fa - fb);
        if (0.0..=1.0).contains(&t) {
            Some(a.lerp(b, t))
        } else {
            None
        }
    };
    let mut segments: Vec<(Vec3, Vec3)> = Vec::new();
    for i in 0..grid - 1 {
        for j in 0..grid - 1 {
            // Corners: (i,j) (i+1,j) (i+1,j+1) (i,j+1)
            let c = [
                (pts_grid[i][j], vals[i][j]),
                (pts_grid[i + 1][j], vals[i + 1][j]),
                (pts_grid[i + 1][j + 1], vals[i + 1][j + 1]),
                (pts_grid[i][j + 1], vals[i][j + 1]),
            ];
            let mut crossings: Vec<Vec3> = Vec::new();
            for e in 0..4 {
                let (pa, fa) = c[e];
                let (pb, fb) = c[(e + 1) % 4];
                if (fa < 0.0 && fb >= 0.0) || (fb < 0.0 && fa >= 0.0) {
                    if fa != fb {
                        if let Some(p) = interp(pa, fa, pb, fb) {
                            crossings.push(p);
                        }
                    }
                }
            }
            if crossings.len() == 2 {
                segments.push((crossings[0], crossings[1]));
            } else if crossings.len() == 4 {
                segments.push((crossings[0], crossings[1]));
                segments.push((crossings[2], crossings[3]));
            }
        }
    }
    if segments.is_empty() {
        return Ok(Vec::new());
    }
    // Chain segments by matching endpoints.
    let tol = 1e-6;
    let mut used = vec![false; segments.len()];
    let mut chains: Vec<Vec<Vec3>> = Vec::new();
    for start in 0..segments.len() {
        if used[start] {
            continue;
        }
        used[start] = true;
        let mut chain = vec![segments[start].0, segments[start].1];
        loop {
            let tail = *chain.last().unwrap();
            let mut extended = false;
            for k in 0..segments.len() {
                if used[k] {
                    continue;
                }
                let (a, b) = segments[k];
                if a.distance(tail) <= tol {
                    chain.push(b);
                    used[k] = true;
                    extended = true;
                    break;
                } else if b.distance(tail) <= tol {
                    chain.push(a);
                    used[k] = true;
                    extended = true;
                    break;
                }
            }
            if !extended {
                break;
            }
        }
        if chain.len() >= 2 {
            chains.push(chain);
        }
    }
    let mut out = Vec::new();
    for chain in chains {
        // Drop consecutive duplicates.
        let mut pts: Vec<Vec3> = Vec::new();
        for p in chain {
            if pts.last().map_or(true, |&last: &Vec3| last.distance(p) > 1e-9) {
                pts.push(p);
            }
        }
        if pts.len() >= 2 {
            if let Ok(c) = build_curve(&pts, false, 3) {
                out.push(c);
            }
        }
    }
    Ok(out)
}

/// Symmetry (`Symmetry`): the mirror image of the surface across
/// the plane (control points reflected; weights and knots kept).
pub fn nurbs_symmetry(srf: &NurbsSurface, params: &Symmetry) -> NurbsResult<NurbsSurface> {
    check_surface(srf, "symmetry")?;
    let normal = check_plane(&params.plane, "symmetry")?;
    let origin = params.plane.origin;
    let cps: Vec<ControlPoint> = srf
        .control_points
        .iter()
        .map(|cp| {
            let d = (cp.pos - origin).dot(normal);
            ControlPoint::new(cp.pos - normal.scale(2.0 * d), cp.weight)
        })
        .collect();
    NurbsSurface::new(
        srf.degree_u,
        srf.degree_v,
        srf.knots_u.clone(),
        srf.knots_v.clone(),
        srf.num_u,
        srf.num_v,
        cps,
    )
}

fn shifted_column(srf: &NurbsSurface, iu: usize, delta: Vec3) -> NurbsSurface {
    let mut cps = srf.control_points.clone();
    for iv in 0..srf.num_v {
        let id = idx(srf, iu, iv);
        cps[id] = ControlPoint::new(cps[id].pos + delta, cps[id].weight);
    }
    NurbsSurface {
        degree_u: srf.degree_u,
        degree_v: srf.degree_v,
        knots_u: srf.knots_u.clone(),
        knots_v: srf.knots_v.clone(),
        num_u: srf.num_u,
        num_v: srf.num_v,
        control_points: cps,
    }
}

/// Set surface tangent (`SetSurfaceTangent`): drive the `u`
/// derivative at `(u, v)` (domain fractions) toward `tangent` by
/// shifting whole control columns along `u`. Each iteration tries
/// the neighbouring columns and keeps the shift that most improves
/// the tangent alignment, stopping when aligned or unimprovable.
pub fn nurbs_set_surface_tangent(
    srf: &NurbsSurface,
    params: &SetSurfaceTangent,
) -> NurbsResult<NurbsSurface> {
    check_surface(srf, "set-tangent")?;
    if !params.u.is_finite() || !params.v.is_finite() || params.u < 0.0 || params.u > 1.0 || params.v < 0.0 || params.v > 1.0 {
        return Err(invalid("set-tangent fractions must lie in [0, 1]"));
    }
    if !finite_vec(params.tangent) || params.tangent.length() < 1e-300 {
        return Err(invalid("tangent must be a finite non-zero vector"));
    }
    if srf.num_u < 2 {
        return Err(invalid("set-tangent needs at least two control rows along u"));
    }
    let desired = params.tangent.normalize();
    let (u0, u1) = srf.domain_u();
    let (v0, v1) = srf.domain_v();
    let u = u0 + (u1 - u0) * params.u;
    let v = v0 + (v1 - v0) * params.v;
    let grev_u = greville(&srf.knots_u, srf.degree_u, srf.num_u);
    let nearest = (0..srf.num_u)
        .min_by(|&a, &b| {
            (grev_u[a] - u).abs().partial_cmp(&(grev_u[b] - u).abs()).unwrap_or(std::cmp::Ordering::Equal)
        })
        .unwrap_or(0);
    let align = |s: &NurbsSurface| -> f64 {
        let su = s.derivatives(u, v).1;
        if su.length() < 1e-300 {
            return -1.0;
        }
        su.normalize().dot(desired)
    };
    let mut current = srf.clone();
    let mut current_align = align(&current);
    for _ in 0..6 {
        if current_align > 0.999 {
            break;
        }
        let su = current.derivatives(u, v).1;
        let speed = su.length();
        if speed < 1e-300 {
            break;
        }
        let delta = desired.scale(speed) - su;
        let mut candidates: Vec<usize> = vec![nearest];
        if nearest + 1 < current.num_u {
            candidates.push(nearest + 1);
        }
        if nearest > 0 {
            candidates.push(nearest - 1);
        }
        // Also try the far columns, which dominate the derivative
        // for low-degree patches.
        if current.num_u - 1 != nearest {
            candidates.push(current.num_u - 1);
        }
        candidates.dedup();
        let mut best: Option<(NurbsSurface, f64)> = None;
        for iu in candidates {
            for scale in [1.0f64, 0.5, -1.0] {
                let trial = shifted_column(&current, iu, delta.scale(scale));
                let a = align(&trial);
                if best.as_ref().map_or(a > current_align, |(_, ba)| a > *ba) {
                    best = Some((trial, a));
                }
            }
        }
        match best {
            Some((trial, a)) if a > current_align + 1e-12 => {
                current = trial;
                current_align = a;
            }
            _ => break,
        }
    }
    Ok(current)
}

fn distinct_interior_knots(knots: &[f64], degree: usize, count: usize) -> Vec<f64> {
    let mut out: Vec<f64> = Vec::new();
    let lo = degree + 1;
    let hi = knots.len().saturating_sub(degree + 1);
    for i in lo..hi.min(count + degree) {
        let k = knots[i];
        if out.iter().all(|&v: &f64| (v - k).abs() > 1e-10) {
            out.push(k);
        }
    }
    out
}

fn crease_fractions(
    srf: &NurbsSurface,
    along_u: bool,
    threshold_rad: f64,
) -> Vec<f64> {
    let (knots, degree, count) = if along_u {
        (&srf.knots_u, srf.degree_u, srf.num_u)
    } else {
        (&srf.knots_v, srf.degree_v, srf.num_v)
    };
    let (d0, d1) = if along_u { srf.domain_u() } else { srf.domain_v() };
    let span = (d1 - d0).abs();
    if !(span > 0.0) {
        return Vec::new();
    }
    let distinct = distinct_interior_knots(knots, degree, count);
    let all_distinct: Vec<f64> = {
        let mut v: Vec<f64> = Vec::new();
        for &k in knots.iter() {
            if v.iter().all(|x: &f64| (x - k).abs() > 1e-10) {
                v.push(k);
            }
        }
        v.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        v
    };
    let mut fracs: Vec<f64> = Vec::new();
    for &k in &distinct {
        // Probe distance: a quarter of the smaller neighbour gap.
        let prev = all_distinct.iter().copied().filter(|&x| x < k - 1e-12).last().unwrap_or(d0);
        let next = all_distinct.iter().copied().filter(|&x| x > k + 1e-12).next().unwrap_or(d1);
        let gap = (k - prev).min(next - k);
        let eps = (gap * 0.25).min(span * 0.05);
        if !(eps > 0.0) {
            continue;
        }
        let mut max_angle = 0.0f64;
        for &tf in &[0.25f64, 0.5, 0.75] {
            let (na, nb) = if along_u {
                let (vv0, vv1) = srf.domain_v();
                let v = vv0 + (vv1 - vv0) * tf;
                (srf.normal(k - eps, v), srf.normal(k + eps, v))
            } else {
                let (uu0, uu1) = srf.domain_u();
                let u = uu0 + (uu1 - uu0) * tf;
                (srf.normal(u, k - eps), srf.normal(u, k + eps))
            };
            if na.length() > 0.0 && nb.length() > 0.0 {
                let dot = na.normalize().dot(nb.normalize()).clamp(-1.0, 1.0);
                max_angle = max_angle.max(dot.acos());
            }
        }
        if max_angle > threshold_rad {
            fracs.push((k - d0) / span);
        }
    }
    fracs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    fracs.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
    fracs.retain(|&f| f > 1e-9 && f < 1.0 - 1e-9);
    fracs
}

/// Divide along creases (`DivideAlongCreases`): split the surface
/// into patch refits along interior knot lines whose dihedral
/// angle (probed across the knot) exceeds `angle_deg`. With no
/// creases above the threshold the original surface is returned.
pub fn nurbs_divide_along_creases(
    srf: &NurbsSurface,
    params: &DivideAlongCreases,
) -> NurbsResult<Vec<NurbsSurface>> {
    check_surface(srf, "divide-along-creases")?;
    if !params.angle_deg.is_finite() || params.angle_deg < 0.0 {
        return Err(invalid("crease angle threshold must be finite and non-negative"));
    }
    let threshold = params.angle_deg.to_radians();
    let u_splits = crease_fractions(srf, true, threshold);
    let v_splits = crease_fractions(srf, false, threshold);
    if u_splits.is_empty() && v_splits.is_empty() {
        return Ok(vec![srf.clone()]);
    }
    let mut ub: Vec<f64> = vec![0.0];
    ub.extend(u_splits.iter().copied());
    ub.push(1.0);
    let mut vb: Vec<f64> = vec![0.0];
    vb.extend(v_splits.iter().copied());
    vb.push(1.0);
    let cells_u = ub.len() - 1;
    let cells_v = vb.len() - 1;
    let num_u = (srf.num_u / cells_u.max(1)).max(2);
    let num_v = (srf.num_v / cells_v.max(1)).max(2);
    let mut out = Vec::new();
    for i in 0..cells_u {
        for j in 0..cells_v {
            out.push(refit_region(
                srf,
                ub[i],
                ub[i + 1],
                vb[j],
                vb[j + 1],
                num_u,
                num_v,
                srf.degree_u,
                srf.degree_v,
            )?);
        }
    }
    Ok(out)
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn approx(actual: f64, expected: f64, tol: f64) {
        assert!((actual - expected).abs() < tol, "expected {actual} ~= {expected} (tol {tol})");
    }

    fn vec_approx(actual: Vec3, expected: Vec3, tol: f64) {
        let d = actual.distance(expected);
        assert!(d < tol, "expected {actual:?} ~= {expected:?} (diff {d}, tol {tol})");
    }

    fn plane_at(z: f64, size: f64) -> NurbsSurface {
        let plane = Plane {
            origin: Vec3::new(0.0, 0.0, z),
            x_axis: Vec3::unit_x(),
            y_axis: Vec3::unit_y(),
            normal: Vec3::unit_z(),
        };
        NurbsSurface::plane(plane, size, size)
    }

    fn wall_xz() -> NurbsSurface {
        // Vertical wall in XZ at y=0, x in [-2,2], z in [0,4]:
        // built as a plane patch then positioned via control points.
        let mut srf = NurbsSurface::plane(Plane::xy(), 4.0, 4.0);
        for cp in &mut srf.control_points {
            let (x, y) = (cp.pos.x, cp.pos.y);
            cp.pos = Vec3::new(x, 0.0, y + 2.0);
        }
        srf
    }

    fn line_x() -> NurbsCurve {
        NurbsCurve::line(Vec3::new(-1.0, 0.0, 0.0), Vec3::new(1.0, 0.0, 0.0))
    }

    #[test]
    fn variable_fillet_between_floor_and_wall() {
        let floor = plane_at(0.0, 4.0);
        let wall = wall_xz();
        // Floor edge 3 is v_max (y=+2) -- not the shared edge; use
        // edge 0 (y=-2) facing.. wall bottom is at z=0 along x.
        // Match against wall edges regardless of which; radius 0.5.
        let fillet = nurbs_variable_fillet_srf(
            &floor,
            &wall,
            0,
            &VariableFilletSrf::constant(0.5, 5),
        )
        .unwrap();
        assert_eq!(fillet.num_u, 5);
        assert_eq!(fillet.num_v, 3);
        // Every row's control points must be finite.
        assert!(fillet.control_points.iter().all(|cp| finite_vec(cp.pos)));
        // Varying radii.
        let varying = nurbs_variable_fillet_srf(
            &floor,
            &wall,
            0,
            &VariableFilletSrf::new(vec![0.25, 0.75], 5),
        )
        .unwrap();
        assert!(varying.control_points.iter().all(|cp| finite_vec(cp.pos)));
        assert!(nurbs_variable_fillet_srf(
            &floor,
            &wall,
            0,
            &VariableFilletSrf::constant(0.0, 5)
        )
        .is_err());
        assert!(nurbs_variable_fillet_srf(
            &floor,
            &wall,
            9,
            &VariableFilletSrf::constant(0.5, 5)
        )
        .is_err());
    }

    #[test]
    fn variable_blend_and_chamfer_profiles() {
        let floor = plane_at(0.0, 4.0);
        let wall = wall_xz();
        let blend =
            nurbs_variable_blend_srf(&floor, &wall, 0, &VariableBlendSrf::constant(0.6, 4)).unwrap();
        assert_eq!(blend.num_v, 4);
        assert_eq!(blend.degree_v, 3);
        let chamfer = nurbs_variable_chamfer_srf(
            &floor,
            &wall,
            0,
            &VariableChamferSrf::constant(0.4, 0.3, 4),
        )
        .unwrap();
        assert_eq!(chamfer.num_v, 2);
        assert_eq!(chamfer.degree_v, 1);
        assert!(nurbs_variable_blend_srf(
            &floor,
            &wall,
            0,
            &VariableBlendSrf::constant(-1.0, 4)
        )
        .is_err());
        assert!(nurbs_variable_chamfer_srf(
            &floor,
            &wall,
            0,
            &VariableChamferSrf::new(vec![], vec![0.3], 4)
        )
        .is_err());
    }

    #[test]
    fn variable_offset_plane_exact() {
        let srf = plane_at(0.0, 4.0);
        let out = nurbs_variable_offset_srf(&srf, &VariableOffsetSrf::constant(1.5)).unwrap();
        vec_approx(out.evaluate(0.3, 0.7), Vec3::new(-0.8, 0.8, 1.5), 1e-9);
        let varying = nurbs_variable_offset_srf(&srf, &VariableOffsetSrf::new(vec![0.0, 2.0])).unwrap();
        approx(varying.evaluate(0.0, 0.5).z, 0.0, 1e-9);
        approx(varying.evaluate(1.0, 0.5).z, 2.0, 1e-9);
        assert!(nurbs_variable_offset_srf(&srf, &VariableOffsetSrf::new(vec![])).is_err());
    }

    #[test]
    fn tween_planes_midpoint() {
        let a = plane_at(0.0, 4.0);
        let b = plane_at(2.0, 4.0);
        let tweens = nurbs_tween_surfaces(&a, &b, &TweenSurfaces::new(1)).unwrap();
        assert_eq!(tweens.len(), 1);
        approx(tweens[0].evaluate(0.5, 0.5).z, 1.0, 1e-9);
        let five = nurbs_tween_surfaces(&a, &b, &TweenSurfaces::new(3)).unwrap();
        assert_eq!(five.len(), 3);
        approx(five[0].evaluate(0.5, 0.5).z, 0.5, 1e-9);
        approx(five[2].evaluate(0.5, 0.5).z, 1.5, 1e-9);
        assert!(nurbs_tween_surfaces(&a, &b, &TweenSurfaces::new(0)).unwrap().is_empty());
    }

    #[test]
    fn srf_seam_moves_start_to_middle() {
        let srf = plane_at(0.0, 4.0);
        let seamed = nurbs_srf_seam(&srf, &SrfSeam::new(0.5)).unwrap();
        // New start edge is the old middle (x=0 plane line).
        let p = seamed.evaluate(0.0, 0.5);
        approx(p.x, 0.0, 1e-6);
        approx(p.y, 0.0, 1e-6);
        let same = nurbs_srf_seam(&srf, &SrfSeam::new(0.0)).unwrap();
        vec_approx(same.evaluate(0.25, 0.5), srf.evaluate(0.25, 0.5), 1e-12);
        assert!(nurbs_srf_seam(&srf, &SrfSeam::new(1.0)).is_err());
        assert!(nurbs_srf_seam(&srf, &SrfSeam::new(-0.1)).is_err());
    }

    #[test]
    fn rebuild_uv_and_uniform_uv_counts() {
        let srf = plane_at(0.0, 4.0);
        let rebuilt = nurbs_rebuild_uv(&srf, &RebuildUV::new(5, 4, 2, 2)).unwrap();
        assert_eq!((rebuilt.num_u, rebuilt.num_v), (5, 4));
        assert_eq!((rebuilt.degree_u, rebuilt.degree_v), (2, 2));
        vec_approx(rebuilt.evaluate(0.5, 0.5), Vec3::zero(), 1e-9);
        let uniform = nurbs_make_uniform_uv(&srf, &MakeUniformUV::new(6, 3)).unwrap();
        assert_eq!((uniform.num_u, uniform.num_v), (6, 3));
        assert_eq!((uniform.degree_u, uniform.degree_v), (1, 1));
        vec_approx(uniform.evaluate(0.0, 0.0), srf.evaluate(0.0, 0.0), 1e-9);
        assert!(nurbs_rebuild_uv(&srf, &RebuildUV::new(5, 4, 0, 2)).is_err());
    }

    #[test]
    fn refit_trim_subrectangle() {
        let srf = plane_at(0.0, 4.0);
        let trimmed = nurbs_refit_trim(&srf, &RefitTrim::new(0.25, 0.75, 0.0, 0.5, 4, 3)).unwrap();
        // x from -1..1 (fractions .25..75 of [-2,2]), y from -2..0.
        let corner = trimmed.evaluate(0.0, 0.0);
        approx(corner.x, -1.0, 1e-9);
        approx(corner.y, -2.0, 1e-9);
        let far = trimmed.evaluate(1.0, 1.0);
        approx(far.x, 1.0, 1e-9);
        approx(far.y, 0.0, 1e-9);
        assert!(nurbs_refit_trim(&srf, &RefitTrim::new(0.8, 0.2, 0.0, 1.0, 3, 3)).is_err());
    }

    #[test]
    fn split_refit_surface_halves_join() {
        let srf = plane_at(0.0, 4.0);
        let (left, right) =
            nurbs_split_refit_surface(&srf, &SplitRefitSurface::new(0.5, 4, 3)).unwrap();
        // Left covers x in [-2, 0], right x in [0, 2].
        approx(left.evaluate(1.0, 0.5).x, 0.0, 1e-9);
        approx(right.evaluate(0.0, 0.5).x, 0.0, 1e-9);
        approx(left.evaluate(0.0, 0.5).x, -2.0, 1e-9);
        approx(right.evaluate(1.0, 0.5).x, 2.0, 1e-9);
        assert!(nurbs_split_refit_surface(&srf, &SplitRefitSurface::new(1.0, 3, 3)).is_err());
    }

    fn surface_with_interior_knot() -> NurbsSurface {
        // Degree (1,1), 3x2 grid, interior u-knot at 0.5:
        // a tent peak along u=0.5.
        let rows = [
            Vec3::new(-1.0, -1.0, 0.0),
            Vec3::new(0.0, -1.0, 1.0),
            Vec3::new(1.0, -1.0, 0.0),
        ];
        let mut cps = Vec::new();
        for r in rows {
            cps.push(ControlPoint::unweighted(r));
            cps.push(ControlPoint::unweighted(Vec3::new(r.x, 1.0, r.z)));
        }
        NurbsSurface::new(
            1,
            1,
            vec![0.0, 0.0, 0.5, 1.0, 1.0],
            vec![0.0, 0.0, 1.0, 1.0],
            3,
            2,
            cps,
        )
        .unwrap()
    }

    #[test]
    fn remove_multi_knot_reduces_count() {
        let srf = surface_with_interior_knot();
        let out = nurbs_remove_multi_knot(&srf, &RemoveMultiKnot::new(true, 0.5)).unwrap();
        assert_eq!(out.num_u, 2);
        assert_eq!(out.knots_u.len(), 4);
        assert!(!out.knots_u.contains(&0.5));
        // With the crease knot gone the degree-1 patch is the single
        // segment between the end rows, so the tent peak is removed;
        // the end rows themselves are retained exactly.
        approx(out.evaluate(0.5, 0.5).z, 0.0, 1e-9);
        vec_approx(out.evaluate(0.0, 0.0), Vec3::new(-1.0, -1.0, 0.0), 1e-9);
        vec_approx(out.evaluate(1.0, 1.0), Vec3::new(1.0, 1.0, 0.0), 1e-9);
        assert!(nurbs_remove_multi_knot(&srf, &RemoveMultiKnot::new(true, 0.25)).is_err());
        assert!(nurbs_remove_multi_knot(&srf, &RemoveMultiKnot::new(true, 0.0)).is_err());
    }

    #[test]
    fn rebuild_crv_non_uniform_keeps_endpoints() {
        let pts = [
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(0.1, 1.0, 0.0),
            Vec3::new(2.0, 1.0, 0.0),
            Vec3::new(3.0, 0.0, 0.0),
        ];
        let curve = NurbsCurve::from_control_points(&pts, 3, false).unwrap();
        let rebuilt =
            nurbs_rebuild_crv_non_uniform(&curve, &RebuildCrvNonUniform::new(8, 3)).unwrap();
        assert_eq!(rebuilt.control_points.len(), 8);
        vec_approx(rebuilt.start_point(), curve.start_point(), 1e-9);
        vec_approx(rebuilt.end_point(), curve.end_point(), 1e-9);
        assert!(nurbs_rebuild_crv_non_uniform(&curve, &RebuildCrvNonUniform::new(1, 3)).is_err());
    }

    #[test]
    fn fillet_corners_cuts_the_corner() {
        let pts = [
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(1.0, 0.0, 0.0),
            Vec3::new(1.0, 1.0, 0.0),
        ];
        let curve = NurbsCurve::polyline(&pts, false).unwrap();
        let filleted = nurbs_fillet_corners(&curve, &FilletCorners::new(0.3)).unwrap();
        vec_approx(filleted.start_point(), pts[0], 1e-9);
        vec_approx(filleted.end_point(), pts[2], 1e-9);
        let corner = pts[1];
        let min_dist = (0..101)
            .map(|i| filleted.evaluate(i as f64 / 100.0).distance(corner))
            .fold(f64::INFINITY, f64::min);
        assert!(min_dist > 0.05, "corner should be cut, min dist {min_dist}");
        assert!(filleted.approximate_length(65) < 2.0);
        assert!(nurbs_fillet_corners(&curve, &FilletCorners::new(0.0)).is_err());
    }

    #[test]
    fn sub_crv_middle_section() {
        let curve = line_x();
        let sub = nurbs_sub_crv(&curve, &SubCrv::new(0.25, 0.75)).unwrap();
        vec_approx(sub.start_point(), Vec3::new(-0.5, 0.0, 0.0), 1e-12);
        vec_approx(sub.end_point(), Vec3::new(0.5, 0.0, 0.0), 1e-12);
        assert!(nurbs_sub_crv(&curve, &SubCrv::new(0.9, 0.1)).is_err());
    }

    #[test]
    fn offset_normal_and_multiple() {
        let curve = line_x();
        let off = nurbs_offset_normal(&curve, &OffsetNormal::new(1.0)).unwrap();
        // Tangent +X, normal = Z x X = +Y.
        vec_approx(off.start_point(), Vec3::new(-1.0, 1.0, 0.0), 1e-9);
        vec_approx(off.end_point(), Vec3::new(1.0, 1.0, 0.0), 1e-9);
        let multi = nurbs_offset_multiple(
            &curve,
            &OffsetMultiple::new(vec![-1.0, 0.0, 2.0]),
        )
        .unwrap();
        assert_eq!(multi.len(), 3);
        approx(multi[0].start_point().y, -1.0, 1e-9);
        approx(multi[1].start_point().y, 0.0, 1e-9);
        approx(multi[2].start_point().y, 2.0, 1e-9);
        assert!(nurbs_offset_multiple(&curve, &OffsetMultiple::new(vec![])).is_err());
    }

    #[test]
    fn offset_crv_on_srf_stays_on_plane() {
        let srf = plane_at(0.0, 4.0);
        let curve = line_x();
        let off = nurbs_offset_crv_on_srf(&curve, &srf, &OffsetCrvOnSrf::new(1.0)).unwrap();
        // Normal +Z, tangent +X => in-surface normal +Y.
        vec_approx(off.start_point(), Vec3::new(-1.0, 1.0, 0.0), 1e-6);
        vec_approx(off.end_point(), Vec3::new(1.0, 1.0, 0.0), 1e-6);
        let same = nurbs_offset_crv_on_srf(&curve, &srf, &OffsetCrvOnSrf::new(0.0)).unwrap();
        approx(same.start_point().y, 0.0, 1e-6);
    }

    #[test]
    fn extend_crv_on_srf_reaches_edges() {
        let srf = plane_at(0.0, 4.0);
        // Curve from x=-1 to x=1 sits at u fractions 0.25..0.75.
        let curve = line_x();
        let ext = nurbs_extend_crv_on_srf(&curve, &srf, &ExtendCrvOnSrf::new(0.25, 0.25)).unwrap();
        approx(ext.start_point().x, -2.0, 1e-6);
        approx(ext.end_point().x, 2.0, 1e-6);
        approx(ext.start_point().z, 0.0, 1e-9);
        let none = nurbs_extend_crv_on_srf(&curve, &srf, &ExtendCrvOnSrf::new(0.0, 0.0)).unwrap();
        approx(none.start_point().x, -1.0, 1e-6);
        assert!(nurbs_extend_crv_on_srf(&curve, &srf, &ExtendCrvOnSrf::new(-1.0, 0.0)).is_err());
    }

    #[test]
    fn fit_curve_to_surface_projects_down() {
        let srf = plane_at(0.0, 4.0);
        let floating = NurbsCurve::line(Vec3::new(-1.0, 0.0, 2.0), Vec3::new(1.0, 0.0, 2.0));
        let fitted = nurbs_fit_curve_to_surface(&floating, &srf, &FitCurveToSurface::new(9)).unwrap();
        vec_approx(fitted.start_point(), Vec3::new(-1.0, 0.0, 0.0), 1e-6);
        vec_approx(fitted.end_point(), Vec3::new(1.0, 0.0, 0.0), 1e-6);
        approx(fitted.evaluate(0.5).z, 0.0, 1e-6);
    }

    #[test]
    fn csec_plane_intersection_line() {
        let srf = plane_at(0.0, 4.0);
        let sections = nurbs_csec(&srf, &CSec::new(Plane::yz())).unwrap();
        assert_eq!(sections.len(), 1);
        let curve = &sections[0];
        // Section along Y at x=0, z=0, spanning y in [-2, 2].
        let mid = curve.evaluate(0.5);
        approx(mid.x, 0.0, 1e-6);
        approx(mid.z, 0.0, 1e-6);
        let (a, b) = (curve.start_point(), curve.end_point());
        approx(a.y.abs(), 2.0, 1e-4);
        approx(b.y.abs(), 2.0, 1e-4);
        // A parallel plane beyond the patch yields nothing.
        let far = Plane {
            origin: Vec3::new(10.0, 0.0, 0.0),
            ..Plane::yz()
        };
        assert!(nurbs_csec(&srf, &CSec::new(far)).unwrap().is_empty());
    }

    #[test]
    fn symmetry_mirrors_across_plane() {
        let mut srf = plane_at(1.0, 4.0);
        srf.control_points[0].pos.z = 3.0;
        let mirrored = nurbs_symmetry(&srf, &Symmetry::new(Plane::xy())).unwrap();
        // z -> -z reflection.
        approx(mirrored.control_points[0].pos.z, -3.0, 1e-12);
        for (a, b) in srf.control_points.iter().zip(mirrored.control_points.iter()) {
            approx(a.pos.x, b.pos.x, 1e-12);
            approx(a.pos.y, b.pos.y, 1e-12);
            approx(a.pos.z, -b.pos.z, 1e-12);
        }
        let bad = Plane {
            origin: Vec3::zero(),
            x_axis: Vec3::unit_x(),
            y_axis: Vec3::unit_y(),
            normal: Vec3::zero(),
        };
        assert!(nurbs_symmetry(&srf, &Symmetry::new(bad)).is_err());
    }

    #[test]
    fn set_surface_tangent_improves_alignment() {
        let srf = plane_at(0.0, 4.0);
        let desired = Vec3::new(1.0, 1.0, 0.0).normalize();
        let before = srf.derivatives(0.5, 0.5).1.normalize().dot(desired);
        let out = nurbs_set_surface_tangent(
            &srf,
            &SetSurfaceTangent::new(0.5, 0.5, Vec3::new(1.0, 1.0, 0.0)),
        )
        .unwrap();
        let after = out.derivatives(0.5, 0.5).1.normalize().dot(desired);
        assert!(after > before + 0.2, "alignment {before} -> {after}");
        assert!(after > 0.8, "alignment should be close to desired, got {after}");
        assert!(nurbs_set_surface_tangent(
            &srf,
            &SetSurfaceTangent::new(0.5, 0.5, Vec3::zero())
        )
        .is_err());
        assert!(nurbs_set_surface_tangent(
            &srf,
            &SetSurfaceTangent::new(1.5, 0.5, Vec3::unit_x())
        )
        .is_err());
    }

    #[test]
    fn divide_along_creases_splits_tent() {
        let tent = surface_with_interior_knot();
        let pieces = nurbs_divide_along_creases(&tent, &DivideAlongCreases::new(30.0)).unwrap();
        assert!(pieces.len() >= 2, "expected at least 2 patches, got {}", pieces.len());
        // A high threshold keeps the surface whole.
        let whole = nurbs_divide_along_creases(&tent, &DivideAlongCreases::new(170.0)).unwrap();
        assert_eq!(whole.len(), 1);
        assert!(nurbs_divide_along_creases(&tent, &DivideAlongCreases::new(-5.0)).is_err());
    }

    #[test]
    fn divide_along_creases_flat_plane_single() {
        let srf = plane_at(0.0, 4.0);
        let pieces = nurbs_divide_along_creases(&srf, &DivideAlongCreases::new(10.0)).unwrap();
        assert_eq!(pieces.len(), 1);
    }

    #[test]
    fn empty_and_degenerate_inputs_error() {
        let empty_curve = NurbsCurve::unchecked(1, vec![0.0, 1.0], vec![], false);
        assert!(nurbs_offset_normal(&empty_curve, &OffsetNormal::new(1.0)).is_err());
        let srf = plane_at(0.0, 4.0);
        assert!(nurbs_srf_seam(&srf, &SrfSeam::new(f64::NAN)).is_err());
        assert!(nurbs_variable_offset_srf(
            &srf,
            &VariableOffsetSrf::new(vec![f64::INFINITY])
        )
        .is_err());
    }
}
