//! Bounded IFC4 ADD2 TC1 AdvancedBrep direct masters and natural charts.
//! The pinned ApplicableEdgeCurves rule excludes SurfaceCurve wrappers;
//! periodic/seam and arbitrary trimmed support profiles are not silently
//! replaced. Every emitted edge is an original certified master.
use super::{
    spf::{real, reference_list, Ref, Spf},
    Ifc4Error, Ifc4GeometryKind,
};
use std::collections::{BTreeMap, BTreeSet};
use tomo_geom::{Plane, Vec3};
use tomo_nurbs::brep::v2::{
    validate::validate, BrepBodyV2, Curve3D, Orientation, PCurve2D, ParameterRange, ShellKind,
    Surface3D, SurfaceDomain,
};
use tomo_nurbs::{NurbsCurve, NurbsSurface};
type R<T> = Result<T, Ifc4Error>;
const UNIT: ParameterRange = ParameterRange { min: 0., max: 1. };
const FULL: SurfaceDomain = SurfaceDomain { u: UNIT, v: UNIT };
fn unsupported() -> Ifc4Error {
    Ifc4Error::Unsupported("IFC4 AdvancedBrep requires certified natural nonperiodic faces and direct line or full quadratic spline masters")
}
// Preserve the exact geometric line direction without silently rounding
// an authored endpoint difference. IFC line magnitude parameterizes the
// same infinite line, while actual source endpoint vertices delimit it.
fn exact_delta(a: Vec3, b: Vec3) -> Option<Vec3> {
    let sub = |x: f64, y: f64| {
        let s = x - y;
        let v = s - x;
        let r = (x - (s - v)) + (-y - v);
        (s.is_finite() && r == 0.).then_some(s)
    };
    Some(Vec3::new(sub(b.x, a.x)?, sub(b.y, a.y)?, sub(b.z, a.z)?))
}
fn knot(p: usize, k: &[f64]) -> bool {
    (1..=2).contains(&p)
        && k.len() == 2 * (p + 1)
        && k[..=p].iter().all(|&x| x == 0.)
        && k[p + 1..].iter().all(|&x| x == 1.)
}
fn spline_ok(s: &NurbsSurface) -> bool {
    matches!((s.degree_u, s.degree_v), (1, 2) | (2, 2))
        && s.num_u == s.degree_u + 1
        && s.num_v == s.degree_v + 1
        && s.control_points.len() == s.num_u * s.num_v
        && knot(s.degree_u, &s.knots_u)
        && knot(s.degree_v, &s.knots_v)
        && s.control_points
            .iter()
            .all(|p| p.weight.is_finite() && p.weight > 0.)
}
fn rational_side(s: &NurbsSurface) -> bool {
    spline_ok(s)
        && (s.degree_u, s.degree_v) == (1, 2)
        && s.control_points.iter().any(|p| p.weight != 1.)
}
fn polynomial_roof(s: &NurbsSurface) -> bool {
    spline_ok(s)
        && (s.degree_u, s.degree_v) == (2, 2)
        && s.control_points.iter().all(|p| p.weight == 1.)
}
fn curve_ok(c: &NurbsCurve) -> bool {
    c.degree == 2
        && c.control_points.len() == 3
        && knot(2, &c.knots)
        && !c.closed
        && c.control_points
            .iter()
            .all(|p| p.weight.is_finite() && p.weight > 0.)
}
fn plan(b: &BrepBodyV2) -> R<()> {
    if !matches!(b.shells.as_slice(),[s]if s.kind==ShellKind::Outer)
        || b.faces.len() > 128
        || b.vertices.len() > 256
        || b.edges.len() > 768
        || b.coedges.len() > 1536
        || b.loops.len() > 128
    {
        return Err(unsupported());
    }
    let sides = b
        .faces
        .iter()
        .filter(|f| matches!(&f.surface,Surface3D::NurbsSurface{surface:s}if rational_side(s)))
        .count();
    let roofs = b
        .faces
        .iter()
        .filter(|f| matches!(&f.surface,Surface3D::NurbsSurface{surface:s}if polynomial_roof(s)))
        .count();
    let planes = b
        .faces
        .iter()
        .filter(|f| matches!(f.surface, Surface3D::Plane { .. }))
        .count();
    // These structural hints select the *existing* exact whole-shell validator
    // branches (section sweep and height partition), not generic fitted support.
    let section = sides >= 3 && planes == 2 && sides + planes == b.faces.len();
    let floor=b.faces.iter().filter(|f|matches!(f.surface,Surface3D::Plane{frame}if frame.origin==Vec3::zero()&&frame.x_axis==Vec3::unit_y()&&frame.y_axis==Vec3::unit_x()&&frame.normal == -Vec3::unit_z()&&f.orientation==Orientation::Forward)).count();
    let constants=b.faces.iter().filter(|f|matches!(f.surface,Surface3D::Plane{frame}if frame.normal==Vec3::unit_z()&&frame.origin.z>0.)).count();
    let partition = roofs > 0
        && roofs + planes == b.faces.len()
        && floor == roofs + constants
        && (roofs > 1
            || b.edges
                .iter()
                .filter(|e| matches!(e.curve, Curve3D::NurbsCurve { .. }))
                .count()
                >= 2);
    if !section && !partition {
        return Err(unsupported());
    }
    if b.faces.iter().any(|f| {
        f.outer_loop.is_none()
            || !f.inner_loops.is_empty()
            || matches!(&f.surface,Surface3D::NurbsSurface{..}if f.domain!=FULL)
    }) || b.edges.iter().any(|e| {
        e.domain != UNIT
            || e.start == e.end
            || match &e.curve {
                Curve3D::Line { start, end } => start == end || exact_delta(*start, *end).is_none(),
                Curve3D::NurbsCurve { curve } => !curve_ok(curve),
                _ => true,
            }
    }) {
        return Err(unsupported());
    }
    if b.coedges.iter().any(|c| match &c.pcurve {
        PCurve2D::Line { domain, .. } => *domain != UNIT,
        PCurve2D::NurbsCurve {
            degree,
            knots,
            control_points,
            domain,
        } => {
            !partition
                || *degree != 2
                || !knot(2, knots)
                || control_points.len() != 3
                || control_points.iter().any(|p| p.weight != 1.)
                || *domain != UNIT
        }
        _ => true,
    }) {
        return Err(unsupported());
    }
    validate(b, 1e-9).map_err(|_| unsupported())?;
    // Original distinct face owners, oppositely directed coedges, full incidence.
    let mut uses = BTreeMap::new();
    let mut used_loops = BTreeSet::new();
    let mut used_co = BTreeSet::new();
    let fmap: BTreeMap<_, _> = b.faces.iter().map(|f| (&f.id, f)).collect();
    let lmap: BTreeMap<_, _> = b.loops.iter().map(|l| (&l.id, l)).collect();
    let cmap: BTreeMap<_, _> = b.coedges.iter().map(|c| (&c.id, c)).collect();
    let emap: BTreeMap<_, _> = b.edges.iter().map(|e| (&e.id, e)).collect();
    let vmap: BTreeMap<_, _> = b.vertices.iter().map(|v| (&v.id, v)).collect();
    if [fmap.len(), lmap.len(), cmap.len(), emap.len(), vmap.len()]
        != [
            b.faces.len(),
            b.loops.len(),
            b.coedges.len(),
            b.edges.len(),
            b.vertices.len(),
        ]
    {
        return Err(unsupported());
    }
    let mut fs = BTreeSet::new();
    let mut vs = BTreeSet::new();
    for fid in &b.shells[0].faces {
        let f = fmap.get(fid).ok_or_else(unsupported)?;
        if !fs.insert(fid) {
            return Err(unsupported());
        }
        let lid = f.outer_loop.as_ref().ok_or_else(unsupported)?;
        if !used_loops.insert(lid) {
            return Err(unsupported());
        }
        let l = lmap.get(lid).ok_or_else(unsupported)?;
        if l.coedges.len() < 3 {
            return Err(unsupported());
        }
        let mut first = None;
        let mut last = None;
        for cid in &l.coedges {
            let c = cmap.get(cid).ok_or_else(unsupported)?;
            if !used_co.insert(cid) {
                return Err(unsupported());
            }
            let e = emap.get(&c.edge).ok_or_else(unsupported)?;
            let (p, q) = if c.orientation == Orientation::Forward {
                (&e.start, &e.end)
            } else {
                (&e.end, &e.start)
            };
            if !vmap.contains_key(p) || !vmap.contains_key(q) || last.is_some_and(|v| v != p) {
                return Err(unsupported());
            }
            first.get_or_insert(p);
            last = Some(q);
            vs.insert(p);
            vs.insert(q);
            uses.entry(&e.id)
                .or_insert_with(Vec::new)
                .push((fid, c.orientation));
        }
        if first != last {
            return Err(unsupported());
        }
    }
    if fs.len() != fmap.len()
        || used_loops.len() != lmap.len()
        || used_co.len() != cmap.len()
        || uses.len() != emap.len()
        || vs.len() != vmap.len()
        || uses
            .values()
            .any(|v| !matches!(v.as_slice(),[(a,s),(b,t)]if a!=b&&s!=t))
    {
        return Err(unsupported());
    }
    Ok(())
}
fn real_list(v: &[f64]) -> R<String> {
    Ok(format!(
        "({})",
        v.iter().map(|&n| real(n)).collect::<R<Vec<_>>>()?.join(",")
    ))
}
fn p(w: &mut Spf, v: Vec3) -> R<Ref> {
    w.entity("IFCCARTESIANPOINT", real_list(&[v.x, v.y, v.z])?)
}
fn direction(w: &mut Spf, v: Vec3) -> R<Ref> {
    w.entity("IFCDIRECTION", real_list(&[v.x, v.y, v.z])?)
}
fn axis(w: &mut Spf, f: Plane) -> R<Ref> {
    let o = p(w, f.origin)?;
    let z = direction(w, f.normal)?;
    let x = direction(w, f.x_axis)?;
    w.entity("IFCAXIS2PLACEMENT3D", format!("{o},{z},{x}"))
}
fn surface(w: &mut Spf, s: &Surface3D) -> R<Ref> {
    match s {
        Surface3D::Plane { frame } => {
            let a = axis(w, *frame)?;
            w.entity("IFCPLANE", format!("{a}"))
        }
        Surface3D::NurbsSurface { surface: s } => {
            let rows = s
                .control_points
                .chunks(s.num_v)
                .map(|r| {
                    Ok(reference_list(
                        &r.iter().map(|c| p(w, c.pos)).collect::<R<Vec<_>>>()?,
                    ))
                })
                .collect::<R<Vec<_>>>()?
                .join(",");
            let base=format!("{},{},({rows}),.UNSPECIFIED.,.F.,.F.,.U.,({u},{u}),({v},{v}),(0.,1.),(0.,1.),.UNSPECIFIED.",s.degree_u,s.degree_v,u=s.degree_u+1,v=s.degree_v+1);
            if s.control_points.iter().all(|c| c.weight == 1.) {
                w.entity("IFCBSPLINESURFACEWITHKNOTS", base)
            } else {
                let weights = s
                    .control_points
                    .chunks(s.num_v)
                    .map(|r| real_list(&r.iter().map(|c| c.weight).collect::<Vec<_>>()))
                    .collect::<R<Vec<_>>>()?
                    .join(",");
                w.entity(
                    "IFCRATIONALBSPLINESURFACEWITHKNOTS",
                    format!("{base},({weights})"),
                )
            }
        }
        _ => Err(unsupported()),
    }
}
fn master(w: &mut Spf, c: &Curve3D) -> R<Ref> {
    match c {
        Curve3D::Line { start, end } => {
            let a = p(w, *start)?;
            let delta = exact_delta(*start, *end).ok_or_else(unsupported)?;
            let d = direction(w, delta)?;
            let mag = delta.length();
            if !mag.is_finite() || mag <= 0. {
                return Err(unsupported());
            }
            let v = w.entity("IFCVECTOR", format!("{d},{}", real(mag)?))?;
            w.entity("IFCLINE", format!("{a},{v}"))
        }
        Curve3D::NurbsCurve { curve: c } => {
            let pts = c
                .control_points
                .iter()
                .map(|p0| p(w, p0.pos))
                .collect::<R<Vec<_>>>()?;
            let base = format!(
                "2,{},.UNSPECIFIED.,.F.,.U.,(3,3),(0.,1.),.UNSPECIFIED.",
                reference_list(&pts)
            );
            if c.control_points.iter().all(|x| x.weight == 1.) {
                w.entity("IFCBSPLINECURVEWITHKNOTS", base)
            } else {
                let ws = real_list(
                    &c.control_points
                        .iter()
                        .map(|x| x.weight)
                        .collect::<Vec<_>>(),
                )?;
                w.entity("IFCRATIONALBSPLINECURVEWITHKNOTS", format!("{base},{ws}"))
            }
        }
        _ => Err(unsupported()),
    }
}
fn sense(o: Orientation) -> &'static str {
    if o == Orientation::Forward {
        ".T."
    } else {
        ".F."
    }
}
pub(super) fn emit_body(w: &mut Spf, b: &BrepBodyV2, ctx: Ref) -> R<(Ref, Ref, Ifc4GeometryKind)> {
    plan(b)?;
    let mut verts = BTreeMap::new();
    let mut es = BTreeMap::new();
    let mut cs = BTreeMap::new();
    let mut ls = BTreeMap::new();
    let mut fs = BTreeMap::new();
    for v in &b.vertices {
        let q = p(w, v.position)?;
        verts.insert(&v.id, w.entity("IFCVERTEXPOINT", format!("{q}"))?);
    }
    for e in &b.edges {
        let m = master(w, &e.curve)?;
        es.insert(
            &e.id,
            w.entity(
                "IFCEDGECURVE",
                format!("{},{},{m},.T.", verts[&e.start], verts[&e.end]),
            )?,
        );
    }
    for c in &b.coedges {
        cs.insert(
            &c.id,
            w.entity(
                "IFCORIENTEDEDGE",
                format!("*,*,{},{}", es[&c.edge], sense(c.orientation)),
            )?,
        );
    }
    for l in &b.loops {
        let uses = l.coedges.iter().map(|c| cs[c]).collect::<Vec<_>>();
        ls.insert(&l.id, w.entity("IFCEDGELOOP", reference_list(&uses))?);
    }
    for f in &b.faces {
        let s = surface(w, &f.surface)?;
        let l = ls[f.outer_loop.as_ref().ok_or_else(unsupported)?];
        let bound = w.entity("IFCFACEOUTERBOUND", format!("{l},.T."))?;
        fs.insert(
            &f.id,
            w.entity(
                "IFCADVANCEDFACE",
                format!("{},{s},{}", reference_list(&[bound]), sense(f.orientation)),
            )?,
        );
    }
    let faces = b.shells[0]
        .faces
        .iter()
        .map(|id| fs[id])
        .collect::<Vec<_>>();
    let shell = w.entity("IFCCLOSEDSHELL", reference_list(&faces))?;
    let solid = w.entity("IFCADVANCEDBREP", format!("{shell}"))?;
    let rep = w.entity(
        "IFCSHAPEREPRESENTATION",
        format!("{ctx},'Body','AdvancedBrep',{}", reference_list(&[solid])),
    )?;
    let shape = w.entity(
        "IFCPRODUCTDEFINITIONSHAPE",
        format!("$,$,{}", reference_list(&[rep])),
    )?;
    Ok((shape, rep, Ifc4GeometryKind::AdvancedBrep))
}

#[cfg(test)]
mod tests {
    use super::super::{
        write_ifc4_with_advanced, Ifc4ElementClass, Ifc4Model, Ifc4Occurrence, Ifc4Project,
        Ifc4Spatial, Ifc4SpatialKind,
    };
    use super::*;
    use tomo_nurbs::brep::v2::{
        boolean::ops::{boolean_op, BooleanOpV2},
        primitives::{create_box, create_cone, create_cylinder},
        section_sweep::create_section_sweep,
        sweep_extrude::create_heightfield_solid,
        BodyId, RigidPlacement,
    };
    fn id(n: u64) -> String {
        format!("00112233-4455-6677-8899-{n:012x}")
    }
    fn model(b: &BrepBodyV2) -> Ifc4Model {
        Ifc4Model {
            project: Ifc4Project {
                id: "project".into(),
                uuid: id(1),
                name: "H1 certified geometry".into(),
            },
            spatial: vec![
                Ifc4Spatial {
                    id: "site".into(),
                    uuid: id(2),
                    name: "Site".into(),
                    parent_id: "project".into(),
                    aggregation_uuid: id(3),
                    kind: Ifc4SpatialKind::Site,
                    world_frame: Plane::xy(),
                },
                Ifc4Spatial {
                    id: "building".into(),
                    uuid: id(4),
                    name: "Building".into(),
                    parent_id: "site".into(),
                    aggregation_uuid: id(5),
                    kind: Ifc4SpatialKind::Building,
                    world_frame: Plane::xy(),
                },
                Ifc4Spatial {
                    id: "storey".into(),
                    uuid: id(6),
                    name: "Storey".into(),
                    parent_id: "building".into(),
                    aggregation_uuid: id(7),
                    kind: Ifc4SpatialKind::Storey,
                    world_frame: Plane::xy(),
                },
            ],
            materials: vec![],
            occurrences: vec![Ifc4Occurrence {
                body_id: b.id.clone(),
                uuid: id(8),
                name: "Certified nonperiodic body".into(),
                storey_id: "storey".into(),
                containment_uuid: id(9),
                class: Ifc4ElementClass::BuildingElementProxy,
                layer: None,
                material: None,
                quantity: None,
            }],
        }
    }
    fn pose() -> RigidPlacement {
        RigidPlacement::try_from(Plane::xy()).unwrap()
    }
    fn witness(name: &str, b: &BrepBodyV2) -> String {
        let m = model(b);
        let out = write_ifc4_with_advanced(&m, &[b]).unwrap();
        assert_eq!(
            out.occurrences[0].geometry_kind,
            Ifc4GeometryKind::AdvancedBrep
        );
        assert_eq!(out.text.matches("=IFCADVANCEDFACE(").count(), b.faces.len());
        assert_eq!(out.text.matches("=IFCEDGECURVE(").count(), b.edges.len());
        assert_eq!(
            out.text.matches("=IFCORIENTEDEDGE(").count(),
            b.coedges.len()
        );
        assert_eq!(
            out.text.matches("=IFCVERTEXPOINT(").count(),
            b.vertices.len()
        );
        assert!(
            !out.text.contains("IFCFACETEDBREP")
                && !out.text.contains("IFCTRIANGULATEDFACESET")
                && !out.text.contains("IFCSURFACECURVE")
        );
        if let Some(dir) = std::env::var_os("TOMO_H1_ADVANCED_WITNESS") {
            std::fs::write(
                std::path::Path::new(&dir).join(format!("{name}.ifc")),
                &out.text,
            )
            .unwrap();
            let mut sess =
                tomo_nurbs::brep::v2::session::KernelSessionV2::new("h1-source").unwrap();
            sess.import_bodies_atomic_at(0, vec![b.clone()]).unwrap();
            std::fs::write(
                std::path::Path::new(&dir).join(format!("{name}-source.json")),
                sess.export_checkpoint_json().unwrap(),
            )
            .unwrap();
        }
        out.text
    }
    #[test]
    fn true_rational_section_and_owner_admission() {
        let profile = [
            Vec3::new(-2., -2., 0.),
            Vec3::new(2., -2., 0.),
            Vec3::new(2., 2., 0.),
            Vec3::new(-2., 2., 0.),
        ];
        let b = create_section_sweep(BodyId("section".into()), pose(), &profile, 16., 1., 1e-9)
            .unwrap();
        let t = witness("advanced-section-sweep", &b);
        assert_eq!(t.matches("=IFCRATIONALBSPLINESURFACEWITHKNOTS(").count(), 4);
        assert_eq!(t.matches("=IFCRATIONALBSPLINECURVEWITHKNOTS(").count(), 4);
        let mut bad = b.clone();
        let surface = bad
            .faces
            .iter_mut()
            .find_map(|f| {
                if let Surface3D::NurbsSurface { surface } = &mut f.surface {
                    Some(surface)
                } else {
                    None
                }
            })
            .unwrap();
        surface.control_points[0].weight = surface.control_points[0].weight.next_up();
        assert!(plan(&bad).is_err());
        for b in [
            create_cylinder(BodyId("cyl".into()), pose(), 2., 4.).unwrap(),
            create_cone(BodyId("cone".into()), pose(), 2., 4.).unwrap(),
        ] {
            assert!(plan(&b).is_err());
        }
    }
    #[test]
    fn true_polynomial_roof_partition() {
        let k = vec![0., 0., 0., 1., 1., 1.];
        let cp = (0..3)
            .flat_map(|i| {
                (0..3).map(move |j| {
                    tomo_nurbs::ControlPoint::new(
                        Vec3::new(
                            4. * i as f64,
                            4. * j as f64,
                            if i == 1 && j == 1 { 8. } else { 4. },
                        ),
                        1.,
                    )
                })
            })
            .collect();
        let s = NurbsSurface::new(2, 2, k.clone(), k, 3, 3, cp).unwrap();
        let a =
            create_heightfield_solid(BodyId("roof".into()), Plane::xy(), 8., 8., &s, 1e-9).unwrap();
        let b = create_box(
            BodyId("tool".into()),
            RigidPlacement::try_from(Plane {
                origin: Vec3::new(2., 2., 0.),
                ..Plane::xy()
            })
            .unwrap(),
            4.,
            4.,
            9.,
        )
        .unwrap();
        for (label, op) in [
            ("intersection", BooleanOpV2::Intersection),
            ("difference", BooleanOpV2::Difference),
            ("union", BooleanOpV2::Union),
        ] {
            let out = boolean_op(&a, &b, op, 1e-9).unwrap();
            let t = witness(&format!("advanced-roof-{label}"), &out.bodies[0]);
            assert!(t.contains("=IFCBSPLINESURFACEWITHKNOTS("));
        }
    }
}
