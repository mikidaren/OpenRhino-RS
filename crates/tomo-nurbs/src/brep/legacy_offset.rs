//! Legacy trimmed shell construction helpers (unchanged behavior).
use super::{BrepEdge,TrimLoop};
use crate::curve::{ControlPoint,NurbsCurve};
use crate::surface::NurbsSurface;
use crate::planar_display_trim::{clean_uv_polygon,uv_signed_area};
use crate::{NurbsError,NurbsResult};

// ---------------------------------------------------------------------------
// Offset shell helpers
// ---------------------------------------------------------------------------

/// Greville abscissa of control point `index`.
fn greville_abscissa(knots: &[f64], degree: usize, index: usize) -> f64 {
    if degree == 0 || knots.len() <= index + degree {
        return knots.get(index).copied().unwrap_or(0.0);
    }
    let mut sum = 0.0;
    for k in 1..=degree {
        sum += knots[index + k];
    }
    sum / degree as f64
}

/// Control-net offset of `surface` along its normals: degrees, knots
/// and weights are preserved (so the parameterization is unchanged and
/// UV trim polygons stay valid), and every control point moves by
/// `distance` along the surface normal at its Greville parameter.
/// Exact for planar and translationally ruled patches.
pub(super) fn offset_surface(surface: &NurbsSurface, distance: f64) -> NurbsSurface {
    let (u0, u1) = surface.domain_u();
    let (v0, v1) = surface.domain_v();
    let control_points = surface
        .control_points
        .iter()
        .enumerate()
        .map(|(index, point)| {
            let iu = index / surface.num_v.max(1);
            let iv = index % surface.num_v.max(1);
            let u = greville_abscissa(&surface.knots_u, surface.degree_u, iu).clamp(u0, u1);
            let v = greville_abscissa(&surface.knots_v, surface.degree_v, iv).clamp(v0, v1);
            let normal = surface.normal(u, v);
            ControlPoint {
                pos: point.pos.add(normal.scale(distance)),
                weight: point.weight,
            }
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

/// The curve in its traversal direction.
pub(super) fn directed_curve(curve: &NurbsCurve, reversed: bool) -> NurbsCurve {
    if reversed {
        curve.reverse()
    } else {
        curve.clone()
    }
}

/// The same curve pulled onto `to` through the parameters it has on
/// `from`: degree, knots and weights are kept, and every control point
/// becomes the offset of the curve point at the matching Greville
/// parameter, so the two curves can rule an exact wall.
pub(super) fn offset_curve_onto(curve: &NurbsCurve, from: &NurbsSurface, to: &NurbsSurface) -> NurbsCurve {
    let (a, b) = curve.domain();
    let control_points = curve
        .control_points
        .iter()
        .enumerate()
        .map(|(index, point)| {
            let t = greville_abscissa(&curve.knots, curve.degree, index).clamp(a, b);
            let (u, v, _, _) = from.closest_uv(curve.evaluate(t));
            ControlPoint {
                pos: to.evaluate(u, v),
                weight: point.weight,
            }
        })
        .collect();
    NurbsCurve {
        degree: curve.degree,
        knots: curve.knots.clone(),
        control_points,
        closed: curve.closed,
    }
}

/// Exact ruled surface between two curves that share degree, knots and
/// control point count: `v = 0` is `inner` (the trim curve on the
/// offset skin) and `v = 1` is `outer` (the same trim curve on the
/// original skin).  With `u` following the loop direction this makes
/// `S_u x S_v` point out of the shell for outer loops wound
/// counter-clockwise in UV and for holes wound clockwise.
pub(super) fn ruled_wall(outer: &NurbsCurve, inner: &NurbsCurve) -> NurbsResult<NurbsSurface> {
    if outer.control_points.len() < 2
        || outer.control_points.len() != inner.control_points.len()
        || outer.degree != inner.degree
        || outer.knots.len() != inner.knots.len()
    {
        return Err(NurbsError::Invalid(
            "ruled wall needs two curves with matching degree, knots and control points"
                .to_string(),
        ));
    }
    let mut control_points = Vec::with_capacity(outer.control_points.len() * 2);
    for (a, b) in inner.control_points.iter().zip(outer.control_points.iter()) {
        control_points.push(*a);
        control_points.push(*b);
    }
    NurbsSurface::new(
        outer.degree,
        1,
        outer.knots.clone(),
        vec![0.0, 0.0, 1.0, 1.0],
        outer.control_points.len(),
        2,
        control_points,
    )
}

/// UV polygon of a trim loop in traversal order.
fn loop_uv_polygon(trim: &TrimLoop, surface: &NurbsSurface) -> Vec<[f64; 2]> {
    const PER_EDGE: usize = 8;
    let mut uv: Vec<[f64; 2]> = Vec::with_capacity(trim.edges.len() * PER_EDGE);
    for edge in &trim.edges {
        let (a, b) = edge.curve.domain();
        for s in 0..PER_EDGE {
            let t = s as f64 / PER_EDGE as f64;
            let parameter = if edge.reversed {
                b + (a - b) * t
            } else {
                a + (b - a) * t
            };
            let (u, v, _, _) = surface.closest_uv(edge.curve.evaluate(parameter));
            uv.push([u, v]);
        }
    }
    let scale = uv
        .iter()
        .flat_map(|point| point.iter())
        .fold(1.0_f64, |max, value| max.max(value.abs()));
    clean_uv_polygon(&uv, scale * 1e-12)
}

/// Orients a trim loop on `surface`: outer loops counter-clockwise in
/// UV, holes clockwise, so wall normals point out of the shell.
pub(super) fn orient_loop(trim: &TrimLoop, surface: &NurbsSurface, outer: bool) -> Vec<BrepEdge> {
    let mut edges: Vec<BrepEdge> = trim.edges.clone();
    let area = uv_signed_area(&loop_uv_polygon(trim, surface));
    let reverse = if outer { area < 0.0 } else { area > 0.0 };
    if reverse {
        edges.reverse();
        for edge in &mut edges {
            edge.reversed = !edge.reversed;
        }
    }
    edges
}

