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

#[test]
fn decimal_miter_preview_preserves_named_faces_and_cold_history() {
    use crate::brep::v2::{
        command::{EntityIdV2, KernelCommandV2 as Cmd, KernelOutputV2},
        session::KernelSessionV2,
    };
    let fixture: serde_json::Value = serde_json::from_str(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../corpus/failures/kernel/chamfer-star-miter-exact-rational-crossing.json",
    )))
    .unwrap();
    let commands: Vec<Cmd> = serde_json::from_value(fixture["commands"].clone()).unwrap();
    let [stock, command] = commands.as_slice() else {
        panic!("one actual box and one chamfer-star command required");
    };
    let mut session = KernelSessionV2::new("decimal-miter").unwrap();
    session.execute(stock.clone()).unwrap();
    let Cmd::ChamferEdgeStar {
        body,
        members,
        corner_face: Some(miter),
    } = command
    else {
        panic!("expected authored miter");
    };
    let id = EntityIdV2::from(body);
    let before = session.export_checkpoint_json().unwrap();
    let original = session.body(&id).unwrap().clone();
    let mut reversed = members.clone();
    reversed.reverse();
    let expected = chamfer_edge_star_miter(&original, &reversed, miter.clone(), 1e-9).unwrap();
    let KernelOutputV2::Preview { lease, .. } = session
        .execute(Cmd::Preview {
            owner: "decimal-miter-preview".into(),
            base_revision: session.revision(),
            edit: Box::new(command.clone()),
        })
        .unwrap()
        .output
    else {
        panic!("expected native preview");
    };
    assert_eq!(session.export_checkpoint_json().unwrap(), before);
    let preview = session.preview_entity(&lease, &id).unwrap().unwrap();
    assert_eq!(preview.body(), Some(&expected.body));
    let staged = preview.body().unwrap();
    assert_eq!(staged.faces.len(), original.faces.len() + members.len() + 1);
    for face in members.iter().map(|m| &m.new_face).chain([miter]) {
        assert!(staged.faces.iter().any(|f| &f.id == face));
    }
    let result = session.execute(Cmd::CommitPreview { lease }).unwrap();
    assert_eq!(result.revision, 2);
    let KernelOutputV2::Edited { change } = result.output else {
        panic!("expected one native edit");
    };
    assert_eq!(change.topology, expected.evolution);
    assert_eq!(session.body(&id).unwrap(), &expected.body);
    session.execute(Cmd::Undo {}).unwrap();
    assert_eq!(session.body(&id).unwrap(), &original);
    let mut cold = KernelSessionV2::import_checkpoint_json(
        "decimal-miter-cold",
        &session.export_checkpoint_json().unwrap(),
    )
    .unwrap();
    cold.execute(Cmd::Redo {}).unwrap();
    assert_eq!(cold.body(&id).unwrap(), &expected.body);

    // Exchange the exact same local topology and supports without involving
    // the fixture's unrelated oblique assembly placement serialization.
    let mut local = expected.body;
    local.placement = RigidPlacement::try_from(Plane::xy()).unwrap();
    for schema in [step_io::StepSchema::Ap214, step_io::StepSchema::Ap242] {
        let step = step_io::write_step(&local, schema).unwrap();
        assert!(step.contains("CLOSED_SHELL") && !step.contains("FACETED_BREP"));
        assert_eq!(step_io::read_step(&step).unwrap(), local);
    }
}

#[test]
fn segmented_bevel_preserves_every_named_patch_and_rail_descendant() {
    use crate::brep::v2::{
        command::{EntityIdV2, KernelCommandV2 as Cmd, KernelOutputV2},
        session::KernelSessionV2,
    };
    let fixture: serde_json::Value = serde_json::from_str(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../corpus/failures/kernel/chamfer-segmented-owned-collinear-rail.json",
    )))
    .unwrap();
    let commands: Vec<Cmd> = serde_json::from_value(fixture["commands"].clone()).unwrap();
    let [stock, command] = commands.as_slice() else {
        panic!("expected the actual imported segmented box and requested setback");
    };
    let Cmd::ChamferEdges { members } = command else {
        panic!("expected the original chamfer batch");
    };
    let id = EntityIdV2::from(&members[0].target.body);
    let mut session = KernelSessionV2::new("segmented-bevel").unwrap();
    session.execute(stock.clone()).unwrap();
    let original = session.body(&id).unwrap().clone();
    let checkpoint = session.export_checkpoint_json().unwrap();
    let inputs: Vec<_> = members.iter()
        .map(|m| (m.target.edge.clone(), m.distance, m.new_face.clone()))
        .collect();
    let t = 1e-9;
    let selected = inputs.iter().map(|m| m.0.clone()).collect();
    let mut mixed = inputs.clone();
    mixed[0].1 *= 0.5;
    assert!(segmented::detect(&original, &selected, &mixed, t).is_none());
    let partial_inputs = &inputs[..2];
    let partial_ids = partial_inputs.iter().map(|m| m.0.clone()).collect();
    assert!(segmented::detect(&original, &partial_ids, partial_inputs, t).is_none());
    let expected = chamfer_edges(&original, &inputs, t).unwrap();
    let mut permuted = inputs.clone();
    permuted.reverse();
    let actual = chamfer_edges(&original, &permuted, t).unwrap();
    assert_eq!(actual, expected);
    let out = &actual.body;
    let measured = measure(out).unwrap();
    assert!((measured.volume - (24. - 2. * 0.25f64.powi(2) / 2.)).abs() < t);
    assert!((measured.area - (52. - 2. * 0.25f64.powi(2) / 2.
        - 2. * 2. * 0.25 + 2. * 0.25 * 2f64.sqrt())).abs() < t);
    assert_eq!(out.faces.len(), original.faces.len() + inputs.len());
    assert_eq!(actual.evolution.split.len(), inputs.len());
    let eulers = out.vertices.len() + out.faces.len() - out.edges.len();
    assert_eq!(eulers, 2);
    let range = |e: &Edge| {
        let Curve3D::Line { start, end } = e.curve else { panic!("nonlinear bevel rail") };
        [start.z.min(end.z), start.z.max(end.z)]
    };
    let mut preceding: Option<BTreeSet<EdgeId>> = None;
    for (edge_id, _, face_id) in &inputs {
        let face = out.faces.iter().find(|f| &f.id == face_id).unwrap();
        let ring = out.loops.iter().find(|l| Some(&l.id) == face.outer_loop.as_ref()).unwrap();
        let bounds: BTreeSet<_> = ring.coedges.iter().map(|id| {
            let c = out.coedges.iter().find(|c| &c.id == id).unwrap();
            let twin = out.coedges.iter().find(|w| Some(&w.id) == c.twin.as_ref()).unwrap();
            assert_eq!(twin.twin.as_ref(), Some(&c.id));
            assert_ne!(c.orientation, twin.orientation);
            c.edge.clone()
        }).collect();
        assert_eq!(bounds.len(), 4);
        if let Some(previous) = preceding.replace(bounds.clone()) {
            assert_eq!(previous.intersection(&bounds).count(), 1);
        }
        let old = original.edges.iter().find(|e| &e.id == edge_id).unwrap();
        let split = actual.evolution.split.iter().find(|s| s.from.entity == TopologyId::Edge(edge_id.clone())).unwrap();
        assert_eq!(split.into.len(), 2);
        for r in &split.into {
            let TopologyId::Edge(id) = &r.entity else { panic!("non-edge descendant") };
            assert!(bounds.contains(id));
            let e = out.edges.iter().find(|e| &e.id == id).unwrap();
            assert_eq!(range(e), range(old));
        }
    }
    let KernelOutputV2::Preview { lease, .. } = session
        .execute(Cmd::Preview {
            owner: "segmented-bevel-preview".into(),
            base_revision: session.revision(),
            edit: Box::new(command.clone()),
        })
        .unwrap().output
    else {
        panic!("expected a native chamfer preview");
    };
    assert_eq!(session.export_checkpoint_json().unwrap(), checkpoint);
    assert_eq!(session.preview_entity(&lease, &id).unwrap().unwrap().body(), Some(out));
    let display = tessellate::tessellate(out, 0.002).unwrap();
    assert!(inputs.iter().all(|m| display.triangle_face_ids.contains(&m.2)));
    let receipt = session.execute(Cmd::CommitPreview { lease }).unwrap();
    assert_eq!(receipt.revision, 2);
    let KernelOutputV2::Edited { change } = receipt.output else {
        panic!("expected a native chamfer edit");
    };
    assert_eq!(change.topology, actual.evolution);
    session.execute(Cmd::Undo {}).unwrap();
    assert_eq!(session.body(&id).unwrap(), &original);
    let mut cold = KernelSessionV2::import_checkpoint_json(
        "segmented-bevel-cold", &session.export_checkpoint_json().unwrap(),
    ).unwrap();
    cold.execute(Cmd::Redo {}).unwrap();
    assert_eq!(cold.body(&id).unwrap(), out);
    for schema in [step_io::StepSchema::Ap214, step_io::StepSchema::Ap242] {
        let bytes = step_io::write_step(out, schema).unwrap();
        assert!(bytes.contains("CLOSED_SHELL") && !bytes.contains("FACETED_BREP"));
        assert_eq!(&step_io::read_step(&bytes).unwrap(), out);
    }
}

#[test]
fn slanted_bevel_preserves_authored_masters_and_repairs_only_the_cut_chart() {
    use crate::brep::v2::{
        command::{EntityIdV2, KernelCommandV2 as Cmd, KernelOutputV2},
        session::KernelSessionV2,
    };
    let files = [
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../corpus/failures/kernel/chamfer-slanted-extrusion-master-endpoint-roundoff.json",
        )),
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../corpus/failures/kernel/chamfer-slanted-extrusion-cut-chart-roundoff.json",
        )),
    ];
    for (i, bytes) in files.into_iter().enumerate() {
        let fixture: serde_json::Value = serde_json::from_str(bytes).unwrap();
        let commands: Vec<Cmd> = serde_json::from_value(fixture["commands"].clone()).unwrap();
        let [stock, bevel] = commands.as_slice() else { panic!("one extrusion and its actual bevel") };
        let Cmd::ChamferEdge { target, distance, new_face } = bevel else { panic!("expected native bevel") };
        let id = EntityIdV2::from(&target.body);
        let mut session = KernelSessionV2::new("slanted-analytic-bevel").unwrap();
        session.execute(stock.clone()).unwrap();
        let original = session.body(&id).unwrap().clone();
        let before = session.export_checkpoint_json().unwrap();
        if i == 1 {
            let chosen = original.edges.iter().find(|e| e.id == target.edge).unwrap();
            let Curve3D::Line { start, end } = chosen.curve else { panic!("selected rail must be analytic line") };
            let cut = bevel_plane(&original, &target.edge, *distance, 1e-9).unwrap();
            let former = Plane { x_axis: unit(end - start, "test").unwrap(), ..cut };
            assert!(RigidPlacement::try_from(former).is_err());
            assert!(RigidPlacement::try_from(cut).is_ok());
            assert_eq!(former.normal, cut.normal);
            assert_eq!(former.origin, cut.origin);
        }
        let KernelOutputV2::Preview { lease, .. } = session.execute(Cmd::Preview {
            owner: "slanted-bevel".into(), base_revision: session.revision(),
            edit: Box::new(bevel.clone()),
        }).unwrap().output else { panic!("expected real native preview") };
        assert_eq!(session.export_checkpoint_json().unwrap(), before);
        let preview = session.preview_entity(&lease, &id).unwrap().unwrap();
        let out = preview.body().unwrap().clone();
        let mut distinct_endpoint_preserved = false;
        for old in &original.edges {
            let Some(new) = out.edges.iter().find(|e| e.id == old.id) else { continue };
            let Curve3D::Line { start: a, end: z } = old.curve else { panic!("planar extrusion") };
            let Curve3D::Line { start: p, end: q } = new.curve else { panic!("planar bevel") };
            if new.start == old.start {
                assert_eq!(p, a);
            }
            if new.end == old.end {
                assert_eq!(q, z);
                let vertex = original.vertices.iter().find(|v| v.id == old.end).unwrap();
                distinct_endpoint_preserved |= vertex.position != z;
            }
        }
        if i == 0 {
            assert!(distinct_endpoint_preserved, "a retained master must not become a vertex chord");
        }
        let properties = measure(&out).unwrap();
        let expected = &fixture["expected"];
        assert!((properties.volume - expected["volume"].as_f64().unwrap()).abs() < 1e-8);
        assert!((properties.area - expected["area"].as_f64().unwrap()).abs() < 2e-8);
        assert!(properties.centroid.distance(serde_json::from_value(expected["centroid"].clone()).unwrap()) < 2e-8);
        let display = tessellate::tessellate(&out, 0.002).unwrap();
        assert!(display.triangle_face_ids.contains(new_face));
        let commit = session.execute(Cmd::CommitPreview { lease }).unwrap();
        assert_eq!(commit.revision, 2);
        assert_eq!(session.body(&id).unwrap(), &out);
        let checkpoint = session.export_checkpoint_json().unwrap();
        let mut cold = KernelSessionV2::import_checkpoint_json("slanted-bevel-cold", &checkpoint).unwrap();
        cold.execute(Cmd::Undo {}).unwrap();
        assert_eq!(cold.body(&id).unwrap(), &original);
        cold.execute(Cmd::Redo {}).unwrap();
        assert_eq!(cold.body(&id).unwrap(), &out);
    }
}

fn bevel_set(b:&BrepBodyV2, vertical:bool, distance:f64)->Vec<(EdgeId,f64,FaceId)> {
    b.edges.iter().filter(|e|matches!(e.curve,Curve3D::Line{start,end} if
        if vertical { (start.x-end.x).abs()<1e-10 && (start.y-end.y).abs()<1e-10 && (start.z-end.z).abs()>1e-9 }
        else { (start.z-2.).abs()<1e-10 && (end.z-2.).abs()<1e-10 }
    )).enumerate().map(|(i,e)|(e.id.clone(),distance,FaceId(format!("bevel-{i}")))).collect()
}

fn assert_bevel_set(source:&BrepBodyV2, members:&[(EdgeId,f64,FaceId)], expected:f64) -> BrepBodyV2 {
    let edited=chamfer_edges(source,members,1e-9).unwrap();
    let b=edited.body;
    assert_eq!(b.id,source.id);
    validate::validate(&b,1e-9).unwrap();
    assert!(matches!(b.shells.as_slice(),[s] if s.kind==ShellKind::Outer));
    assert!((measure(&b).unwrap().volume-expected).abs()<1e-8);
    assert!(source.faces.iter().all(|f|b.faces.iter().any(|g|g.id==f.id)));
    for (edge,_,face) in members{
        assert!(!b.edges.iter().any(|e|&e.id==edge));
        assert!(b.faces.iter().any(|f|&f.id==face && matches!(f.surface,Surface3D::Plane{..})));
    }
    assert_eq!(source.faces.len()+members.len(),b.faces.len());
    assert_eq!(edited.evolution.preserved.len()+edited.evolution.deleted.len(),topology_ids(source).len());
    assert_eq!(edited.evolution.preserved.len()+edited.evolution.created.len(),topology_ids(&b).len());
    // Real archived native B-Rep, rather than a triangulated shape.
    let command=crate::brep::v2::command::KernelCommandV2::ImportBrep{archive:serde_json::to_string(&b).unwrap()};
    let mut session=crate::brep::v2::session::KernelSessionV2::new("bevel-cold").unwrap();
    session.execute(command).unwrap();
    let file=session.export_checkpoint_json().unwrap();
    let cold=crate::brep::v2::session::KernelSessionV2::import_checkpoint_json("bevel-reopened",&file).unwrap();
    assert_eq!(file,cold.export_checkpoint_json().unwrap());
    assert_eq!(cold.body(&crate::brep::v2::command::EntityIdV2(b.id.0.clone())).unwrap(),&b);
    b
}

#[test]
fn chamfer_four_original_vertical_and_top_rim_rails() {
    let r=0.2;
    for angle in [0.,30_f64.to_radians()]{
        let (s,c)=angle.sin_cos();
        let mut b=cuboid();
        b.placement=RigidPlacement::try_from(Plane{
            origin:Vec3::new(0.15,0.23,0.),x_axis:Vec3::new(c,s,0.),y_axis:Vec3::new(-s,c,0.),normal:Vec3::unit_z()
        }).unwrap();
        let vertical=bevel_set(&b,true,r);
        assert_eq!(vertical.len(),4);
        assert_bevel_set(&b,&vertical,24.-4.*0.5*r*r*2.);
        let top=bevel_set(&b,false,r);
        assert_eq!(top.len(),4);
        assert_bevel_set(&b,&top,24.-7.*r*r+4.*r*r*r/3.);
    }
}

#[test]
fn chamfer_four_vertical_rails_after_real_rotated_scale1d() {
    use crate::brep::v2::{session::KernelSessionV2,command::{KernelCommandV2,EntityIdV2}};
    let mut b=cuboid();
    let(s,c)=30_f64.to_radians().sin_cos();
    b.placement=RigidPlacement::try_from(Plane{
        origin:Vec3::new(0.15,0.23,0.),x_axis:Vec3::new(c,s,0.),y_axis:Vec3::new(-s,c,0.),normal:Vec3::unit_z()
    }).unwrap();
    let mut live=KernelSessionV2::new("scale-skew-bevel").unwrap();
    live.execute(KernelCommandV2::ImportBrep{archive:serde_json::to_string(&b).unwrap()}).unwrap();
    live.execute(serde_json::from_value(serde_json::json!({
        "type":"transform_batch","targets":[{"kind":"entity","id":"b"}],
        "transform":{"kind":"scale_axis","world_pivot":{"x":0.15,"y":0.23,"z":0.},"world_axis":{"x":1.,"y":0.,"z":0.},"factor":1.25}
    })).unwrap()).unwrap();
    let b=live.body(&EntityIdV2("b".into())).unwrap();
    let r=0.2;
    let vertical=bevel_set(b,true,r);
    assert_eq!(vertical.len(),4);
    let mut removed=0.;
    for (id,_,_) in &vertical{
        let e=b.edges.iter().find(|e|&e.id==id).unwrap();
        let Curve3D::Line{start,end}=e.curve else{unreachable!()};
        let owners=b.faces.iter().filter(|f|f.outer_loop.iter().filter_map(|l|b.loops.iter().find(|r|&r.id==l)).any(|l|l.coedges.iter().any(|c|b.coedges.iter().any(|u| &u.id==c&&u.edge==*id)))).map(|f|match f.surface{Surface3D::Plane{frame}=>frame.normal,_=>panic!("planar support required")}).collect::<Vec<_>>();
        assert_eq!(owners.len(),2);
        assert!(owners[0].dot(owners[1]).abs()>1e-3,"fixture really has non-orthogonal supports");
        removed+=0.5*r*r*owners[0].cross(owners[1]).length()*start.distance(end);
    }
    let expected=measure(b).unwrap().volume-removed;
    assert_bevel_set(b,&vertical,expected);
}

#[test]
fn unequal_star_noncartesian_corner_retains_three_exact_trimmed_masters() {
    use crate::brep::v2::{
        command::{EntityIdV2, KernelCommandV2 as Cmd, KernelOutputV2},
        projection::Dyadic as D,
        session::KernelSessionV2,
        tessellate,
    };
    fn fixed_point(v: Vec3) -> [f64; 3] {
        [v.x, v.y, v.z]
    }
    for fixture in [
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../corpus/failures/kernel/chamfer-star-unequal-nonrepresentable-corner-6.json",
        )),
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../corpus/failures/kernel/chamfer-star-unequal-nonrepresentable-corner-7.json",
        )),
    ] {
        let record: serde_json::Value = serde_json::from_str(fixture).unwrap();
        let commands: Vec<Cmd> = serde_json::from_value(record["commands"].clone()).unwrap();
        let [stock, chamfer] = commands.as_slice() else {
            panic!("expected the original box and preserved three-rail operation");
        };
        let Cmd::ChamferEdgeStar { body, members, corner_face: None } = chamfer else {
            panic!("expected the original unequal rail star");
        };
        let mut session = KernelSessionV2::new("unequal-star").unwrap();
        session.execute(stock.clone()).unwrap();
        let id = EntityIdV2::from(body);
        let original = session.body(&id).unwrap().clone();
        let before = session.export_checkpoint_json().unwrap();
        let KernelOutputV2::Preview { lease, .. } = session.execute(Cmd::Preview {
            owner: "unequal-star-preview".into(),
            base_revision: session.revision(),
            edit: Box::new(chamfer.clone()),
        }).unwrap().output else {
            panic!("expected native star preview");
        };
        assert_eq!(session.export_checkpoint_json().unwrap(), before);
        let expected_body = session.preview_entity(&lease, &id).unwrap().unwrap()
            .body().unwrap().clone();
        eprintln!(
            "TOMO3D_UNEQUAL_STAR {} {}",
            record["baseline"]["index"],
            serde_json::to_string(&expected_body).unwrap()
        );
        assert_eq!((expected_body.vertices.len(), expected_body.edges.len(), expected_body.faces.len()),
                   (14, 21, 9));
        assert_eq!(expected_body.placement, original.placement);
        for m in members {
            assert!(expected_body.faces.iter().any(|f| f.id == m.new_face));
            assert!(!expected_body.edges.iter().any(|e| e.id == m.edge));
        }
        let trimmed: Vec<_> = expected_body.edges.iter().filter(|e| {
            e.domain != (ParameterRange { min: 0., max: 1. })
        }).collect();
        assert_eq!(trimmed.len(), 3);
        let [joint] = [&trimmed[0].start, &trimmed[0].end].into_iter()
            .filter(|v| trimmed[1..].iter().all(|e| &e.start == *v || &e.end == *v))
            .collect::<Vec<_>>()[..] else {
            panic!("three real edge domains must share one exact triple point");
        };
        // Independent integer Cramer's-rule oracle in units of 2^-57 m.
        // e3=X: y+z=a, e0=Y: x+z=b, e9=Z: x+y=c, so D=2.
        let scale = 2_f64.powi(57);
        let ticks = |name: &str| {
            let x = members.iter().find(|m| m.edge.0 == name).unwrap().setback * scale;
            assert_eq!(x.fract(), 0.);
            x as i128
        };
        let (a, b, c) = (ticks("e3"), ticks("e0"), ticks("e9"));
        let exact = [b + c - a, a + c - b, a + b - c].map(|n| {
            assert_eq!(n % 2, 0);
            n / 2
        });
        let rounded = expected_body.vertices.iter().find(|v| &v.id == joint).unwrap().position;
        assert_ne!((rounded.x * scale) as i128, exact[0]);
        for e in trimmed {
            let Curve3D::Line { start, end } = e.curve else { panic!("not an analytic line"); };
            let u = if &e.start == joint { e.domain.min } else { e.domain.max };
            let u = D::from_f64(u).unwrap();
            for (k, (p, z)) in fixed_point(start).into_iter().zip(fixed_point(end)).enumerate() {
                let p = D::from_f64(p).unwrap();
                let z = D::from_f64(z).unwrap();
                let x = p.add(z.sub(p).unwrap().mul(u).unwrap()).unwrap();
                let n = x.mul(D::from_f64(scale).unwrap()).unwrap();
                assert!(n.exponent() >= 0);
                assert_eq!(n.significand << n.exponent() as u32, exact[k]);
            }
            let samples = tessellate::tessellate_edge(e, 1e-3).unwrap();
            assert_eq!(samples.len(), 2);
            assert!(samples.iter().any(|p| p.distance(rounded) <= f64::EPSILON));
        }
        let display = tessellate::tessellate(&expected_body, 1e-3).unwrap();
        assert!(!display.mesh.indices.is_empty());
        assert_eq!(
            display.triangle_face_ids.iter().collect::<BTreeSet<_>>(),
            expected_body.faces.iter().map(|f| &f.id).collect(),
        );
        assert_eq!(
            display.edge_segment_ids.iter().collect::<BTreeSet<_>>(),
            expected_body.edges.iter().map(|e| &e.id).collect(),
        );
        let mass = measure(&expected_body).unwrap();
        let truth = &record["expected"];
        assert!((mass.volume - truth["volume"].as_f64().unwrap()).abs() < 2e-8);
        assert!((mass.area - truth["area"].as_f64().unwrap()).abs() < 2e-8);
        let want: Vec3 = serde_json::from_value(truth["centroid"].clone()).unwrap();
        assert!(mass.centroid.distance(want) < 2e-8);

        session.execute(Cmd::CommitPreview { lease }).unwrap();
        assert_eq!(session.body(&id).unwrap(), &expected_body);
        session.execute(Cmd::Undo {}).unwrap();
        assert_eq!(session.body(&id).unwrap(), &original);
        let mut cold = KernelSessionV2::import_checkpoint_json(
            "unequal-star-cold", &session.export_checkpoint_json().unwrap(),
        ).unwrap();
        cold.execute(Cmd::Redo {}).unwrap();
        assert_eq!(cold.body(&id).unwrap(), &expected_body);
        let mut moved = expected_body.clone();
        let mut frame = moved.placement.frame();
        let displacement = frame.origin * -0.5;
        frame.origin = frame.origin + displacement;
        moved.placement = RigidPlacement::try_from(frame).unwrap();
        cold.execute(Cmd::Move {
            body: body.clone(),
            world_displacement: displacement,
        }).unwrap();
        assert_eq!(cold.body(&id).unwrap(), &moved);
    }
}
