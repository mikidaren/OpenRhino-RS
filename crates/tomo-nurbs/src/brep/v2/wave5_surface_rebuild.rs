//! Wave 5 surface reconstruction, exact rational degree elevation and heightfields.
use super::{
    extra_surface_ops::{build_exact_nurbs_sheet_body, wave5_local_surface},
    BodyId, BrepBodyV2, BrepV2Error, Face, Orientation, RigidPlacement, ShellKind, Surface3D,
};
use crate::{
    basis::{basis_funs, clamped_uniform_knots, find_span},
    ControlPoint, NurbsCurve, NurbsSurface,
};
use tomo_geom::{Plane, Vec3};

type R<T> = Result<T, BrepV2Error>;
const MAX_DEGREE: usize = 32;
const MAX_POLES: usize = 65_536;

fn invalid(field: &'static str, reason: impl Into<String>) -> BrepV2Error {
    BrepV2Error::InvalidParameter {
        field,
        reason: reason.into(),
    }
}

fn degree_pair(u: usize, v: usize) -> R<()> {
    if [u, v].into_iter().all(|d| (1..=MAX_DEGREE).contains(&d)) {
        return Ok(());
    }
    Err(invalid(
        "degree",
        format!("Choose UDegree and VDegree from 1 to {MAX_DEGREE}."),
    ))
}

fn net_size(u: usize, v: usize) -> R<usize> {
    u.checked_mul(v).filter(|&n| n <= MAX_POLES).ok_or_else(|| {
        invalid(
            "control_count",
            format!("Use at most {MAX_POLES} total control points."),
        )
    })
}

fn sheet_face(body: &BrepBodyV2) -> R<&Face> {
    match (body.shells.as_slice(), body.faces.as_slice()) {
        ([shell], [face]) if shell.kind == ShellKind::Open => Ok(face),
        _ => Err(invalid(
            "surface",
            "Select or extract a standalone surface, not a solid or joined polysurface.",
        )),
    }
}

fn greville(knots: &[f64], degree: usize, count: usize) -> Vec<f64> {
    let anchor = knots[degree];
    (0..count)
        .map(|i| {
            anchor
                + knots[i + 1..=i + degree]
                    .iter()
                    .map(|&k| k - anchor)
                    .sum::<f64>()
                    / degree as f64
        })
        .collect()
}

fn domain_knots(count: usize, degree: usize, (a, b): (f64, f64)) -> Vec<f64> {
    clamped_uniform_knots(count, degree)
        .into_iter()
        .map(|t| if t == 1. { b } else { a + (b - a) * t })
        .collect()
}

/// The ordered B-spline collocation matrix is totally nonnegative. Factor
/// its actual bands once, then apply that factorization to every tensor row.
struct Collocation {
    n: usize,
    lower: usize,
    upper: usize,
    band: Vec<f64>,
}
impl Collocation {
    fn slot(&self, i: usize, j: usize) -> usize {
        i * (self.lower + self.upper + 1) + self.lower + j - i
    }
    fn get(&self, i: usize, j: usize) -> f64 {
        self.band[self.slot(i, j)]
    }
    fn set(&mut self, i: usize, j: usize, x: f64) {
        let k = self.slot(i, j);
        self.band[k] = x;
    }
    fn factor(knots: &[f64], degree: usize, parameters: &[f64]) -> R<Self> {
        let n = parameters.len();
        let spans: Vec<_> = parameters
            .iter()
            .map(|&u| find_span(n - 1, degree, u, knots))
            .collect();
        let lower = spans
            .iter()
            .enumerate()
            .map(|(i, &s)| i.saturating_sub(s - degree))
            .max()
            .unwrap_or(0);
        let upper = spans
            .iter()
            .enumerate()
            .map(|(i, &s)| s.saturating_sub(i))
            .max()
            .unwrap_or(0);
        let mut lu = Self {
            n,
            lower,
            upper,
            band: vec![0.; n * (lower + upper + 1)],
        };
        for (i, (&u, &span)) in parameters.iter().zip(&spans).enumerate() {
            for (k, value) in basis_funs(span, u, degree, knots).into_iter().enumerate() {
                lu.set(i, span - degree + k, value);
            }
        }
        for k in 0..n {
            let pivot = lu.get(k, k);
            if !(pivot > f64::EPSILON) {
                return Err(invalid(
                    "surface",
                    "Surface parameters are too close to resolve this control grid.",
                ));
            }
            for i in k + 1..=(k + lower).min(n - 1) {
                let a = lu.get(i, k) / pivot;
                lu.set(i, k, a);
                if a == 0. {
                    continue;
                }
                for j in k + 1..=(k + upper).min(n - 1) {
                    lu.set(i, j, lu.get(i, j) - a * lu.get(k, j));
                }
            }
        }
        Ok(lu)
    }
    fn solve(&self, p: &mut [Vec3]) {
        for i in 0..self.n {
            for j in i.saturating_sub(self.lower)..i {
                p[i] = p[i] - p[j] * self.get(i, j);
            }
        }
        for i in (0..self.n).rev() {
            for j in i + 1..=(i + self.upper).min(self.n - 1) {
                p[i] = p[i] - p[j] * self.get(i, j);
            }
            p[i] = p[i] * (1. / self.get(i, i));
        }
    }
}

fn interpolate_tensor(
    knots_u: Vec<f64>,
    knots_v: Vec<f64>,
    degree_u: usize,
    degree_v: usize,
    u: &[f64],
    v: &[f64],
    mut samples: Vec<Vec3>,
) -> R<NurbsSurface> {
    let a = Collocation::factor(&knots_u, degree_u, u)?;
    let b = Collocation::factor(&knots_v, degree_v, v)?;
    let anchor = samples[0];
    for x in &mut samples {
        *x = *x - anchor;
    }
    let mut column = vec![Vec3::zero(); u.len()];
    for j in 0..v.len() {
        for i in 0..u.len() {
            column[i] = samples[i * v.len() + j];
        }
        a.solve(&mut column);
        for i in 0..u.len() {
            samples[i * v.len() + j] = column[i];
        }
    }
    for row in samples.chunks_exact_mut(v.len()) {
        b.solve(row);
    }
    NurbsSurface::new(
        degree_u,
        degree_v,
        knots_u,
        knots_v,
        u.len(),
        v.len(),
        samples
            .into_iter()
            .map(|p| ControlPoint::unweighted(p + anchor))
            .collect(),
    )
    .map_err(|e| invalid("surface", e.to_string()))
}

// Rebuild retains the four original corner samples. Reuse IDs only when the
// new four-sided topology has a one-to-one match (including native Plane
// sheets whose IDs were not assigned by the NURBS sheet builder).
fn retain_boundary_ids(source: &BrepBodyV2, result: &mut BrepBodyV2) {
    if source.vertices.len() != 4
        || source.edges.len() != 4
        || source.coedges.len() != 4
        || source.loops.len() != 1
    {
        return;
    }
    let old_vertices: Option<Vec<_>> = result
        .vertices
        .iter()
        .map(|v| {
            let scale = v
                .position
                .x
                .abs()
                .max(v.position.y.abs())
                .max(v.position.z.abs());
            let tol = 1e-9 + scale * 8. * f64::EPSILON;
            source
                .vertices
                .iter()
                .min_by(|a, b| {
                    (a.position - v.position)
                        .length()
                        .total_cmp(&(b.position - v.position).length())
                })
                .filter(|old| (old.position - v.position).length() <= tol)
        })
        .collect();
    let Some(old_vertices) = old_vertices else {
        return;
    };
    if (0..4).any(|i| (0..i).any(|j| old_vertices[i].id == old_vertices[j].id)) {
        return;
    }
    let vertex_index = |id: &_| result.vertices.iter().position(|v| &v.id == id).unwrap();
    let old_edges: Option<Vec<_>> = result
        .edges
        .iter()
        .map(|e| {
            let a = &old_vertices[vertex_index(&e.start)].id;
            let b = &old_vertices[vertex_index(&e.end)].id;
            source.edges.iter().find(|old| {
                (&old.start == a && &old.end == b) || (&old.start == b && &old.end == a)
            })
        })
        .collect();
    let Some(old_edges) = old_edges else {
        return;
    };
    let old_coedges: Option<Vec<_>> = old_edges
        .iter()
        .map(|e| source.coedges.iter().find(|c| c.edge == e.id))
        .collect();
    let Some(old_coedges) = old_coedges else {
        return;
    };
    let ends: Vec<_> = result
        .edges
        .iter()
        .map(|e| (vertex_index(&e.start), vertex_index(&e.end)))
        .collect();
    for i in 0..4 {
        result.vertices[i].id = old_vertices[i].id.clone();
        result.edges[i].id = old_edges[i].id.clone();
        result.edges[i].start = old_vertices[ends[i].0].id.clone();
        result.edges[i].end = old_vertices[ends[i].1].id.clone();
        result.coedges[i].id = old_coedges[i].id.clone();
        result.coedges[i].edge = old_edges[i].id.clone();
        result.loops[0].coedges[i] = old_coedges[i].id.clone();
    }
    result.loops[0].id = source.loops[0].id.clone();
    result.faces[0].outer_loop = Some(result.loops[0].id.clone());
}

fn rebuilt_sheet(body: &BrepBodyV2, face: &Face, surface: NurbsSurface) -> R<BrepBodyV2> {
    let mut out = build_exact_nurbs_sheet_body(
        body.id.clone(),
        surface,
        face.orientation == Orientation::Reversed,
    )?;
    out.placement = body.placement;
    out.faces[0].id = face.id.clone();
    out.shells[0].faces[0] = face.id.clone();
    retain_boundary_ids(body, &mut out);
    Ok(out)
}

pub(super) fn rebuild_surface(
    body: &BrepBodyV2,
    u_count: usize,
    v_count: usize,
    degree_u: usize,
    degree_v: usize,
) -> R<BrepBodyV2> {
    degree_pair(degree_u, degree_v)?;
    let n = net_size(u_count, v_count)?;
    if u_count <= degree_u || v_count <= degree_v {
        return Err(invalid(
            "control_count",
            "Set each point count to at least one more than its degree.",
        ));
    }
    let face = sheet_face(body)?;
    let old = wave5_local_surface(body)?;
    let ku = domain_knots(u_count, degree_u, old.domain_u());
    let kv = domain_knots(v_count, degree_v, old.domain_v());
    let u = greville(&ku, degree_u, u_count);
    let v = greville(&kv, degree_v, v_count);
    let mut samples = Vec::with_capacity(n);
    for &s in &u {
        for &t in &v {
            samples.push(old.evaluate(s, t));
        }
    }
    rebuilt_sheet(
        body,
        face,
        interpolate_tensor(ku, kv, degree_u, degree_v, &u, &v, samples)?,
    )
}

type Pole = [f64; 4];
fn mix(a: Pole, b: Pole, t: f64) -> Pole {
    std::array::from_fn(|k| a[k] * (1.0 - t) + b[k] * t)
}
fn homogeneous(cp: ControlPoint, anchor: Vec3) -> Pole {
    let p = (cp.pos - anchor) * cp.weight;
    [p.x, p.y, p.z, cp.weight]
}

/// Evaluate the B-spline blossom with p-j left and j right endpoints
/// of the fixed span, giving the j-th exact homogeneous Bézier pole.
fn span_bezier(poles: &[Pole], knots: &[f64], p: usize, k: usize) -> Vec<Pole> {
    let mut out = Vec::with_capacity(p + 1);
    for j in 0..=p {
        let mut work = poles[k - p..=k].to_vec();
        for r in 1..=p {
            let t = knots[k + usize::from(r > p - j)];
            for i in (r..=p).rev() {
                let global = k - p + i;
                let a = (t - knots[global]) / (knots[global + p + 1 - r] - knots[global]);
                work[i] = mix(work[i - 1], work[i], a);
            }
        }
        out.push(work[p]);
    }
    out
}

/// Inverse Boehm refinement: the input is already known to be in the
/// coarser elevated spline space. Work from each affected block end, using
/// the better-conditioned half of the insertion equations on each side.
fn unrefine(poles: &mut Vec<Pole>, knots: &mut Vec<f64>, p: usize, u: f64) {
    let end = knots.partition_point(|&k| k <= u) - 1;
    knots.remove(end);
    let k = end - 1;
    let s = knots.partition_point(|&x| x <= u) - knots.partition_point(|&x| x < u);
    let left = k - p;
    let right = k - s;
    let alpha = |i: usize| (u - knots[i]) / (knots[i + p] - knots[i]);
    let mut mid = left;
    for i in left + 1..right {
        let t = alpha(i);
        if t < 0.5 {
            break;
        }
        poles[i] = std::array::from_fn(|c| (poles[i][c] - (1. - t) * poles[i - 1][c]) / t);
        mid = i;
    }
    let mut right_pole = poles[right + 1];
    let mut rhs = poles[right];
    for i in (mid + 1..right).rev() {
        let t = alpha(i + 1);
        let pole = std::array::from_fn(|c| (rhs[c] - t * right_pole[c]) / (1. - t));
        rhs = poles[i];
        poles[i] = pole;
        right_pole = pole;
    }
    poles.remove(right);
}

pub(super) fn elevate_curve(curve: &NurbsCurve, target: usize) -> R<NurbsCurve> {
    if target == curve.degree {
        return Ok(curve.clone());
    }
    if target < curve.degree || target > MAX_DEGREE {
        return Err(invalid(
            "degree",
            format!(
                "Choose a degree from {} to {MAX_DEGREE} for exact elevation.",
                curve.degree
            ),
        ));
    }
    let p = curve.degree;
    net_size(
        elevated_count(&curve.knots, curve.control_points.len(), p, target)?,
        1,
    )?;
    let (a, b) = curve.domain();
    let anchor = curve.control_points[0].pos;
    let source: Vec<_> = curve
        .control_points
        .iter()
        .copied()
        .map(|cp| homogeneous(cp, anchor))
        .collect();
    let mut knots = vec![a; target + 1];
    let mut poles = Vec::new();
    let mut internal = Vec::new();
    for k in p..source.len() {
        let left = curve.knots[k];
        if curve.knots[k + 1] <= left {
            continue;
        }
        let mut segment = span_bezier(&source, &curve.knots, p, k);
        for q in p + 1..=target {
            let mut elevated = Vec::with_capacity(q + 1);
            elevated.push(segment[0]);
            for i in 1..q {
                elevated.push(mix(segment[i], segment[i - 1], i as f64 / q as f64));
            }
            elevated.push(segment[q - 1]);
            segment = elevated;
        }
        if !poles.is_empty() {
            let mul = k + 1 - curve.knots.partition_point(|&v| v < left);
            if mul <= p {
                knots.extend(std::iter::repeat_n(left, target));
                internal.push((left, p - mul));
                poles.extend_from_slice(&segment[1..]);
            } else {
                knots.extend(std::iter::repeat_n(left, target + 1));
                poles.extend(segment);
            }
        } else {
            poles.extend(segment);
        }
    }
    knots.extend(std::iter::repeat_n(b, target + 1));
    for (u, count) in internal {
        for _ in 0..count {
            unrefine(&mut poles, &mut knots, target, u);
        }
    }
    let points = poles
        .into_iter()
        .map(|h| ControlPoint::new(anchor + Vec3::new(h[0], h[1], h[2]) * (1. / h[3]), h[3]))
        .collect();
    NurbsCurve::new(target, knots, points, curve.closed)
        .map_err(|e| invalid("surface_degree", e.to_string()))
}

fn elevated_count(knots: &[f64], count: usize, degree: usize, target: usize) -> R<usize> {
    if target < degree {
        return Err(invalid(
            "degree",
            format!("An exact elevation cannot lower degree {degree}."),
        ));
    }
    if target == degree {
        return Ok(count);
    }
    let (a, b) = (knots[degree], knots[count]);
    let interior = &knots[knots.partition_point(|&u| u <= a)..knots.partition_point(|&u| u < b)];
    let distinct =
        usize::from(!interior.is_empty()) + interior.windows(2).filter(|w| w[0] != w[1]).count();
    Ok(target + 1 + interior.len() + distinct * (target - degree))
}

pub(super) fn elevate_tensor(old: &NurbsSurface, degree_u: usize, degree_v: usize) -> R<NurbsSurface> {
    let (mut nu, mut ku) = (old.num_u, old.knots_u.clone());
    let (mut nv, mut kv) = (old.num_v, old.knots_v.clone());
    let target_u = elevated_count(&ku, nu, old.degree_u, degree_u)?;
    let target_v = elevated_count(&kv, nv, old.degree_v, degree_v)?;
    net_size(target_u, target_v)?;
    let mut points = old.control_points.clone();
    if degree_u != old.degree_u {
        let mut elevated = Vec::new();
        for j in 0..nv {
            let line = NurbsCurve {
                degree: old.degree_u,
                knots: ku.clone(),
                closed: false,
                control_points: (0..nu).map(|i| points[i * nv + j]).collect(),
            };
            elevated.push(elevate_curve(&line, degree_u)?);
        }
        nu = elevated[0].control_points.len();
        net_size(nu, nv)?;
        ku = elevated[0].knots.clone();
        points = (0..nu)
            .flat_map(|i| elevated.iter().map(move |line| line.control_points[i]))
            .collect();
    }
    if degree_v != old.degree_v {
        let mut elevated = Vec::new();
        for row in points.chunks_exact(nv) {
            let line = NurbsCurve {
                degree: old.degree_v,
                knots: kv.clone(),
                closed: false,
                control_points: row.to_vec(),
            };
            elevated.push(elevate_curve(&line, degree_v)?);
        }
        nv = elevated[0].control_points.len();
        net_size(nu, nv)?;
        kv = elevated[0].knots.clone();
        points = elevated
            .into_iter()
            .flat_map(|line| line.control_points)
            .collect();
    }
    NurbsSurface::new(degree_u, degree_v, ku, kv, nu, nv, points)
        .map_err(|e| invalid("surface_degree", e.to_string()))
}

pub(super) fn change_surface_degree(
    body: &BrepBodyV2,
    degree_u: usize,
    degree_v: usize,
) -> R<BrepBodyV2> {
    degree_pair(degree_u, degree_v)?;
    let face = sheet_face(body)?;
    let old = match &face.surface {
        Surface3D::NurbsSurface { surface } => surface.clone(),
        _ => wave5_local_surface(body)?,
    };
    let surface = elevate_tensor(&old, degree_u, degree_v)?;
    if matches!(&face.surface, Surface3D::NurbsSurface { .. }) {
        let mut result = body.clone();
        // Shape and parameterization are invariant. No need to replace trims,
        // corner vertices or stable topological identifiers.
        result.faces[0].surface = Surface3D::NurbsSurface { surface };
        Ok(result)
    } else {
        rebuilt_sheet(body, face, surface)
    }
}

fn uniform_parameters(n: usize) -> Vec<f64> {
    (0..n).map(|i| i as f64 / (n - 1) as f64).collect()
}
fn interpolation_knots(parameters: &[f64], p: usize) -> Vec<f64> {
    let n = parameters.len();
    let mut out = vec![0.; p + 1];
    for i in 1..n - p {
        out.push(parameters[i..i + p].iter().sum::<f64>() / p as f64);
    }
    out.extend(std::iter::repeat_n(1., p + 1));
    out
}

pub(super) fn heightfield(
    id: BodyId,
    plane: Plane,
    width: f64,
    depth: f64,
    u_count: usize,
    v_count: usize,
    height: f64,
    heights: &[f64],
) -> R<BrepBodyV2> {
    if !width.is_finite() || !depth.is_finite() || !height.is_finite() || width <= 0. || depth <= 0.
    {
        return Err(invalid(
            "heightfield",
            "Choose a positive footprint and a finite height.",
        ));
    }
    let count = net_size(u_count, v_count)?;
    if u_count < 2 || v_count < 2 || (!heights.is_empty() && heights.len() != count) {
        return Err(invalid(
            "heightfield",
            "Provide at least two samples per direction and exactly UCount × VCount values.",
        ));
    }
    let placement = RigidPlacement::try_from(plane).map_err(|e| invalid("plane", e.to_string()))?;
    let (u, v) = (uniform_parameters(u_count), uniform_parameters(v_count));
    let (p, q) = ((u_count - 1).min(3), (v_count - 1).min(3));
    let mut samples = Vec::with_capacity(count);
    for (iu, &s) in u.iter().enumerate() {
        for (iv, &t) in v.iter().enumerate() {
            let value = if heights.is_empty() {
                16. * s * (1. - s) * t * (1. - t)
            } else {
                heights[iu * v_count + iv]
            };
            samples.push(Vec3::new(s * width, t * depth, value * height));
        }
    }
    let surface = interpolate_tensor(
        interpolation_knots(&u, p),
        interpolation_knots(&v, q),
        p,
        q,
        &u,
        &v,
        samples,
    )?;
    let mut body = build_exact_nurbs_sheet_body(id, surface, false)?;
    body.placement = placement;
    Ok(body)
}

#[cfg(test)]
#[path = "wave5_surface_rebuild_tests.rs"]
mod tests;
