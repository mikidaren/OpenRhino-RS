use super::*;
use serde_json::{json, Value};
use tomo_geom::Plane;

fn id(s: &str) -> EntityIdV2 {
    EntityIdV2(s.into())
}
fn line(s: &str) -> KernelCommandV2 {
    KernelCommandV2::Line {
        id: id(s),
        start: Vec3::new(1., 2., 3.),
        end: Vec3::new(4., 5., 6.),
    }
}
fn placement() -> RigidPlacement {
    RigidPlacement::try_from(Plane::xy()).unwrap()
}
fn body(s: &str) -> BrepBodyV2 {
    primitives::create_box(BodyId(s.into()), placement(), 2., 3., 4.).unwrap()
}
fn checkpoint(s: &KernelSessionV2) -> Value {
    serde_json::from_str(&s.export_checkpoint_json().unwrap()).unwrap()
}
fn open(doc: &Value) -> Result<KernelSessionV2> {
    KernelSessionV2::import_checkpoint_json("new", &doc.to_string())
}

#[test]
fn p2b_checkpoint_cold_open_traverses_copy_atomic_batch_and_retains_abandoned_ids() {
    let mut a = KernelSessionV2::new("old").unwrap();
    a.execute(line("retired")).unwrap();
    a.execute(KernelCommandV2::Undo {}).unwrap();
    a.import_bodies_atomic_at(a.revision(), vec![body("host"), body("peer")])
        .unwrap();
    a.execute(KernelCommandV2::Copy {
        body: BodyId("host".into()),
        new_body: BodyId("copy".into()),
    })
    .unwrap();
    a.execute(KernelCommandV2::Undo {}).unwrap();
    a.execute(KernelCommandV2::Preview {
        owner: "mouse".into(),
        base_revision: a.revision(),
        edit: Box::new(line("preview-only")),
    })
    .unwrap();
    let lease = a.active_preview().unwrap().clone();
    let original = a.export_checkpoint_json().unwrap();
    let mut b = KernelSessionV2::import_checkpoint_json("fresh incarnation", &original).unwrap();
    assert_eq!(b.export_checkpoint_json().unwrap(), original);
    assert!(b.active_preview().is_none());
    assert!(b.execute(KernelCommandV2::CommitPreview { lease }).is_err());
    assert_eq!(b.history_depths(), (1, 1));
    assert!(b.entity(&id("copy")).is_none());
    assert_eq!(
        a.execute(KernelCommandV2::Redo {}).unwrap(),
        b.execute(KernelCommandV2::Redo {}).unwrap()
    );
    for _ in 0..2 {
        assert_eq!(
            a.execute(KernelCommandV2::Undo {}).unwrap(),
            b.execute(KernelCommandV2::Undo {}).unwrap()
        );
    }
    assert_eq!(b.entities().count(), 0);
    assert!(matches!(
        b.execute(line("retired")),
        Err(KernelSessionErrorV2::DuplicateEntity(_))
    ));
    b.execute(line("preview-only")).unwrap();
    assert!(b.execute(KernelCommandV2::Redo {}).is_err());
}

#[test]
fn p2b_checkpoint_rejects_inconsistent_histories_and_preserves_live_document() {
    let mut s = KernelSessionV2::new("old").unwrap();
    s.execute(line("a")).unwrap();
    s.execute(line("b")).unwrap();
    s.execute(KernelCommandV2::Undo {}).unwrap();
    let good = checkpoint(&s);
    let mut rejected = Vec::new();
    for (ptr, val) in [
        ("/schema", json!("unknown")),
        ("/cursor", json!(8)),
        ("/revision", json!(0)),
        ("/edits/1/records/0/before", json!(0)),
        ("/edits/1/records/0/after", json!(99)),
        ("/snapshots/1/id", json!("a")),
        ("/allocated", json!(["a"])),
        ("/allocated", json!(["a", "b", "b"])),
        ("/current", json!([1])),
        ("/snapshots/0/start", json!([4, 5, 6])),
        ("/edits/0/records", json!([])),
        ("/edits/1/records/0/id", json!("absent")),
    ] {
        let mut bad = good.clone();
        *bad.pointer_mut(ptr).unwrap() = val;
        rejected.push(bad);
    }
    let mut missing = good.clone();
    missing["edits"][0]["records"][0]
        .as_object_mut()
        .unwrap()
        .remove("before");
    rejected.push(missing);
    let mut extra = good.clone();
    extra["edits"][0]["extra"] = json!(42);
    rejected.push(extra);
    let mut unused = good.clone();
    let snap = unused["snapshots"][0].clone();
    unused["snapshots"].as_array_mut().unwrap().push(snap);
    rejected.push(unused);
    for bad in rejected {
        assert!(open(&bad).is_err(), "{bad}");
    }
    let duplicate = s.export_checkpoint_json().unwrap().replacen(
        "\"cursor\":1",
        "\"cursor\":1,\"cursor\":1",
        1,
    );
    assert!(KernelSessionV2::import_checkpoint_json("new", &duplicate).is_err());
    assert_eq!(checkpoint(&s), good);
}

#[test]
fn p2b_checkpoint_rejects_invalid_body_history_tombstone_and_broken_lineage() {
    let mut s = KernelSessionV2::new("old").unwrap();
    s.import_bodies_atomic_at(0, vec![body("wall")]).unwrap();
    s.execute(KernelCommandV2::Copy {
        body: BodyId("wall".into()),
        new_body: BodyId("copy".into()),
    })
    .unwrap();
    s.execute(KernelCommandV2::Undo {}).unwrap();
    let good = checkpoint(&s);
    let mut bad = good.clone();
    let geom: Value =
        serde_json::from_str(bad["snapshots"][1]["archive"].as_str().unwrap()).unwrap();
    let mut malformed = geom.clone();
    malformed["faces"] = json!([]);
    bad["snapshots"][1]["archive"] = json!(malformed.to_string());
    assert!(open(&bad).is_err());
    let mut bad = good.clone();
    let mut wrong = geom;
    wrong["mystery"] = json!(true);
    bad["snapshots"][1]["archive"] = json!(wrong.to_string());
    assert!(open(&bad).is_err());
    let mut bad = good.clone();
    bad["allocated_topology"].as_array_mut().unwrap().pop();
    assert!(open(&bad).is_err());
    let mut bad = good.clone();
    bad["edits"][1]["evolution"]["preserved"][0]["to"]["body"] = json!("unknown");
    assert!(open(&bad).is_err());
    let mut incomplete = good.clone();
    incomplete["edits"][1]["evolution"]["preserved"]
        .as_array_mut()
        .unwrap()
        .pop();
    assert!(open(&incomplete).is_err());
    let mut duplicate = good.clone();
    let duplicate_ref = duplicate["edits"][1]["evolution"]["preserved"][0].clone();
    duplicate["edits"][1]["evolution"]["preserved"]
        .as_array_mut()
        .unwrap()
        .push(duplicate_ref);
    assert!(open(&duplicate).is_err());
    assert!(open(&good).is_ok());
}

#[test]
fn p2b_checkpoint_failed_import_batch_is_atomic_even_with_preview_and_stale_revision() {
    let mut s = KernelSessionV2::new("doc").unwrap();
    s.execute(KernelCommandV2::Preview {
        owner: "mouse".into(),
        base_revision: 0,
        edit: Box::new(line("p")),
    })
    .unwrap();
    let lease = s.active_preview().unwrap().clone();
    let before = checkpoint(&s);
    assert!(s.import_bodies_atomic_at(1, vec![body("a")]).is_err());
    assert!(s.import_bodies_atomic_at(0, vec![]).is_err());
    assert!(s
        .import_bodies_atomic_at(0, vec![body("a"), body("a")])
        .is_err());
    let mut bad = body("invalid");
    bad.shells.clear();
    assert!(s.import_bodies_atomic_at(0, vec![body("a"), bad]).is_err());
    assert_eq!(s.active_preview(), Some(&lease));
    assert_eq!(checkpoint(&s), before);
    s.import_bodies_atomic_at(0, vec![body("a"), body("b")])
        .unwrap();
    assert_eq!(s.entities().count(), 2);
    assert_eq!(s.history_depths(), (1, 0));
    assert!(s.active_preview().is_none());
}

#[test]
fn p2b_checkpoint_replay_preserves_discarded_cap_topology_and_never_reuses_pick() {
    use crate::brep::v2::{command::EdgeTargetV2, FaceId, ShellKind};
    let mut open_body = body("sheet");
    let missing_face = open_body.faces.remove(0);
    let loop_id = missing_face.outer_loop.unwrap();
    let ring = open_body
        .loops
        .iter()
        .find(|l| l.id == loop_id)
        .unwrap()
        .coedges
        .clone();
    open_body.loops.retain(|l| l.id != loop_id);
    open_body.coedges.retain(|c| !ring.contains(&c.id));
    for c in &mut open_body.coedges {
        if c.twin.as_ref().is_some_and(|id| ring.contains(id)) {
            c.twin = None;
        }
    }
    open_body.shells[0].faces.retain(|f| f != &missing_face.id);
    open_body.shells[0].kind = ShellKind::Open;
    let edge = open_body
        .coedges
        .iter()
        .find(|c| c.twin.is_none())
        .unwrap()
        .edge
        .clone();
    let cap = || KernelCommandV2::Cap {
        target: EdgeTargetV2 {
            body: open_body.id.clone(),
            edge: edge.clone(),
        },
        new_face: FaceId("new-cap".into()),
    };
    let mut s = KernelSessionV2::new("draft").unwrap();
    s.execute(KernelCommandV2::ImportBrep {
        archive: serde_json::to_string(&open_body).unwrap(),
    })
    .unwrap();
    s.execute(cap()).unwrap();
    s.execute(KernelCommandV2::Undo {}).unwrap();
    s.execute(line("branched")).unwrap();
    let mut restored = open(&checkpoint(&s)).unwrap();
    assert!(matches!(
        restored.execute(cap()),
        Err(KernelSessionErrorV2::RetiredTopology(_))
    ));
    assert_eq!(restored.history_depths(), (2, 0));
}

#[test]
fn p2b_checkpoint_external_json_integer_coordinate_and_revision_invariants() {
    let mut s = KernelSessionV2::new("doc").unwrap();
    s.execute(line("a")).unwrap();
    let mut a = checkpoint(&s);
    a["snapshots"][0]["start"] = json!([1, 2, 3]);
    assert_eq!(open(&a).unwrap().entity(&id("a")), s.entity(&id("a")));
    a["revision"] = json!(2);
    assert!(open(&a).is_err());
    a["revision"] = json!(1);
    a["allocated"].as_array_mut().unwrap().push(json!("orphan"));
    assert!(open(&a).is_err());
}

#[test]
fn p2b_checkpoint_rejects_cross_kind_and_out_of_transaction_lineage() {
    let mut s = KernelSessionV2::new("doc").unwrap();
    let mut spectator = body("spectator");
    spectator.placement = RigidPlacement::try_from(Plane {
        origin: Vec3::new(10., 0., 0.),
        ..Plane::xy()
    })
    .unwrap();
    s.import_bodies_atomic_at(0, vec![body("source"), spectator])
        .unwrap();
    s.execute(KernelCommandV2::Copy {
        body: BodyId("source".into()),
        new_body: BodyId("destination".into()),
    })
    .unwrap();
    let good = checkpoint(&s);
    assert!(open(&good).is_ok());

    let mut wrong = good.clone();
    let list = wrong["edits"][1]["evolution"]["preserved"]
        .as_array_mut()
        .unwrap();
    let i = list
        .iter()
        .position(|r| r["to"]["entity"]["kind"] == "face")
        .unwrap();
    let j = list
        .iter()
        .position(|r| r["to"]["entity"]["kind"] == "edge")
        .unwrap();
    let a = list[i]["to"].clone();
    list[i]["to"] = list[j]["to"].clone();
    list[j]["to"] = a;
    assert!(open(&wrong).is_err());

    let foreign = json!({"body":"spectator","entity":{"kind":"body","id":"spectator"}});
    for field in ["created", "deleted"] {
        let mut wrong = good.clone();
        wrong["edits"][1]["evolution"][field]
            .as_array_mut()
            .unwrap()
            .push(foreign.clone());
        assert!(open(&wrong).is_err());
    }
    let mut wrong = good.clone();
    for pair in wrong["edits"][1]["evolution"]["preserved"]
        .as_array_mut()
        .unwrap()
    {
        pair["from"]["body"] = json!("spectator");
        if pair["from"]["entity"]["kind"] == "body" {
            pair["from"]["entity"]["id"] = json!("spectator");
        }
    }
    // Spectator owns the same local handles but has a different placement;
    // it cannot have produced this derived body.
    assert!(open(&wrong).is_err());
}

#[test]
fn p2b_checkpoint_requires_named_records_and_explicit_nullable_fields() {
    let mut s = KernelSessionV2::new("active").unwrap();
    s.import_bodies_atomic_at(0, vec![body("model")]).unwrap();
    s.execute(KernelCommandV2::Copy {
        body: BodyId("model".into()),
        new_body: BodyId("copy".into()),
    })
    .unwrap();
    let good = checkpoint(&s);
    let assert_array_rejected = |target: &str, keys: &[&str]| {
        let mut bad = good.clone();
        let node = bad.pointer_mut(target).unwrap();
        *node = Value::Array(keys.iter().map(|key| node[*key].clone()).collect());
        assert!(
            open(&bad).is_err(),
            "accepted positional records at {target}"
        );
    };
    assert_array_rejected(
        "",
        &[
            "schema",
            "revision",
            "cursor",
            "snapshots",
            "edits",
            "current",
            "allocated",
            "allocated_topology",
        ],
    );
    assert_array_rejected("/snapshots/0", &["kind", "archive"]);
    assert_array_rejected("/edits/1", &["records", "evolution"]);
    assert_array_rejected("/edits/1/records/0", &["id", "before", "after"]);
    assert_array_rejected(
        "/edits/1/evolution",
        &["preserved", "split", "merged", "created", "deleted"],
    );
    assert_array_rejected("/edits/1/evolution/preserved/0", &["from", "to"]);
    assert_array_rejected("/edits/1/evolution/preserved/0/from", &["body", "entity"]);
    assert_array_rejected(
        "/edits/1/evolution/preserved/0/from/entity",
        &["kind", "id"],
    );
    assert_array_rejected("/allocated_topology/0", &["body", "entity"]);
    for (target, field) in [
        ("/edits/0", "evolution"),
        ("/edits/0/records/0", "before"),
        ("/edits/0/records/0", "after"),
    ] {
        let mut bad = good.clone();
        bad.pointer_mut(target)
            .unwrap()
            .as_object_mut()
            .unwrap()
            .remove(field)
            .unwrap();
        assert!(open(&bad).is_err(), "accepted missing {target}/{field}");
    }
    let text = s.export_checkpoint_json().unwrap();
    let dup = text.replacen(
        "\"kind\":\"body\"",
        "\"kind\":\"body\",\"kind\":\"body\"",
        1,
    );
    assert_ne!(dup, text);
    assert!(KernelSessionV2::import_checkpoint_json("fresh", &dup).is_err());
    assert_eq!(open(&good).unwrap().export_checkpoint_json().unwrap(), text);
}
