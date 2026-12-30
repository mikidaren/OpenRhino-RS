//! Test-only area readback over actual native supports, used where the
//! production combined MassProperties API does not yet expose spline area.
use std::collections::BTreeMap;
use tomo_nurbs::brep::v2::{BrepBodyV2, Curve3D, Orientation, ParameterRange, Surface3D};

// Positive nodes and weights of the order-12 Gauss–Legendre rule on [-1,1].
const GL: [(f64, f64); 6] = [
    (0.1252334085114689, 0.2491470458134028),
    (0.3678314989981802, 0.2334925365383548),
    (0.5873179542866175, 0.2031674267230659),
    (0.7699026741943047, 0.1600783285433462),
    (0.9041172563704749, 0.1069393259953184),
    (0.9815606342467192, 0.04717533638651183),
];

fn quad(f: impl Fn(f64) -> f64, r: ParameterRange, parts: usize) -> f64 {
    let step = (r.max - r.min) / parts as f64;
    let half = step / 2.;
    (0..parts)
        .map(|i| {
            let mid = r.min + (i as f64 + 0.5) * step;
            GL.iter()
                .map(|(u, w)| w * (f(mid - half * u) + f(mid + half * u)))
                .sum::<f64>()
                * half
        })
        .sum()
}

pub(super) fn variable_area(b: &BrepBodyV2) -> Result<f64, String> {
    let loops: BTreeMap<_, _> = b.loops.iter().map(|l| (&l.id, l)).collect();
    let coedges: BTreeMap<_, _> = b.coedges.iter().map(|c| (&c.id, c)).collect();
    let edges: BTreeMap<_, _> = b.edges.iter().map(|e| (&e.id, e)).collect();
    let integrate = |parts| {
        let mut total = 0.;
        for f in &b.faces {
            match &f.surface {
                Surface3D::Plane { frame } => {
                    let mut area2 = 0.;
                    // Green integral in the actual plane, directed by real
                    // model-edge coedges. No trim polyline sampling.
                    for lid in f.outer_loop.iter().chain(&f.inner_loops) {
                        for id in &loops[lid].coedges {
                            let c = coedges[id];
                            let e = edges[&c.edge];
                            let sign = if c.orientation == Orientation::Forward {
                                1.
                            } else {
                                -1.
                            };
                            let a = match &e.curve {
                                Curve3D::Line { start, end } => {
                                    let u = start.lerp(*end, e.domain.min) - frame.origin;
                                    let v = start.lerp(*end, e.domain.max) - frame.origin;
                                    u.cross(v).dot(frame.normal)
                                }
                                Curve3D::NurbsCurve { curve } => quad(
                                    |u| {
                                        (curve.evaluate(u) - frame.origin)
                                            .cross(curve.derivative(u))
                                            .dot(frame.normal)
                                    },
                                    e.domain,
                                    parts,
                                ),
                                _ => return Err("unexpected variable-fillet planar master"),
                            };
                            area2 += sign * a;
                        }
                    }
                    total += area2.abs() / 2.;
                }
                Surface3D::NurbsSurface { surface }
                    if f.inner_loops.is_empty()
                        && surface.domain_u() == (f.domain.u.min, f.domain.u.max)
                        && surface.domain_v() == (f.domain.v.min, f.domain.v.max) =>
                {
                    // The native variable-fillet validator certifies the
                    // full natural rectangle; integrate its actual derivatives.
                    total += quad(
                        |u| {
                            quad(
                                |v| {
                                    let (_, du, dv) = surface.derivatives(u, v);
                                    du.cross(dv).length()
                                },
                                f.domain.v,
                                parts,
                            )
                        },
                        f.domain.u,
                        parts,
                    );
                }
                _ => return Err("no exact area integration domain for variable fillet"),
            }
        }
        Ok(total)
    };
    let coarse = integrate(1)?;
    let refined = integrate(4)?;
    if !refined.is_finite() || (coarse - refined).abs() > 2e-9 * refined.max(1.) {
        return Err("actual support quadrature did not converge".into());
    }
    Ok(refined)
}
