//! Native tensor-product grip edits. A face chart, not its tessellation, is
//! the source of all positions, weights, knots and boundary topology.
use super::{
    control_edit_types::{ControlDirectionV2, ControlEditActionV2, ControlPointEditV2},
    extra_surface_ops::{build_exact_nurbs_sheet_body, wave5_local_surface},
    BrepBodyV2, BrepV2Error, Curve3D, FaceId, Orientation, PCurve2D, ShellKind, Surface3D,
};
use crate::{
    basis::{basis_funs, find_span},
    ControlPoint, NurbsCurve, NurbsSurface,
};
use tomo_geom::Vec3;

type R<T> = Result<T, BrepV2Error>;
fn invalid(reason: impl Into<String>) -> BrepV2Error {
    BrepV2Error::InvalidParameter {
        field: "surface_controls",
        reason: reason.into(),
    }
}
fn greville(knots: &[f64], p: usize, n: usize) -> Vec<f64> {
    let a = knots[p];
    (0..n)
        .map(|i| {
            if p == 0 {
                (knots[i] + knots[i + 1]) * 0.5
            } else {
                a + knots[i + 1..=i + p].iter().map(|x| x - a).sum::<f64>() / p as f64
            }
        })
        .collect()
}
fn basis_rows(knots: &[f64], p: usize, n: usize) -> Vec<(usize, Vec<f64>)> {
    greville(knots, p, n)
        .into_iter()
        .map(|u| {
            let s = find_span(n - 1, p, u, knots);
            (s - p, basis_funs(s, u, p, knots))
        })
        .collect()
}

/// Banded tensor interpolation in the original rational spline space.
/// We solve only the displacement numerator; original weights stay exact.
struct Collocation {
    n: usize,
    lo: usize,
    hi: usize,
    a: Vec<f64>,
}
impl Collocation {
    fn index(&self, i: usize, j: usize) -> usize {
        i * (self.lo + self.hi + 1) + self.lo + j - i
    }
    fn get(&self, i: usize, j: usize) -> f64 {
        self.a[self.index(i, j)]
    }
    fn set(&mut self, i: usize, j: usize, v: f64) {
        let k = self.index(i, j);
        self.a[k] = v;
    }
    fn factor(rows: &[(usize, Vec<f64>)]) -> R<Self> {
        let n = rows.len();
        let lo = rows
            .iter()
            .enumerate()
            .map(|(i, (j, _))| i.saturating_sub(*j))
            .max()
            .unwrap_or(0);
        let hi = rows
            .iter()
            .enumerate()
            .map(|(i, (j, v))| (j + v.len() - 1).saturating_sub(i))
            .max()
            .unwrap_or(0);
        let mut m = Self {
            n,
            lo,
            hi,
            a: vec![0.; n * (lo + hi + 1)],
        };
        for (i, (j, v)) in rows.iter().enumerate() {
            for (k, x) in v.iter().enumerate() {
                m.set(i, j + k, *x);
            }
        }
        for k in 0..n {
            let p = m.get(k, k);
            if !p.is_finite() || p <= f64::EPSILON {
                return Err(invalid(
                    "The edit-point grid has a degenerate parameter span.",
                ));
            }
            for i in k + 1..=(k + lo).min(n - 1) {
                let q = m.get(i, k) / p;
                m.set(i, k, q);
                for j in k + 1..=(k + hi).min(n - 1) {
                    m.set(i, j, m.get(i, j) - q * m.get(k, j));
                }
            }
        }
        Ok(m)
    }
    fn solve(&self, x: &mut [Vec3]) {
        for i in 0..self.n {
            for j in i.saturating_sub(self.lo)..i {
                x[i] = x[i] - x[j] * self.get(i, j);
            }
        }
        for i in (0..self.n).rev() {
            for j in i + 1..=(i + self.hi).min(self.n - 1) {
                x[i] = x[i] - x[j] * self.get(i, j);
            }
            x[i] = x[i] * (1. / self.get(i, i));
        }
    }
}
fn move_points(
    body: &BrepBodyV2,
    s: &mut NurbsSurface,
    edits: &[ControlPointEditV2],
    edit_points: bool,
) -> R<()> {
    let nu = s.num_u;
    let nv = s.num_v;
    if edits.iter().any(|e| e.index >= nu * nv) {
        return Err(invalid("Choose a current surface control point."));
    }
    if !edit_points {
        for e in edits {
            s.control_points[e.index].pos = body
                .placement
                .local_point(e.point)
                .map_err(|e| invalid(e.to_string()))?;
        }
        return Ok(());
    }
    let u = greville(&s.knots_u, s.degree_u, nu);
    let v = greville(&s.knots_v, s.degree_v, nv);
    let ur = basis_rows(&s.knots_u, s.degree_u, nu);
    let vr = basis_rows(&s.knots_v, s.degree_v, nv);
    let mut delta = vec![Vec3::zero(); nu * nv];
    for e in edits {
        let (i, j) = (e.index / nv, e.index % nv);
        let (a, bu) = &ur[i];
        let (b, bv) = &vr[j];
        let w = bu
            .iter()
            .enumerate()
            .map(|(k, x)| {
                bv.iter()
                    .enumerate()
                    .map(|(l, y)| x * y * s.control_points[(a + k) * nv + b + l].weight)
                    .sum::<f64>()
            })
            .sum::<f64>();
        let local = body
            .placement
            .local_point(e.point)
            .map_err(|e| invalid(e.to_string()))?;
        delta[e.index] = (local - s.evaluate(u[i], v[j])) * w;
    }
    let a = Collocation::factor(&ur)?;
    let b = Collocation::factor(&vr)?;
    let mut col = vec![Vec3::zero(); nu];
    for j in 0..nv {
        for i in 0..nu {
            col[i] = delta[i * nv + j];
        }
        a.solve(&mut col);
        for i in 0..nu {
            delta[i * nv + j] = col[i];
        }
    }
    for row in delta.chunks_exact_mut(nv) {
        b.solve(row);
    }
    for (cp, d) in s.control_points.iter_mut().zip(delta) {
        cp.pos = cp.pos + d * (1. / cp.weight);
    }
    Ok(())
}

pub(super) fn tensor_lines(
    s: &NurbsSurface,
    direction: &ControlDirectionV2,
    mut f: impl FnMut(NurbsCurve) -> R<NurbsCurve>,
) -> R<NurbsSurface> {
    let u = matches!(direction, ControlDirectionV2::U);
    let (n, lines, p, k) = if u {
        (s.num_u, s.num_v, s.degree_u, &s.knots_u)
    } else {
        (s.num_v, s.num_u, s.degree_v, &s.knots_v)
    };
    let mut out = Vec::with_capacity(lines);
    for j in 0..lines {
        let c = NurbsCurve::new(
            p,
            k.clone(),
            (0..n)
                .map(|i| s.control_points[if u { i * s.num_v + j } else { j * s.num_v + i }])
                .collect(),
            false,
        )
        .map_err(|e| invalid(e.to_string()))?;
        out.push(f(c)?);
    }
    let (q, knots) = (out[0].control_points.len(), out[0].knots.clone());
    if q.checked_mul(lines).is_none_or(|x| x > 65_536) {
        return Err(invalid("Use at most 65,536 surface control points."));
    }
    let controls = if u {
        (0..q)
            .flat_map(|i| out.iter().map(move |c| c.control_points[i]))
            .collect()
    } else {
        out.into_iter().flat_map(|c| c.control_points).collect()
    };
    let (nu, nv, ku, kv) = if u {
        (q, lines, knots, s.knots_v.clone())
    } else {
        (lines, q, s.knots_u.clone(), knots)
    };
    NurbsSurface::new(s.degree_u, s.degree_v, ku, kv, nu, nv, controls)
        .map_err(|e| invalid(e.to_string()))
}

/// Reverse Boehm with fixed unaffected poles. The blended equations form a
/// bidiagonal least-squares system, so the normal equations are tridiagonal.
/// An inserted knot is removed to roundoff; a nonredundant knot is reduced
/// smoothly in the original homogeneous space, not by dropping a pole.
fn remove_curve_knot(c: NurbsCurve, index: usize) -> R<NurbsCurve> {
    let p = c.degree;
    let n = c.control_points.len();
    if n <= p + 1 || index >= n {
        return Err(invalid(
            "This direction needs at least degree + 1 controls; select another row.",
        ));
    }
    let g = greville(&c.knots, p, n)[index];
    let (a, b) = c.domain();
    let j = (p + 1..n)
        .filter(|&i| c.knots[i] > a && c.knots[i] < b)
        .min_by(|&i, &j| (c.knots[i] - g).abs().total_cmp(&(c.knots[j] - g).abs()))
        .ok_or_else(|| invalid("No interior knot remains in this direction."))?;
    let t = c.knots[j];
    let mut knots = c.knots.clone();
    knots.remove(j);
    let k = find_span(n - 2, p, t, &knots);
    let mult = knots.iter().filter(|&&x| x == t).count();
    let left = k - p;
    let right = k - mult;
    let anchor = c.control_points[0].pos;
    let hp = |cp: ControlPoint| {
        let v = (cp.pos - anchor) * cp.weight;
        [v.x, v.y, v.z, cp.weight]
    };
    let old: Vec<_> = c.control_points.iter().copied().map(hp).collect();
    let mut controls = old[..=left].to_vec();
    let m = right.saturating_sub(left + 1);
    if m > 0 {
        let mut diag = vec![0.; m];
        let mut upper = vec![0.; m];
        let mut rhs = vec![[0.; 4]; m];
        for i in left + 1..=right {
            let x = (t - knots[i]) / (knots[i + p] - knots[i]);
            let coeff = [(i - 1, 1. - x), (i, x)];
            let mut value = old[i];
            for &(j, w) in &coeff {
                if j == left || j == right {
                    let known = if j == left { old[left] } else { old[right + 1] };
                    for q in 0..4 {
                        value[q] -= w * known[q];
                    }
                }
            }
            for &(j, w) in &coeff {
                if j > left && j < right {
                    let l = j - left - 1;
                    diag[l] += w * w;
                    for q in 0..4 {
                        rhs[l][q] += w * value[q];
                    }
                }
            }
            if i > left + 1 && i < right {
                upper[i - left - 2] += x * (1. - x);
            }
        }
        for i in 1..m {
            let d = upper[i - 1] / diag[i - 1];
            diag[i] -= d * upper[i - 1];
            for q in 0..4 {
                rhs[i][q] -= d * rhs[i - 1][q];
            }
        }
        for i in (0..m).rev() {
            if i + 1 < m {
                for q in 0..4 {
                    rhs[i][q] -= upper[i] * rhs[i + 1][q];
                }
            }
            for q in 0..4 {
                rhs[i][q] /= diag[i];
            }
        }
        controls.extend(rhs);
    }
    controls.extend_from_slice(&old[right + 1..]);
    let points = controls
        .into_iter()
        .map(|h| ControlPoint::new(Vec3::new(h[0], h[1], h[2]) * (1. / h[3]) + anchor, h[3]))
        .collect();
    NurbsCurve::new(p, knots, points, false).map_err(|e| invalid(e.to_string()))
}

/// Rebuild the actual isocurve masters after grip/cage editing. Preserve UV
/// corner, edge and coedge identities even when every corner moves.
pub(super) fn replace_control_surface(
    body: &BrepBodyV2,
    face_id: &FaceId,
    surface: NurbsSurface,
) -> R<BrepBodyV2> {
    let [face] = body.faces.as_slice() else {
        return Err(invalid("Select an individual open surface."));
    };
    let [shell] = body.shells.as_slice() else {
        return Err(invalid("Select an individual open surface."));
    };
    if &face.id != face_id || shell.kind != ShellKind::Open {
        return Err(invalid("Select the current open surface face."));
    }
    let old = wave5_local_surface(body)?;
    let mut result = build_exact_nurbs_sheet_body(
        body.id.clone(),
        surface,
        face.orientation == Orientation::Reversed,
    )?;
    result.placement = body.placement;
    result.faces[0].id = face.id.clone();
    result.shells[0].faces[0] = face.id.clone();
    // Keep the new NURBS sheet marker when promoting a planar carrier;
    // originally native NURBS shells retain their existing ID.
    if matches!(face.surface, Surface3D::NurbsSurface { .. }) {
        result.shells[0].id = shell.id.clone();
    }
    let ring_id = face
        .outer_loop
        .as_ref()
        .ok_or_else(|| invalid("Missing surface boundary."))?;
    let ring = body
        .loops
        .iter()
        .find(|l| &l.id == ring_id)
        .ok_or_else(|| invalid("Missing surface boundary."))?;
    let ((u0, u1), (v0, v1)) = (old.domain_u(), old.domain_v());
    let uv = [[u0, v0], [u1, v0], [u1, v1], [u0, v1]];
    let corner = |p: [f64; 2]| {
        uv.iter().position(|q| {
            (q[0] - p[0]).abs() <= 1e-9 * (u1 - u0).abs()
                && (q[1] - p[1]).abs() <= 1e-9 * (v1 - v0).abs()
        })
    };
    let mut vertices = vec![None; 4];
    let mut edges = vec![None; 4];
    for (i, id) in ring.coedges.iter().enumerate() {
        let c = body
            .coedges
            .iter()
            .find(|c| &c.id == id)
            .ok_or_else(|| invalid("Missing surface boundary coedge."))?;
        let e = body
            .edges
            .iter()
            .find(|e| e.id == c.edge)
            .ok_or_else(|| invalid("Missing surface boundary edge."))?;
        let (a, b) = if matches!(face.surface, Surface3D::Plane { .. }) {
            (i, (i + 1) % 4)
        } else {
            let PCurve2D::Line { start, end, .. } = &c.pcurve else {
                return Err(invalid("Select the full surface boundary."));
            };
            (
                corner(*start).ok_or_else(|| invalid("Missing chart corner."))?,
                corner(*end).ok_or_else(|| invalid("Missing chart corner."))?,
            )
        };
        let side = if (a + 1) % 4 == b {
            a
        } else if (b + 1) % 4 == a {
            b
        } else {
            return Err(invalid("Surface boundary is not a full chart side."));
        };
        let (start, end) = if c.orientation == Orientation::Forward {
            (&e.start, &e.end)
        } else {
            (&e.end, &e.start)
        };
        vertices[a] = Some(start.clone());
        vertices[b] = Some(end.clone());
        edges[side] = Some((e, c));
    }
    let vertices = vertices
        .into_iter()
        .collect::<Option<Vec<_>>>()
        .ok_or_else(|| invalid("Missing chart corners."))?;
    let edges = edges
        .into_iter()
        .collect::<Option<Vec<_>>>()
        .ok_or_else(|| invalid("Missing chart sides."))?;
    for (i, v) in result.vertices.iter_mut().enumerate() {
        v.id = vertices[i].clone();
    }
    let ends = [(0, 1), (1, 2), (3, 2), (0, 3)];
    for (i, (e, c)) in edges.iter().enumerate() {
        let ne = &mut result.edges[i];
        ne.id = e.id.clone();
        let (a, b) = ends[i];
        ne.start = vertices[a].clone();
        ne.end = vertices[b].clone();
        let nc = &mut result.coedges[i];
        nc.id = c.id.clone();
        nc.edge = e.id.clone();
        if ne.start != e.start {
            std::mem::swap(&mut ne.start, &mut ne.end);
            if let Curve3D::NurbsCurve { curve } = &mut ne.curve {
                *curve = curve.reverse();
            }
            nc.orientation = if nc.orientation == Orientation::Forward {
                Orientation::Reversed
            } else {
                Orientation::Forward
            };
        }
        result.loops[0].coedges[i] = nc.id.clone();
    }
    if matches!(face.surface, Surface3D::NurbsSurface { .. }) {
        // Renaming by natural side must not reorder the original directed ring.
        result.loops[0].coedges.clone_from(&ring.coedges);
    } else if face.orientation == Orientation::Reversed {
        result.loops[0].coedges.reverse();
    }
    result.loops[0].id = ring_id.clone();
    result.faces[0].outer_loop = Some(ring_id.clone());
    Ok(result)
}

pub(super) fn edit_surface(
    body: &BrepBodyV2,
    face: &FaceId,
    action: &ControlEditActionV2,
) -> R<BrepBodyV2> {
    let original = wave5_local_surface(body)?;
    let mut s = original.clone();
    match action {
        ControlEditActionV2::Move {
            points,
            edit_points,
        } => move_points(body, &mut s, points, *edit_points)?,
        ControlEditActionV2::Insert {
            direction,
            parameter,
        } => {
            let (a, b) = if matches!(direction, ControlDirectionV2::U) {
                s.domain_u()
            } else {
                s.domain_v()
            };
            let t = a + (b - a) * parameter;
            s = tensor_lines(&s, direction, |c| super::native_curve_controls::refine_control_line(&c, t))?;
        }
        ControlEditActionV2::InsertPicked { direction, point } => {
            let local = body.placement.local_point(*point).map_err(|e| invalid(e.to_string()))?;
            s = super::native_curve_controls::picked_insert::surface_row(&s, *direction, local)?;
        }
        ControlEditActionV2::Remove { direction, index } => {
            s = tensor_lines(&s, direction, |c| remove_curve_knot(c, *index))?
        }
        _ => return Err(invalid("Choose a surface control edit.")),
    }
    finish_surface_control_edit(body, face, original, s)
}

pub(super) fn set_surface_control_coordinates(
    body: &BrepBodyV2,
    face: &FaceId,
    indices: &[usize],
    project: impl Fn(Vec3) -> Vec3,
) -> R<BrepBodyV2> {
    if indices.is_empty() ||
        !matches!(body.faces.first().map(|f| &f.surface), Some(Surface3D::NurbsSurface { .. }))
    {
        return Err(invalid("Select authored NURBS surface poles."));
    }
    let original = wave5_local_surface(body)?;
    let mut edited = original.clone();
    let chart = body.placement.frame();
    for &index in indices {
        let source = original.control_points.get(index)
            .ok_or_else(|| invalid("Choose a current authored surface pole."))?;
        let world = body.placement.world_point(source.pos).map_err(|e| invalid(e.to_string()))?;
        let delta = project(world) - world;
        // Map the displacement, not the whole position, into the stored local net.
        edited.control_points[index].pos = source.pos + Vec3::new(
            delta.dot(chart.x_axis), delta.dot(chart.y_axis), delta.dot(chart.normal),
        );
    }
    finish_surface_control_edit(body, face, original, edited)
}

fn finish_surface_control_edit(
    body: &BrepBodyV2, face: &FaceId, original: NurbsSurface, s: NurbsSurface,
) -> R<BrepBodyV2> {
    if s == original { return Ok(body.clone()); }
    // Validate finite rational geometry before passing it to the sheet builder.
    let s = NurbsSurface::new(
        s.degree_u,
        s.degree_v,
        s.knots_u,
        s.knots_v,
        s.num_u,
        s.num_v,
        s.control_points,
    )
    .map_err(|e| invalid(e.to_string()))?;
    replace_control_surface(body, face, s)
}

#[cfg(test)]
#[path = "native_surface_controls_tests.rs"]
mod tests;
