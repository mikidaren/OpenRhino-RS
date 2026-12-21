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
fn chamfer_keeps_one_closed_shell_and_accounts_for_every_handle() {
    let mut b = cuboid();
    b.placement = RigidPlacement::try_from(Plane {
        origin: Vec3::new(12345., -128., 27.),
        x_axis: Vec3::unit_y(),
        y_axis: Vec3::unit_z(),
        normal: Vec3::unit_x(),
    })
    .unwrap();
    let face = FaceId("new-bevel".into());
    let id = at_origin(&b);
    let edit = chamfer_edge(&b, id, 0.5, face.clone(), T).unwrap();
    let a = &edit.body;
    assert_eq!(
        (a.vertices.len(), a.edges.len(), a.faces.len()),
        (10, 15, 7)
    );
    validate::validate(a, T).unwrap();
    assert!((measure(a).unwrap().volume - 23.75).abs() < T);
    assert_eq!(a.placement, b.placement);
    let e = edit.evolution;
    assert!(e
        .deleted
        .iter()
        .any(|r| r.entity == TopologyId::Edge(id.clone())));
    assert!(e
        .created
        .iter()
        .any(|r| r.entity == TopologyId::Face(face.clone())));
    assert_eq!(e.deleted.len() + e.preserved.len(), topology_ids(&b).len());
    assert_eq!(e.created.len() + e.preserved.len(), topology_ids(a).len());
    assert!(a
        .faces
        .iter()
        .all(|f| matches!(f.surface, Surface3D::Plane { .. })));
    assert_eq!(
        a.vertices
            .iter()
            .filter(|v| v.position.x + v.position.y == 0.5)
            .count(),
        4
    );
}
#[test]
fn chamfer_correctly_cuts_a_triangular_prism_not_an_object_kind() {
    let pts = [[0., 0.], [4., 0.], [0., 4.]];
    let b = create_extrude_profile(
        BodyId("triangle".into()),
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
    let a = chamfer_edge(&b, at_origin(&b), 0.5, FaceId("bevel".into()), T)
        .unwrap()
        .body;
    assert_eq!(a.faces.len(), 6);
    assert!((measure(&a).unwrap().volume - 15.75).abs() < T);
}
#[test]
fn chamfer_rejects_bad_handle_radius_id_and_other_corners_without_mutation() {
    let b = cuboid();
    let original = b.clone();
    let id = at_origin(&b);
    let f = FaceId("bevel".into());
    for w in [-1., 0., f64::NAN, 3., 3.5, 12.] {
        assert!(chamfer_edge(&b, id, w, f.clone(), T).is_err(), "{w}");
    }
    assert!(matches!(
        chamfer_edge(&b, &EdgeId("missing".into()), 0.5, f, T),
        Err(BrepV2Error::MissingReference(_))
    ));
    assert!(matches!(
        chamfer_edge(&b, id, 0.5, b.faces[0].id.clone(), T),
        Err(BrepV2Error::DuplicateId(_))
    ));
    assert_eq!(b, original);
}

#[test]
fn chamfer_true_step_roundtrip_preserves_all_edge_directions_in_both_schemas() {
    let b = cuboid();
    for edge in &b.edges {
        let Curve3D::Line { start, end } = edge.curve else {
            panic!("test box is linear")
        };
        let expected = 24. - start.distance(end) * 0.5 * 0.5 * 0.5;
        let a = chamfer_edge(&b, &edge.id, 0.5, FaceId("bevel".into()), T)
            .unwrap()
            .body;
        for s in [step_io::StepSchema::Ap214, step_io::StepSchema::Ap242] {
            let bytes = step_io::write_step(&a, s).unwrap_or_else(|e| panic!("{}: {e}", edge.id.0));
            assert!(bytes.contains("ADVANCED_FACE"));
            assert!(!bytes.contains("TRIANGULATED_FACE_SET"));
            let r = step_io::read_step(&bytes).unwrap();
            assert_eq!(r, a);
            assert!((measure(&r).unwrap().volume - expected).abs() < T);
        }
    }
}

#[test]
fn circular_chamfer_both_disk_senses_are_exact_frusta_with_real_step() {
    use crate::brep::v2::{
        primitives::create_cylinder,
        step_io::{read_step, write_step, StepSchema::*},
    };
    let b = create_cylinder(
        BodyId("pillar".into()),
        RigidPlacement::try_from(Plane::xy()).unwrap(),
        2.,
        6.,
    )
    .unwrap();
    for edge in &b.edges {
        let Curve3D::Circle { frame, .. } = edge.curve else {
            continue;
        };
        let target = FaceId("bevel".into());
        let edited = chamfer_edge(&b, &edge.id, 0.5, target.clone(), T)
            .unwrap_or_else(|e| panic!("z={} construct: {e}", frame.origin.z));
        let a = edited.body;
        validate::validate(&a, T).unwrap();
        assert!(matches!(
            a.faces.iter().find(|f| f.id == target).unwrap().surface,
            Surface3D::Cone { .. }
        ));
        let p = measure(&a).unwrap();
        let expected =
            std::f64::consts::PI * (22. + 0.5 * (1.5f64.powi(2) + 1.5 * 2. + 2f64.powi(2)) / 3.);
        assert!((p.volume - expected).abs() < 1e-10);
        assert_eq!(
            edited.evolution.deleted.len() + edited.evolution.preserved.len(),
            topology_ids(&b).len()
        );
        for schema in [Ap214, Ap242] {
            let bytes =
                write_step(&a, schema).unwrap_or_else(|e| panic!("z={} STEP: {e}", frame.origin.z));
            assert!(
                bytes.contains("CONICAL_SURFACE")
                    && bytes.contains("CYLINDRICAL_SURFACE")
                    && !bytes.contains("FACETED_BREP")
            );
            assert_eq!(read_step(&bytes).unwrap(), a);
        }
        let display = tessellate::tessellate(&a, 1e-3).unwrap();
        assert_eq!(
            display
                .triangle_face_ids
                .into_iter()
                .collect::<BTreeSet<_>>(),
            a.faces.iter().map(|f| f.id.clone()).collect()
        );
    }
}

#[test]
fn ring_chamfer_rejects_collapsed_disk_nonadjacent_sphere_and_corrupt_conical_trim() {
    let b = primitives::create_cylinder(
        BodyId("s".into()),
        RigidPlacement::try_from(Plane::xy()).unwrap(),
        2.,
        4.,
    )
    .unwrap();
    let e = &b
        .edges
        .iter()
        .find(|e| matches!(e.curve, Curve3D::Circle { .. }))
        .unwrap()
        .id;
    for d in [2., 2.5, 4., f64::INFINITY] {
        assert!(chamfer_edge(&b, e, d, FaceId("bevel".into()), T).is_err());
    }
    let mut b2 = chamfer_edge(&b, e, 0.5, FaceId("bevel".into()), T)
        .unwrap()
        .body;
    let cone = b2
        .faces
        .iter_mut()
        .find(|f| matches!(f.surface, Surface3D::Cone { .. }))
        .unwrap();
    if let Surface3D::Cone { semi_angle, .. } = &mut cone.surface {
        *semi_angle *= 0.9;
    }
    assert!(validate::validate(&b2, T).is_err());
    let sphere = primitives::create_sphere(
        BodyId("sphere".into()),
        RigidPlacement::try_from(Plane::xy()).unwrap(),
        2.,
    )
    .unwrap();
    assert!(matches!(
        chamfer_edge(
            &sphere,
            &sphere.edges[0].id,
            0.5,
            FaceId("unused".into()),
            T
        ),
        Err(BrepV2Error::UnsupportedGeometry { .. })
    ));
}

#[test]
fn independent_rim_edits_compose_and_reject_thin_remaining_wall() {
    use crate::brep::v2::step_io::{read_step, write_step, StepSchema};
    let b = primitives::create_cylinder(
        BodyId("pier".into()),
        RigidPlacement::try_from(Plane::xy()).unwrap(),
        2.,
        6.,
    )
    .unwrap();
    let rims = b
        .edges
        .iter()
        .filter(|e| matches!(e.curve, Curve3D::Circle { .. }))
        .map(|e| e.id.clone())
        .collect::<Vec<_>>();
    let first = chamfer_edge(&b, &rims[1], 0.5, FaceId("top".into()), T)
        .unwrap()
        .body;
    let double = chamfer_edge(&first, &rims[0], 0.25, FaceId("base".into()), T)
        .unwrap()
        .body;
    assert_eq!(
        double
            .faces
            .iter()
            .filter(|f| matches!(f.surface, Surface3D::Cone { .. }))
            .count(),
        2
    );
    let removed = |d: f64| std::f64::consts::PI * (2. * d * d - d * d * d / 3.);
    assert!(
        (measure(&double).unwrap().volume
            - (24. * std::f64::consts::PI - removed(0.5) - removed(0.25)))
        .abs()
            < T
    );
    for schema in [StepSchema::Ap214, StepSchema::Ap242] {
        assert_eq!(
            read_step(&write_step(&double, schema).unwrap()).unwrap(),
            double
        );
    }
    let squat = primitives::create_cylinder(
        BodyId("short".into()),
        RigidPlacement::try_from(Plane::xy()).unwrap(),
        3.,
        1.,
    )
    .unwrap();
    let rims = squat
        .edges
        .iter()
        .filter(|e| matches!(e.curve, Curve3D::Circle { .. }))
        .map(|e| e.id.clone())
        .collect::<Vec<_>>();
    let first = chamfer_edge(&squat, &rims[0], 0.5, FaceId("base".into()), T)
        .unwrap()
        .body;
    assert!(matches!(
        chamfer_edge(&first, &rims[1], 0.5, FaceId("top".into()), T),
        Err(BrepV2Error::UnsupportedGeometry { .. })
    ));
}

#[test]
fn metric_5mm_rim_setbacks_retain_both_analytic_supports_and_reject_lost_precision() {
    use step_io::{read_step, write_step, StepSchema::*};
    for (r, h) in [(2., 5.), (0.3, 2.7)] {
        let b = primitives::create_cylinder(
            BodyId("metric".into()),
            RigidPlacement::try_from(Plane::xy()).unwrap(),
            r,
            h,
        )
        .unwrap();
        for e in &b.edges {
            let Curve3D::Circle { frame, .. } = e.curve else {
                continue;
            };
            let d = 0.005;
            let a = chamfer_edge(&b, &e.id, d, FaceId("5mm".into()), 1e-9)
                .unwrap_or_else(|e| panic!("r={r}, h={h}, z={}: {e}", frame.origin.z))
                .body;
            let mut reordered = a.clone();
            reordered.faces.reverse();
            reordered.shells[0].faces.reverse();
            validate::validate(&reordered, 1e-9).unwrap();
            assert_eq!(
                measure::measure(&reordered).unwrap(),
                measure::measure(&a).unwrap()
            );
            let v = std::f64::consts::PI * (r * r * h - d * d * (r - d / 3.));
            assert!((measure::measure(&a).unwrap().volume - v).abs() < 1e-11);
            assert_eq!(
                a.faces
                    .iter()
                    .filter(|f| matches!(f.surface, Surface3D::Cone { .. }))
                    .count(),
                1
            );
            for s in [Ap214, Ap242] {
                let out = write_step(&a, s).unwrap();
                assert_eq!(read_step(&out).unwrap(), a);
            }
        }
    }
    let b = primitives::create_cylinder(
        BodyId("survey".into()),
        RigidPlacement::try_from(Plane::xy()).unwrap(),
        2.,
        1e12,
    )
    .unwrap();
    let e = b
        .edges
        .iter()
        .find(|e| matches!(e.curve,Curve3D::Circle{frame,..} if frame.origin.z>0.))
        .unwrap();
    assert!(matches!(
        chamfer_edge(&b, &e.id, 0.005, FaceId("5mm".into()), 1e-9),
        Err(BrepV2Error::UnsupportedGeometry { .. })
            | Err(BrepV2Error::UnsupportedDegeneracy { .. })
    ));
}
#[test]
fn h3_actual_original_three_rail_star() {
    let b = crate::brep::v2::primitives::create_box(
        BodyId("star".into()),
        RigidPlacement::try_from(Plane::xy()).unwrap(),
        4.,
        3.,
        2.,
    )
    .unwrap();
    let rails:Vec<_>=b.edges.iter().filter(|e|matches!(e.curve,Curve3D::Line{start,end} if start==Vec3::zero()||end==Vec3::zero())).collect();
    assert_eq!(rails.len(), 3);
    for (n, setbacks, expected) in [
        ("unequal", [0.5, 0.375, 0.25], 48033. / 2048.),
        ("equal", [0.5; 3], 735. / 32.),
    ] {
        let members = rails
            .iter()
            .enumerate()
            .map(|(i, e)| {
                let Curve3D::Line { start, end } = e.curve else {
                    panic!()
                };
                let v = end - start;
                let k = if v.z != 0. {
                    0
                } else if v.y != 0. {
                    1
                } else {
                    2
                };
                ChamferStarMemberV2 {
                    edge: e.id.clone(),
                    setback: setbacks[k],
                    new_face: FaceId(format!("{n}-{i}")),
                }
            })
            .collect::<Vec<_>>();
        let r = chamfer_edge_star(&b, &members, 1e-9).unwrap();
        let m = crate::brep::v2::measure::measure(&r.body).unwrap();
        assert!((m.volume - expected).abs() < 1e-9, "{n}: {}", m.volume);
        for schema in [
            crate::brep::v2::step_io::StepSchema::Ap214,
            crate::brep::v2::step_io::StepSchema::Ap242,
        ] {
            let x = crate::brep::v2::step_io::write_step(&r.body, schema).unwrap();
            assert_eq!(crate::brep::v2::step_io::read_step(&x).unwrap(), r.body);
        }
    }
}
#[test]
fn h3_nonbox_star_and_explicit_triangular_miter() {
    let pts = [[0., 0.], [4., 0.], [0., 4.]];
    let b = create_extrude_profile(
        BodyId("nonbox-star".into()),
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
    let make = |b: &BrepBodyV2| {
        b.edges.iter().filter(|e|matches!(e.curve,Curve3D::Line{start,end}if start==Vec3::zero()||end==Vec3::zero())).enumerate().map(|(i,e)|ChamferStarMemberV2{edge:e.id.clone(),setback:0.5,new_face:FaceId(format!("star-{i}"))}).collect::<Vec<_>>()
    };
    let r = chamfer_edge_star(&b, &make(&b), T).unwrap();
    assert!((measure(&r.body).unwrap().volume - 1429. / 96.).abs() < T);
    let b = cuboid();
    let r = chamfer_edge_star_miter(&b, &make(&b), FaceId("miter".into()), T).unwrap();
    assert!((measure(&r.body).unwrap().volume - 551. / 24.).abs() < T);
    for schema in [
        crate::brep::v2::step_io::StepSchema::Ap214,
        crate::brep::v2::step_io::StepSchema::Ap242,
    ] {
        let x = crate::brep::v2::step_io::write_step(&r.body, schema).unwrap();
        let b = crate::brep::v2::step_io::read_step(&x).unwrap();
        assert_eq!(b, r.body);
    }
}
