//! Public wire commands must stage actual certified edits, not a preview mesh.
use super::*;
use serde_json::{json, Value};

fn scene() -> (KernelSessionV2, BrepBodyV2) {
    let body = primitives::create_box(
        BodyId("member".into()),
        RigidPlacement::try_from(tomo_geom::Plane::xy()).unwrap(),
        2.,
        4.,
        8.,
    )
    .unwrap();
    let mut session = KernelSessionV2::new("live").unwrap();
    session
        .import_bodies_atomic_at(0, vec![body.clone()])
        .unwrap();
    (session, body)
}

fn wires(b: &BrepBodyV2) -> Vec<Value> {
    let target = json!({"body":b.id,"edge":b.edges[0].id});
    vec![
        json!({"type":"fillet_edge","target":target,"new_face":"round","radius":0.25}),
        json!({"type":"chamfer_edge","target":target,"new_face":"bevel","distance":0.25}),
        json!({"type":"shell_solid","body":b.id,"inward_thickness":0.25,
            "boundary":{"kind":"sealed","void_shell":"cavity"}}),
        json!({"type":"shell_solid","body":b.id,"inward_thickness":0.25,
            "boundary":{"kind":"open","opening_faces":[b.faces[0].id]}}),
        json!({"type":"offset_solid","body":b.id,"signed_distance":0.25}),
    ]
}

fn run_wire(wire: Value, mut session: KernelSessionV2, original: &BrepBodyV2) {
    let id = EntityIdV2::from(&original.id);
    let cmd: KernelCommandV2 = serde_json::from_value(wire.clone()).unwrap();
    assert!(cmd.is_mutating());
    assert_eq!(serde_json::to_value(&cmd).unwrap(), wire);
    let checkpoint = session.export_checkpoint_json().unwrap();
    let rev = session.revision();
    let run_preview = |s: &mut KernelSessionV2| {
        let result = s
            .execute(KernelCommandV2::Preview {
                owner: "edge-drag".into(),
                base_revision: rev,
                edit: Box::new(cmd.clone()),
            })
            .unwrap_or_else(|err| panic!("{wire}: {err}"));
        assert_eq!((result.base_revision, result.revision), (rev, rev));
        let KernelOutputV2::Preview { lease, change } = result.output else {
            panic!("expected staged edit")
        };
        assert_eq!(change.upserted, vec![id.clone()]);
        assert!(change.removed.is_empty());
        assert!(!change.topology.preserved.is_empty());
        (lease, change)
    };
    let (old_lease, _) = run_preview(&mut session);
    session
        .execute(KernelCommandV2::CancelPreview {
            lease: old_lease.clone(),
        })
        .unwrap();
    let (lease, preview_change) = run_preview(&mut session);
    assert_ne!(lease, old_lease);
    assert!(session
        .execute(KernelCommandV2::CommitPreview { lease: old_lease })
        .is_err());
    assert_eq!(session.export_checkpoint_json().unwrap(), checkpoint);
    assert_eq!(session.body(&id).unwrap(), original);
    let reply = session
        .execute(KernelCommandV2::CommitPreview { lease })
        .unwrap();
    assert_eq!((reply.base_revision, reply.revision), (rev, rev + 1));
    assert_eq!(
        reply.output,
        KernelOutputV2::Edited {
            change: preview_change
        }
    );
    let edited = session.body(&id).unwrap().clone();
    assert_eq!(edited.id, original.id);
    assert_ne!(&edited, original);
    assert_eq!(session.history_depths(), (2, 0));
    session.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(session.body(&id).unwrap(), original);
    let doc = session.export_checkpoint_json().unwrap();
    let mut corrupt: Value = serde_json::from_str(&doc).unwrap();
    corrupt["edits"][1]["evolution"]["preserved"][0]["to"]["body"] = json!("foreign");
    assert!(KernelSessionV2::import_checkpoint_json("broken", &corrupt.to_string()).is_err());
    let mut cold = KernelSessionV2::import_checkpoint_json("reopened", &doc)
        .unwrap_or_else(|err| panic!("cold-open {wire}: {err}"));
    assert_eq!(cold.export_checkpoint_json().unwrap(), doc);
    assert_eq!(cold.history_depths(), (1, 1));
    assert_eq!(
        cold.execute(KernelCommandV2::Redo {}).unwrap(),
        session.execute(KernelCommandV2::Redo {}).unwrap()
    );
    assert_eq!(cold.body(&id).unwrap(), &edited);
    cold.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(cold.body(&id).unwrap(), original);
}

fn certify_lifecycle(index: usize) {
    let (session, b) = scene();
    run_wire(wires(&b).remove(index), session, &b);
}

#[test]
fn p3b_fillet_command_round_preview_undo_and_cold_redo() {
    certify_lifecycle(0);
}

#[test]
fn p3b_fillet_command_chamfer_preview_undo_and_cold_redo() {
    certify_lifecycle(1);
}

#[test]
fn p3b_fillet_command_sealed_shell_preview_undo_and_cold_redo() {
    certify_lifecycle(2);
}

#[test]
fn p3b_fillet_command_open_shell_preview_undo_and_cold_redo() {
    certify_lifecycle(3);
}

#[test]
fn p3b_fillet_command_offset_preview_undo_and_cold_redo() {
    certify_lifecycle(4);
}

#[test]
fn p3b_fillet_command_wire_is_strict_and_shell_modes_are_exclusive() {
    let (_, b) = scene();
    for mut wire in wires(&b) {
        wire["triangles"] = json!([]);
        assert!(serde_json::from_value::<KernelCommandV2>(wire).is_err());
    }
    for boundary in [
        json!({"kind":"open","opening_faces":[],"void_shell":"ignored"}),
        json!({"kind":"sealed","void_shell":"v","opening_faces":[]}),
        json!({"kind":"open"}),
        json!({"kind":"sealed"}),
        json!({"kind":"automatic"}),
    ] {
        assert!(serde_json::from_value::<KernelCommandV2>(json!({
            "type":"shell_solid","body":"member","inward_thickness":0.25,"boundary":boundary
        }))
        .is_err());
    }
}

#[test]
fn p3b_fillet_command_failed_edits_leave_pending_preview_and_checkpoint_intact() {
    let (mut s, b) = scene();
    let w = wires(&b);
    let stage = s
        .execute(KernelCommandV2::Preview {
            owner: "live".into(),
            base_revision: s.revision(),
            edit: Box::new(serde_json::from_value(w[4].clone()).unwrap()),
        })
        .unwrap();
    let KernelOutputV2::Preview { lease, .. } = stage.output else {
        panic!("expected staged offset")
    };
    let saved = s.export_checkpoint_json().unwrap();
    let mut bad = w;
    bad[0]["target"]["edge"] = json!("missing");
    bad[1]["distance"] = json!(-0.25);
    bad[2]["inward_thickness"] = json!(100.0);
    bad[3]["boundary"]["opening_faces"] = json!([]);
    bad[4]["signed_distance"] = json!(-100.0);
    for wire in bad {
        let cmd = serde_json::from_value(wire.clone()).unwrap();
        assert!(s.execute(cmd).is_err(), "{wire}");
        assert_eq!(s.export_checkpoint_json().unwrap(), saved);
        assert_eq!(s.active_preview(), Some(&lease));
    }
    s.execute(KernelCommandV2::CommitPreview { lease }).unwrap();
}

#[test]
fn p3b_fillet_command_undo_does_not_release_a_previously_committed_pick() {
    let (mut s, b) = scene();
    let wire = wires(&b).remove(1);
    let snap = s
        .execute(serde_json::from_value(wire.clone()).unwrap())
        .unwrap();
    let KernelOutputV2::Edited { change } = snap.output else {
        panic!("expected chamfer change")
    };
    let new_face = TopologyRef {
        body: b.id.clone(),
        entity: TopologyId::Face(super::super::FaceId("bevel".into())),
    };
    assert!(change.topology.created.contains(&new_face));
    assert!(s.contains_topology(&new_face));
    s.execute(KernelCommandV2::Undo {}).unwrap();
    let mut cold =
        KernelSessionV2::import_checkpoint_json("new", &s.export_checkpoint_json().unwrap())
            .unwrap();
    assert!(!cold.contains_topology(&new_face));
    let before = cold.export_checkpoint_json().unwrap();
    let mut different = wire;
    different["distance"] = json!(0.125);
    assert!(matches!(
        cold.execute(serde_json::from_value(different).unwrap()),
        Err(KernelSessionErrorV2::RetiredTopology(_))
    ));
    assert_eq!(cold.export_checkpoint_json().unwrap(), before);
    cold.execute(KernelCommandV2::Redo {}).unwrap();
    assert!(cold.contains_topology(&new_face));
}
