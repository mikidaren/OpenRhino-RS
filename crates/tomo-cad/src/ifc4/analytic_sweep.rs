//! Export the actual native line/circle swept profile, with a complete
//! reconstructed-boundary comparison before emitting any IFC representation.
use super::{
    Ifc4Error, Ifc4GeometryKind,
    spf::{Ref, Spf, real, reference_list},
};
use std::{collections::BTreeMap, f64::consts::TAU};
use tomo_geom::{Plane, Vec3};
use tomo_nurbs::brep::v2::{
    measure::measure,
    sweep_extrude::{PlanarProfile, ProfileSegment, create_extrude_profile},
    validate::validate,
    *,
};

type R<T> = Result<T, Ifc4Error>;
const T: f64 = 1e-9;
fn unsupported() -> Ifc4Error {
    Ifc4Error::Unsupported(
        "IFC analytic sweep requires an actual closed reconstructed orthogonal line/arc extrusion",
    )
}
fn near(a: f64, b: f64) -> bool {
    (a - b).abs() <= (32. * f64::EPSILON * a.abs().max(b.abs()).max(1.)).min(T)
}
fn near2(a: [f64; 2], b: [f64; 2]) -> bool {
    near(a[0], b[0]) && near(a[1], b[1])
}
fn near3(a: Vec3, b: Vec3) -> bool {
    near(a.x, b.x) && near(a.y, b.y) && near(a.z, b.z)
}
fn frame(a: Plane, b: Plane) -> bool {
    near3(a.origin, b.origin)
        && near3(a.x_axis, b.x_axis)
        && near3(a.y_axis, b.y_axis)
        && near3(a.normal, b.normal)
}
fn range(a: ParameterRange, b: ParameterRange) -> bool {
    near(a.min, b.min) && near(a.max, b.max)
}
fn surface_domain(a: SurfaceDomain, b: SurfaceDomain) -> bool {
    range(a.u, b.u) && range(a.v, b.v)
}
fn curve(a: &Curve3D, b: &Curve3D) -> bool {
    match (a, b) {
        (Curve3D::Line { start: x, end: y }, Curve3D::Line { start: u, end: v }) => {
            near3(*x, *u) && near3(*y, *v)
        }
        (
            Curve3D::Arc {
                frame: x,
                radius: r,
                angles: a,
            },
            Curve3D::Arc {
                frame: y,
                radius: s,
                angles: b,
            },
        ) => frame(*x, *y) && near(*r, *s) && range(*a, *b),
        (
            Curve3D::Circle {
                frame: x,
                radius: r,
            },
            Curve3D::Circle {
                frame: y,
                radius: s,
            },
        ) => frame(*x, *y) && near(*r, *s),
        _ => a == b,
    }
}
fn surface(a: &Surface3D, b: &Surface3D) -> bool {
    match (a, b) {
        (Surface3D::Plane { frame: x }, Surface3D::Plane { frame: y }) => frame(*x, *y),
        (
            Surface3D::Cylinder {
                frame: x,
                radius: r,
            },
            Surface3D::Cylinder {
                frame: y,
                radius: s,
            },
        ) => frame(*x, *y) && near(*r, *s),
        (
            Surface3D::ExtrudedSurface {
                profile: x,
                displacement: u,
            },
            Surface3D::ExtrudedSurface {
                profile: y,
                displacement: v,
            },
        ) => curve(x, y) && near3(*u, *v),
        _ => a == b,
    }
}
fn trim(a: &PCurve2D, b: &PCurve2D) -> bool {
    match (a, b) {
        (
            PCurve2D::Line {
                start: x,
                end: y,
                domain: d,
            },
            PCurve2D::Line {
                start: u,
                end: v,
                domain: e,
            },
        ) => near2(*x, *u) && near2(*y, *v) && range(*d, *e),
        (
            PCurve2D::Arc {
                center: x,
                radius: r,
                angles: d,
                reversed: k,
            },
            PCurve2D::Arc {
                center: y,
                radius: s,
                angles: e,
                reversed: l,
            },
        ) => near2(*x, *y) && near(*r, *s) && range(*d, *e) && k == l,
        _ => a == b,
    }
}
fn all<T>(a: &[T], b: &[T], f: impl Fn(&T, &T) -> bool) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| f(x, y))
}
fn same_body(a: &BrepBodyV2, b: &BrepBodyV2) -> bool {
    a.schema == b.schema
        && a.id == b.id
        && a.placement == b.placement
        && a.shells == b.shells
        && a.loops == b.loops
        && all(&a.vertices, &b.vertices, |x, y| {
            x.id == y.id && near3(x.position, y.position)
        })
        && all(&a.edges, &b.edges, |x, y| {
            x.id == y.id
                && x.start == y.start
                && x.end == y.end
                && curve(&x.curve, &y.curve)
                && range(x.domain, y.domain)
        })
        && all(&a.coedges, &b.coedges, |x, y| {
            x.id == y.id
                && x.edge == y.edge
                && x.twin == y.twin
                && x.orientation == y.orientation
                && trim(&x.pcurve, &y.pcurve)
        })
        && all(&a.faces, &b.faces, |x, y| {
            x.id == y.id
                && x.orientation == y.orientation
                && x.outer_loop == y.outer_loop
                && x.inner_loops == y.inner_loops
                && surface(&x.surface, &y.surface)
                && surface_domain(x.domain, y.domain)
        })
}
fn plan(body: &BrepBodyV2) -> R<(PlanarProfile, f64)> {
    if !matches!(body.shells.as_slice(),[s] if s.kind==ShellKind::Outer) {
        return Err(unsupported());
    }
    let bottom = body
        .faces
        .iter()
        .find(|f| {
            f.orientation == Orientation::Reversed
                && matches!(f.surface,Surface3D::Plane{frame} if frame==Plane::xy())
        })
        .ok_or_else(unsupported)?;
    let depth = body
        .faces
        .iter()
        .find_map(|f| match f.surface {
            Surface3D::Plane { frame }
                if f.orientation == Orientation::Forward
                    && frame.origin.x == 0.
                    && frame.origin.y == 0.
                    && frame.origin.z > T
                    && frame.x_axis == Vec3::unit_x()
                    && frame.y_axis == Vec3::unit_y()
                    && frame.normal == Vec3::unit_z() =>
            {
                Some(frame.origin.z)
            }
            _ => None,
        })
        .ok_or_else(unsupported)?;
    let coedges: BTreeMap<_, _> = body.coedges.iter().map(|c| (&c.id, c)).collect();
    let loops: BTreeMap<_, _> = body.loops.iter().map(|l| (&l.id, l)).collect();
    let mut rings = vec![];
    let mut curved = false;
    for lid in bottom.outer_loop.iter().chain(&bottom.inner_loops) {
        let mut segments = vec![];
        for cid in loops.get(lid).ok_or_else(unsupported)?.coedges.iter().rev() {
            let c = coedges.get(cid).ok_or_else(unsupported)?;
            if c.orientation != Orientation::Reversed {
                return Err(unsupported());
            }
            segments.push(match c.pcurve {
                PCurve2D::Line { start, end, .. } => ProfileSegment::Line {
                    start: end,
                    end: start,
                },
                PCurve2D::Arc {
                    center,
                    radius,
                    angles,
                    reversed,
                } => {
                    curved = true;
                    let (a, b) = if reversed {
                        (angles.min, angles.max)
                    } else {
                        (angles.max, angles.min)
                    };
                    ProfileSegment::Arc {
                        center,
                        radius,
                        start_angle: a,
                        sweep_angle: b - a,
                    }
                }
                _ => return Err(unsupported()),
            });
        }
        rings.push(segments);
    }
    if !curved || rings.is_empty() {
        return Err(unsupported());
    }
    let p = PlanarProfile {
        frame: Plane::xy(),
        outer: rings.remove(0),
        holes: rings,
    };
    validate(body, T).map_err(|_| unsupported())?;
    let mut b = create_extrude_profile(body.id.clone(), &p, Vec3::unit_z() * depth, T)
        .map_err(|_| unsupported())?;
    b.placement = body.placement;
    if b != *body && !same_body(&b, body) {
        return Err(unsupported());
    }
    let expected = measure(&b).map_err(|_| unsupported())?;
    let actual = measure(body).map_err(|_| unsupported())?;
    if actual.volume <= 0.
        || !near(expected.volume, actual.volume)
        || !near(expected.area, actual.area)
        || !near3(expected.centroid, actual.centroid)
    {
        return Err(unsupported());
    }
    Ok((p, depth))
}
fn tuple(p: &[f64]) -> R<String> {
    Ok(format!(
        "({})",
        p.iter().map(|x| real(*x)).collect::<R<Vec<_>>>()?.join(",")
    ))
}
fn point(w: &mut Spf, p: &[f64]) -> R<Ref> {
    w.entity("IFCCARTESIANPOINT", tuple(p)?)
}
fn direction(w: &mut Spf, p: &[f64]) -> R<Ref> {
    w.entity("IFCDIRECTION", tuple(p)?)
}
fn circle(w: &mut Spf, center: [f64; 2], r: f64, angle: f64) -> R<Ref> {
    let p = point(w, &center)?;
    let x = direction(w, &[angle.cos(), angle.sin()])?;
    let f = w.entity("IFCAXIS2PLACEMENT2D", format!("{p},{x}"))?;
    w.entity("IFCCIRCLE", format!("{f},{}", real(r)?))
}
fn full_circle(ring: &[ProfileSegment]) -> Option<([f64; 2], f64, f64)> {
    let ProfileSegment::Arc {
        center,
        radius,
        start_angle,
        sweep_angle,
    } = *ring.first()?
    else {
        return None;
    };
    let mut sum = 0.;
    for seg in ring {
        let ProfileSegment::Arc {
            center: c,
            radius: r,
            start_angle: u,
            sweep_angle: d,
        } = *seg
        else {
            return None;
        };
        if !near2(center, c)
            || !near(radius, r)
            || d.signum() != sweep_angle.signum()
            || !near((u - start_angle - sum).sin(), 0.)
            || !near((u - start_angle - sum).cos(), 1.)
        {
            return None;
        }
        sum += d;
    }
    near(sum.abs(), TAU).then_some((center, radius, start_angle))
}
fn emit_ring(w: &mut Spf, ring: &[ProfileSegment]) -> R<Ref> {
    // Whole analytic rings use an untrimmed closed circle, not two equal
    // trim parameters. Ring role in the profile establishes outer/void.
    if let Some((p, r, u)) = full_circle(ring) {
        return circle(w, p, r, u);
    }
    let mut segments = Vec::with_capacity(ring.len());
    for &seg in ring {
        let curve = match seg {
            ProfileSegment::Line { start, end } => {
                let p = point(w, &start)?;
                let q = point(w, &end)?;
                w.entity("IFCPOLYLINE", reference_list(&[p, q]))?
            }
            ProfileSegment::Arc {
                center,
                radius,
                start_angle,
                sweep_angle,
            } => {
                let c = circle(w, center, radius, 0.)?;
                let a = real(start_angle.rem_euclid(TAU))?;
                let b = real((start_angle + sweep_angle).rem_euclid(TAU))?;
                let sense = if sweep_angle > 0. { ".T." } else { ".F." };
                w.entity(
                    "IFCTRIMMEDCURVE",
                    format!(
                        "{c},(IFCPARAMETERVALUE({a})),(IFCPARAMETERVALUE({b})),{sense},.PARAMETER."
                    ),
                )?
            }
        };
        segments.push(w.entity(
            "IFCCOMPOSITECURVESEGMENT",
            format!(".CONTINUOUS.,.T.,{curve}"),
        )?);
    }
    w.entity(
        "IFCCOMPOSITECURVE",
        format!("{},.F.", reference_list(&segments)),
    )
}
pub(super) fn emit_body(
    w: &mut Spf,
    body: &BrepBodyV2,
    ctx: Ref,
) -> R<(Ref, Ref, Ifc4GeometryKind)> {
    let (p, depth) = plan(body)?;
    let outer = emit_ring(w, &p.outer)?;
    let profile = if p.holes.is_empty() {
        w.entity("IFCARBITRARYCLOSEDPROFILEDEF", format!(".AREA.,$,{outer}"))?
    } else {
        let inner = p
            .holes
            .iter()
            .map(|h| emit_ring(w, h))
            .collect::<R<Vec<_>>>()?;
        w.entity(
            "IFCARBITRARYPROFILEDEFWITHVOIDS",
            format!(".AREA.,$,{outer},{}", reference_list(&inner)),
        )?
    };
    let p = point(w, &[0., 0., 0.])?;
    let z = direction(w, &[0., 0., 1.])?;
    let x = direction(w, &[1., 0., 0.])?;
    let axis = w.entity("IFCAXIS2PLACEMENT3D", format!("{p},{z},{x}"))?;
    let solid = w.entity(
        "IFCEXTRUDEDAREASOLID",
        format!("{profile},{axis},{z},{}", real(depth)?),
    )?;
    let r = w.entity(
        "IFCSHAPEREPRESENTATION",
        format!("{ctx},'Body','SweptSolid',({solid})"),
    )?;
    let sh = w.entity("IFCPRODUCTDEFINITIONSHAPE", format!("$,$,({r})"))?;
    Ok((sh, r, Ifc4GeometryKind::ExtrudedProfile))
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::native_building_linear::{
        LinearBuildingPath, LinearBuildingRecipe, build_linear_building,
    };
    #[test]
    fn analytic_witness_retains_actual_sector_and_whole_ring() {
        for sweep in [std::f64::consts::FRAC_PI_2, -2.1, TAU] {
            let b = build_linear_building(&LinearBuildingRecipe {
                id: "curtain".into(),
                path: LinearBuildingPath::Arc {
                    center: [0.15, 0.23, -0.5],
                    radius: 4.,
                    start_angle: 0.37,
                    sweep_angle: sweep,
                },
                thickness: 0.2,
                height: 3.,
            })
            .unwrap();
            let mut w = Spf::new();
            let p = point(&mut w, &[0., 0., 0.]).unwrap();
            let a = w.entity("IFCAXIS2PLACEMENT3D", format!("{p},$,$")).unwrap();
            let q = w
                .entity(
                    "IFCGEOMETRICREPRESENTATIONCONTEXT",
                    format!("$,'Model',3,1.E-9,{a},$"),
                )
                .unwrap();
            emit_body(&mut w, &b, q).unwrap();
            let text = w.finish();
            assert_eq!(text.matches("=IFCCIRCLE(").count(), 2);
            assert_eq!(
                text.matches("=IFCTRIMMEDCURVE(").count(),
                if sweep == TAU { 0 } else { 2 }
            );
            assert!(!text.contains("=IFCTRIANGULATEDFACESET("));
        }
    }
}
