//! Exact IFC4 ADD2 TC1 Body representations from certified native B-Rep.
//! IFC faceted geometry is a plane/line polyhedral solid, not triangulation.
//! Neither branch applies the body's placement; product placement is the
//! caller's independent semantic responsibility.
use super::{
    spf::{real, reference_list, Ref, Spf},
    Ifc4Error, Ifc4GeometryKind,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    f64::consts::TAU,
};
use tomo_geom::{Plane, Vec3};
use tomo_nurbs::brep::v2::{
    boolean::classify::CertifiedSolid, BrepBodyV2, Orientation, ParameterRange, ShellKind,
    Surface3D,
};
type R<T> = Result<T, Ifc4Error>;
const TOL: f64 = 1e-9;
const UNIT: ParameterRange = ParameterRange { min: 0., max: 1. };
const TURN: ParameterRange = ParameterRange { min: 0., max: TAU };

fn unsupported() -> Ifc4Error {
    Ifc4Error::Unsupported("IFC4 requires a certified trivalent convex plane/line shell or canonical full circular cylinder")
}

#[derive(Debug)]
enum Shape {
    Faceted {
        points: Vec<Vec3>,
        faces: Vec<Vec<usize>>,
    },
    CircularExtrusion {
        radius: f64,
        depth: f64,
    },
}

/// All topology and source-shape evidence is checked before emitting any
/// representation rows. A face is a full original hull facet, and a point
/// denotes one actual shared source VertexId rather than a welded location.
#[cfg(test)]
fn plan(body: &BrepBodyV2) -> R<Shape> {
    plan_profile(body, false)
}
pub(super) fn can_export(body: &BrepBodyV2, cardinal: bool) -> R<()> {
    plan_profile(body, cardinal).map(|_| ())
}
fn plan_profile(body: &BrepBodyV2, cardinal: bool) -> R<Shape> {
    if !matches!(body.shells.as_slice(),[s] if s.kind==ShellKind::Outer) {
        return Err(unsupported());
    }
    if body.faces.len() > 128
        || body.vertices.len() > 128
        || body.edges.len() > 768
        || body.loops.len() > 128
        || body.coedges.len() > 768
    {
        return Err(Ifc4Error::ResourceLimit);
    }
    let convex_certified = CertifiedSolid::from_body(body, TOL).is_ok();
    if !convex_certified && !cardinal {
        return Err(unsupported());
    }
    if body
        .faces
        .iter()
        .all(|f| matches!(f.surface, Surface3D::Plane { .. }))
    {
        let vertices: BTreeMap<_, _> = body
            .vertices
            .iter()
            .enumerate()
            .map(|(i, v)| (&v.id, i))
            .collect();
        let faces: BTreeMap<_, _> = body.faces.iter().map(|f| (&f.id, f)).collect();
        let loops: BTreeMap<_, _> = body.loops.iter().map(|l| (&l.id, l)).collect();
        let coedges: BTreeMap<_, _> = body.coedges.iter().map(|c| (&c.id, c)).collect();
        let edges: BTreeMap<_, _> = body.edges.iter().map(|e| (&e.id, e)).collect();
        if vertices.len() != body.vertices.len()
            || faces.len() != body.faces.len()
            || loops.len() != body.loops.len()
            || coedges.len() != body.coedges.len()
            || edges.len() != body.edges.len()
        {
            return Err(unsupported());
        }
        let mut face_ids = BTreeSet::new();
        let mut loop_ids = BTreeSet::new();
        let mut uses = BTreeSet::new();
        let mut edge_uses = BTreeMap::<_, Vec<_>>::new();
        let mut point_uses = vec![0usize; vertices.len()];
        let mut polygons = Vec::with_capacity(faces.len());
        for fid in &body.shells[0].faces {
            let f = faces.get(fid).ok_or_else(unsupported)?;
            if !face_ids.insert(fid) || !f.inner_loops.is_empty() {
                return Err(unsupported());
            }
            let lid = f.outer_loop.as_ref().ok_or_else(unsupported)?;
            if !loop_ids.insert(lid) {
                return Err(unsupported());
            }
            let ring = loops.get(lid).ok_or_else(unsupported)?;
            if ring.coedges.len() < 3 {
                return Err(unsupported());
            }
            let mut polygon = Vec::with_capacity(ring.coedges.len());
            let mut distinct = BTreeSet::new();
            let mut first = None;
            let mut last = None;
            for cid in &ring.coedges {
                let c = coedges.get(cid).ok_or_else(unsupported)?;
                let e = edges.get(&c.edge).ok_or_else(unsupported)?;
                if !uses.insert(cid) || e.domain != UNIT {
                    return Err(unsupported());
                }
                let (a, b) = if c.orientation == Orientation::Forward {
                    (&e.start, &e.end)
                } else {
                    (&e.end, &e.start)
                };
                if last.is_some_and(|v| v != a) || !distinct.insert(a) {
                    return Err(unsupported());
                }
                first.get_or_insert(a);
                last = Some(b);
                let i = *vertices.get(a).ok_or_else(unsupported)?;
                point_uses[i] += 1;
                polygon.push(i);
                edge_uses
                    .entry(&e.id)
                    .or_default()
                    .push((fid, c.orientation));
            }
            if first != last {
                return Err(unsupported());
            }
            polygons.push(polygon);
        }
        if face_ids.len() != faces.len()
            || loop_ids.len() != loops.len()
            || uses.len() != coedges.len()
            || edge_uses.len() != edges.len()
            || point_uses.iter().any(|&n| n < 3)
            || edge_uses
                .values()
                .any(|owners| !matches!(owners.as_slice(),[(f,a),(g,b)] if f!=g && a!=b))
        {
            // This conservative trivalent scope resolves IFC4's exact-three
            // point incidence note without splitting or welding source facets.
            return Err(unsupported());
        }
        if !convex_certified || point_uses.iter().any(|&n| n != 3) {
            if !cardinal {
                return Err(unsupported());
            }
            super::orthogonal::certify(body, &polygons)?;
        }
        // Source convex or cardinal proof verifies whole outward boundary; all
        // covered loops, distinct point refs and directed edge incidences
        // independently agree with the IFC closed-shell representation.
        if (vertices.len() as i64) - (edges.len() as i64) + (faces.len() as i64) != 2 {
            return Err(unsupported());
        }
        return Ok(Shape::Faceted {
            points: body.vertices.iter().map(|v| v.position).collect(),
            faces: polygons,
        });
    }
    // Exact canonical full cylinder: its actual wall and disk caps were
    // proved above (including circle masters and seam/chart incidence).
    // Limit the initial profile to local XY and u=[0,2pi], v=[0,depth];
    // native placement may be independent of this local geometry.
    if !convex_certified || body.faces.len() != 3 {
        return Err(unsupported());
    }
    let mut walls = body.faces.iter().filter_map(|f| match f.surface {
        Surface3D::Cylinder { frame, radius } => Some((f, frame, radius)),
        _ => None,
    });
    let (wall, frame, radius) = walls.next().ok_or_else(unsupported)?;
    if walls.next().is_some()
        || frame != Plane::xy()
        || wall.orientation != Orientation::Forward
        || wall.domain.u != TURN
        || wall.domain.v.min != 0.
        || !radius.is_finite()
        || radius <= TOL
        || !wall.domain.v.max.is_finite()
        || wall.domain.v.max <= TOL
    {
        return Err(unsupported());
    }
    Ok(Shape::CircularExtrusion {
        radius,
        depth: wall.domain.v.max,
    })
}

fn tuple(values: &[f64]) -> R<String> {
    Ok(format!(
        "({})",
        values
            .iter()
            .map(|&v| real(v))
            .collect::<R<Vec<_>>>()?
            .join(",")
    ))
}
fn point(spf: &mut Spf, vals: &[f64]) -> R<Ref> {
    spf.entity("IFCCARTESIANPOINT", tuple(vals)?)
}
fn direction(spf: &mut Spf, vals: &[f64]) -> R<Ref> {
    spf.entity("IFCDIRECTION", tuple(vals)?)
}

/// Workbench plane/line shell admission delegates closure, manifoldness,
/// intersections and material measure to the original native kernel.
pub(super) fn workbench_facets(body: &BrepBodyV2) -> R<()> {
    use tomo_nurbs::brep::v2::{Curve3D, PCurve2D};
    if !matches!(body.shells.as_slice(),[s] if s.kind==ShellKind::Outer)
        || !body
            .faces
            .iter()
            .all(|f| matches!(f.surface, Surface3D::Plane { .. }))
        || !body
            .edges
            .iter()
            .all(|e| matches!(e.curve, Curve3D::Line { .. }))
        || !body
            .coedges
            .iter()
            .all(|e| matches!(e.pcurve, PCurve2D::Line { .. }))
    {
        return Err(unsupported());
    }
    let p = tomo_nurbs::brep::v2::measure::measure(body).map_err(|_| unsupported())?;
    if p.volume <= 0. || !p.bounds.is_valid() {
        return Err(unsupported());
    }
    Ok(())
}
pub(super) fn emit_workbench_facets(
    spf: &mut Spf,
    body: &BrepBodyV2,
    ctx: Ref,
) -> R<(Ref, Ref, Ifc4GeometryKind)> {
    workbench_facets(body)?;
    let points = body
        .vertices
        .iter()
        .map(|v| {
            Ok((
                &v.id,
                point(spf, &[v.position.x, v.position.y, v.position.z])?,
            ))
        })
        .collect::<R<BTreeMap<_, _>>>()?;
    let edges = body
        .edges
        .iter()
        .map(|e| (&e.id, e))
        .collect::<BTreeMap<_, _>>();
    let coedges = body
        .coedges
        .iter()
        .map(|c| (&c.id, c))
        .collect::<BTreeMap<_, _>>();
    let loops = body
        .loops
        .iter()
        .map(|l| (&l.id, l))
        .collect::<BTreeMap<_, _>>();
    let mut faces = Vec::new();
    for f in &body.faces {
        let mut bounds = Vec::new();
        for (i, lid) in f.outer_loop.iter().chain(&f.inner_loops).enumerate() {
            let l = loops.get(lid).ok_or_else(unsupported)?;
            let ring = l
                .coedges
                .iter()
                .map(|id| {
                    let c = coedges.get(id).ok_or_else(unsupported)?;
                    let e = edges.get(&c.edge).ok_or_else(unsupported)?;
                    points
                        .get(if c.orientation == Orientation::Forward {
                            &e.start
                        } else {
                            &e.end
                        })
                        .copied()
                        .ok_or_else(unsupported)
                })
                .collect::<R<Vec<_>>>()?;
            let lp = spf.entity("IFCPOLYLOOP", reference_list(&ring))?;
            bounds.push(spf.entity(
                if i == 0 {
                    "IFCFACEOUTERBOUND"
                } else {
                    "IFCFACEBOUND"
                },
                format!("{lp},.T."),
            )?);
        }
        faces.push(spf.entity("IFCFACE", reference_list(&bounds))?);
    }
    let shell = spf.entity("IFCCLOSEDSHELL", reference_list(&faces))?;
    let solid = spf.entity("IFCFACETEDBREP", shell.to_string())?;
    let rep = spf.entity(
        "IFCSHAPEREPRESENTATION",
        format!("{ctx},'Body','Brep',({solid})"),
    )?;
    let shape = spf.entity("IFCPRODUCTDEFINITIONSHAPE", format!("$,$,({rep})"))?;
    Ok((shape, rep, Ifc4GeometryKind::FacetedBrep))
}
/// A canonical full sphere, proved by comparing the original native B-Rep
/// with the native analytic primitive. The old faceted profile stays unchanged.
pub(super) fn sphere_radius(body: &BrepBodyV2) -> Option<f64> {
    let Surface3D::Sphere { radius, .. } = &body.faces.first()?.surface else {
        return None;
    };
    let expected =
        tomo_nurbs::brep::v2::primitives::create_sphere(body.id.clone(), body.placement, *radius)
            .ok()?;
    (&expected == body).then_some(*radius)
}
pub(super) fn emit_sphere(
    spf: &mut Spf,
    body: &BrepBodyV2,
    context: Ref,
) -> R<(Ref, Ref, Ifc4GeometryKind)> {
    let radius = sphere_radius(body).ok_or_else(unsupported)?;
    let p = point(spf, &[0., 0., 0.])?;
    let z = direction(spf, &[0., 0., 1.])?;
    let x = direction(spf, &[1., 0., 0.])?;
    let frame = spf.entity("IFCAXIS2PLACEMENT3D", format!("{p},{z},{x}"))?;
    let sphere = spf.entity("IFCSPHERE", format!("{frame},{}", real(radius)?))?;
    let csg = spf.entity("IFCCSGSOLID", sphere.to_string())?;
    let rep = spf.entity(
        "IFCSHAPEREPRESENTATION",
        format!("{context},'Body','CSG',({csg})"),
    )?;
    let shape = spf.entity("IFCPRODUCTDEFINITIONSHAPE", format!("$,$,({rep})"))?;
    Ok((shape, rep, Ifc4GeometryKind::Sphere))
}
pub(super) fn emit_body(
    spf: &mut Spf,
    body: &BrepBodyV2,
    context: Ref,
) -> R<(Ref, Ref, Ifc4GeometryKind)> {
    emit_body_profile(spf, body, context, false)
}
pub(super) fn emit_body_profile(
    spf: &mut Spf,
    body: &BrepBodyV2,
    context: Ref,
    cardinal: bool,
) -> R<(Ref, Ref, Ifc4GeometryKind)> {
    let (solid, kind, representation) = match plan_profile(body, cardinal)? {
        Shape::Faceted { points, faces } => {
            let refs = points
                .iter()
                .map(|p| point(spf, &[p.x, p.y, p.z]))
                .collect::<R<Vec<_>>>()?;
            let mut face_refs = Vec::with_capacity(faces.len());
            for polygon in faces {
                let ring = polygon
                    .iter()
                    .map(|&i| refs.get(i).copied().ok_or_else(unsupported))
                    .collect::<R<Vec<_>>>()?;
                let lp = spf.entity("IFCPOLYLOOP", reference_list(&ring))?;
                let bound = spf.entity("IFCFACEOUTERBOUND", format!("{lp},.T."))?;
                face_refs.push(spf.entity("IFCFACE", reference_list(&[bound]))?);
            }
            let shell = spf.entity("IFCCLOSEDSHELL", reference_list(&face_refs))?;
            (
                spf.entity("IFCFACETEDBREP", format!("{shell}"))?,
                Ifc4GeometryKind::FacetedBrep,
                "Brep",
            )
        }
        Shape::CircularExtrusion { radius, depth } => {
            let p2 = point(spf, &[0., 0.])?;
            let x2 = direction(spf, &[1., 0.])?;
            let axis2 = spf.entity("IFCAXIS2PLACEMENT2D", format!("{p2},{x2}"))?;
            let profile = spf.entity(
                "IFCCIRCLEPROFILEDEF",
                format!(".AREA.,$,{axis2},{}", real(radius)?),
            )?;
            let p3 = point(spf, &[0., 0., 0.])?;
            let z = direction(spf, &[0., 0., 1.])?;
            let x = direction(spf, &[1., 0., 0.])?;
            let pos = spf.entity("IFCAXIS2PLACEMENT3D", format!("{p3},{z},{x}"))?;
            let ext = spf.entity(
                "IFCEXTRUDEDAREASOLID",
                format!("{profile},{pos},{z},{}", real(depth)?),
            )?;
            (ext, Ifc4GeometryKind::ExtrudedCircle, "SweptSolid")
        }
    };
    let rep = spf.entity(
        "IFCSHAPEREPRESENTATION",
        format!(
            "{context},'Body','{representation}',{}",
            reference_list(&[solid])
        ),
    )?;
    let shape = spf.entity(
        "IFCPRODUCTDEFINITIONSHAPE",
        format!("$,$,{}", reference_list(&[rep])),
    )?;
    Ok((shape, rep, kind))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tomo_nurbs::brep::v2::{
        primitives::{create_box, create_cylinder, create_sphere},
        BodyId, RigidPlacement,
    };
    fn identity() -> RigidPlacement {
        RigidPlacement::try_from(Plane::xy()).unwrap()
    }
    #[test]
    fn exact_faceted_plan_retains_all_source_points_and_polygons() {
        let b = create_box(BodyId("box".into()), identity(), 3., 2., 1.).unwrap();
        let Shape::Faceted { points, faces } = plan(&b).unwrap() else {
            panic!("plane geometry replaced")
        };
        assert_eq!(
            points,
            b.vertices.iter().map(|v| v.position).collect::<Vec<_>>()
        );
        assert_eq!(faces.len(), 6);
        assert!(faces.iter().all(|f| f.len() == 4));
        assert_eq!(faces.iter().map(Vec::len).sum::<usize>(), 24);
        let mut translated = b.clone();
        translated.placement = RigidPlacement::try_from(Plane {
            origin: Vec3::new(12., 34., 56.),
            ..Plane::xy()
        })
        .unwrap();
        let Shape::Faceted {
            points: p,
            faces: f,
        } = plan(&translated).unwrap()
        else {
            panic!()
        };
        assert_eq!((p, f), (points, faces));
    }
    #[test]
    fn exact_nonrectangular_prism_keeps_two_triangles_and_three_quads() {
        use tomo_nurbs::brep::v2::{
            sweep_extrude::{create_extrude_profile, PlanarProfile, ProfileSegment},
            PCurve2D,
        };
        // Same exact oblique chart authored in the certified convex kernel
        // tests: its support axes and UV domain genuinely lift the original
        // vertices; no geometry is manufactured by the IFC writer.
        let s = std::f64::consts::FRAC_1_SQRT_2;
        let vertices = [[0., 0.], [s, 0.], [0., s]];
        let profile = PlanarProfile {
            frame: Plane::xy(),
            outer: vertices
                .iter()
                .copied()
                .zip(vertices.iter().copied().cycle().skip(1))
                .map(|(start, end)| ProfileSegment::Line { start, end })
                .collect(),
            holes: vec![],
        };
        let mut b = create_extrude_profile(
            BodyId("oblique-profile".into()),
            &profile,
            Vec3::new(0., 0., 2.),
            TOL,
        )
        .unwrap();
        let wall = b.faces.iter_mut().find(|f| f.id.0 == "side:0:1").unwrap();
        let Surface3D::Plane { frame } = &mut wall.surface else {
            unreachable!()
        };
        frame.x_axis = Vec3::new(-s, s, 0.);
        frame.y_axis = Vec3::unit_z();
        frame.normal = Vec3::new(s, s, 0.);
        let old = wall.domain.u.max;
        wall.domain.u.max = 1.;
        let ring = b
            .loops
            .iter()
            .find(|l| Some(&l.id) == wall.outer_loop.as_ref())
            .unwrap();
        for c in b
            .coedges
            .iter_mut()
            .filter(|c| ring.coedges.contains(&c.id))
        {
            let PCurve2D::Line { start, end, .. } = &mut c.pcurve else {
                unreachable!()
            };
            for q in [start, end] {
                q[0] = if q[0] == old { 1. } else { 0. };
                q[1] = if q[1] == 0. { 0. } else { 2. };
            }
        }
        let Shape::Faceted { points, faces } = plan(&b).unwrap() else {
            panic!("not exact plane shell")
        };
        assert_eq!(points.len(), 6);
        let mut counts = faces.iter().map(Vec::len).collect::<Vec<_>>();
        counts.sort_unstable();
        assert_eq!(counts, [3, 3, 4, 4, 4]);
    }
    #[test]
    fn actual_spf_body_rows_are_planes_and_circle_not_tessellation() {
        let mut writer = Spf::new();
        let zero = point(&mut writer, &[0., 0., 0.]).unwrap();
        let z = direction(&mut writer, &[0., 0., 1.]).unwrap();
        let x = direction(&mut writer, &[1., 0., 0.]).unwrap();
        let axis = writer
            .entity("IFCAXIS2PLACEMENT3D", format!("{zero},{z},{x}"))
            .unwrap();
        let context = writer
            .entity(
                "IFCGEOMETRICREPRESENTATIONCONTEXT",
                format!("$,'Model',3,1.E-9,{axis},$"),
            )
            .unwrap();
        let b = create_box(BodyId("box".into()), identity(), 3., 2., 1.).unwrap();
        let c = create_cylinder(BodyId("cylinder".into()), identity(), 2., 5.).unwrap();
        assert!(matches!(
            emit_body(&mut writer, &b, context).unwrap().2,
            Ifc4GeometryKind::FacetedBrep
        ));
        assert!(matches!(
            emit_body(&mut writer, &c, context).unwrap().2,
            Ifc4GeometryKind::ExtrudedCircle
        ));
        let text = writer.finish();
        assert_eq!(text.matches("=IFCFACETEDBREP(").count(), 1);
        assert_eq!(text.matches("=IFCPOLYLOOP(").count(), 6);
        assert_eq!(text.matches("=IFCFACEOUTERBOUND(").count(), 6);
        assert_eq!(text.matches("=IFCCIRCLEPROFILEDEF(").count(), 1);
        assert_eq!(text.matches("=IFCEXTRUDEDAREASOLID(").count(), 1);
        assert!(!text.contains("IFCTRIANGULATEDFACESET") && !text.contains("IFCPOLYGONALFACESET"));
    }
    #[test]
    fn exact_cylinder_profile_and_fail_closed_unsupported_or_altered_master() {
        let b = create_cylinder(BodyId("cylinder".into()), identity(), 2., 5.).unwrap();
        assert!(matches!(
            plan(&b).unwrap(),
            Shape::CircularExtrusion {
                radius: 2.,
                depth: 5.
            }
        ));
        let mut bad = b.clone();
        let wall = bad
            .faces
            .iter_mut()
            .find(|f| matches!(f.surface, Surface3D::Cylinder { .. }))
            .unwrap();
        let Surface3D::Cylinder { radius, .. } = &mut wall.surface else {
            unreachable!()
        };
        *radius = radius.next_up();
        assert!(plan(&bad).is_err());
        let sphere = create_sphere(BodyId("curved".into()), identity(), 2.).unwrap();
        assert!(matches!(plan(&sphere), Err(Ifc4Error::Unsupported(_))));
        let mut open = b;
        open.shells[0].kind = ShellKind::Open;
        assert!(plan(&open).is_err());
    }
}
