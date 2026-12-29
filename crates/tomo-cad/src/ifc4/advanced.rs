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
    (1..=3).contains(&p)
        && k.len() == 2 * (p + 1)
        && k[..=p].iter().all(|&x| x == 0.)
        && k[p + 1..].iter().all(|&x| x == 1.)
}
fn spline_ok(s: &NurbsSurface) -> bool {
    matches!((s.degree_u, s.degree_v), (1, 2) | (2, 2) | (3, 3))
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
fn cubic_surface(s: &NurbsSurface) -> bool {
    spline_ok(s)
        && (s.degree_u, s.degree_v, s.num_u, s.num_v) == (3, 3, 4, 4)
        && s.control_points.iter().all(|p| p.weight == 1.)
}
fn cubic_curve(c: &NurbsCurve) -> bool {
    c.degree == 3
        && c.control_points.len() == 4
        && knot(3, &c.knots)
        && !c.closed
        && c.control_points.iter().all(|p| p.weight == 1.)
}
fn periodic_cubic_hint(b: &BrepBodyV2) -> bool {
    (16..=64).contains(&b.faces.len())
        && b.vertices.len() == b.faces.len()
        && b.edges.len() == 2 * b.faces.len()
        && b.coedges.len() == 4 * b.faces.len()
        && b.faces
            .iter()
            .all(|f| matches!(&f.surface,Surface3D::NurbsSurface{surface}if cubic_surface(surface)))
}
pub(super) fn plan(b: &BrepBodyV2) -> R<()> {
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
    let cubic = periodic_cubic_hint(b);
    if !section && !partition && !cubic {
        return Err(unsupported());
    }
    if b.faces.iter().any(|f| {
        f.outer_loop.is_none()
            || !f.inner_loops.is_empty()
            || matches!(&f.surface,Surface3D::NurbsSurface{..}if f.domain!=FULL)
    }) || b.edges.iter().any(|e| {
        e.start == e.end
            || match &e.curve {
                Curve3D::Line { start, end } => {
                    e.domain != UNIT || start == end || exact_delta(*start, *end).is_none()
                }
                Curve3D::NurbsCurve { curve } => {
                    e.domain != UNIT || !(curve_ok(curve) || (cubic && cubic_curve(curve)))
                }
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
                "{},{},.UNSPECIFIED.,.F.,.U.,({n},{n}),(0.,1.),.UNSPECIFIED.",
                c.degree,
                reference_list(&pts),
                n = c.degree + 1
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
            assemblies: vec![],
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
                predefined_type: None,
                object_type: None,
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
    fn i3_mixed_authored_multistorey_actual_model() {
        use super::super::{
            read_ifc4, write_ifc4_mixed, Ifc4Layer, Ifc4Material, Ifc4MaterialBinding,
            Ifc4OccurrenceProfile as Profile, Ifc4Opening, Ifc4OpeningType, Ifc4ProfileBinding,
            Ifc4QuantityRequest,
        };
        use tomo_nurbs::brep::v2::{
            subd_limit::{regular_subd_limit_closed, RegularSubdSpan},
            sweep_extrude::{create_extrude_profile, PlanarProfile, ProfileSegment},
        };
        let position = |x: f64, y: f64, z: f64| {
            RigidPlacement::try_from(Plane {
                origin: Vec3::new(x, y, z),
                ..Plane::xy()
            })
            .unwrap()
        };
        let prism = |name: &str, w: f64, d: f64, h: f64, pose: RigidPlacement| {
            let p = [[0., 0.], [w, 0.], [w, d], [0., d]];
            let mut b = create_extrude_profile(
                BodyId(name.into()),
                &PlanarProfile {
                    frame: Plane::xy(),
                    outer: (0..4)
                        .map(|i| ProfileSegment::Line {
                            start: p[i],
                            end: p[(i + 1) % 4],
                        })
                        .collect(),
                    holes: vec![],
                },
                Vec3::new(0., 0., h),
                1e-9,
            )
            .unwrap();
            b.placement = pose;
            b
        };
        let authored = read_ifc4(include_str!(
            "../../../../bench/fixtures/h4/doorway-void.ifc"
        ))
        .unwrap();
        let bind = &authored.openings[0];
        let host = bind.gross_body.clone();
        let tool = bind.opening_body.clone();
        let upper = prism("upper-wall", 8., 0.25, 3.75, position(0., 0., 4.));
        let mut column = create_cylinder(BodyId("column".into()), pose(), 1., 2.).unwrap();
        column.placement = position(12., 0., 0.);
        let a = [[3., 0.], [0., 3.], [-3., 0.], [0., -3.]];
        let r = [[2.75, 0.], [2., 0.75], [1.25, 0.], [2., -0.75]];
        let p = |u: usize, v: usize| {
            Vec3::new(
                a[u % 4][0] * r[v % 4][0],
                a[u % 4][1] * r[v % 4][0],
                r[v % 4][1],
            )
        };
        let ix = |u, v| 4 * (u % 4) + v % 4;
        let mut spans = vec![];
        for i in 0..4 {
            for j in 0..4 {
                spans.push(RegularSubdSpan {
                    source_face: ix(i, j),
                    corners: [ix(i, j), ix(i + 1, j), ix(i + 1, j + 1), ix(i, j + 1)],
                    controls: std::array::from_fn(|u| {
                        std::array::from_fn(|v| p(i + u + 3, j + v + 3))
                    }),
                });
            }
        }
        let mut ring =
            regular_subd_limit_closed(BodyId("periodic-roof".into()), &spans, 1e-9).unwrap();
        ring.placement = position(12., 12., 8.);
        let k = vec![0., 0., 0., 1., 1., 1.];
        let pts = (0..3)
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
        let surf = NurbsSurface::new(2, 2, k.clone(), k, 3, 3, pts).unwrap();
        let roof_src =
            create_heightfield_solid(BodyId("roof".into()), Plane::xy(), 8., 8., &surf, 1e-9)
                .unwrap();
        let box_cut =
            create_box(BodyId("roof-cut".into()), position(2., 2., 0.), 4., 4., 9.).unwrap();
        let mut roof = boolean_op(&roof_src, &box_cut, BooleanOpV2::Intersection, 1e-9)
            .unwrap()
            .bodies
            .remove(0);
        roof.placement = position(0., 12., 4.);
        let bodies = [&host, &upper, &column, &ring, &roof];
        let mut m = model(&host);
        m.project.name = "I3 public authored architectural model".into();
        m.spatial.push(Ifc4Spatial {
            id: "upper".into(),
            uuid: id(12),
            name: "Second storey".into(),
            parent_id: "building".into(),
            aggregation_uuid: id(13),
            kind: Ifc4SpatialKind::Storey,
            world_frame: position(0., 0., 4.).frame(),
        });
        m.materials = vec![Ifc4Material {
            id: "concrete".into(),
            name: "Concrete".into(),
        }];
        m.occurrences.clear();
        for (i, (b, class, storey, advanced)) in [
            (&host, Ifc4ElementClass::Wall, "storey", false),
            (&upper, Ifc4ElementClass::Wall, "upper", false),
            (&column, Ifc4ElementClass::Column, "storey", false),
            (&ring, Ifc4ElementClass::Roof, "upper", true),
            (&roof, Ifc4ElementClass::Roof, "upper", true),
        ]
        .into_iter()
        .enumerate()
        {
            let n = 20 + 10 * i as u64;
            m.occurrences.push(Ifc4Occurrence {
                predefined_type: None,
                object_type: None,
                body_id: b.id.clone(),
                uuid: id(n),
                name: b.id.0.clone(),
                storey_id: storey.into(),
                containment_uuid: id(n + 1),
                class,
                layer: Some(Ifc4Layer {
                    id: if advanced {
                        "roof-layer"
                    } else {
                        "structure-layer"
                    }
                    .into(),
                    name: if advanced { "屋面" } else { "A-Structure" }.into(),
                    identifier: None,
                }),
                material: if advanced {
                    None
                } else {
                    Some(Ifc4MaterialBinding {
                        material_id: "concrete".into(),
                        relation_uuid: id(n + 2),
                    })
                },
                quantity: Some(Ifc4QuantityRequest {
                    set_uuid: id(n + 3),
                    relation_uuid: id(n + 4),
                    volume: true,
                    surface_area: !advanced,
                }),
            });
        }
        let profiles = bodies
            .iter()
            .enumerate()
            .map(|(i, b)| Ifc4ProfileBinding {
                body_id: b.id.clone(),
                profile: if i >= 3 {
                    Profile::AdvancedBrep
                } else {
                    Profile::StrictDefault
                },
            })
            .collect::<Vec<_>>();
        let opening = Ifc4Opening {
            host_body_id: host.id.clone(),
            body: &tool,
            uuid: id(90),
            relation_uuid: id(91),
            name: "Explicit ground door".into(),
            predefined_type: Ifc4OpeningType::Opening,
        };
        let f = write_ifc4_mixed(&m, &bodies, &profiles, &[opening]).unwrap();
        let back = read_ifc4(&f.text).unwrap();
        assert_eq!(back.bodies.len(), 5);
        assert_eq!(back.openings.len(), 1);
        let door = &back.openings[0];
        assert!((door.net_volume_m3 - 6.75).abs() < 1e-9);
        assert_eq!(back.model.spatial.len(), 4);
        assert_eq!(back.quantities.len(), 5);
        use tomo_nurbs::brep::v2::measure::{
            measure, spline_area_bounds, spline_bounds, volume_centroid,
        };
        for (i, src) in bodies.iter().enumerate() {
            let uuid = &m.occurrences[i].uuid;
            let imported_id = &back
                .model
                .occurrences
                .iter()
                .find(|o| &o.uuid == uuid)
                .unwrap()
                .body_id;
            let imported = back.bodies.iter().find(|b| &b.id == imported_id).unwrap();
            let expected = *src;
            let actual = if i == 0 { &door.gross_body } else { imported };
            let a = volume_centroid(expected, 1e-9).unwrap();
            let b = volume_centroid(actual, 1e-9).unwrap();
            assert!((a.volume - b.volume).abs() < 1e-6);
            assert!((a.centroid - b.centroid).length() < 1e-6);
            if i < 3 {
                let a = measure(if i == 0 { *src } else { expected }).unwrap();
                let b = measure(actual).unwrap();
                assert!((a.area - b.area).abs() < 1e-6);
                assert!((a.bounds.min - b.bounds.min).length() < 1e-6);
                assert!((a.bounds.max - b.bounds.max).length() < 1e-6);
            } else {
                let a = spline_bounds(expected, 1e-9, 1e-6).unwrap();
                let b = spline_bounds(actual, 1e-9, 1e-6).unwrap();
                for (u, v) in [
                    (a.min_lo, b.min_lo),
                    (a.min_hi, b.min_hi),
                    (a.max_lo, b.max_lo),
                    (a.max_hi, b.max_hi),
                ] {
                    assert!(u.iter().zip(v).all(|(x, y)| (*x - y).abs() <= 1e-6));
                }
                let a = spline_area_bounds(expected, 1e-9, 0.1).unwrap();
                let b = spline_area_bounds(actual, 1e-9, 0.1).unwrap();
                assert!((a.lower - b.lower).abs() < 1e-6 && (a.upper - b.upper).abs() < 1e-6);
                let oracle = if i == 3 {
                    117.33611698822371
                } else {
                    107.2788146807561
                };
                assert!(a.lower <= oracle && oracle <= a.upper);
            }
        }

        if let Some(dir) = std::env::var_os("TOMO_H1_ADVANCED_WITNESS") {
            let dir = std::path::Path::new(&dir);
            std::fs::write(dir.join("i3-mixed.ifc"), &f.text).unwrap();
            let mut session =
                tomo_nurbs::brep::v2::session::KernelSessionV2::new("i3-mixed-source").unwrap();
            let mut source = bodies.iter().map(|b| (*b).clone()).collect::<Vec<_>>();
            source.push(tool.clone());
            session.import_bodies_atomic_at(0, source).unwrap();
            std::fs::write(
                dir.join("i3-mixed-source.json"),
                session.export_checkpoint_json().unwrap(),
            )
            .unwrap();
        }
    }
    #[test]
    fn i3_spherical_star_remains_refused_in_ifc_profile_until_independent_reader_support() {
        let stock = create_box(BodyId("star".into()), pose(), 8., 6., 4.).unwrap();
        let rails=stock.edges.iter().filter(|e|matches!(e.curve,Curve3D::Line{start,end} if start==Vec3::zero()||end==Vec3::zero())).map(|e|e.id.clone()).collect::<Vec<_>>();
        let b = tomo_nurbs::brep::v2::fillet::edge_chain::fillet_edge_chain(
            &stock,
            &rails,
            1.,
            tomo_nurbs::brep::v2::FaceId("sphere".into()),
            1e-9,
        )
        .unwrap()
        .body;
        validate(&b, 1e-9).unwrap();
        assert!(write_ifc4_with_advanced(&model(&b), &[&b]).is_err());
    }
    #[test]
    fn i3_closed_periodic_actual_advanced_roundtrip() {
        use tomo_nurbs::brep::v2::subd_limit::{regular_subd_limit_closed, RegularSubdSpan};
        let a = [[3., 0.], [0., 3.], [-3., 0.], [0., -3.]];
        let r = [[2.75, 0.], [2., 0.75], [1.25, 0.], [2., -0.75]];
        let p = |u: usize, v: usize| {
            Vec3::new(
                a[u % 4][0] * r[v % 4][0],
                a[u % 4][1] * r[v % 4][0],
                r[v % 4][1],
            )
        };
        let ix = |u, v| 4 * (u % 4) + v % 4;
        let mut spans = vec![];
        for i in 0..4 {
            for j in 0..4 {
                spans.push(RegularSubdSpan {
                    source_face: ix(i, j),
                    corners: [ix(i, j), ix(i + 1, j), ix(i + 1, j + 1), ix(i, j + 1)],
                    controls: std::array::from_fn(|u| {
                        std::array::from_fn(|v| p(i + u + 3, j + v + 3))
                    }),
                });
            }
        }
        let b = regular_subd_limit_closed(BodyId("periodic".into()), &spans, 1e-9).unwrap();
        let t = witness("i3-periodic", &b);
        let r = super::super::read_ifc4(&t).unwrap();
        let result = &r.bodies[0];
        validate(result, 1e-9).unwrap();
        // Mutate actual emitted geometry rather than testing source text.
        let cases = [
            (
                "surface degree",
                "IFCBSPLINESURFACEWITHKNOTS(3,3,",
                "IFCBSPLINESURFACEWITHKNOTS(4,3,",
            ),
            (
                "curve degree",
                "IFCBSPLINECURVEWITHKNOTS(3,",
                "IFCBSPLINECURVEWITHKNOTS(4,",
            ),
            (
                "knots",
                "(4,4),(0.,1.),.UNSPECIFIED.",
                "(4,4),(1.,0.),.UNSPECIFIED.",
            ),
            (
                "multiplicity",
                "(4,4),(0.,1.),.UNSPECIFIED.",
                "(3,4),(0.,1.),.UNSPECIFIED.",
            ),
            (
                "self edge",
                "IFCEDGECURVE(#39,#41,#74,.T.)",
                "IFCEDGECURVE(#39,#39,#74,.T.)",
            ),
            (
                "dangling edge",
                "IFCEDGECURVE(#39,#41,#74,.T.)",
                "IFCEDGECURVE(#39,#999999,#74,.T.)",
            ),
            (
                "face missing bound",
                "IFCADVANCEDFACE((#359),#358,.T.)",
                "IFCADVANCEDFACE((),#358,.T.)",
            ),
            (
                "face sense",
                "IFCADVANCEDFACE((#359),#358,.T.)",
                "IFCADVANCEDFACE((#359),#358,.F.)",
            ),
            (
                "duplicate shell face",
                "IFCCLOSEDSHELL((#360,#379,",
                "IFCCLOSEDSHELL((#360,#360,",
            ),
            (
                "oriented edge sense",
                "IFCORIENTEDEDGE(*,*,#87,.T.)",
                "IFCORIENTEDEDGE(*,*,#87,.F.)",
            ),
            (
                "outer bound sense",
                "IFCFACEOUTERBOUND(#326,.T.)",
                "IFCFACEOUTERBOUND(#326,.F.)",
            ),
            (
                "bad units",
                "IFCUNITASSIGNMENT((#6,#7,#8,#9))",
                "IFCUNITASSIGNMENT((#6,#6,#8,#9))",
            ),
        ];
        for (label, from, to) in cases {
            let broken = t.replacen(from, to, 1);
            assert_ne!(broken, t, "mutation missing: {label}");
            assert!(
                super::super::read_ifc4(&broken).is_err(),
                "accepted {label}"
            );
        }

        let oversized = " ".repeat(super::super::MAX_IFC4_SPF_BYTES + 1);
        assert!(matches!(
            super::super::read_ifc4(&oversized),
            Err(super::super::Ifc4Error::ResourceLimit)
        ));
        let m = tomo_nurbs::brep::v2::measure::volume_centroid(result, 1e-9).unwrap();
        assert!((m.volume - 37.21).abs() < 1e-9);
        let mut semantics = model(&b);
        semantics.occurrences[0].quantity = Some(super::super::Ifc4QuantityRequest {
            set_uuid: id(10),
            relation_uuid: id(11),
            volume: true,
            surface_area: false,
        });
        let v = write_ifc4_with_advanced(&semantics, &[&b]).unwrap();
        let read = super::super::read_ifc4(&v.text).unwrap();
        assert_eq!(read.quantities[0].native_surface_area_m2, None);
        assert!((read.quantities[0].native_volume_m3.unwrap() - 37.21).abs() < 1e-9);
        semantics.occurrences[0]
            .quantity
            .as_mut()
            .unwrap()
            .surface_area = true;
        assert!(write_ifc4_with_advanced(&semantics, &[&b]).is_err());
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
            // I3 inverse admission of the actual previously exported roof.
            let cold = super::super::read_ifc4(&t).unwrap();
            let back = &cold.bodies[0];
            validate(back, 1e-9).unwrap();
            let expected =
                tomo_nurbs::brep::v2::measure::volume_centroid(&out.bodies[0], 1e-9).unwrap();
            let m = tomo_nurbs::brep::v2::measure::volume_centroid(back, 1e-9).unwrap();
            assert!((expected.volume - m.volume).abs() < 1e-9);
        }
    }
}
