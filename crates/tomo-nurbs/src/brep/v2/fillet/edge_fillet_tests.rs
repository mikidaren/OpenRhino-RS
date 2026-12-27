use super::*;
use crate::brep::v2::{
    measure::measure,
    primitives::create_box,
    sweep_extrude::{create_extrude_profile, PlanarProfile, ProfileSegment},
};
const T: f64 = 1e-8;
fn at_origin(b: &BrepBodyV2) -> &EdgeId {
    &b.edges.iter().find(|e|matches!(e.curve,Curve3D::Line{start,end} if start.x==0. && start.y==0. && end.x==0. && end.y==0.)).unwrap().id
}
fn cuboid() -> BrepBodyV2 {
    create_box(
        BodyId("b".into()),
        RigidPlacement::try_from(Plane::xy()).unwrap(),
        4.,
        3.,
        2.,
    )
    .unwrap()
}
#[test]
fn rolling_ball_makes_two_true_quarter_arcs_with_the_expected_volume() {
    let b = cuboid();
    let id = at_origin(&b);
    let rounded = fillet_edge(&b, id, 0.5, FaceId("round".into()), T)
        .unwrap()
        .body;
    validate::validate(&rounded, T).unwrap();
    assert_eq!(
        rounded
            .edges
            .iter()
            .filter(|e| matches!(e.curve, Curve3D::Arc { radius: 0.5, .. }))
            .count(),
        2
    );
    assert!(rounded.faces.iter().any(|f| matches!(
        &f.surface,
        Surface3D::ExtrudedSurface {
            profile: Curve3D::Arc { radius: 0.5, .. },
            ..
        }
    )));
    let expected = 24. - 2. * 0.25 * (1. - std::f64::consts::FRAC_PI_4);
    assert!((measure(&rounded).unwrap().volume - expected).abs() < T);
}
#[test]
fn rolling_ball_roundtrips_a_true_fillet_in_both_step_schemas() {
    let b = cuboid();
    let a = fillet_edge(&b, at_origin(&b), 0.5, FaceId("round".into()), T)
        .unwrap()
        .body;
    for schema in [step_io::StepSchema::Ap214, step_io::StepSchema::Ap242] {
        let p = step_io::write_step(&a, schema).unwrap();
        for needle in [
            "SURFACE_OF_LINEAR_EXTRUSION",
            "PCURVE(",
            "TRIMMED_CURVE(",
            "ADVANCED_FACE(",
        ] {
            assert!(p.contains(needle), "{needle}");
        }
        assert!(!p.contains("TRIANGULATED_FACE_SET"));
        assert_eq!(step_io::read_step(&p).unwrap(), a);
    }
}
#[test]
fn rolling_ball_checks_each_axis_and_does_not_depend_on_table_order() {
    let mut b = cuboid();
    b.faces.reverse();
    b.edges.reverse();
    for e in &b.edges {
        let Curve3D::Line { start, end } = e.curve else {
            panic!("linear fixture")
        };
        let h = start.distance(end);
        let a = fillet_edge(&b, &e.id, 0.5, FaceId("arc".into()), T)
            .unwrap_or_else(|x| panic!("{}: {x}", e.id.0))
            .body;
        assert!(
            (measure(&a).unwrap().volume - (24. - h * 0.25 * (1. - std::f64::consts::FRAC_PI_4)))
                .abs()
                < T
        );
        let p = step_io::write_step(&a, step_io::StepSchema::Ap242)
            .unwrap_or_else(|x| panic!("{}: {x}", e.id.0));
        assert_eq!(step_io::read_step(&p).unwrap(), a);
    }
}
#[test]
fn round_rejects_pinched_circular_envelope_and_rounds_nonright_dihedral() {
    let cy = primitives::create_cylinder(
        BodyId("cy".into()),
        RigidPlacement::try_from(Plane::xy()).unwrap(),
        2.,
        3.,
    )
    .unwrap();
    let edge = &cy
        .edges
        .iter()
        .find(|e| matches!(e.curve, Curve3D::Circle { .. }))
        .unwrap()
        .id;
    assert!(matches!(
        fillet_edge(&cy, edge, 1., FaceId("f".into()), T),
        Err(BrepV2Error::UnsupportedDegeneracy { .. })
    ));
    let pts = [[0., 0.], [4., 0.], [2., 2.]];
    let tri = create_extrude_profile(
        BodyId("tri".into()),
        &PlanarProfile {
            frame: Plane::xy(),
            outer: (0..3)
                .map(|i| ProfileSegment::Line {
                    start: pts[i],
                    end: pts[(i + 1) % 3],
                })
                .collect(),
            holes: vec![],
        },
        Vec3::new(0., 0., 2.),
        T,
    )
    .unwrap();
    let orig = tri.clone();
    let rounded=fillet_edge(&tri,at_origin(&tri),0.5,FaceId("f".into()),T).unwrap().body;
    validate::validate(&rounded,T).unwrap();
    let turn=3.*std::f64::consts::FRAC_PI_4;
    let expected=8.-2.*0.5_f64.powi(2)*((turn/2.).tan()-turn/2.);
    assert!((measure(&rounded).unwrap().volume-expected).abs()<T);
    assert_eq!(tri,orig);
}
#[test]
fn round_step_rejects_finite_same_locus_with_reversed_face_parameter_direction() {
    let b = cuboid();
    let a = fillet_edge(&b, at_origin(&b), 0.5, FaceId("round".into()), T)
        .unwrap()
        .body;
    // An actual reflected end chart appears on one cap. Reverse both its
    // defining sense AND its trim endpoints: syntactically valid and the
    // same geometric quarter of the circle, but now the wrong directed
    // pcurve for the EDGE_CURVE. A proximity-only check would miss it.
    for schema in [step_io::StepSchema::Ap214, step_io::StepSchema::Ap242] {
        let p = step_io::write_step(&a, schema).unwrap();
        let row = p
            .lines()
            .find(|l| l.contains("TRIMMED_CURVE(") && l.contains(".F.,.PARAMETER.)"))
            .unwrap();
        let (prefix, rest) = row.split_once(",(PARAMETER_VALUE(").unwrap();
        let (first, rest) = rest.split_once(")),(PARAMETER_VALUE(").unwrap();
        let (last, tail) = rest.split_once(")),.F.,.PARAMETER.)").unwrap();
        let changed = format!(
            "{prefix},(PARAMETER_VALUE({last})),(PARAMETER_VALUE({first})),.T.,.PARAMETER.){tail}"
        );
        let mutated = p.replacen(row, &changed, 1);
        assert!(step_io::read_step(&mutated)
            .unwrap_err()
            .to_string()
            .contains("directed basis disagrees"));
    }
}
#[test]
fn circular_fillet_sews_real_torus_at_either_rim_and_integrates_mass() {
    let mut b = primitives::create_cylinder(
        BodyId("column".into()),
        RigidPlacement::try_from(Plane::xy()).unwrap(),
        4.,
        6.,
    )
    .unwrap();
    b.edges.reverse();
    b.faces.reverse();
    for (i, e) in b
        .edges
        .iter()
        .filter(|e| matches!(e.curve, Curve3D::Circle { .. }))
        .enumerate()
    {
        let id = FaceId(format!("round_{i}"));
        let out = fillet_edge(&b, &e.id, 1., id.clone(), T).unwrap();
        validate::validate(&out.body, T).unwrap();
        let f = out.body.faces.iter().find(|f| f.id == id).unwrap();
        assert!(matches!(
            f.surface,
            Surface3D::Torus {
                major_radius: 3.,
                minor_radius: 1.,
                ..
            }
        ));
        let p = measure(&out.body).unwrap();
        let pi = std::f64::consts::PI;
        assert!((p.volume - pi * (80. + 9. + 1.5 * pi + 2. / 3.)).abs() < T);
        assert_eq!(p.bounds.min, Vec3::new(-4., -4., 0.));
        assert_eq!(p.bounds.max, Vec3::new(4., 4., 6.));
        assert!(out
            .evolution
            .deleted
            .iter()
            .any(|t| t.entity == TopologyId::Edge(e.id.clone())));
        for schema in [step_io::StepSchema::Ap214, step_io::StepSchema::Ap242] {
            let stp = step_io::write_step(&out.body, schema).unwrap();
            assert!(stp.contains("TOROIDAL_SURFACE") && stp.contains("SEAM_CURVE"));
            let back = step_io::read_step(&stp).unwrap();
            assert_eq!(out.body, back);
        }
        let mut bad = out.body;
        let fk = bad.faces.iter_mut().find(|f| f.id == id).unwrap();
        if let Surface3D::Torus { major_radius, .. } = &mut fk.surface {
            *major_radius += 1e-10
        }
        assert!(validate::validate(&bad, T).is_err());
    }
}
#[test]
fn circular_trim_refuses_overcut_foreign_and_colliding_handles_without_mutation() {
    let b = primitives::create_cylinder(
        BodyId("column".into()),
        RigidPlacement::try_from(Plane::xy()).unwrap(),
        5.,
        0.5,
    )
    .unwrap();
    let before = b.clone();
    let e = b
        .edges
        .iter()
        .find(|e| matches!(e.curve, Curve3D::Circle { .. }))
        .unwrap();
    assert!(fillet_edge(&b, &e.id, 0.5, FaceId("too-long".into()), T).is_err());
    assert!(matches!(
        fillet_edge(&b, &EdgeId("not-here".into()), 0.25, FaceId("a".into()), T),
        Err(BrepV2Error::MissingReference(_))
    ));
    assert!(matches!(
        fillet_edge(&b, &e.id, 0.25, b.faces[0].id.clone(), T),
        Err(BrepV2Error::DuplicateId(_))
    ));
    assert_eq!(b, before);
}
#[test]
fn circular_fillet_measures_after_nontrivial_placement_without_world_retrim() {
    let p = RigidPlacement::try_from(Plane {
        origin: Vec3::new(10000., 20000., 30000.),
        x_axis: Vec3::unit_y(),
        y_axis: Vec3::unit_z(),
        normal: Vec3::unit_x(),
    })
    .unwrap();
    let b = primitives::create_cylinder(BodyId("column".into()), p, 2., 5.).unwrap();
    let e = b
        .edges
        .iter()
        .find(|e| matches!(e.curve,Curve3D::Circle{frame,..} if frame.origin.z==5.))
        .unwrap();
    let a = fillet_edge(&b, &e.id, 0.25, FaceId("blend".into()), T).unwrap();
    let m = measure(&a.body).unwrap();
    assert!((m.volume - 62.66801120777022).abs() < 1e-12);
    assert_eq!(m.bounds.min, Vec3::new(10000., 19998., 29998.));
    assert_eq!(m.bounds.max, Vec3::new(10005., 20002., 30002.));
    assert!(m.centroid.x < 10002.5 && m.centroid.x > 10002.48);
    assert_eq!(m.centroid.y, 20000.);
    assert_eq!(m.centroid.z, 30000.);
}
#[test]
fn circular_step_refuses_loss_of_periodic_ownership_and_torus_radius_drift() {
    let b = primitives::create_cylinder(
        BodyId("col".into()),
        RigidPlacement::try_from(Plane::xy()).unwrap(),
        2.,
        5.,
    )
    .unwrap();
    let e = &b
        .edges
        .iter()
        .find(|e| matches!(e.curve, Curve3D::Circle { .. }))
        .unwrap()
        .id;
    let a = fillet_edge(&b, e, 0.25, FaceId("round".into()), T)
        .unwrap()
        .body;
    let s = step_io::write_step(&a, step_io::StepSchema::Ap242).unwrap();
    let mixed = s.replacen("SEAM_CURVE(", "SURFACE_CURVE(", 1);
    assert_ne!(s, mixed);
    assert!(step_io::read_step(&mixed).is_err());
    let face = s.lines().find(|l| l.contains("TOROIDAL_SURFACE")).unwrap();
    let (prefix, suffix) = face.rsplit_once(',').unwrap();
    assert!(!suffix.is_empty());
    let perturbed = s.replace(face, &format!("{prefix},0.251);"));
    assert_ne!(s, perturbed);
    assert!(step_io::read_step(&perturbed).is_err());
}
#[test]
fn oblique_prism_uses_owned_supports_and_lossless_explicit_step_charts() {
    let pts = [[0., 0.], [4., 0.], [0., 4.]];
    let b = create_extrude_profile(
        BodyId("brace".into()),
        &PlanarProfile {
            frame: Plane::xy(),
            outer: (0..3)
                .map(|i| ProfileSegment::Line {
                    start: pts[i],
                    end: pts[(i + 1) % 3],
                })
                .collect(),
            holes: vec![],
        },
        Vec3::new(0., 0., 3.),
        T,
    )
    .unwrap();
    let a = fillet_edge(&b, at_origin(&b), 0.5, FaceId("smooth".into()), T)
        .unwrap()
        .body;
    let expected = 24. - 0.75 * (1. - std::f64::consts::FRAC_PI_4);
    assert!((measure(&a).unwrap().volume - expected).abs() < T);
    for schema in [step_io::StepSchema::Ap214, step_io::StepSchema::Ap242] {
        // I1 adds explicit dual owner charts precisely for this previously
        // refused native result. Continue requiring complete body equality.
        for body in [&b, &a] {
            let text=step_io::write_step(body,schema).unwrap();
            let back=step_io::read_step(&text).unwrap();
            assert_eq!(&back,body);
        }
    }
}
#[test]
fn roll_after_an_independent_oblique_chamfer_preserves_both_schemas() {
    let b = cuboid();
    let far=b.edges.iter().find(|e|matches!(e.curve,Curve3D::Line{start,end} if start.x==4. && start.y==3. && end.x==4. && end.y==3.)).unwrap();
    let p = chamfer_edge(&b, &far.id, 0.5, FaceId("miter".into()), T)
        .unwrap()
        .body;
    let a = fillet_edge(&p, at_origin(&p), 0.5, FaceId("round".into()), T)
        .unwrap()
        .body;
    let expected = 24. - 0.25 - 0.5 * (1. - std::f64::consts::FRAC_PI_4);
    assert!((measure(&a).unwrap().volume - expected).abs() < T);
    for schema in [step_io::StepSchema::Ap214, step_io::StepSchema::Ap242] {
        for body in [&p, &a] {
            let text = step_io::write_step(body, schema).unwrap();
            assert_eq!(step_io::read_step(&text).unwrap(), *body);
        }
    }
}
#[test]
fn opposite_circular_rims_compose_in_both_orders_with_distinct_radii() {
    let b = primitives::create_cylinder(
        BodyId("column".into()),
        RigidPlacement::try_from(Plane::xy()).unwrap(),
        2.,
        5.,
    )
    .unwrap();
    let lo = b
        .edges
        .iter()
        .find(|e| matches!(e.curve,Curve3D::Circle{frame,..} if frame.origin.z==0.))
        .unwrap()
        .id
        .clone();
    let hi = b
        .edges
        .iter()
        .find(|e| matches!(e.curve,Curve3D::Circle{frame,..} if frame.origin.z==5.))
        .unwrap()
        .id
        .clone();
    let ops = [
        (&lo, 0.375, FaceId("round-b".into())),
        (&hi, 0.25, FaceId("round-t".into())),
    ];
    for order in [[0, 1], [1, 0]] {
        let mut out = b.clone();
        for ix in order {
            let (e, r, id) = &ops[ix];
            let edit = fillet_edge(&out, e, *r, id.clone(), T).unwrap();
            if ix == order[1] {
                assert!(edit
                    .evolution
                    .preserved
                    .iter()
                    .any(|x| x.from.entity == TopologyId::Face(ops[order[0]].2.clone())));
            }
            out = edit.body;
        }
        validate::validate(&out, T).unwrap();
        let m = measure(&out).unwrap();
        let pi = std::f64::consts::PI;
        let removed = |r: f64| pi * ((2. - pi / 2.) * 2. * r * r + (pi / 2. - 5. / 3.) * r.powi(3));
        assert!((m.volume - (pi * 20. - removed(0.375) - removed(0.25))).abs() < 1e-12);
        assert!((m.centroid.z - 2.5076565947239104).abs() < 1e-12);
        assert!((m.area - 84.50328116323692).abs() < 1e-12);
        assert_eq!(m.bounds.min, Vec3::new(-2., -2., 0.));
        assert_eq!(m.bounds.max, Vec3::new(2., 2., 5.));
        for s in [step_io::StepSchema::Ap214, step_io::StepSchema::Ap242] {
            let file = step_io::write_step(&out, s).unwrap();
            assert_eq!(file.matches("TOROIDAL_SURFACE(").count(), 2);
            assert_eq!(step_io::read_step(&file).unwrap(), out);
        }
    }
}
#[test]
fn opposite_rim_fillet_rejects_overlapping_bands_atomically() {
    let b = primitives::create_cylinder(
        BodyId("short".into()),
        RigidPlacement::try_from(Plane::xy()).unwrap(),
        4.,
        1.,
    )
    .unwrap();
    let ring = |z| {
        b.edges
            .iter()
            .find(|e| matches!(e.curve,Curve3D::Circle{frame,..} if frame.origin.z==z))
            .unwrap()
            .id
            .clone()
    };
    let lo = ring(0.);
    let hi = ring(1.);
    let a = fillet_edge(&b, &lo, 0.625, FaceId("round-b".into()), T)
        .unwrap()
        .body;
    let original = a.clone();
    for r in [0.375, 0.5] {
        assert!(matches!(
            fillet_edge(&a, &hi, r, FaceId("round-t".into()), T),
            Err(BrepV2Error::UnsupportedGeometry { .. } | BrepV2Error::UnsupportedDegeneracy { .. })
        ));
    }
    assert_eq!(a, original);
}
#[test]
fn a_bounded_arc_with_end_corners_is_not_promoted_to_a_full_rim() {
    let b = cuboid();
    let p = fillet_edge(&b, at_origin(&b), 0.5, FaceId("main-roll".into()), T)
        .unwrap()
        .body;
    let end = p
        .edges
        .iter()
        .find(|e| matches!(e.curve, Curve3D::Arc { .. }))
        .unwrap();
    let before = p.clone();
    assert!(matches!(
        fillet_edge(&p, &end.id, 0.125, FaceId("new-roll".into()), T),
        Err(BrepV2Error::UnsupportedGeometry { .. })
    ));
    assert_eq!(p, before);
}
#[test]
fn five_mm_on_a_two_metre_radius_roundtrips_but_survey_scale_loss_is_refused() {
    let r = 0.005;
    let t = 1e-9;
    for h in [5., 100_000_000.] {
        let b = primitives::create_cylinder(
            BodyId("metric-column".into()),
            RigidPlacement::try_from(Plane::xy()).unwrap(),
            2.,
            h,
        )
        .unwrap();
        validate::validate(&b, t).unwrap();
        let e = b
            .edges
            .iter()
            .find(|e| matches!(e.curve,Curve3D::Circle{frame,..} if frame.origin.z==h))
            .unwrap();
        let new = fillet_edge(&b, &e.id, r, FaceId("5mm".into()), t);
        if h > 1e7 {
            assert!(
                matches!(new,Err(BrepV2Error::UnsupportedGeometry{reason,..}) if reason.contains("rounding budget"))
            );
            continue;
        }
        let new = new.unwrap().body;
        assert!(new
            .faces
            .iter()
            .any(|f| matches!(f.surface,Surface3D::Torus{minor_radius,..}if minor_radius==r)));
        for schema in [step_io::StepSchema::Ap214, step_io::StepSchema::Ap242] {
            let s = step_io::write_step(&new, schema).unwrap();
            assert_eq!(step_io::read_step(&s).unwrap(), new);
        }
    }
}


/// The cap-normal rails are selected by actual owned topology, not a fixed
/// edge name or world-axis assumption. Test real rotation and Scale1D
/// engineering transform before resolving their persistent source IDs.
fn four_normal_rails(b:&BrepBodyV2,r:f64)->Vec<(EdgeId,f64,FaceId)> {
    let frame=b.placement.frame();
    let cap_axis=Vec3::new(frame.x_axis.z,frame.y_axis.z,frame.normal.z);
    let mut rails=b.edges.iter().filter(|e|matches!(e.curve,Curve3D::Line{start,end} if (end-start).normalize().cross(cap_axis).length()<1e-9))
        .map(|e|e.id.clone()).collect::<Vec<_>>();
    rails.sort();
    assert_eq!(rails.len(),4);
    rails.into_iter().enumerate().map(|(i,e)|(e,r,FaceId(format!("rolling-rail-{i}")))).collect()
}

fn real_rail_turn(b:&BrepBodyV2,id:&EdgeId)->f64{
    let uses:BTreeSet<_>=b.coedges.iter().filter(|c|&c.edge==id).map(|c|&c.id).collect();
    let normals=b.faces.iter().filter(|f|f.outer_loop.iter().chain(&f.inner_loops).filter_map(|l|b.loops.iter().find(|r|&r.id==l))
        .any(|l|l.coedges.iter().any(|c|uses.contains(c))))
        .map(|f|{let Surface3D::Plane{frame}=f.surface else{panic!("expected original plane")};
            if f.orientation==Orientation::Forward{frame.normal.normalize()}else{-frame.normal.normalize()}})
        .collect::<Vec<_>>();
    let [a,z]=normals.as_slice()else{panic!("expected two source faces")};
    a.cross(*z).length().atan2(a.dot(*z))
}

fn four_rails_oracle(source:&BrepBodyV2,r:f64){
    let rails=four_normal_rails(source,r);
    let old=source.clone();
    let result=fillet_edges(source,&rails,1e-9).unwrap();
    let b=&result.body;
    assert_eq!(source,&old);
    assert_eq!(b.id,source.id);
    assert_eq!(b.placement,source.placement);
    validate::validate(b,1e-9).unwrap();
    assert_eq!(b.shells.len(),1);
    assert_eq!(b.faces.len(),source.faces.len()+4);
    assert_eq!(b.edges.iter().filter(|e|matches!(e.curve,Curve3D::Arc{..})).count(),8);
    let mut loss=0.;
    for (edge, radius, face) in &rails {
        let original=source.edges.iter().find(|e|&e.id==edge).unwrap();
        let Curve3D::Line{start,end}=original.curve else{panic!("expected original rail")};
        let angle=real_rail_turn(source,edge);
        let expected=start.distance(end)*r*r*((angle/2.).tan()-angle/2.);
        loss+=expected;
        let f=b.faces.iter().find(|f| &f.id==face).unwrap();
        let Surface3D::ExtrudedSurface{profile:Curve3D::Arc{radius:actual,angles,..},displacement}=&f.surface else{panic!("missing true rolling support")};
        assert_eq!(*actual,*radius);
        assert!(((angles.max-angles.min)-angle).abs()<1e-12);
        assert!((displacement.length()-start.distance(end)).abs()<1e-9);
        assert!(!b.edges.iter().any(|e|&e.id==edge));
        assert!(result.evolution.deleted.iter().any(|e|e.entity==TopologyId::Edge(edge.clone())));
        assert!(result.evolution.created.iter().any(|e|e.entity==TopologyId::Face(face.clone())));
    }
    for original in &source.faces {
        assert!(b.faces.iter().any(|f|f.id==original.id));
    }
    assert!((measure(b).unwrap().volume-(measure(source).unwrap().volume-loss)).abs()<1e-8);
    assert!(crate::brep::v2::tessellate::tessellate(b,0.001).is_ok());
    // Independent native checkpoint faithfully restores the actual product.
    use crate::brep::v2::{command::KernelCommandV2 as Cmd, session::KernelSessionV2};
    let mut s=KernelSessionV2::new("rounded-product").unwrap();
    s.execute(Cmd::ImportBrep{archive:serde_json::to_string(b).unwrap()}).unwrap();
    let cold=KernelSessionV2::import_checkpoint_json("cold",&s.export_checkpoint_json().unwrap()).unwrap();
    let id=crate::brep::v2::command::EntityIdV2::from(&b.id);
    assert_eq!(cold.body(&id).unwrap(),b);
}

#[test]
fn four_disjoint_vertical_rails_keep_exact_circular_geometry_and_cold_topology(){
    for angle in [0_f64,30.] {
        let (sin,cos)=angle.to_radians().sin_cos();
        let placed=create_box(BodyId("four".into()),RigidPlacement::try_from(Plane{
            origin:Vec3::new(0.15,0.23,0.),
            x_axis:Vec3::new(cos,sin,0.),y_axis:Vec3::new(-sin,cos,0.),normal:Vec3::unit_z(),
        }).unwrap(),4.,3.,2.).unwrap();
        four_rails_oracle(&placed,0.2);
    }
}

#[test]
fn four_rails_after_real_scale1d_use_original_nonright_dihedral_geometry(){
    use crate::brep::v2::{command::{KernelCommandV2 as Cmd,EntityIdV2},session::KernelSessionV2};
    let (sin,cos)=30_f64.to_radians().sin_cos();
    let b=create_box(BodyId("skew".into()),RigidPlacement::try_from(Plane{
        origin:Vec3::new(0.15,0.23,0.),
        x_axis:Vec3::new(cos,sin,0.),y_axis:Vec3::new(-sin,cos,0.),normal:Vec3::unit_z(),
    }).unwrap(),4.,3.,2.).unwrap();
    let mut s=KernelSessionV2::new("scaled-rails").unwrap();
    s.execute(Cmd::ImportBrep{archive:serde_json::to_string(&b).unwrap()}).unwrap();
    let cmd:Cmd=serde_json::from_value(serde_json::json!({"type":"transform_batch",
        "targets":[{"kind":"entity","id":"skew"}],"transform":{"kind":"scale_axis",
        "world_pivot":{"x":0.15,"y":0.23,"z":0.},"world_axis":{"x":1.,"y":0.,"z":0.},"factor":1.25}})).unwrap();
    s.execute(cmd).unwrap();
    let part=s.body(&EntityIdV2("skew".into())).unwrap();
    let edges=four_normal_rails(part,0.2);
    assert!(edges.iter().any(|(e,_,_)|(real_rail_turn(part,e)-std::f64::consts::FRAC_PI_2).abs()>0.01));
    four_rails_oracle(part,0.2);
}
