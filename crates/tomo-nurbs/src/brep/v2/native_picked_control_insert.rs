//! Place the new authored pole or tensor row using the native picked point.
//! A numeric knot-only action is intentionally distinct.
use super::super::BrepV2Error;
use crate::{basis::{basis_funs, find_span}, ControlPoint, NurbsCurve, NurbsSurface};
use tomo_geom::Vec3;
use super::super::{control_edit_types::ControlDirectionV2, native_surface_controls::tensor_lines};

type R<T> = Result<T, BrepV2Error>;
fn invalid(reason: &'static str) -> BrepV2Error {
    BrepV2Error::InvalidParameter { field: "control insertion", reason: reason.into() }
}

struct Axis<'a> { count: usize, degree: usize, knots: &'a [f64] }
impl<'a> Axis<'a> {
    fn curve(c: &'a NurbsCurve) -> Self {
        Self { count: c.control_points.len(), degree: c.degree, knots: &c.knots }
    }
    fn surface(s: &'a NurbsSurface, direction: ControlDirectionV2) -> Self {
        match direction {
            ControlDirectionV2::U => Self { count: s.num_u, degree: s.degree_u, knots: &s.knots_u },
            ControlDirectionV2::V => Self { count: s.num_v, degree: s.degree_v, knots: &s.knots_v },
        }
    }
    fn span(&self, t: f64) -> usize { find_span(self.count - 1, self.degree, t, self.knots) }
    fn active(&self, t: f64) -> (usize, Vec<f64>) {
        let k = self.span(t);
        (k - self.degree, basis_funs(k, t, self.degree, self.knots))
    }
}

/// The rightmost actual span and its original multiplicity identify exactly
/// the scope of a one-knot Boehm insertion.
pub(super) fn station(c: &NurbsCurve, t: f64) -> R<usize> {
    insertion_multiplicity(&Axis::curve(c), t)
}
fn insertion_multiplicity(axis: &Axis<'_>, t: f64) -> R<usize> {
    if !(axis.knots[axis.degree] < t && t < axis.knots[axis.count]) {
        return Err(invalid("Pick inside the active curve or surface direction."));
    }
    let s = axis.knots.iter().filter(|&&k| k == t).count();
    if s >= axis.degree.max(1) {
        return Err(invalid("That knot is already at full multiplicity; pick inside either adjoining span."));
    }
    Ok(s)
}

/// The winning candidate is the Boehm-created pole with largest actual
/// rational basis influence at the native station. Use the lowest index
/// for an exact tie. A row uses the weighted sum in the other direction.
fn influence(axis: &Axis<'_>, station: f64, multiplicity: usize, weight: impl Fn(usize) -> f64) -> usize {
    let (first, basis) = axis.active(station);
    let last = first + (axis.degree - multiplicity).saturating_sub(1);
    let mut best = first;
    let mut score = 0.;
    for i in first..=last {
        let w = basis[i - first] * weight(i);
        if w > score {
            score = w;
            best = i;
        }
    }
    best
}

pub(super) fn curve_index(c: &NurbsCurve, t: f64, multiplicity: usize) -> usize {
    influence(&Axis::curve(c), t, multiplicity, |i| c.control_points[i].weight)
}

pub(in crate::brep::v2) fn surface_row(s: &NurbsSurface, direction: ControlDirectionV2, point: Vec3) -> R<NurbsSurface> {
    use ControlDirectionV2::{U,V};
    let (u,v,_,_) = s.closest_uv(point);
    let (other, along, cross) = match direction { U => (V,u,v), V => (U,v,u) };
    let axis = Axis::surface(s, direction);
    let multiplicity = insertion_multiplicity(&axis, along)?;
    let mut refined = tensor_lines(s, &direction, |c| super::refine_control_line(&c, along))?;
    let axis = Axis::surface(&refined, direction);
    let transverse = Axis::surface(&refined, other);
    let (first, basis) = transverse.active(cross);
    let stride = refined.num_v;
    let index = |row, col| match direction { U => row * stride + col, V => col * stride + row };
    let chosen = influence(&axis, along, multiplicity, |row| {
        basis.iter().enumerate().map(|(j,&b)| b * refined.control_points[index(row, first + j)].weight).sum()
    });
    let poles = (0..transverse.count).map(|j| refined.control_points[index(chosen, j)]).collect::<Vec<ControlPoint>>();
    let row = NurbsCurve::new(transverse.degree, transverse.knots.to_vec(), poles, false)?;
    // The continuous native row, rather than the closest discrete CV,
    // goes through the real chosen 3D destination's transverse station.
    let delta = point - row.evaluate(cross);
    for j in 0..transverse.count {
        let cp = &mut refined.control_points[index(chosen, j)];
        cp.pos = cp.pos + delta;
    }
    Ok(refined)
}
