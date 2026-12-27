use super::*;
use crate::brep::v2::{
    sweep_extrude::{create_extrude_profile, PlanarProfile, ProfileSegment},
    ShellKind,
};
use tomo_geom::Plane;

fn id(s: &str) -> BodyId {
    BodyId(s.into())
}
fn entity(s: &str) -> EntityIdV2 {
    EntityIdV2(s.into())
}
fn prism(name: &str, min: [f64; 3], max: [f64; 3]) -> BrepBodyV2 {
    let p = [
        [min[0], min[1]],
        [max[0], min[1]],
        [max[0], max[1]],
        [min[0], max[1]],
    ];
    create_extrude_profile(
        id(name),
        &PlanarProfile {
            frame: Plane {
                origin: Vec3::new(0., 0., min[2]),
                ..Plane::xy()
            },
            outer: (0..4)
                .map(|i| ProfileSegment::Line {
                    start: p[i],
                    end: p[(i + 1) % 4],
                })
                .collect(),
            holes: vec![],
        },
        Vec3::new(0., 0., max[2] - min[2]),
        1e-9,
    )
    .unwrap()
}
fn session(tool: BrepBodyV2) -> KernelSessionV2 {
    let mut s = KernelSessionV2::new("doc").unwrap();
    for b in [prism("a", [0., 0., 0.], [6., 5., 4.]), tool] {
        s.execute(KernelCommandV2::ImportBrep {
            archive: serde_json::to_string(&b).unwrap(),
        })
        .unwrap();
    }
    s
}
fn cmd(operation: &str) -> KernelCommandV2 {
    serde_json::from_value(
        serde_json::json!({"type":"boolean","operation":operation,"left":"a","right":"b"}),
    )
    .unwrap()
}
fn volume(s: &KernelSessionV2, name: &str) -> f64 {
    measure::measure(s.body(&entity(name)).unwrap())
        .unwrap()
        .volume
}
fn state(s: &KernelSessionV2) -> String {
    serde_json::to_string(&s.entities().collect::<Vec<_>>()).unwrap()
}

#[test]
fn p2b_commands_boolean_atomic_exact_difference_undo_redo_and_preview() {
    let mut s = session(prism("b", [4., -1., -1.], [10., 8., 6.]));
    let original = state(&s);
    let p = s
        .execute(KernelCommandV2::Preview {
            owner: "drag".into(),
            base_revision: 2,
            edit: Box::new(cmd("difference")),
        })
        .unwrap();
    let KernelOutputV2::Preview { lease, change } = p.output else {
        panic!("missing preview")
    };
    assert_eq!(change.removed, [entity("b")]);
    assert_eq!(state(&s), original);
    assert!(s.preview_entity(&lease, &entity("b")).unwrap().is_none());
    let preview = s
        .preview_entity(&lease, &entity("a"))
        .unwrap()
        .unwrap()
        .body()
        .unwrap();
    assert_eq!(measure::measure(preview).unwrap().volume, 80.);
    s.execute(KernelCommandV2::CommitPreview {
        lease: lease.clone(),
    })
    .unwrap();
    assert_eq!(s.history_depths(), (3, 0));
    assert_eq!(s.revision(), 3);
    assert!(s.execute(KernelCommandV2::CommitPreview { lease }).is_err());
    let cut = state(&s);
    s.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(state(&s), original);
    s.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(state(&s), cut);
}

#[test]
fn p2b_commands_boolean_empty_disjoint_and_contained_outputs() {
    let mut s = session(prism("b", [9., 1., 1.], [11., 3., 3.]));
    assert_eq!(
        s.execute(cmd("union")).unwrap().output,
        KernelOutputV2::Unchanged
    );
    assert_eq!(s.history_depths(), (2, 0));
    let original = state(&s);
    s.execute(cmd("intersection")).unwrap();
    assert_eq!(s.entities().count(), 0);
    s.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(state(&s), original);
    let mut s = session(prism("b", [1., 1., 1.], [3., 3., 3.]));
    s.execute(cmd("union")).unwrap();
    assert_eq!(s.entities().count(), 1);
    assert_eq!(volume(&s, "a"), 120.);
    s.execute(KernelCommandV2::Undo {}).unwrap();
    s.execute(cmd("intersection")).unwrap();
    assert_eq!(s.entities().count(), 1);
    assert_eq!(volume(&s, "b"), 8.);
}

#[test]
fn p2b_commands_split_persists_cutter_closed_pieces_and_exact_lineage() {
    let mut s = session(prism("b", [4., -1., -1.], [10., 8., 6.]));
    let original = state(&s);
    let cutter = s.body(&entity("b")).unwrap().clone();
    let split = || {
        serde_json::from_str(
            r#"{"type":"split_solid","body":"a","cutter":"b","inside_body":"part"}"#,
        )
        .unwrap()
    };
    let KernelOutputV2::Edited { change } = s.execute(split()).unwrap().output else {
        panic!("missing edit")
    };
    assert_eq!(change.upserted, [entity("a"), entity("part")]);
    assert!(change.removed.is_empty());
    assert_eq!(
        change
            .topology
            .split
            .iter()
            .filter(|r| r.from.entity == TopologyId::Body(id("a")))
            .count(),
        1
    );
    assert!(change.topology.deleted.iter().all(|r| r.body != id("b")));
    assert_eq!(s.body(&entity("b")).unwrap(), &cutter);
    assert_eq!(volume(&s, "a"), 80.);
    assert_eq!(volume(&s, "part"), 40.);
    for k in ["a", "part"] {
        let x = s.body(&entity(k)).unwrap();
        validate::validate(x, 1e-9).unwrap();
        assert!(x.shells.iter().all(|sh| sh.kind != ShellKind::Open));
    }
    let stored = state(&s);
    s.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(state(&s), original);
    assert!(
        s.execute(split()).is_err(),
        "retired result ID cannot be reused"
    );
    assert_eq!(s.history_depths(), (2, 1));
    s.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(stored, state(&s));
}

#[test]
fn p2b_commands_refuses_stale_unknown_and_duplicate_without_changes() {
    let mut s = session(prism("b", [6., 1., 1.], [8., 3., 3.]));
    let original = state(&s);
    let initial_depth = s.history_depths();
    assert!(s.execute_at(1, cmd("union")).is_err());
    for input in [
        r#"{"type":"boolean","operation":"union","left":"a","right":"a"}"#,
        r#"{"type":"boolean","operation":"intersection","left":"a","right":"no_such_body"}"#,
        r#"{"type":"split_solid","body":"a","cutter":"b","inside_body":"b"}"#,
    ] {
        assert!(s.execute(serde_json::from_str(input).unwrap()).is_err());
    }
    assert!(serde_json::from_str::<KernelCommandV2>(
        r#"{"type":"boolean","operation":"union","left":"a","right":"b","mesh":true}"#
    )
    .is_err());
    assert_eq!(s.revision(), 2);
    assert_eq!(initial_depth, s.history_depths());
    assert_eq!(original, state(&s));
}

#[test]
fn p2b_face_touch_is_legal_and_atomic() {
    let mut s = session(prism("b", [6., 1., 1.], [8., 3., 3.]));
    let original = state(&s);
    s.execute(cmd("union")).unwrap();
    assert_eq!(s.entities().count(), 1);
    assert!((volume(&s,"a")-128.).abs()<1e-9);
    s.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(state(&s), original);
    let before=s.export_checkpoint_json().unwrap();
    assert_eq!(s.execute(cmd("difference")).unwrap().output,KernelOutputV2::Unchanged);
    assert_eq!(s.export_checkpoint_json().unwrap(),before);
    assert_eq!(s.entities().count(), 2);
    assert_eq!(volume(&s,"a"),120.);
    s.execute(cmd("intersection")).unwrap();
    assert_eq!(s.entities().count(), 0);
    s.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(state(&s),original);
}

#[test]
fn p2b_commands_honors_placed_scene_operands_and_rejects_precision_loss() {
    let mut s = KernelSessionV2::new("doc").unwrap();
    let mut tool = prism("b", [0., 0., 0.], [6., 9., 7.]);
    tool.placement = RigidPlacement::try_from(Plane {
        origin: Vec3::new(4., -1., -1.),
        ..Plane::xy()
    })
    .unwrap();
    for body in [prism("a", [0., 0., 0.], [6., 5., 4.]), tool] {
        s.execute(KernelCommandV2::ImportBrep {
            archive: serde_json::to_string(&body).unwrap(),
        })
        .unwrap();
    }
    let old = state(&s);
    s.execute(cmd("difference")).unwrap();
    assert_eq!(volume(&s, "a"), 80.);
    s.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(old, state(&s));
    s.execute(KernelCommandV2::SetPlacement {
        entity: entity("b"),
        placement: RigidPlacement::try_from(Plane {
            origin: Vec3::new(2.0f64.powi(58), 0., 0.),
            ..Plane::xy()
        })
        .unwrap(),
    })
    .unwrap();
    let snapshot = state(&s);
    let rev = s.revision();
    let depths = s.history_depths();
    assert!(s.execute(cmd("union")).is_err());
    assert_eq!(snapshot, state(&s));
    assert_eq!(s.revision(), rev);
    assert_eq!(s.history_depths(), depths);
}
#[test]
fn p2b_commands_curved_opening_exact_solid_through_json_preview_and_undo() {
    use crate::brep::v2::{Curve3D, ParameterRange};
    let q = std::f64::consts::FRAC_PI_2;
    let profile = PlanarProfile {
        frame: Plane::xy(),
        holes: vec![],
        outer: vec![
            ProfileSegment::Arc {
                center: [0., 0.],
                radius: 5.,
                start_angle: 0.,
                sweep_angle: q,
            },
            ProfileSegment::Line {
                start: [0., 5.],
                end: [0., 4.],
            },
            ProfileSegment::Arc {
                center: [0., 0.],
                radius: 4.,
                start_angle: q,
                sweep_angle: -q,
            },
            ProfileSegment::Line {
                start: [4., 0.],
                end: [5., 0.],
            },
        ],
    };
    let solid =
        create_extrude_profile(id("arc-wall"), &profile, Vec3::new(0., 0., 8.), 1e-9).unwrap();
    let mut s = KernelSessionV2::new("curved-wall-doc").unwrap();
    s.execute(KernelCommandV2::ImportBrep {
        archive: serde_json::to_string(&solid).unwrap(),
    })
    .unwrap();
    let before = volume(&s, "arc-wall");
    let request = serde_json::json!({"type":"cut_opening","body":"arc-wall","outer_face":"side:0:0","inner_face":"side:0:2","angle_range":{"min":0.3,"max":0.8},"sweep_range":{"min":0.25,"max":0.75}});
    let cmd: KernelCommandV2 = serde_json::from_value(request.clone()).unwrap();
    assert_eq!(serde_json::to_value(&cmd).unwrap(), request);
    let KernelOutputV2::Preview { lease, change } = s
        .execute(KernelCommandV2::Preview {
            owner: "window".into(),
            base_revision: s.revision(),
            edit: Box::new(cmd),
        })
        .unwrap()
        .output
    else {
        panic!("expected preview")
    };
    assert_eq!(change.upserted, [entity("arc-wall")]);
    assert!(change.removed.is_empty());
    assert_eq!(s.body(&entity("arc-wall")).unwrap(), &solid);
    let preview = s
        .preview_entity(&lease, &entity("arc-wall"))
        .unwrap()
        .unwrap()
        .body()
        .unwrap();
    let after = measure::measure(preview).unwrap();
    assert!((before - after.volume - 9.).abs() < 1e-9);
    assert_eq!(preview.faces.len(), solid.faces.len() + 4);
    assert!(preview.coedges.iter().all(|c| c.twin.is_some()));
    assert!(
        preview
            .edges
            .iter()
            .filter(|e| matches!(e.curve, Curve3D::Arc { .. }))
            .count()
            > solid
                .edges
                .iter()
                .filter(|e| matches!(e.curve, Curve3D::Arc { .. }))
                .count()
    );
    let expected = preview.clone();
    s.execute(KernelCommandV2::CommitPreview { lease }).unwrap();
    assert_eq!(s.body(&entity("arc-wall")).unwrap(), &expected);
    s.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(s.body(&entity("arc-wall")).unwrap(), &solid);
    s.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(s.body(&entity("arc-wall")).unwrap(), &expected);
    let r = ParameterRange { min: 0.1, max: 1. };
    assert!(s
        .execute(KernelCommandV2::CutOpening {
            body: id("arc-wall"),
            outer_face: crate::brep::v2::FaceId("not-a-face".into()),
            inner_face: crate::brep::v2::FaceId("side:0:2".into()),
            angle_range: r,
            sweep_range: r
        })
        .is_err());
    assert_eq!(s.body(&entity("arc-wall")).unwrap(), &expected);
}

#[test]
fn p2b_commands_ordered_native_batch_atomic_through_wire_preview_and_history() {
    let mut s = KernelSessionV2::new("skp-wire").unwrap();
    let arc = |name| serde_json::to_string(&prism(name, [0., 0., 0.], [4., 3., 2.])).unwrap();
    let a = arc("component-z");
    let b = arc("component-a");
    let import = |archives: Vec<String>| {
        serde_json::from_value::<KernelCommandV2>(
            serde_json::json!({"type":"import_brep_batch","archives":archives}),
        )
        .unwrap()
    };
    assert!(s.execute_at(1, import(vec![a.clone(), b.clone()])).is_err());
    assert!(s.execute(import(Vec::new())).is_err());
    assert!(s.execute(import(vec![String::new(); MAX_IMPORT_BATCH_BODIES + 1])).is_err());
    assert!(s
        .execute(import(vec![a.clone(), "{\"broken\":1}".into()]))
        .is_err());
    assert!(s.execute(import(vec![a.clone(), a.clone()])).is_err());
    assert_eq!(
        (s.revision(), s.history_depths(), s.entities().count()),
        (0, (0, 0), 0)
    );

    let preview = |s: &mut KernelSessionV2| {
        let KernelOutputV2::Preview { lease, change } = s
            .execute(KernelCommandV2::Preview {
                owner: "import".into(),
                base_revision: 0,
                edit: Box::new(import(vec![a.clone(), b.clone()])),
            })
            .unwrap()
            .output
        else {
            panic!("expected batch preview")
        };
        assert_eq!(
            change.upserted,
            [entity("component-z"), entity("component-a")]
        );
        lease
    };
    let lease = preview(&mut s);
    assert!(s.entity(&entity("component-z")).is_none());
    assert!(s
        .preview_entity(&lease, &entity("component-z"))
        .unwrap()
        .is_some());
    // A failed replacement from the same owner retains the previous valid draft.
    assert!(s
        .execute(KernelCommandV2::Preview {
            owner: "import".into(),
            base_revision: 0,
            edit: Box::new(import(vec![a.clone(), "[]".into()]))
        })
        .is_err());
    assert_eq!(s.active_preview(), Some(&lease));
    s.execute(KernelCommandV2::CancelPreview { lease }).unwrap();
    assert_eq!(
        (s.revision(), s.history_depths(), s.entities().count()),
        (0, (0, 0), 0)
    );
    let KernelOutputV2::Edited { change } = s.execute_at(0, import(vec![a, b])).unwrap().output
    else {
        panic!("expected one batch")
    };
    assert_eq!(
        change.upserted,
        [entity("component-z"), entity("component-a")]
    );
    let after = state(&s);
    assert_eq!(
        (s.revision(), s.history_depths(), s.entities().count()),
        (1, (1, 0), 2)
    );
    s.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(s.entities().count(), 0);
    s.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(state(&s), after);
}

#[test]
fn boolean_undo_then_reboolean_and_chained_never_hit_retired_topology() {
    let fbox = |name: &str, x: f64, y: f64, z: f64, w: f64, d: f64, h: f64| {
        let p = RigidPlacement::try_from(Plane {
            origin: Vec3::new(x, y, z),
            ..Plane::xy()
        })
        .unwrap();
        primitives::create_box(id(name), p, w, d, h).unwrap()
    };
    let import = |s: &mut KernelSessionV2, b: &BrepBodyV2| {
        s.execute(KernelCommandV2::ImportBrep {
            archive: serde_json::to_string(b).unwrap(),
        })
        .unwrap();
    };
    let roundtrip = |s: &KernelSessionV2| {
        let json = s.export_checkpoint_json().unwrap();
        let reopened = KernelSessionV2::import_checkpoint_json("reopened", &json).unwrap();
        assert_eq!(reopened.revision(), s.revision());
    };

    // 1. Float mouse-drawn overlapping boxes with different heights on Z=0:
    //    Difference -> Undo -> Union -> Undo -> Intersection -> Undo -> Difference
    let mut s = KernelSessionV2::new("bool-undo-float").unwrap();
    let a = fbox("a", 0.12, -0.34, 0., 5.1, 4.2, 3.3);
    let b = fbox("b", 2.45, 1.15, 0., 4.7, 3.8, 5.9);
    let c = fbox("c", 1.25, -1.0, 0.5, 2.0, 2.0, 4.0);
    let va = measure::measure(&a).unwrap().volume;
    let vb = measure::measure(&b).unwrap().volume;
    import(&mut s, &a);
    import(&mut s, &b);

    s.execute(cmd("difference")).unwrap();
    let vd = volume(&s, "a");
    assert!(crate::brep::v2::tessellate::tessellate(s.body(&entity("a")).unwrap(), 1e-3).is_ok());
    roundtrip(&s);
    s.execute(KernelCommandV2::Undo {}).unwrap();

    s.execute(cmd("union")).unwrap();
    let vu = volume(&s, "a");
    assert!(crate::brep::v2::tessellate::tessellate(s.body(&entity("a")).unwrap(), 1e-3).is_ok());
    roundtrip(&s);
    s.execute(KernelCommandV2::Undo {}).unwrap();

    s.execute(cmd("intersection")).unwrap();
    let vi = volume(&s, "a");
    assert!(crate::brep::v2::tessellate::tessellate(s.body(&entity("a")).unwrap(), 1e-3).is_ok());
    roundtrip(&s);
    assert!((vu - (va + vb - vi)).abs() < 1e-4, "vu={vu} va={va} vb={vb} vi={vi}");
    assert!((vd - (va - vi)).abs() < 1e-4, "vd={vd} va={va} vi={vi}");
    s.execute(KernelCommandV2::Undo {}).unwrap();

    s.execute(cmd("difference")).unwrap();
    assert!((volume(&s, "a") - vd).abs() < 1e-6);
    assert!(crate::brep::v2::tessellate::tessellate(s.body(&entity("a")).unwrap(), 1e-3).is_ok());
    roundtrip(&s);

    // 2. Chained (A ∪ B) - C -> Undo -> (A ∪ B) ∩ C
    s.execute(KernelCommandV2::Undo {}).unwrap();
    s.execute(cmd("union")).unwrap();
    import(&mut s, &c);
    let ac = |op: &str| -> KernelCommandV2 {
        serde_json::from_str(&format!(
            r#"{{"type":"boolean","operation":"{op}","left":"a","right":"c"}}"#
        ))
        .unwrap()
    };
    s.execute(ac("difference")).unwrap();
    assert!(crate::brep::v2::tessellate::tessellate(s.body(&entity("a")).unwrap(), 1e-3).is_ok());
    roundtrip(&s);
    s.execute(KernelCommandV2::Undo {}).unwrap();
    s.execute(ac("intersection")).unwrap();
    assert!(crate::brep::v2::tessellate::tessellate(s.body(&entity("a")).unwrap(), 1e-3).is_ok());
    roundtrip(&s);

    // 3. Strict integer lane: Difference -> Undo -> Difference + Union
    let mut s = session(prism("b", [4., -1., -1.], [10., 8., 6.]));
    s.execute(cmd("difference")).unwrap();
    assert_eq!(volume(&s, "a"), 80.);
    s.execute(KernelCommandV2::Undo {}).unwrap();
    s.execute(cmd("difference")).unwrap();
    assert_eq!(volume(&s, "a"), 80.);
    roundtrip(&s);
    s.execute(KernelCommandV2::Undo {}).unwrap();
    s.execute(cmd("union")).unwrap();
    roundtrip(&s);

    // 4. SplitSolid -> Undo -> SplitSolid with a NEW inside_body succeeds
    //    (while reusing the retired inside_body ID is still rejected).
    let mut s = session(prism("b", [4., -1., -1.], [10., 8., 6.]));
    let split_with = |inside: &str| -> KernelCommandV2 {
        serde_json::from_str(&format!(
            r#"{{"type":"split_solid","body":"a","cutter":"b","inside_body":"{inside}"}}"#
        ))
        .unwrap()
    };
    s.execute(split_with("part1")).unwrap();
    s.execute(KernelCommandV2::Undo {}).unwrap();
    assert!(s.execute(split_with("part1")).is_err());
    s.execute(split_with("part2")).unwrap();
    assert_eq!(volume(&s, "a"), 80.);
    assert_eq!(volume(&s, "part2"), 40.);
    roundtrip(&s);
}
