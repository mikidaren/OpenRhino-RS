//! Exercise the real transport and cold history, not source spellings.
use super::*;

fn base() -> KernelSessionV2 {
    create(vec![
        line("source", p(0., 0., 0.), p(8., 0., 0.)),
        line("two", p(2., -4., 0.), p(2., 4., 0.)),
        line("six", p(6., -4., 0.), p(6., 4., 0.)),
        line("right", p(10., -4., 0.), p(10., 4., 0.)),
        line("left", p(-2., -4., 0.), p(-2., 4., 0.)),
    ])
}
fn picked(s: &mut KernelSessionV2, ed: serde_json::Value) -> Result<KernelReplyV2> {
    let packet = json!({"type":"curve_edit","edits":[ed]});
    let cmd = serde_json::from_value(packet).unwrap();
    s.execute(cmd)
}
fn segment(x: f64, y: f64, q: f64, r: f64) -> Curve3D {
    Curve3D::Line {
        start: p(x, y, 0.),
        end: p(q, r, 0.),
    }
}

#[test]
fn wave_m1_pick_trim_removes_clicked_interval_selectively_one_history_item() {
    let mut s = base();
    let before = s.export_checkpoint_json().unwrap();
    let ed = json!({"operation":"trim_picked","chart":xy(),"curve":"source","cutters":["two","six"],"pick":[4.,0.1],"output_prefix":"survivor"});
    picked(&mut s, ed).unwrap();
    assert_eq!(curve(&s, "source"), segment(0., 0., 2., 0.));
    assert_eq!(curve(&s, "survivor:1"), segment(6., 0., 8., 0.));
    assert_eq!(curve(&s, "two"), segment(2., -4., 2., 4.));
    let after = s.export_checkpoint_json().unwrap();
    let mut s = KernelSessionV2::import_checkpoint_json("cold", &after).unwrap();
    s.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(curve(&s, "source"), segment(0., 0., 8., 0.));
    assert!(s.entity(&id("survivor:1")).is_none());
    s.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(curve(&s, "survivor:1"), segment(6., 0., 8., 0.));
    assert_ne!(before, after);
}
#[test]
fn wave_m1_pick_offset_cursor_selects_signed_side_or_throughpoint_and_preserves_input() {
    for (distance, y, want) in [(Some(2.), 0.3, 2.), (Some(2.), -0.3, -2.), (None, 3., 3.)] {
        let mut s = base();
        let ed = json!({"operation":"offset_picked","chart":xy(),"curve":"source","distance":distance,"pick":[3.,y],"output_prefix":"off"});
        picked(&mut s, ed).unwrap();
        assert_eq!(curve(&s, "off:1"), segment(0., want, 8., want));
        assert_eq!(curve(&s, "source"), segment(0., 0., 8., 0.));
        s.execute(KernelCommandV2::Undo {}).unwrap();
        assert!(s.entity(&id("off:1")).is_none());
    }
}
#[test]
fn wave_m1_pick_extend_nearest_end_to_first_finite_boundary_undo() {
    for (x, expected) in [
        (0.1, segment(-2., 0., 8., 0.)),
        (7.9, segment(0., 0., 10., 0.)),
    ] {
        let mut s = base();
        let ed = json!({"operation":"extend_picked","chart":xy(),"curve":"source","cutters":["right","left"],"pick":[x,0.25]});
        picked(&mut s, ed).unwrap();
        assert_eq!(curve(&s, "source"), expected);
        s.execute(KernelCommandV2::Undo {}).unwrap();
        assert_eq!(curve(&s, "source"), segment(0., 0., 8., 0.));
    }
}
#[test]
fn wave_m1_pick_rejects_split_node_tied_ends_zero_side_and_rolls_back_late_failure() {
    let mut s = base();
    let before = s.export_checkpoint_json().unwrap();
    for ed in [
        json!({"operation":"trim_picked","chart":xy(),"curve":"source","cutters":["two"],"pick":[2.,0.],"output_prefix":"r"}),
        json!({"operation":"extend_picked","chart":xy(),"curve":"source","cutters":["right","left"],"pick":[4.,0.]}),
        json!({"operation":"offset_picked","chart":xy(),"curve":"source","distance":1.,"pick":[3.,0.],"output_prefix":"r"}),
    ] {
        assert!(picked(&mut s, ed).is_err());
        assert_eq!(before, s.export_checkpoint_json().unwrap());
    }
    let first = json!({"operation":"trim_picked","chart":xy(),"curve":"source","cutters":["two","six"],"pick":[4.,0.],"output_prefix":"r"});
    let bad = json!({"operation":"extend_picked","chart":xy(),"curve":"six","cutters":["nonexistent"],"pick":[6.,3.]});
    let cmd = serde_json::from_value(json!({"type":"curve_edit","edits":[first,bad]})).unwrap();
    assert!(s.execute(cmd).is_err());
    assert_eq!(before, s.export_checkpoint_json().unwrap());
}

fn authored_scene(locked: bool) -> KernelSessionV2 {
    use crate::brep::v2::session_document::*;
    let uuid = |n| DocumentIdV2(format!("00000000-0000-0000-0000-{n:012x}"));
    let mut s = base();
    let layer = DocumentLayerV2 {
        id: uuid(1),
        name: "Curves".into(),
        parent: None,
        material: None,
        color: [1, 2, 3, 0],
        plot_color: [0; 4],
        plot_weight_mm: 0.25,
        visible: true,
        locked,
        expanded: true,
    };
    s.execute(KernelCommandV2::DocumentEdit {
        edit: DocumentEditV2::Initialize(layer),
    })
    .unwrap();
    let object = DocumentObjectV2 {
        id: uuid(2),
        name: "axis".into(),
        layer: uuid(1),
        material: None,
        material_source: DocumentMaterialSourceV2::Layer,
        owner: DocumentOwnerV2::Model,
        mode: DocumentObjectModeV2::Normal,
        geometry: DocumentGeometryV2::SessionEntity { id: id("source") },
    };
    s.execute(KernelCommandV2::DocumentEdit {
        edit: DocumentEditV2::Attach(vec![object]),
    })
    .unwrap();
    s
}
#[test]
fn wave_m1_pick_linked_trim_preserves_authored_layer_and_replays_exact_history() {
    let mut s = authored_scene(false);
    let before = s.document_graph().unwrap().clone();
    let ed = json!({"operation":"trim_picked","chart":xy(),"curve":"source","cutters":["two","six"],"pick":[4.,0.],"output_prefix":"survivor"});
    picked(&mut s, ed).unwrap();
    assert!(s.entity(&id("source")).is_none());
    assert_eq!(curve(&s, "survivor:1"), segment(0., 0., 2., 0.));
    assert_eq!(curve(&s, "survivor:2"), segment(6., 0., 8., 0.));
    let after = s.document_graph().unwrap().clone();
    assert_eq!(after.objects.len(), 2);
    assert!(after.objects.iter().all(|r| r.name == "axis"
        && r.layer == before.objects[0].layer
        && r.material_source == before.objects[0].material_source));
    let cp = s.export_checkpoint_json().unwrap();
    let mut cold = KernelSessionV2::import_checkpoint_json("cold", &cp).unwrap();
    cold.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(cold.document_graph(), Some(&before));
    assert_eq!(curve(&cold, "source"), segment(0., 0., 8., 0.));
    cold.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(cold.document_graph(), Some(&after));
}
#[test]
fn wave_m1_pick_offset_inherits_layer_without_editing_locked_source() {
    let ed = json!({"operation":"offset_picked","chart":xy(),"curve":"source","distance":2.,"pick":[4.,-1.],"output_prefix":"off"});
    let mut locked = authored_scene(true);
    let pre = locked.export_checkpoint_json().unwrap();
    assert!(picked(&mut locked, ed.clone()).is_err());
    assert_eq!(locked.export_checkpoint_json().unwrap(), pre);
    let mut s = authored_scene(false);
    picked(&mut s, ed).unwrap();
    let g = s.document_graph().unwrap();
    assert_eq!(g.objects[0].layer, g.objects[1].layer);
    assert_eq!(curve(&s, "off:1"), segment(0., -2., 8., -2.));
    let cp = s.export_checkpoint_json().unwrap();
    let mut cold = KernelSessionV2::import_checkpoint_json("cold", &cp).unwrap();
    cold.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(cold.document_graph().unwrap().objects.len(), 1);
    assert!(cold.entity(&id("off:1")).is_none());
}

#[test]
fn wave_m1_pick_trim_multiple_intervals_of_same_curve_one_transaction() {
    let mut s = base();
    let ed = json!({"operation":"trim_picked","chart":xy(),"curve":"source","cutters":["two","six"],
        "pick":[1.,0.],"additional_picks":[[7.,0.],[7.2,0.]],"output_prefix":"r"});
    picked(&mut s, ed).unwrap();
    assert_eq!(curve(&s, "source"), segment(2., 0., 6., 0.));
    assert!(s.entity(&id("r:1")).is_none());
    s.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(curve(&s, "source"), segment(0., 0., 8., 0.));
}
#[test]
fn wave_m1_pick_trim_all_intervals_deletes_only_target_one_undo() {
    for mut s in [base(), authored_scene(false)] {
        let old_graph = s.document_graph().cloned();
        let ed = json!({"operation":"trim_picked","chart":xy(),"curve":"source","cutters":["two","six"],
            "pick":[1.,0.],"additional_picks":[[4.,0.],[7.,0.]],"output_prefix":"r"});
        picked(&mut s, ed).unwrap();
        assert!(s.entity(&id("source")).is_none());
        assert!(s.entity(&id("two")).is_some());
        let cp = s.export_checkpoint_json().unwrap();
        let mut cold = KernelSessionV2::import_checkpoint_json("cold", &cp).unwrap();
        cold.execute(KernelCommandV2::Undo {}).unwrap();
        assert_eq!(curve(&cold, "source"), segment(0., 0., 8., 0.));
        assert_eq!(cold.document_graph(), old_graph.as_ref());
    }
}

fn mixed_scene() -> KernelSessionV2 {
    let mut s = authored_scene(false);
    s.execute(KernelCommandV2::Line {
        id: id("loose"),
        start: p(0., 1., 0.),
        end: p(8., 1., 0.),
    })
    .unwrap();
    s
}
fn trim_pair() -> KernelCommandV2 {
    serde_json::from_value(json!({"type":"curve_edit","edits":[
        {"operation":"trim_picked","chart":xy(),"curve":"source","cutters":["two","six"],"pick":[4.,0.],"output_prefix":"a"},
        {"operation":"trim_picked","chart":xy(),"curve":"loose","cutters":["two","six"],"pick":[7.,1.],"output_prefix":"b"}
    ]})).unwrap()
}
#[test]
fn wave_m1_pick_mixed_linked_loose_trim_replays_geometry_layers_and_future_reservations() {
    let mut s = mixed_scene();
    let old = s.document_graph().unwrap().clone();
    s.execute(trim_pair()).unwrap();
    assert!(s.entity(&id("source")).is_none());
    assert_eq!(curve(&s, "loose"), segment(0., 1., 2., 1.));
    assert_eq!(curve(&s, "b:1"), segment(2., 1., 6., 1.));
    let after = s.document_graph().unwrap().clone();
    assert_eq!(after.objects.len(), 2);
    let later = json!({"operation":"offset_picked","chart":xy(),"curve":"a:1","distance":2.,"pick":[1.,-1.],"output_prefix":"future"});
    picked(&mut s, later).unwrap();
    s.execute(KernelCommandV2::Undo {}).unwrap();
    let cp = s.export_checkpoint_json().unwrap();
    let mut cold = KernelSessionV2::import_checkpoint_json("cold", &cp).unwrap();
    assert_eq!(cold.export_checkpoint_json().unwrap(), cp);
    assert_eq!(cold.document_graph(), Some(&after));
    cold.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(cold.document_graph(), Some(&old));
    assert_eq!(curve(&cold, "loose"), segment(0., 1., 8., 1.));
    cold.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(cold.document_graph(), Some(&after));
}
#[test]
fn wave_m1_pick_mixed_witness_tampered_pick_graph_or_missing_proof_rejected() {
    let mut s = mixed_scene();
    s.execute(trim_pair()).unwrap();
    let archive: serde_json::Value =
        serde_json::from_str(&s.export_checkpoint_json().unwrap()).unwrap();
    let end = archive["edits"].as_array().unwrap().len() - 1;
    for variant in 0..4 {
        let mut broken = archive.clone();
        let event = &mut broken["edits"][end];
        match variant {
            0 => {
                event.as_object_mut().unwrap().remove("mixed_witness");
            }
            1 => event["mixed_witness"]["operation"]["edits"][0]["pick"] = json!([1., 0.]),
            2 => event["document"]["objects"][0]["name"] = json!("forged metadata"),
            _ => event["mixed_witness"] = serde_json::Value::Null,
        }
        assert!(
            KernelSessionV2::import_checkpoint_json("reject", &broken.to_string()).is_err(),
            "variant {variant}"
        );
    }
}
#[test]
fn wave_m1_pick_mixed_split_linked_and_loose_sources_same_knife_one_cold_undo() {
    let mut s = mixed_scene();
    let old = s.document_graph().unwrap().clone();
    let cmd:KernelCommandV2=serde_json::from_value(json!({"type":"replace_exact","edit":{
        "operation":"split_batch","targets":["source","loose"],"cutters":["two"],"points":[],"chart":xy(),"output_prefix":"section"
    }})).unwrap();
    s.execute(cmd).unwrap();
    assert_eq!(s.document_graph().unwrap().objects.len(), 2);
    assert_eq!(curve(&s, "section:0:0"), segment(0., 0., 2., 0.));
    assert_eq!(curve(&s, "section:1:1"), segment(2., 1., 8., 1.));
    let cp = s.export_checkpoint_json().unwrap();
    let mut cold = KernelSessionV2::import_checkpoint_json("cold", &cp).unwrap();
    cold.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(cold.document_graph(), Some(&old));
    assert_eq!(curve(&cold, "source"), segment(0., 0., 8., 0.));
    assert_eq!(curve(&cold, "loose"), segment(0., 1., 8., 1.));
}

#[test]
fn wave_m1_pick_linked_join_rejects_valid_but_unrelated_metadata_in_its_checkpoint() {
    use crate::brep::v2::session_document::*;
    let mut s = authored_scene(false);
    s.execute(KernelCommandV2::Line {
        id: id("adjacent"),
        start: p(8., 0., 0.),
        end: p(12., 0., 0.),
    })
    .unwrap();
    let mut object = s.document_graph().unwrap().objects[0].clone();
    object.id = DocumentIdV2("00000000-0000-0000-0000-000000000004".into());
    object.geometry = DocumentGeometryV2::SessionEntity { id: id("adjacent") };
    s.execute(KernelCommandV2::DocumentEdit {
        edit: DocumentEditV2::Attach(vec![object]),
    })
    .unwrap();
    let cmd=serde_json::from_value(json!({"type":"replace_exact","edit":{"operation":"join","sources":["source","adjacent"],"result":"joined","closed":false,"chart":xy()}})).unwrap();
    s.execute(cmd).unwrap();
    let cp = s.export_checkpoint_json().unwrap();
    let mut broken: serde_json::Value = serde_json::from_str(&cp).unwrap();
    assert_eq!(broken["schema"], "tomo.session-history/6");
    let idx = broken["edits"].as_array().unwrap().len() - 1;
    broken["edits"][idx]["document"]["layers"][0]["name"] = json!("unrelated layer change");
    assert!(KernelSessionV2::import_checkpoint_json("bad", &broken.to_string()).is_err());
    let mut cold = KernelSessionV2::import_checkpoint_json("cold", &cp).unwrap();
    cold.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(curve(&cold, "source"), segment(0., 0., 8., 0.));
    assert_eq!(curve(&cold, "adjacent"), segment(8., 0., 12., 0.));
}

#[test]
fn wave_m1_pick_witness_uuid_seed_survives_later_splits_and_discarded_redo_branch() {
    let mut s = mixed_scene();
    // Two exact half splits (0..8 at 4, then 4..8 at 6). This test
    // exercises UUID history, not a non-dyadic line/cutter quotient.
    s.execute(KernelCommandV2::Line {
        id: id("four"),
        start: p(4., -4., 0.),
        end: p(4., 4., 0.),
    })
    .unwrap();
    let original = s.document_graph().unwrap().clone();
    let split = |targets: [&str; 2], knife: &str, prefix: &str| {
        serde_json::from_value(json!({"type":"replace_exact","edit":{
            "operation":"split_batch","targets":targets,"cutters":[knife],"points":[],
            "chart":xy(),"output_prefix":prefix
        }}))
        .unwrap()
    };
    let ids = |g: &DocumentGraphV2| {
        g.objects
            .iter()
            .map(|o| o.id.clone())
            .collect::<BTreeSet<_>>()
    };
    s.execute(split(["source", "loose"], "four", "first"))
        .unwrap();
    let first = s.document_graph().unwrap().clone();
    let first_tail = ["first:0:1", "first:1:1"];
    // Second event encounters occupied sequential UUIDs from the first.
    s.execute(split(first_tail, "six", "discarded")).unwrap();
    let discarded = ids(s.document_graph().unwrap())
        .difference(&ids(&first))
        .cloned()
        .collect::<BTreeSet<_>>();
    assert_eq!(discarded.len(), 2);
    s.execute(KernelCommandV2::Undo {}).unwrap();
    // Redo is discarded, but all UUIDs from that branch remain reserved.
    s.execute(split(first_tail, "six", "kept")).unwrap();
    let kept = s.document_graph().unwrap().clone();
    assert!(ids(&kept).is_disjoint(&discarded));
    let cp = s.export_checkpoint_json().unwrap();
    let archive: serde_json::Value = serde_json::from_str(&cp).unwrap();
    assert_eq!(archive["witnessed"].as_array().unwrap().len(), 2);
    let ledger = archive["allocated_document"].as_array().unwrap();
    assert!(discarded.iter().all(|u| ledger.contains(&json!(u.0))));
    let mut cold = KernelSessionV2::import_checkpoint_json("reopened", &cp).unwrap();
    assert_eq!(cold.export_checkpoint_json().unwrap(), cp);
    assert_eq!(cold.document_graph(), Some(&kept));
    assert!(cold.entity(&id("kept:0:0")).is_some());
    assert!(cold.entity(&id("discarded:0:0")).is_none());
    cold.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(cold.document_graph(), Some(&first));
    cold.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(cold.document_graph(), Some(&original));
    cold.execute(KernelCommandV2::Redo {}).unwrap();
    cold.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(cold.document_graph(), Some(&kept));
}
