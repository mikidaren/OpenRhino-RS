use super::*;
use crate::brep::v2::command::{FaceTargetV2, KernelPushPullModeV2, KernelTransformAxisV2};
use tomo_geom::Plane;
fn bid(s: &str) -> BodyId {
    BodyId(s.into())
}
fn id(s: &str) -> EntityIdV2 {
    EntityIdV2(s.into())
}
fn face(s: &str, f: &str) -> FaceTargetV2 {
    FaceTargetV2 {
        body: bid(s),
        face: super::super::FaceId(f.into()),
    }
}
fn box_cmd(s: &str) -> KernelCommandV2 {
    KernelCommandV2::Box {
        id: bid(s),
        placement: RigidPlacement::try_from(Plane::xy()).unwrap(),
        width: 8.,
        depth: 6.,
        height: 4.,
    }
}
fn snapshot(s: &KernelSessionV2) -> Vec<u8> {
    serde_json::to_vec(
        &s.entities()
            .map(|(id, entity)| (id.clone(), entity.clone()))
            .collect::<Vec<_>>(),
    )
    .unwrap()
}
#[test]
fn j3_mixed_hundred_real_history_steps() {
    let mut s = KernelSessionV2::new("mixed-100").unwrap();
    let mut cmds = vec![
        box_cmd("stock"),
        KernelCommandV2::InsetFace {
            target: face("stock", "f1"),
            distance: 1.,
            new_face: super::super::FaceId("patch".into()),
        },
        KernelCommandV2::PushPullWithMode {
            target: face("stock", "patch"),
            signed_distance: 1.,
            mode: KernelPushPullModeV2::Extrude,
        },
        box_cmd("door"),
        KernelCommandV2::CutPlanarWallOpening {
            body: bid("door"),
            entry_face: super::super::FaceId("f1".into()),
            exit_face: super::super::FaceId("f0".into()),
            profile: vec![[2., 2.], [6., 2.], [6., 4.], [2., 4.]],
            new_outer_rim: super::super::LoopId("opening".into()),
        },
        box_cmd("seed"),
        KernelCommandV2::PushPullWithMode {
            target: face("seed", "f1"),
            signed_distance: 1.,
            mode: KernelPushPullModeV2::Extend,
        },
        KernelCommandV2::ArrayLinear {
            body: bid("seed"),
            new_bodies: vec![bid("a"), bid("b")],
            world_step: Vec3::new(16., 0., 0.),
        },
        KernelCommandV2::Scale1dReference {
            body: bid("a"),
            local_pivot: Vec3::zero(),
            axis: KernelTransformAxisV2::X,
            reference_length: 1.,
            target_length: 2.,
        },
        KernelCommandV2::Mirror3Pt {
            body: bid("a"),
            local_plane: [Vec3::zero(), Vec3::unit_y(), Vec3::unit_z()],
        },
        KernelCommandV2::Orient2Pt {
            body: bid("b"),
            source: [Vec3::zero(), Vec3::unit_x()],
            target: [Vec3::new(1., 1., 0.), Vec3::new(1., 2., 0.)],
            normal: Vec3::unit_z(),
        },
    ];
    while cmds.len() < 100 {
        cmds.push(KernelCommandV2::Move {
            body: bid("stock"),
            world_displacement: Vec3::unit_x(),
        });
    }
    let mut states = vec![snapshot(&s)];
    for cmd in cmds {
        assert!(cmd.is_mutating());
        s.execute(cmd).unwrap();
        states.push(snapshot(&s));
    }
    assert_eq!(s.history_depths(), (100, 0));
    let cp = s.export_checkpoint_json().unwrap();
    assert!(cp.len() < 16 * 1024 * 1024);
    let mut cold = KernelSessionV2::import_checkpoint_json("cold-100", &cp).unwrap();
    assert_eq!(cold.export_checkpoint_json().unwrap(), cp);
    for i in (0..100).rev() {
        cold.execute(KernelCommandV2::Undo {}).unwrap();
        assert_eq!(snapshot(&cold), states[i]);
    }
    assert_eq!(cold.history_depths(), (0, 100));
    for i in 1..=100 {
        cold.execute(KernelCommandV2::Redo {}).unwrap();
        assert_eq!(snapshot(&cold), states[i]);
    }
    assert_eq!(cold.history_depths(), (100, 0));
    cold.execute(KernelCommandV2::Undo {}).unwrap();
    cold.execute(KernelCommandV2::Move {
        body: bid("stock"),
        world_displacement: -Vec3::unit_x(),
    })
    .unwrap();
    assert_eq!(cold.history_depths(), (100, 0));
    assert!(matches!(
        cold.entity(&id("a")),
        Some(KernelEntityV2::Body { .. })
    ));
}
