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

fn mixed_non_metre_curve(name: &str) -> KernelEntityV2 {
    use crate::curve::{ControlPoint, NurbsCurve};
    // Exact metres after conversion from fixture dimensions expressed in mm.
    let curve = NurbsCurve::new(
        2,
        vec![2., 2., 2., 5., 5., 5.],
        vec![
            ControlPoint::new(Vec3::new(0., 0., 0.), 1.),
            ControlPoint::new(Vec3::new(0.125, 0.25, 0.), 0.75),
            ControlPoint::new(Vec3::new(0.5, 0., 0.), 1.),
        ],
        false,
    )
    .unwrap();
    KernelEntityV2::Curve {
        id: id(name),
        curve: Curve3D::NurbsCurve { curve },
    }
}

#[test]
fn p3_mixed_checkpoint_atomic_rational_curve_body_cold_open_preserves_both_history_directions() {
    let mut session = KernelSessionV2::new("mixed").unwrap();
    let curve = mixed_non_metre_curve("sample-curve");
    let canonical_body = body("mixed-body");
    let imported = session
        .import_entities_atomic_at(
            0,
            vec![
                KernelEntityV2::Body {
                    body: canonical_body.clone(),
                },
                curve.clone(),
            ],
        )
        .unwrap();
    assert_eq!(imported.revision, 1);
    assert_eq!(session.history_depths(), (1, 0));
    assert_eq!(session.entity(&id("sample-curve")), Some(&curve));
    session.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(session.entities().count(), 0);
    let archived = session.export_checkpoint_json().unwrap();
    let mut cold = KernelSessionV2::import_checkpoint_json("cold", &archived).unwrap();
    assert_eq!(cold.export_checkpoint_json().unwrap(), archived);
    assert_eq!(cold.history_depths(), (0, 1));
    cold.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(cold.entity(&id("sample-curve")), Some(&curve));
    assert_eq!(cold.body(&id("mixed-body")).unwrap(), &canonical_body);
    cold.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(cold.entities().count(), 0);
}

#[test]
fn p3_mixed_checkpoint_rejects_invalid_late_member_stale_revision_and_mislabeled_schema() {
    let mut session = KernelSessionV2::new("mixed").unwrap();
    session.execute(line("existing")).unwrap();
    let old = session.export_checkpoint_json().unwrap();
    let make_body = || KernelEntityV2::Body {
        body: body("saved-only-after-success"),
    };
    let mut invalid = mixed_non_metre_curve("rational");
    if let KernelEntityV2::Curve {
        curve: Curve3D::NurbsCurve { curve },
        ..
    } = &mut invalid
    {
        curve.control_points[1].weight = 0.;
    }
    assert!(session
        .import_entities_atomic_at(1, vec![make_body(), invalid])
        .is_err());
    assert!(matches!(
        session.import_entities_atomic_at(0, vec![make_body(), mixed_non_metre_curve("rational")]),
        Err(KernelSessionErrorV2::StaleRevision { .. })
    ));
    assert_eq!(session.export_checkpoint_json().unwrap(), old);
    assert_eq!(checkpoint(&session)["schema"], "tomo.session-history/1");
    session
        .import_entities_atomic_at(1, vec![make_body(), mixed_non_metre_curve("rational")])
        .unwrap();
    let mut archived = checkpoint(&session);
    assert_eq!(archived["schema"], "tomo.session-history/2");
    let mut corrupt = archived.clone();
    let snap = corrupt["snapshots"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|row| row["kind"] == "nurbs_curve")
        .unwrap();
    snap["controls"][1][3] = json!(0.);
    assert!(open(&corrupt).is_err());
    archived["schema"] = json!("tomo.session-history/1");
    assert!(open(&archived).is_err());
}

#[test]
fn wave_a_archive_keeps_true_circle_arc_and_knots_through_cold_redo() {
    use crate::brep::v2::ParameterRange;
    let mut root = KernelSessionV2::new("wave-a-original").unwrap();
    root.execute(KernelCommandV2::Circle {
        id: id("analytic-circle"),
        placement: placement(),
        radius: 2.5,
    }).unwrap();
    root.execute(KernelCommandV2::Arc {
        id: id("analytic-arc"),
        placement: placement(),
        radius: 3.,
        angles: ParameterRange { min: 5.5, max: 7.0 },
    }).unwrap();
    root.import_entities_atomic_at(2, vec![mixed_non_metre_curve("original-nurbs")]).unwrap();
    let entities: Vec<_> = root.entities().map(|(_, entity)| entity.clone()).collect();
    root.execute(KernelCommandV2::Undo {}).unwrap();
    root.execute(KernelCommandV2::Undo {}).unwrap();
    let archived = checkpoint(&root);
    assert_eq!(archived["schema"], "tomo.session-history/3");
    for (snapshot_kind, assertion) in [("circle", "frame"), ("arc", "angles"), ("nurbs_curve", "knots")] {
        assert!(archived["snapshots"].as_array().unwrap().iter()
            .any(|s| s["kind"] == snapshot_kind && s.get(assertion).is_some()));
    }
    let mut cold = open(&archived).unwrap();
    assert_eq!(cold.history_depths(), (1, 2));
    assert_eq!(checkpoint(&cold), archived);
    cold.execute(KernelCommandV2::Redo {}).unwrap();
    cold.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(cold.entities().map(|(_, entity)| entity.clone()).collect::<Vec<_>>(), entities);
    assert!(matches!(cold.entity(&id("analytic-circle")),
        Some(KernelEntityV2::Curve { curve: Curve3D::Circle { .. }, .. })));
    assert!(matches!(cold.entity(&id("analytic-arc")),
        Some(KernelEntityV2::Curve { curve: Curve3D::Arc { .. }, .. })));

    let mut downgrade = archived.clone();
    downgrade["schema"] = json!("tomo.session-history/2");
    assert!(open(&downgrade).is_err());

    let mut wrong_arc = archived.clone();
    let arc = wrong_arc["snapshots"].as_array_mut().unwrap().iter_mut()
        .find(|s| s["kind"] == "arc").unwrap();
    arc["angles"] = json!([6., 5.]);
    assert!(open(&wrong_arc).is_err());

    let mut inverted_frame = archived.clone();
    let circle = inverted_frame["snapshots"].as_array_mut().unwrap().iter_mut()
        .find(|s| s["kind"] == "circle").unwrap();
    circle["frame"][3] = json!([0., 0., -1.]);
    assert!(open(&inverted_frame).is_err());
    assert_eq!(checkpoint(&root), archived);
}

#[test]
fn derived_checkpoint_saves_retired_topology_but_rebuilds_all_retained_reservations() {
    let mut live = KernelSessionV2::new("derived-working-history").unwrap();
    live.import_bodies_atomic_at(0, vec![body("initial")]).unwrap();
    let retired = live.execute(KernelCommandV2::Copy {
        body: BodyId("initial".into()),
        new_body: BodyId("abandoned-copy".into()),
    }).unwrap();
    assert_eq!(retired.revision, 2);
    live.execute(KernelCommandV2::Undo {}).unwrap();
    live.execute(KernelCommandV2::Copy {
        body: BodyId("initial".into()),
        new_body: BodyId("retained-copy".into()),
    }).unwrap();
    // Keep a real redo-capable edit too, not only the current scene.
    live.execute(KernelCommandV2::Undo {}).unwrap();
    let full = live.export_checkpoint_json_compact().unwrap();
    let packed = live.export_checkpoint_json_derived_reservations().unwrap();
    let legacy: Value = serde_json::from_str(&full).unwrap();
    let thin: Value = serde_json::from_str(&packed).unwrap();
    assert_eq!(legacy["schema"], "tomo.session-history/7");
    assert_eq!(thin["schema"], "tomo.session-history/8");
    assert_eq!(thin["snapshots"], legacy["snapshots"]);
    assert_eq!(thin["edits"], legacy["edits"]);
    let extras = thin["allocated_topology"].as_array().unwrap();
    assert_eq!(extras.len(), 58);
    assert!(extras.iter().all(|r| r["body"] == "abandoned-copy"));
    assert!(packed.len() < full.len());
    let mut cold = KernelSessionV2::import_checkpoint_json("derived-cold", &packed).unwrap();
    assert_eq!(cold.allocated, live.allocated);
    assert_eq!(cold.allocated_topology, live.allocated_topology);
    assert_eq!(cold.export_checkpoint_json_compact().unwrap(), full);
    assert_eq!(cold.export_checkpoint_json_derived_reservations().unwrap(), packed);
    assert_eq!(cold.history_depths(), (1, 1));
    assert_eq!(cold.execute(KernelCommandV2::Redo {}).unwrap(), live.execute(KernelCommandV2::Redo {}).unwrap());
    assert_eq!(cold.execute(KernelCommandV2::Undo {}).unwrap(), live.execute(KernelCommandV2::Undo {}).unwrap());
    assert!(matches!(cold.execute(KernelCommandV2::Copy {
        body: BodyId("initial".into()), new_body: BodyId("abandoned-copy".into()),
    }), Err(KernelSessionErrorV2::DuplicateEntity(_))));
    assert_eq!(cold.export_checkpoint_json_compact().unwrap(), live.export_checkpoint_json_compact().unwrap());

    let owner = legacy["allocated_topology"].as_array().unwrap().iter().find(|r|r["body"]=="initial").unwrap();
    let mut collision=thin.clone();
    collision["allocated_topology"].as_array_mut().unwrap().push(owner.clone());
    assert!(open(&collision).is_err(), "explicit extras cannot overwrite a derived reservation");
    let mut duplicate=thin.clone();
    duplicate["allocated_topology"].as_array_mut().unwrap().push(extras[0].clone());
    assert!(open(&duplicate).is_err());
    let mut wrong_snapshot=thin.clone();
    wrong_snapshot["edits"][0]["records"][0]["after"]=json!(usize::MAX);
    assert!(open(&wrong_snapshot).is_err());
    assert!(KernelSessionV2::import_checkpoint_json("truncated", &packed[..packed.len()-1]).is_err());
}

#[test]
fn rejected_copy_candidate_cannot_poison_live_history_or_reserve_destination_ids() {
    use super::session_batch_types::{BatchCopyV2, BatchDestinationV2, BatchTargetV2};
    let mut live = KernelSessionV2::new("bounded-copy").unwrap();
    live.import_bodies_atomic_at(0,vec![body("source")]).unwrap();
    let before=live.export_checkpoint_json_compact().unwrap();
    let op=KernelCommandV2::CopyBatch {
        copies:vec![BatchCopyV2 {
            source:BatchTargetV2::Entity{id:id("source")},
            destination:BatchDestinationV2::Entity{entity_id:id("reusable-destination"),object_id:None},
        }],
        transform:None,
    };
    let staged=live.prepare(op.clone()).unwrap().unwrap();
    assert!(live.commit_copy_with_checkpoint_budget(staged,2,false,1_024).is_err());
    assert_eq!(live.revision(),1);
    assert_eq!(live.export_checkpoint_json_compact().unwrap(),before);
    assert_eq!(live.execute_at(1,op).unwrap().revision,2);
    assert!(live.entity(&id("reusable-destination")).is_some());
}

#[test]
fn typed_translation_rows_above_generic_array_limit_share_one_durable_undo() {
    use super::session_batch_types::{BatchArrayPatternV2, BatchDestinationV2, BatchTargetV2};
    let mut live=KernelSessionV2::new("translated-many-root-points").unwrap();
    let n=4096u32;
    let name=|i|id(&format!("p-{i}"));
    let scene=(0..n).map(|i|KernelEntityV2::Point{id:name(i),point:Vec3::new(f64::from(i),0.,0.)}).collect();
    live.import_entities_atomic_at(0,scene).unwrap();
    let stations=[Vec3::new(0.,2.,0.),Vec3::new(0.,4.,0.)];
    let targets=(0..n).map(|i|BatchTargetV2::Entity{id:name(i)}).collect();
    let outputs=(0..2).flat_map(|s|(0..n).map(move |i|BatchDestinationV2::Entity{
        entity_id:id(&format!("copy-{s}-{i}")),object_id:None
    })).collect();
    let cmd=KernelCommandV2::ArrayBatch{targets,pattern:BatchArrayPatternV2::Translations{
        world_displacements:stations.to_vec()
    },outputs};
    let wire=serde_json::to_string(&cmd).unwrap();
    let decoded=serde_json::from_str(&wire).unwrap();
    let reply=live.execute_copy_batch_summary_at(1,decoded).unwrap();
    let KernelOutputV2::Edited{change}=reply.output else{panic!("array needs one native edit")};
    assert_eq!(change.upserted.len(),8192);
    assert_eq!(live.entities().count(),12288);
    assert_eq!(live.entity(&id("copy-1-4095")),
        Some(&KernelEntityV2::Point{id:id("copy-1-4095"),point:Vec3::new(4095.,4.,0.)}));
    let text=live.export_checkpoint_json().unwrap();
    let mut cold=KernelSessionV2::import_checkpoint_json("translation-cold",&text).unwrap();
    assert_eq!(text,cold.export_checkpoint_json().unwrap());
    cold.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(cold.entities().count(),4096);
    cold.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(cold.entities().count(),12288);
}
