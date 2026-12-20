use super::*;
use crate::brep::v2::command::{EntityIdV2, KernelCommandV2, KernelOutputV2};
use crate::brep::v2::session::KernelSessionV2;
use serde_json::json;
use tomo_geom::Plane;

#[test]
fn wave_b_empty_or_duplicate_topology_selection_does_not_publish_history() {
    let mut session = KernelSessionV2::new("wave-b-no-partial-selection").unwrap();
    let body = BodyId("beam".into());
    let id = EntityIdV2::from(&body);
    session
        .execute(KernelCommandV2::Box {
            id: body.clone(),
            placement: RigidPlacement::try_from(Plane::xy()).unwrap(),
            width: 6.,
            depth: 4.,
            height: 3.,
        })
        .unwrap();
    session
        .execute(KernelCommandV2::Copy {
            body: body.clone(),
            new_body: BodyId("retained-redo".into()),
        })
        .unwrap();
    session.execute(KernelCommandV2::Undo {}).unwrap();
    let solid = session.body(&id).unwrap().clone();
    let edge = solid.edges[0].id.clone();
    let face = solid.faces[0].id.clone();
    let revision = session.revision();
    let archive = session.export_checkpoint_json().unwrap();
    let candidates = [
        json!({"type":"fillet_edge_chain","body":body,"edges":[],"radius":0.25,"new_face":"new-round"}),
        json!({"type":"fillet_edge_chain","body":body,"edges":[edge,edge],"radius":0.25,"new_face":"new-round"}),
        json!({"type":"shell_with_openings","body":body,"opening_faces":[],"inward_thickness":0.25}),
        json!({"type":"shell_with_openings","body":body,"opening_faces":[face,face],"inward_thickness":0.25}),
    ];
    for wire in candidates {
        let command: KernelCommandV2 = serde_json::from_value(wire.clone()).unwrap();
        assert!(command.is_mutating());
        assert_eq!(serde_json::to_value(&command).unwrap(), wire);
        assert!(session.execute_at(revision, command).is_err());
        assert_eq!(session.revision(), revision);
        assert_eq!(session.body(&id).unwrap(), &solid);
        assert_eq!(session.export_checkpoint_json().unwrap(), archive);
        assert_eq!(session.history_depths(), (1, 1));
    }
    let redo = session.execute(KernelCommandV2::Redo {}).unwrap();
    assert!(matches!(redo.output, KernelOutputV2::Edited { .. }));
    assert!(session
        .entity(&EntityIdV2("retained-redo".into()))
        .is_some());
}

#[test]
fn wave_b_mixed_surface_cut_owns_four_open_outputs_in_one_replayable_edit() {
    use crate::brep::v2::{
        command::FaceTargetV2,
        sweep_extrude::{create_loft, create_planar_srf, PlanarProfile, ProfileSegment},
    };
    use crate::{ControlPoint, NurbsCurve};
    use tomo_geom::Vec3;

    let id = |s: &str| BodyId(s.into());
    let p = |i: usize, j: usize| {
        Vec3::new(
            4. * i as f64,
            4. * j as f64,
            [2., 7., 10.][i] + (1. + i as f64) * [0., 3., 1.][j],
        )
    };
    let stations = [0, 1, 2].map(|j| {
        let points = (0..3)
            .map(|i| {
                let xyz = if j == 1 {
                    (p(i, 0) + p(i, 1) * 2. + p(i, 2)) * 0.25
                } else {
                    p(i, j)
                };
                ControlPoint::new(xyz, [1., 0.5, 1.][i])
            })
            .collect();
        NurbsCurve::new(2, vec![0., 0., 0., 1., 1., 1.], points, false).unwrap()
    });
    let loft = create_loft(id("loft-input"), &stations, 1e-9).unwrap();
    let quad = [[0., 0.], [8., 0.], [8., 16.], [0., 16.]];
    let plane = create_planar_srf(
        id("plane-input"),
        &PlanarProfile {
            frame: Plane {
                origin: Vec3::new(0., 2., 0.),
                x_axis: Vec3::unit_x(),
                y_axis: Vec3::unit_z(),
                normal: -Vec3::unit_y(),
            },
            outer: (0..4)
                .map(|i| ProfileSegment::Line {
                    start: quad[i],
                    end: quad[(i + 1) % 4],
                })
                .collect(),
            holes: vec![],
        },
        1e-9,
    )
    .unwrap();

    let mut session = KernelSessionV2::new("wave-b-mixed-original").unwrap();
    session
        .import_bodies_atomic_at(0, vec![loft.clone(), plane.clone()])
        .unwrap();
    let outputs = [["roof-low", "roof-high"], ["plane-low", "plane-high"]].map(|v| v.map(id));
    let cmd = KernelCommandV2::SplitMixedSurfaces {
        patch: FaceTargetV2 {
            body: loft.id.clone(),
            face: loft.faces[0].id.clone(),
        },
        plane: FaceTargetV2 {
            body: plane.id.clone(),
            face: plane.faces[0].id.clone(),
        },
        outputs: outputs.clone(),
    };
    let wire = serde_json::to_vec(&cmd).unwrap();
    let rebuilt: KernelCommandV2 = serde_json::from_slice(&wire).unwrap();
    assert_eq!(cmd, rebuilt);
    assert!(rebuilt.is_mutating());
    let applied = session.execute_at(1, rebuilt).unwrap();
    let KernelOutputV2::Edited { change } = applied.output else {
        panic!("transverse cut returned no edit");
    };
    assert_eq!((change.removed.len(), change.upserted.len()), (2, 4));
    assert!(!change.topology.split.is_empty());
    assert_eq!(session.history_depths(), (2, 0));
    let actual: Vec<_> = outputs
        .iter()
        .flatten()
        .map(|id| session.body(&EntityIdV2::from(id)).unwrap().clone())
        .collect();
    assert!(actual.iter().all(|b| b.shells[0].kind == ShellKind::Open));
    session.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(session.body(&EntityIdV2::from(&loft.id)).unwrap(), &loft);
    assert_eq!(session.body(&EntityIdV2::from(&plane.id)).unwrap(), &plane);
    let checkpoint = session.export_checkpoint_json().unwrap();
    let mut cold =
        KernelSessionV2::import_checkpoint_json("wave-b-mixed-cold", &checkpoint).unwrap();
    assert_eq!(cold.export_checkpoint_json().unwrap(), checkpoint);
    cold.execute(KernelCommandV2::Redo {}).unwrap();
    for expected in actual {
        assert_eq!(
            cold.body(&EntityIdV2::from(&expected.id)).unwrap(),
            &expected
        );
    }
}

#[test]
fn wave_b_variable_edge_command_replays_the_exact_closed_body_and_rejects_bad_law() {
    assert_variable_edge_cold_replay(0.5, 1., Plane::xy());
}

#[test]
fn wave_b_variable_edge_command_cold_replays_a_rotated_descending_round() {
    assert_variable_edge_cold_replay(
        1.,
        0.5,
        Plane {
            origin: tomo_geom::Vec3::new(10., -3., 4.),
            x_axis: tomo_geom::Vec3::unit_y(),
            y_axis: tomo_geom::Vec3::unit_z(),
            normal: tomo_geom::Vec3::unit_x(),
        },
    );
}

fn assert_variable_edge_cold_replay(start_radius: f64, end_radius: f64, frame: Plane) {
    use crate::brep::v2::{
        command::EdgeTargetV2,
        session::KernelSessionErrorV2,
        step_io::{read_step, write_step, StepSchema},
    };
    let placement = RigidPlacement::try_from(frame).unwrap();
    let body = BodyId("variable-beam".into());
    let id = EntityIdV2::from(&body);
    let mut session = KernelSessionV2::new("wave-b-variable-session").unwrap();
    session
        .execute(KernelCommandV2::Box {
            id: body.clone(),
            placement,
            width: 4.,
            depth: 3.,
            height: 2.,
        })
        .unwrap();
    let original = session.body(&id).unwrap().clone();
    let edge = original
        .edges
        .iter()
        .find(|e| {
            matches!(e.curve,
        Curve3D::Line { start, end } if
        (start.x, start.y, end.x, end.y) == (0.,0.,0.,0.))
        })
        .unwrap()
        .id
        .clone();
    let target = EdgeTargetV2 { body, edge };
    let new_face = FaceId("closed-variable-round".into());
    let wire = json!({
        "type":"variable_fillet_edge", "target":target,
        "start_radius":start_radius, "end_radius":end_radius, "new_face":new_face
    });
    let good: KernelCommandV2 = serde_json::from_value(wire.clone()).unwrap();
    assert!(good.is_mutating());
    assert_eq!(serde_json::to_value(&good).unwrap(), wire);
    let mut bad_wire = wire.clone();
    bad_wire["end_radius"] = json!(300.);
    let before = session.export_checkpoint_json().unwrap();
    assert!(session
        .execute_at(1, serde_json::from_value(bad_wire).unwrap())
        .is_err());
    assert_eq!(session.export_checkpoint_json().unwrap(), before);
    let out = session.execute_at(1, good).unwrap();
    let KernelOutputV2::Edited { change } = out.output else {
        panic!("missing closed edit");
    };
    assert!(!change.topology.split.is_empty() || !change.topology.created.is_empty());
    let result = session.body(&id).unwrap().clone();
    assert_eq!(result.placement, placement);
    assert_eq!(result.shells[0].kind, ShellKind::Outer);
    assert!(result
        .faces
        .iter()
        .any(|f| f.id == new_face && matches!(f.surface, Surface3D::NurbsSurface { .. })));
    for schema in [StepSchema::Ap214, StepSchema::Ap242] {
        let step = write_step(&result, schema).unwrap();
        assert_eq!(read_step(&step).unwrap(), result);
    }
    session.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(session.body(&id).unwrap(), &original);
    let archive = session.export_checkpoint_json().unwrap();
    let mut cold =
        KernelSessionV2::import_checkpoint_json("wave-b-variable-cold", &archive).unwrap();
    assert_eq!(cold.body(&id).unwrap(), &original);
    assert_eq!(cold.export_checkpoint_json().unwrap(), archive);
    assert!(!original.faces.iter().any(|f| f.id == new_face));
    let checkpoint: serde_json::Value = serde_json::from_str(&archive).unwrap();
    let reserved_face = TopologyRef {
        body: result.id.clone(),
        entity: TopologyId::Face(new_face),
    };
    assert!(checkpoint["allocated_topology"]
        .as_array()
        .unwrap()
        .contains(&serde_json::to_value(&reserved_face).unwrap()));
    assert!(matches!(
        cold.execute(serde_json::from_value(wire).unwrap()),
        Err(KernelSessionErrorV2::RetiredTopology(r)) if r.body == result.id
    ));
    assert_eq!(cold.export_checkpoint_json().unwrap(), archive);
    cold.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(cold.body(&id).unwrap(), &result);
}
