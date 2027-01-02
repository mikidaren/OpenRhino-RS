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
fn single_line_offset_side_rejects_exact_collinearity_and_budget_exhaustion() {
    let mut s = create(vec![
        line("rail", p(0., 0., 0.), p(15., 20., 0.)),
        line("keep", p(2., 2., 0.), p(6., 9., 0.)),
    ]);
    let before = s.export_checkpoint_json().unwrap();
    for (distance, pick, reason) in [
        (Some(5.), [3., 4.], "side pick lies on source"),
        (None, [3., 4.], "side pick lies on source"),
        (Some(0.), [-4., 3.], "expected positive offset distance"),
        // Exact subtraction of widely separated exponents exceeds the
        // bounded determinant budget. Do not fall back to a rounded sign.
        (
            Some(5.),
            [2.0_f64.powi(500), 1.],
            "bounded exact dyadic arithmetic profile",
        ),
    ] {
        let edit = json!({"operation":"offset_picked","chart":xy(),"curve":"rail",
            "distance":distance,"pick":pick,"output_prefix":"off"});
        let error = picked(&mut s, edit).unwrap_err().to_string();
        assert!(error.contains(reason), "{error}");
        assert_eq!(s.export_checkpoint_json().unwrap(), before);
    }
}

#[test]
fn single_line_offset_side_reverses_with_traversal_not_with_world_pick() {
    for reverse in [false, true] {
        let (a, b) = if reverse {
            (p(3., 4., 0.), p(0., 0., 0.))
        } else {
            (p(0., 0., 0.), p(3., 4., 0.))
        };
        let mut s = create(vec![
            line("rail", a, b),
            line("keep", p(7., 1., 0.), p(9., 6., 0.)),
        ]);
        let edit = json!({"operation":"offset_picked","chart":xy(),"curve":"rail",
            "distance":5.,"pick":[-4.,3.],"output_prefix":"off"});
        picked(&mut s, edit).unwrap();
        let expected = if reverse {
            segment(-1., 7., -4., 3.)
        } else {
            segment(-4., 3., -1., 7.)
        };
        assert_eq!(curve(&s, "off:1"), expected);
        assert_eq!(curve(&s, "rail"), Curve3D::Line { start: a, end: b });
        assert_eq!(curve(&s, "keep"), segment(7., 1., 9., 6.));
        let snapshot = s.export_checkpoint_json().unwrap();
        let mut cold = KernelSessionV2::import_checkpoint_json("cold", &snapshot).unwrap();
        cold.execute(KernelCommandV2::Undo {}).unwrap();
        assert!(cold.entity(&id("off:1")).is_none());
        cold.execute(KernelCommandV2::Redo {}).unwrap();
        assert_eq!(curve(&cold, "off:1"), expected);
        assert_eq!(curve(&cold, "keep"), segment(7., 1., 9., 6.));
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
fn extend_picked_stops_at_the_first_native_rational_boundary_and_replays_the_line() {
    let mut s = create(vec![
        line("source", p(0., 0., 0.), p(2., 0., 0.)),
        line("far", p(7., -2., 0.), p(7., 2., 0.)),
    ]);
    s.execute(KernelCommandV2::NurbsCurve {
        id: id("curved"), degree: 2, knots: vec![0., 0., 0., 1., 1., 1.],
        controls: vec![[2., -1., 0., 1.], [4.5, 0., 0., 2.], [4., 1., 0., 1.]],
        closed: false,
    }).unwrap();
    let boundary = curve(&s, "curved");
    let old = segment(0., 0., 2., 0.);
    // Homogeneous Y=2u-1, so the unique contact is at u=1/2.
    // X=(2/4+4.5+4/4)/(1/4+1+1/4)=4, not a far linear stop.
    let expected = segment(0., 0., 4., 0.);
    let revision = s.revision();
    let before = s.export_checkpoint_json().unwrap();
    let edit = json!({"operation":"extend_picked","chart":xy(),"curve":"source",
        "cutters":["far","curved"],"pick":[1.9,0.]});
    let cmd: KernelCommandV2 = serde_json::from_value(json!({"type":"curve_edit","edits":[edit]})).unwrap();
    let draft = || KernelCommandV2::Preview {
        owner: "rational-boundary-extend".into(), base_revision: revision, edit: Box::new(cmd.clone()),
    };
    let KernelOutputV2::Preview { lease, change } = s.execute(draft()).unwrap().output
        else { panic!("native Extend preview"); };
    assert_eq!(change.upserted, [id("source")]);
    assert!(change.removed.is_empty());
    assert_eq!(s.preview_entity(&lease, &id("source")).unwrap(), Some(&KernelEntityV2::Curve {
        id: id("source"), curve: expected.clone(),
    }));
    assert_eq!(s.revision(), revision);
    assert_eq!(s.export_checkpoint_json().unwrap(), before);
    s.execute(KernelCommandV2::CancelPreview { lease }).unwrap();
    assert_eq!(s.export_checkpoint_json().unwrap(), before);

    let KernelOutputV2::Preview { lease, .. } = s.execute(draft()).unwrap().output
        else { panic!("native Extend preview"); };
    s.execute(KernelCommandV2::CommitPreview { lease }).unwrap();
    assert_eq!(s.revision(), revision + 1);
    assert_eq!(curve(&s, "source"), expected);
    assert_eq!(curve(&s, "curved"), boundary);
    let checkpoint = s.export_checkpoint_json().unwrap();
    let mut cold = KernelSessionV2::import_checkpoint_json("cold", &checkpoint).unwrap();
    assert_eq!(curve(&cold, "source"), expected);
    assert_eq!(curve(&cold, "curved"), boundary);
    cold.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(curve(&cold, "source"), old);
    cold.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(curve(&cold, "source"), expected);
    assert_eq!(curve(&cold, "curved"), boundary);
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
    attach_source(base(), locked)
}

fn attach_source(mut s: KernelSessionV2, locked: bool) -> KernelSessionV2 {
    use crate::brep::v2::session_document::*;
    let uuid = |n| DocumentIdV2(format!("00000000-0000-0000-0000-{n:012x}"));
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
fn authored_single_offset_native_preview_matches_one_commit_and_cold_history() {
    for (distance, pick, y) in [(Some(2.), [4., -1.], -2.), (None, [4., 3.], 3.)] {
        let mut s = authored_scene(false);
        let base_revision = s.revision();
        let before = s.export_checkpoint_json().unwrap();
        let old_graph = s.document_graph().unwrap().clone();
        let edit = json!({"operation":"offset_picked","chart":xy(),"curve":"source","distance":distance,
            "pick":pick,"output_prefix":"off"});
        let command: KernelCommandV2 = serde_json::from_value(json!({"type":"curve_edit","edits":[edit]})).unwrap();
        let preview = || KernelCommandV2::Preview {
            owner: "single-offset".into(), base_revision, edit: Box::new(command.clone()),
        };
        let result = s.execute(preview()).unwrap();
        let KernelOutputV2::Preview { lease, change } = result.output else { panic!("expected Offset preview"); };
        assert_eq!(change.upserted, [id("off:1")]);
        assert!(change.removed.is_empty());
        assert_eq!(change.document_upserted.len(), 1);
        assert_eq!(s.revision(), base_revision);
        assert_eq!(s.export_checkpoint_json().unwrap(), before);
        let expected = segment(0., y, 8., y);
        let staged = s.preview_entity(&lease, &id("off:1")).unwrap().unwrap().clone();
        assert_eq!(staged, KernelEntityV2::Curve { id: id("off:1"), curve: expected.clone() });
        let graph = s.preview_document_graph(&lease).unwrap().unwrap().clone();
        assert_eq!(&graph.objects[0], &old_graph.objects[0]);
        assert_eq!(graph.objects[1].layer, old_graph.objects[0].layer);
        assert_eq!(graph.objects[1].material_source, old_graph.objects[0].material_source);
        s.execute(KernelCommandV2::CancelPreview { lease }).unwrap();
        assert_eq!(s.export_checkpoint_json().unwrap(), before);

        let result = s.execute(preview()).unwrap();
        let KernelOutputV2::Preview { lease, .. } = result.output else { panic!("expected Offset preview"); };
        s.execute(KernelCommandV2::CommitPreview { lease }).unwrap();
        assert_eq!(s.revision(), base_revision + 1);
        assert_eq!(s.document_graph(), Some(&graph));
        assert_eq!(s.entity(&id("off:1")), Some(&staged));
        let mut direct = KernelSessionV2::import_checkpoint_json("direct", &before).unwrap();
        direct.execute(command).unwrap();
        assert_eq!(direct.entity(&id("off:1")), Some(&staged));
        assert_eq!(direct.document_graph(), Some(&graph));

        let mut cold = KernelSessionV2::import_checkpoint_json("cold", &s.export_checkpoint_json().unwrap()).unwrap();
        cold.execute(KernelCommandV2::Undo {}).unwrap();
        assert!(cold.entity(&id("off:1")).is_none());
        assert_eq!(cold.document_graph(), Some(&old_graph));
        cold.execute(KernelCommandV2::Redo {}).unwrap();
        assert_eq!(curve(&cold, "off:1"), expected);
        assert_eq!(cold.document_graph(), Some(&graph));
    }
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
        let command = serde_json::from_value(json!({"type":"curve_edit","edits":[ed.clone()]})).unwrap();
        let before = s.export_checkpoint_json().unwrap();
        let base_revision = s.revision();
        let preview = s.execute(KernelCommandV2::Preview {
            owner: "trim-preview".into(),
            base_revision,
            edit: Box::new(command),
        }).unwrap();
        let KernelOutputV2::Preview { lease, change } = preview.output else { panic!("expected Trim preview"); };
        assert!(change.upserted.is_empty());
        assert_eq!(change.removed, [id("source")]);
        assert!(s.preview_entity(&lease, &id("source")).unwrap().is_none());
        assert!(s.preview_entity(&lease, &id("two")).unwrap().is_some());
        if let Some(graph) = &old_graph {
            assert!(s.preview_document_graph(&lease).unwrap().unwrap().objects.is_empty());
            assert!(change.document_changed);
            assert_eq!(change.document_removed, [graph.objects[0].id.clone()]);
        }
        assert_eq!(s.revision(), base_revision);
        assert_eq!(s.export_checkpoint_json().unwrap(), before);
        s.execute(KernelCommandV2::CancelPreview { lease }).unwrap();
        assert_eq!(s.document_graph(), old_graph.as_ref());
        assert!(s.entity(&id("source")).is_some());
        let committed = picked(&mut s, ed).unwrap();
        let KernelOutputV2::Edited { change } = committed.output else { panic!("expected one Trim edit"); };
        assert!(change.upserted.is_empty());
        assert_eq!(change.removed, [id("source")]);
        if let Some(graph) = &old_graph {
            assert_eq!(change.document_removed, [graph.objects[0].id.clone()]);
        }
        assert_eq!(s.revision(), base_revision + 1);
        assert!(s.entity(&id("source")).is_none());
        assert!(s.entity(&id("two")).is_some());
        let cp = s.export_checkpoint_json().unwrap();
        let mut cold = KernelSessionV2::import_checkpoint_json("cold", &cp).unwrap();
        cold.execute(KernelCommandV2::Undo {}).unwrap();
        assert_eq!(curve(&cold, "source"), segment(0., 0., 8., 0.));
        assert_eq!(cold.document_graph(), old_graph.as_ref());
        cold.execute(KernelCommandV2::Redo {}).unwrap();
        assert!(cold.entity(&id("source")).is_none());
        assert!(cold.entity(&id("two")).is_some());
        assert_eq!(cold.document_graph(), s.document_graph());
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
fn native_split_keeps_fractional_oblique_seam_and_undo_without_flattening_skew_cutters() {
    for shift in [0., 1_000_000.] {
        let at = |x, y, z| p(shift + x, -shift + y, z);
        let cmd = || serde_json::from_value(json!({"type":"replace_exact","edit":{
            "operation":"split_batch","targets":["rail"],"cutters":["knife"],"points":[],
            "chart":xy(),"output_prefix":"section"
        }})).unwrap();
        let rail = Curve3D::Line { start: at(0., 0., 0.), end: at(4., 0., 0.) };
        for z in [0., 1.] {
            let mut session = create(vec![
                line("rail", at(0., 0., 0.), at(4., 0., 0.)),
                line("knife", at(0., -1., z), at(1., 2., z)),
            ]);
            let before = session.revision();
            if z != 0. {
                assert!(session.execute(cmd()).is_err());
                assert_eq!(session.revision(), before);
                assert_eq!(curve(&session, "rail"), rail);
                continue;
            }
            session.execute(cmd()).unwrap();
            assert_eq!(session.revision(), before + 1);
            let first = curve(&session, "section:0:0");
            let Curve3D::Line { start, end: seam } = first
                else { panic!("expected a native line") };
            assert_eq!(start, at(0., 0., 0.));
            assert!(seam.distance(at(1. / 3., 0., 0.)) <= GEOMETRY_TOLERANCE);
            assert_eq!(curve(&session, "section:0:1"), Curve3D::Line {
                start: seam, end: at(4., 0., 0.)
            });
            let cp = session.export_checkpoint_json().unwrap();
            let mut cold = KernelSessionV2::import_checkpoint_json("cold", &cp).unwrap();
            assert_eq!(curve(&cold, "section:0:0"), first);
            cold.execute(KernelCommandV2::Undo {}).unwrap();
            assert_eq!(curve(&cold, "rail"), rail);
            assert!(cold.entity(&id("section:0:0")).is_none());
        }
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

#[test]
fn through_point_oblique_offset_without_representable_scalar_distance() {
    let mut s = create(vec![
        line("rail", p(0., 0., 0.), p(4., 4., 0.)),
        line("other", p(0., 0., 0.), p(2., 1., 0.)),
    ]);
    let cmd = |curve: &str, pick: [f64; 2], prefix: &str| {
        json!({
            "operation":"offset_picked","chart":xy(),"curve":curve,
            "distance":null,"pick":pick,"output_prefix":prefix
        })
    };
    let before = s.export_checkpoint_json().unwrap();
    // A point beyond the finite rail is still not on the finite offset.
    assert!(picked(&mut s, cmd("rail", [10., 12.], "rejected")).is_err());
    assert_eq!(s.export_checkpoint_json().unwrap(), before);
    // The non-dyadic perpendicular translation produces a finite rail
    // containing the requested point instead of rejecting its representation.
    picked(&mut s, cmd("other", [0., 1.], "first")).unwrap();
    assert!(matches!(curve(&s, "first:1"), Curve3D::Line { start, end }
        if start.distance(p(-0.4, 0.8, 0.)) < 1e-9
        && end.distance(p(1.6, 1.8, 0.)) < 1e-9
        && (end - start).cross(p(0., 1., 0.) - start).length() < 1e-9));
    s.execute(KernelCommandV2::Undo {}).unwrap();
    assert!(s.entity(&id("first:1")).is_none());
    picked(&mut s, cmd("rail", [1., 3.], "out")).unwrap();
    assert_eq!(curve(&s, "out:1"), segment(-1., 1., 3., 5.));
    assert_eq!(curve(&s, "rail"), segment(0., 0., 4., 4.));
    assert_eq!(curve(&s, "other"), segment(0., 0., 2., 1.));
    let cp = s.export_checkpoint_json().unwrap();
    let mut reopened = KernelSessionV2::import_checkpoint_json("cold", &cp).unwrap();
    reopened.execute(KernelCommandV2::Undo {}).unwrap();
    assert!(reopened.entity(&id("out:1")).is_none());
    reopened.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(curve(&reopened, "out:1"), segment(-1., 1., 3., 5.));
}

fn picked_pair(distance: Option<f64>, pick: [f64; 2]) -> serde_json::Value {
    json!({"operation":"offset_picked","curve":"source","chart":xy(),"distance":distance,
        "pick":pick,"output_prefix":"pair","both_sides":true})
}

#[test]
fn picked_both_sides_wire_keeps_old_single_side_witnesses_unmodified() {
    let mut old = picked_pair(Some(2.), [4., 4.]);
    old.as_object_mut().unwrap().remove("both_sides");
    for flag in [None, Some(false), Some(true)] {
        let mut wire = old.clone();
        if let Some(v) = flag {
            wire["both_sides"] = json!(v);
        }
        let decoded = serde_json::from_value::<KernelCurveEditV2>(wire.clone()).unwrap();
        assert_eq!(
            serde_json::to_value(decoded).unwrap(),
            if flag == Some(true) {
                wire
            } else {
                old.clone()
            }
        );
    }
    let mut s = authored_scene(false);
    picked(&mut s, old).unwrap();
    assert!(s.entity(&id("pair:2")).is_none());
    let cp = s.export_checkpoint_json().unwrap();
    assert!(!cp.contains("both_sides"));
    let cold = KernelSessionV2::import_checkpoint_json("old", &cp).unwrap();
    assert_eq!(cold.export_checkpoint_json().unwrap(), cp);
}

#[test]
fn picked_both_sides_fixed_ids_group_and_layer_replay_in_one_edit() {
    use crate::brep::v2::session_document::*;
    let uuid = |n| DocumentIdV2(format!("00000000-0000-0000-0000-{n:012x}"));
    for y in [-3., 3.] {
        let mut s = authored_scene(false);
        let src = s.document_graph().unwrap().objects[0].clone();
        let keep = DocumentObjectV2 {
            id: uuid(3),
            name: "sentinel".into(),
            geometry: DocumentGeometryV2::SessionEntity { id: id("two") },
            ..src.clone()
        };
        s.execute(KernelCommandV2::DocumentEdit {
            edit: DocumentEditV2::Attach(vec![keep.clone()]),
        })
        .unwrap();
        s.execute(KernelCommandV2::DocumentEdit {
            edit: DocumentEditV2::Group(GroupEditV2::Group {
                id: uuid(4),
                name: "source group".into(),
                members: vec![src.id.clone(), keep.id.clone()],
            }),
        })
        .unwrap();
        let graph = s.document_graph().unwrap().clone();
        let (rail, other, rev) = (curve(&s, "source"), curve(&s, "two"), s.revision());
        picked(&mut s, picked_pair(Some(2.), [4., y])).unwrap();
        assert_eq!(s.revision(), rev + 1);
        let after = s.document_graph().unwrap().clone();
        assert_eq!(after.objects.len(), graph.objects.len() + 2);
        assert_eq!(after.groups, graph.groups);
        assert_eq!(&after.objects[..2], &graph.objects[..]);
        for (idx, key) in ["pair:1", "pair:2"].into_iter().enumerate() {
            let row = &after.objects[2 + idx];
            assert_ne!(row.id, src.id);
            assert_ne!(row.id, keep.id);
            assert_eq!(
                *row,
                DocumentObjectV2 {
                    id: row.id.clone(),
                    geometry: DocumentGeometryV2::SessionEntity { id: id(key) },
                    ..src.clone()
                }
            );
        }
        assert_ne!(after.objects[2].id, after.objects[3].id);
        assert_eq!(curve(&s, "pair:1"), segment(0., 2., 8., 2.));
        assert_eq!(curve(&s, "pair:2"), segment(0., -2., 8., -2.));
        assert_eq!(curve(&s, "source"), rail);
        assert_eq!(curve(&s, "two"), other);
        let cp = s.export_checkpoint_json().unwrap();
        let mut cold = KernelSessionV2::import_checkpoint_json("linked", &cp).unwrap();
        assert_eq!(cold.export_checkpoint_json().unwrap(), cp);
        cold.execute(KernelCommandV2::Undo {}).unwrap();
        assert_eq!(cold.document_graph(), Some(&graph));
        for key in ["pair:1", "pair:2"] {
            assert!(cold.entity(&id(key)).is_none());
        }
        cold.execute(KernelCommandV2::Redo {}).unwrap();
        assert_eq!(cold.document_graph(), Some(&after));
        assert_eq!(curve(&cold, "pair:1"), segment(0., 2., 8., 2.));
        assert_eq!(curve(&cold, "pair:2"), segment(0., -2., 8., -2.));
        assert_eq!(curve(&cold, "source"), rail);
        assert_eq!(curve(&cold, "two"), other);
    }
}

#[test]
fn picked_both_sides_late_collision_and_retired_id_are_atomic() {
    for retire in [false, true] {
        let mut s = authored_scene(false);
        s.execute(KernelCommandV2::Line {
            id: id("pair:2"),
            start: p(1., 7., 0.),
            end: p(2., 7., 0.),
        })
        .unwrap();
        if retire {
            s.execute(KernelCommandV2::Undo {}).unwrap();
        }
        let before = s.export_checkpoint_json().unwrap();
        let err = picked(&mut s, picked_pair(Some(2.), [4., 3.])).unwrap_err();
        assert!(matches!(err,KernelSessionErrorV2::DuplicateEntity(ref key) if *key==id("pair:2")));
        assert_eq!(s.export_checkpoint_json().unwrap(), before);
        assert!(s.entity(&id("pair:1")).is_none());
    }
}

#[test]
fn picked_both_sides_rejects_invalid_pairs_without_one_sided_write() {
    let mut s = authored_scene(false);
    let before = s.export_checkpoint_json().unwrap();
    for ed in [
        picked_pair(None, [3., 2.]),
        picked_pair(Some(0.), [3., 2.]),
        picked_pair(Some(2.), [3., 0.]),
    ] {
        assert!(picked(&mut s, ed).is_err());
        assert_eq!(s.export_checkpoint_json().unwrap(), before);
    }
    let mut locked = authored_scene(true);
    let pre = locked.export_checkpoint_json().unwrap();
    assert!(picked(&mut locked, picked_pair(Some(2.), [3., 2.])).is_err());
    assert_eq!(locked.export_checkpoint_json().unwrap(), pre);
    let mut circles = create(vec![circle("source", 0., 0., 4.)]);
    let pre = circles.export_checkpoint_json().unwrap();
    // A valid circular pair is covered by the analytic preview tests;
    // an inner radius of zero still rejects the entire pair.
    assert!(picked(&mut circles, picked_pair(Some(4.), [2., 2.])).is_err());
    assert_eq!(circles.export_checkpoint_json().unwrap(), pre);
}

#[test]
fn picked_both_sides_line_chain_keeps_elevation_and_publishes_left_right_atomically() {
    let chart = KernelLocalPlaneV2 {
        origin: p(23.17, -7.21, 12.13),
        x_axis: p(0.6, 0.8, 0.),
        y_axis: Vec3::unit_z(),
        normal: p(0.8, -0.6, 0.),
    };
    let world = |x, y| chart.origin + chart.x_axis * x + chart.y_axis * y + chart.normal * 3.17;
    let input = [[0., 0.], [6., 0.], [6., 4.]];
    for (corner, pick) in [("round", [2., 1.]), ("sharp", [2., -1.])] {
        let mut s = KernelSessionV2::new("empty-line-chain").unwrap();
        let controls = input.into_iter().zip([1., 1.3, 0.85]).map(|([u, v], w)| {
            let p = world(u, v);
            [p.x,p.y,p.z,w]
        }).collect();
        s.execute(KernelCommandV2::NurbsCurve {
            id: id("chain"), degree: 1, knots: vec![0.,0.,0.37,1.,1.],
            controls, closed: false,
        }).unwrap();
        let original = curve(&s,"chain");
        let before = s.export_checkpoint_json().unwrap();
        let d = 0.625;
        let edit: KernelCommandV2 = serde_json::from_value(json!({
            "type":"curve_edit","edits":[{
                "operation":"offset_picked","curve":"chain","chart":chart,
                "pick":pick,"distance":d,"both_sides":true,"corner":corner,"output_prefix":"pair"
            }]
        })).unwrap();
        let revision=s.revision();
        let preview=s.execute(KernelCommandV2::Preview {
            owner:"line-chain-pair".into(),base_revision:revision,edit:Box::new(edit),
        }).unwrap();
        let KernelOutputV2::Preview {lease,change}=preview.output else {panic!("pair preview")};
        assert_eq!(preview.revision,revision);
        assert_eq!(change.upserted,vec![id("pair:1"),id("pair:2")]);
        assert_eq!(s.export_checkpoint_json().unwrap(),before);
        let known_pick = |y: f64| if pick[1]>0. { y } else { -y };
        for (point, expected) in [
            ([2.,known_pick(1.)],OffsetPreviewSideV2::Same),
            ([2.,known_pick(-1.)],OffsetPreviewSideV2::Opposite),
            ([2.,0.],OffsetPreviewSideV2::Zero),
        ] {
            assert_eq!(s.query_offset_preview_side(&lease,&id("chain"),point).unwrap(),expected);
        }
        let draft=|name| {
            let Some(KernelEntityV2::Curve{curve:Curve3D::NurbsCurve{curve},..})=
                s.preview_entity(&lease,&id(name)).unwrap() else {panic!("native offset line chain")};
            curve.clone()
        };
        let left=draft("pair:1");
        let right=draft("pair:2");
        let close=|a:Vec3,b:Vec3|assert!(a.distance(b)<1e-9,"{a:?} != {b:?}");
        assert_eq!(left.degree,1);
        for (cp,[x,y]) in left.control_points.iter().zip([[0.,d],[6.-d,d],[6.-d,4.]]) {
            close(cp.pos,world(x,y));
        }
        if corner=="round" {
            assert_eq!(right.degree,2);
            let t = d * 0.5f64.sqrt();
            close(right.evaluate(1.5),world(6.+t,-t));
            assert!((right.control_points[3].weight-0.5f64.sqrt()).abs()<1e-12);
        } else {
            assert_eq!(right.degree,1);
            close(right.control_points[1].pos,world(6.+d,-d));
        }
        close(right.start_point(),world(0.,-d));
        close(right.end_point(),world(6.+d,4.));
        s.execute(KernelCommandV2::CommitPreview{lease}).unwrap();
        assert_eq!(s.revision(),revision+1);
        assert_eq!(curve(&s,"chain"),original);
        let saved=s.export_checkpoint_json().unwrap();
        let mut cold=KernelSessionV2::import_checkpoint_json("cold-line-chain-pair",&saved).unwrap();
        cold.execute(KernelCommandV2::Undo {}).unwrap();
        assert!(cold.entity(&id("pair:1")).is_none() && cold.entity(&id("pair:2")).is_none());
        assert_eq!(curve(&cold,"chain"),original);
        cold.execute(KernelCommandV2::Redo {}).unwrap();
        assert_eq!(curve(&cold,"pair:1"),Curve3D::NurbsCurve{curve:left});
        assert_eq!(curve(&cold,"pair:2"),Curve3D::NurbsCurve{curve:right});
    }
}

#[test]
fn picked_both_sides_refuses_whole_pair_if_only_first_side_is_representable() {
    // Below this power of two the grid is twice as fine. For a westbound
    // rail the left coordinates fit; crossing the boundary on the right
    // would require halfway coordinates which binary64 cannot store.
    let step = 2_f64.powi(-23);
    let y = 2_f64.powi(30) - step;
    let d = 2. * step;
    let make = || create(vec![line("source", p(8., y, 0.), p(0., y, 0.))]);
    let wire = picked_pair(Some(d), [4., y - d]);
    let mut one = make();
    let mut single = wire.clone();
    single.as_object_mut().unwrap().remove("both_sides");
    picked(&mut one, single).unwrap();
    assert_eq!(curve(&one, "pair:1"), segment(8., y - d, 0., y - d));
    let mut both = make();
    let before = both.export_checkpoint_json().unwrap();
    assert!(picked(&mut both, wire).is_err());
    assert_eq!(both.export_checkpoint_json().unwrap(), before);
}

#[test]
fn picked_both_sides_resolves_nonempty_child_layer_material_and_parent_lock() {
    use crate::brep::v2::session_document::*;
    let uuid = |n| DocumentIdV2(format!("00000000-0000-0000-0000-{n:012x}"));
    let mut s = authored_scene(false);
    let child = uuid(1);
    let source = uuid(2);
    let parent = uuid(3);
    let mut parent_layer = s.document_graph().unwrap().layers[0].clone();
    parent_layer.id = parent.clone();
    parent_layer.name = "Parent".into();
    let material = DocumentMaterialV2 {
        face_bindings: Vec::new(),
        id: uuid(10),
        name: "brick".into(),
        plugin_id: None,
        ambient: [0; 4],
        diffuse: [80, 40, 20, 0],
        emission: [0; 4],
        specular: [0; 4],
        reflection: [0; 4],
        transparent: [0; 4],
        ior: 1.5,
        reflectivity: 0.,
        shine: 0.,
        transparency: 0.,
        shareable: true,
        disable_lighting: false,
        fresnel: false,
        reflection_glossiness: 0.,
        refraction_glossiness: 0.,
        fresnel_ior: 1.5,
        render_material_id: None,
        use_texture_alpha: false,
    };
    let mat_id = material.id.clone();
    s.execute(KernelCommandV2::DocumentEdit {
        edit: DocumentEditV2::CreateMaterial(material),
    })
    .unwrap();
    let layers = |edits| KernelCommandV2::DocumentEdit {
        edit: DocumentEditV2::Layer(edits),
    };
    s.execute(layers(vec![
        LayerEditV2::Create {
            layer: parent_layer,
        },
        LayerEditV2::Reparent {
            id: child.clone(),
            parent: Some(parent.clone()),
        },
        LayerEditV2::SetMaterial {
            id: child.clone(),
            material: Some(mat_id.clone()),
        },
        LayerEditV2::SetLocked {
            id: parent.clone(),
            locked: true,
        },
    ]))
    .unwrap();
    assert!(
        s.document_effective_properties(&source, &[])
            .unwrap()
            .locked
    );
    let mut before = s.export_checkpoint_json().unwrap();
    let pair = picked_pair(Some(2.), [4., 3.]);
    assert!(picked(&mut s, pair.clone()).is_err());
    assert_eq!(s.export_checkpoint_json().unwrap(), before);
    s.execute(layers(vec![LayerEditV2::SetLocked {
        id: parent,
        locked: false,
    }]))
    .unwrap();
    before = s.export_checkpoint_json().unwrap();
    let original = s.document_graph().unwrap().clone();
    picked(&mut s, pair).unwrap();
    let archive = s.export_checkpoint_json().unwrap();
    assert_ne!(archive, before);
    let mut cold = KernelSessionV2::import_checkpoint_json("cold-material", &archive).unwrap();
    let current = cold.document_graph().unwrap().clone();
    assert_eq!(current.layers, original.layers);
    assert_eq!(current.materials, original.materials);
    assert_eq!(current.objects.len(), 3);
    assert_eq!(current.objects[0], original.objects[0]);
    for row in &current.objects {
        let props = cold.document_effective_properties(&row.id, &[]).unwrap();
        assert_eq!(row.material, None);
        assert_eq!(
            props.authored_material_source,
            DocumentMaterialSourceV2::Layer
        );
        assert_eq!(props.authored_layer, child);
        assert_eq!(props.material, Some(mat_id.clone()));
        assert_eq!(props.material_owner, Some(child.clone()));
        assert_eq!(props.material_kind, DocumentEffectiveMaterialKindV2::Layer);
        assert!(props.visible && !props.locked);
    }
    cold.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(cold.document_graph(), Some(&original));
    cold.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(cold.document_graph(), Some(&current));
}

#[test]
fn conic_both_sides_preview_commits_two_analytic_curves_on_source_layer() {
    let center = p(1., 2., 7.);
    let plane = Plane { origin: center, ..Plane::xy() };
    let reverse = Plane { y_axis: -plane.y_axis, normal: -plane.normal, ..plane };
    let swept = ParameterRange { min: 5.9, max: 7.1 };
    for (source, radii) in [
        (Curve3D::Circle { frame: plane, radius: 4. }, [2.5, 5.5]),
        (Curve3D::Arc { frame: reverse, radius: 4., angles: swept }, [5.5, 2.5]),
    ] {
        for (pick, opposite) in [([2., 2.], [8., 2.]), ([8., 2.], [2., 2.])] {
            let mut s = attach_source(create(vec![
                KernelEntityV2::Curve { id: id("source"), curve: source.clone() },
            ]), false);
            let before = s.export_checkpoint_json().unwrap();
            let graph = s.document_graph().unwrap().clone();

            // A collapsed inner radius and an on-curve pick never publish
            // the outer half or create a history revision.
            for (distance, cursor) in [(Some(4.), pick), (Some(1.5), [5., 2.]), (None, pick)] {
                assert!(picked(&mut s, picked_pair(distance, cursor)).is_err());
                assert_eq!(s.export_checkpoint_json().unwrap(), before);
            }
            let edit = serde_json::from_value(json!({
                "type":"curve_edit","edits":[picked_pair(Some(1.5), pick)]
            })).unwrap();
            let KernelOutputV2::Preview { lease, .. } = s.execute(KernelCommandV2::Preview {
                owner: "pair".into(), base_revision: s.revision(), edit: Box::new(edit),
            }).unwrap().output else { panic!("expected an actual graph-bound preview"); };
            assert_eq!(s.document_graph(), Some(&graph));
            assert!(s.entity(&id("pair:1")).is_none() && s.entity(&id("pair:2")).is_none());
            let ids = [id("pair:1"), id("pair:2")];
            let rows = s.bound_offset_preview_rows(&lease, &ids).unwrap().unwrap();
            assert_eq!(rows[0], &graph.objects[0]);
            assert!(rows[1..].iter().all(|row| row.layer == rows[0].layer));
            assert!(s.bound_offset_preview_rows(&lease, &[ids[1].clone(), ids[0].clone()]).unwrap().is_none());
            for (p, expected) in [
                (pick, OffsetPreviewSideV2::Same),
                (opposite, OffsetPreviewSideV2::Opposite),
                ([5., 2.], OffsetPreviewSideV2::Zero),
            ] {
                assert_eq!(s.query_offset_preview_side(&lease, &id("source"), p).unwrap(), expected);
            }
            let revision = s.revision();
            s.execute(KernelCommandV2::CommitPreview { lease }).unwrap();
            assert_eq!(s.revision(), revision + 1);
            let after = s.document_graph().unwrap().clone();
            assert_eq!(after.objects.len(), 3);
            assert_eq!(after.objects[0], graph.objects[0]);
            assert_eq!(curve(&s, "source"), source);
            for (key, radius) in ["pair:1", "pair:2"].into_iter().zip(radii) {
                let expected = match source {
                    Curve3D::Circle { frame, .. } => Curve3D::Circle { frame, radius },
                    Curve3D::Arc { frame, angles, .. } => Curve3D::Arc { frame, angles, radius },
                    _ => unreachable!(),
                };
                assert_eq!(curve(&s, key), expected);
            }
            let cp = s.export_checkpoint_json().unwrap();
            let mut cold = KernelSessionV2::import_checkpoint_json("conic-pair", &cp).unwrap();
            cold.execute(KernelCommandV2::Undo {}).unwrap();
            assert_eq!(cold.document_graph(), Some(&graph));
            assert!(ids.iter().all(|id| cold.entity(id).is_none()));
            cold.execute(KernelCommandV2::Redo {}).unwrap();
            assert_eq!(cold.document_graph(), Some(&after));
            assert_eq!(curve(&cold, "pair:1"), curve(&s, "pair:1"));
            assert_eq!(curve(&cold, "pair:2"), curve(&s, "pair:2"));
        }
    }
}

#[test]
fn graph_bound_line_chain_both_sides_preview_and_history_are_atomic() {
    let source = id("source");
    let ids = [id("pair:1"), id("pair:2")];
    let new_session = |locked| {
        let mut s = KernelSessionV2::new("empty-line-chain").unwrap();
        s.execute(KernelCommandV2::NurbsCurve {
            id: source.clone(), degree: 1, knots: vec![0., 0., 0.37, 1., 1.],
            controls: vec![[0., 0., 3.17, 1.], [6., 0., 3.17, 1.3], [6., 4., 3.17, 0.85]],
            closed: false,
        }).unwrap();
        attach_source(s, locked)
    };
    let edit = |corner: &str, d: f64| -> KernelCommandV2 {
        serde_json::from_value(json!({
            "type":"curve_edit","edits":[{
                "operation":"offset_picked","curve":"source","chart":xy(),
                "pick":[2.,1.],"distance":d,"both_sides":true,
                "corner":corner,"output_prefix":"pair"
            }]
        })).unwrap()
    };
    let draft = |s: &mut KernelSessionV2, cmd: KernelCommandV2| {
        s.execute(KernelCommandV2::Preview {
            owner: "document-line-chain-pair".into(),
            base_revision: s.revision(),
            edit: Box::new(cmd),
        })
    };
    let mut locked = new_session(true);
    let before = locked.export_checkpoint_json().unwrap();
    assert!(draft(&mut locked, edit("round", 0.625)).is_err());
    assert_eq!(locked.export_checkpoint_json().unwrap(), before);

    for (corner, right_degree) in [("sharp", 1), ("round", 2)] {
        let mut s = new_session(false);
        let authored = curve(&s, "source");
        let before = s.export_checkpoint_json().unwrap();
        let graph = s.document_graph().unwrap().clone();
        let rev = s.revision();
        assert!(draft(&mut s, edit(corner, 7.)).is_err(), "inner rail consumed");
        assert_eq!(s.export_checkpoint_json().unwrap(), before);

        let KernelOutputV2::Preview { lease, .. } = draft(&mut s, edit(corner, 0.625)).unwrap().output
            else { panic!("graph-bound pair preview"); };
        s.execute(KernelCommandV2::CancelPreview { lease: lease.clone() }).unwrap();
        assert!(s.execute(KernelCommandV2::CommitPreview { lease }).is_err());
        assert_eq!(s.export_checkpoint_json().unwrap(), before);
        assert_eq!(s.revision(), rev);

        let KernelOutputV2::Preview { lease, change } = draft(&mut s, edit(corner, 0.625)).unwrap().output
            else { panic!("graph-bound pair preview"); };
        let rows = s.bound_offset_preview_rows(&lease, &ids).unwrap().unwrap();
        assert_eq!(rows[0], &graph.objects[0]);
        assert_eq!(change.upserted, ids.to_vec());
        assert_eq!(change.document_upserted, vec![rows[1].id.clone(), rows[2].id.clone()]);
        assert_eq!(s.document_graph(), Some(&graph));
        assert!(s.bound_offset_preview_rows(&lease, &[ids[1].clone(), ids[0].clone()]).unwrap().is_none());
        assert!(ids.iter().all(|id| s.entity(id).is_none()));
        let expected = ids.iter().zip([1, right_degree]).map(|(id, degree)| {
            let Some(KernelEntityV2::Curve { curve: Curve3D::NurbsCurve { curve }, .. }) =
                s.preview_entity(&lease, id).unwrap()
                else { panic!("actual native line-chain offset"); };
            assert_eq!(curve.degree, degree);
            assert!(curve.control_points.iter().all(|cp| (cp.pos.z - 3.17).abs() <= 1e-9));
            Curve3D::NurbsCurve { curve: curve.clone() }
        }).collect::<Vec<_>>();
        for row in &rows[1..] {
            assert_eq!(row.layer, rows[0].layer);
            assert_eq!(row.owner, rows[0].owner);
            assert_eq!(row.material_source, rows[0].material_source);
        }
        let committed = s.execute(KernelCommandV2::CommitPreview { lease }).unwrap();
        assert_eq!(committed.revision, rev + 1);
        let after = s.document_graph().unwrap().clone();
        assert_eq!(after.objects.len(), 3);
        assert_eq!(after.objects[0], graph.objects[0]);
        assert_eq!(curve(&s, "source"), authored);
        let mut cold = KernelSessionV2::import_checkpoint_json(
            "document-line-chain-cold", &s.export_checkpoint_json().unwrap()).unwrap();
        cold.execute(KernelCommandV2::Undo {}).unwrap();
        assert_eq!(cold.document_graph(), Some(&graph));
        assert_eq!(curve(&cold, "source"), authored);
        assert!(ids.iter().all(|id| cold.entity(id).is_none()));
        cold.execute(KernelCommandV2::Redo {}).unwrap();
        assert_eq!(cold.document_graph(), Some(&after));
        for (id, curve_expected) in ids.iter().zip(expected) {
            assert_eq!(curve(&cold, &id.0), curve_expected);
        }
    }
}

#[test]
fn graph_bound_weighted_line_chain_through_point_uses_the_tilted_source_plane() {
    let frame = KernelLocalPlaneV2 {
        origin: p(10., 3., 4.),
        x_axis: p(1., 0., 0.),
        y_axis: p(0., 0.6, 0.8),
        normal: p(0., -0.8, 0.6),
    };
    let source = id("source");
    let output = id("through:1");
    let mut s = KernelSessionV2::new("weighted-through-point").unwrap();
    s.execute(KernelCommandV2::NurbsCurve {
        id: source.clone(),
        degree: 1,
        knots: vec![0., 0., 2., 7., 7.],
        controls: vec![[10.,3.,4.,1.], [30.,3.,4.,2.], [30.,15.,20.,0.5]],
        closed: false,
    }).unwrap();
    let mut s = attach_source(s, false);
    let original = curve(&s, "source");
    let revision = s.revision();
    let original_graph = s.document_graph().unwrap().clone();
    let before = s.export_checkpoint_json().unwrap();
    let command = |distance: Option<f64>, pick: [f64; 2]| {
        serde_json::from_value::<KernelCommandV2>(json!({
            "type": "curve_edit",
            "edits": [{"operation":"offset_picked","curve":"source",
                "chart":frame,"distance":distance,"pick":pick,"output_prefix":"through"}]
        })).unwrap()
    };
    let draft = |edit| KernelCommandV2::Preview {
        owner: "weighted-through-point".into(), base_revision: revision, edit: Box::new(edit),
    };
    let expect_line_chain = |candidate: &Curve3D| {
        let Curve3D::NurbsCurve { curve } = candidate else { panic!("expected native polyline"); };
        assert_eq!(curve.degree, 1);
        assert!(!curve.closed);
        assert_eq!(curve.knots, [0., 0., 1., 2., 2.]);
        // Local rails run +X then +Y. Of the finite supports, the unique
        // nearest foot from (5,-5) is (5,0), distance 5. The offset rail
        // equations are Y=-5 and X=25. Their exact miter is (25,-5).
        assert_eq!(curve.control_points.iter().map(|cp| cp.pos).collect::<Vec<_>>(),
                   [p(10.,0.,0.), p(35.,0.,0.), p(35.,15.,20.)]);
        assert!(curve.control_points.iter().all(|cp| cp.weight == 1.));
    };
    let preview_curve = |s: &KernelSessionV2, lease: &crate::brep::v2::command::PreviewLeaseV2| {
        let Some(KernelEntityV2::Curve { curve, .. }) = s.preview_entity(lease, &output).unwrap()
        else { panic!("missing staged offset"); };
        curve.clone()
    };
    // Existing distance mode on the very same valid weighted rails/CPlane
    // is the positive control. It stages the same result without writing.
    let KernelOutputV2::Preview { lease, .. } =
        s.execute(draft(command(Some(5.), [5.,-5.]))).unwrap().output
    else { panic!("expected fixed distance native control"); };
    let fixed = preview_curve(&s, &lease);
    expect_line_chain(&fixed);
    s.execute(KernelCommandV2::CancelPreview { lease }).unwrap();
    assert_eq!(s.export_checkpoint_json().unwrap(), before);

    // These are still not determinate nonzero ThroughPoint offsets.
    for bad in [[5.,0.], [15.,5.]] {
        assert!(s.execute(draft(command(None, bad))).is_err());
        assert_eq!(s.export_checkpoint_json().unwrap(), before);
    }
    let good = command(None, [5.,-5.]);
    let KernelOutputV2::Preview { lease, change } = s.execute(draft(good.clone())).unwrap().output
    else { panic!("expected weighted ThroughPoint native preview"); };
    assert_eq!(change.upserted, [output.clone()]);
    assert!(change.removed.is_empty());
    assert_eq!(change.document_upserted.len(), 1);
    let staged = preview_curve(&s, &lease);
    expect_line_chain(&staged);
    assert_eq!(staged, fixed);
    assert_eq!(s.revision(), revision);
    assert_eq!(s.export_checkpoint_json().unwrap(), before);
    assert_eq!(s.document_graph(), Some(&original_graph));
    let staged_graph = s.preview_document_graph(&lease).unwrap().unwrap().clone();
    assert_eq!(staged_graph.objects.len(), 2);
    let row = &original_graph.objects[0];
    assert!(staged_graph.objects.contains(row));
    let added = staged_graph.objects.iter().find(|r| r.id != row.id).unwrap();
    assert_eq!(added.layer, row.layer);
    assert_eq!(added.owner, row.owner);
    assert_eq!(added.material_source, row.material_source);
    s.execute(KernelCommandV2::CancelPreview { lease }).unwrap();
    assert_eq!(s.export_checkpoint_json().unwrap(), before);
    let KernelOutputV2::Preview { lease, .. } = s.execute(draft(good)).unwrap().output
    else { panic!("expected replacement preview after Esc"); };
    s.execute(KernelCommandV2::CommitPreview { lease }).unwrap();
    assert_eq!(s.revision(), revision + 1);
    assert_eq!(curve(&s, "source"), original);
    assert_eq!(curve(&s, "through:1"), staged);
    assert_eq!(s.document_graph(), Some(&staged_graph));

    let after = s.export_checkpoint_json().unwrap();
    let mut cold = KernelSessionV2::import_checkpoint_json("weighted-through-cold", &after).unwrap();
    assert_eq!(cold.export_checkpoint_json().unwrap(), after);
    cold.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(curve(&cold, "source"), original);
    assert!(cold.entity(&output).is_none());
    assert_eq!(cold.document_graph(), Some(&original_graph));
    cold.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(curve(&cold, "through:1"), staged);
    assert_eq!(curve(&cold, "source"), original);
    assert_eq!(cold.document_graph(), Some(&staged_graph));
}

#[test]
fn spatial_straight_trim_uses_the_source_parameter_not_the_cursor_chart() {
    let origin = p(2., -3., 4.);
    let tilted = KernelLocalPlaneV2 {
        origin, x_axis: p(0.6, 0.8, 0.), y_axis: p(0., 0., 1.), normal: p(0.8, -0.6, 0.),
    };
    let front = KernelLocalPlaneV2 {
        origin: p(0., 0., 0.), x_axis: p(1., 0., 0.), y_axis: p(0., 0., 1.), normal: p(0., -1., 0.),
    };
    for (frame, axis, cutter, uv) in [
        (xy(), p(0., 0., 1.), p(0., 1., 0.), [0., 0.]),
        (tilted, p(3., 4., 0.), p(0., 0., 1.), [5., 0.]),
        // A world-XY edit must remain legal when the active view is Front.
        (front, p(1., 0., 0.), p(0., 1., 0.), [3., 4.]),
    ] {
        let a = origin - axis * 8.;
        let b = origin + axis * 8.;
        let cut_a = origin - cutter;
        let cut_b = origin + cutter;
        for positive in [false, true] {
            let click = if positive { origin + axis * 4. } else { origin - axis * 4. };
            let expected = if positive {
                Curve3D::Line { start: a, end: origin }
            } else {
                Curve3D::Line { start: origin, end: b }
            };
            let mut s = create(vec![line("source", a, b), line("knife", cut_a, cut_b)]);
            let before = s.revision();
            let edit = json!({"operation":"trim_picked","chart":frame,"curve":"source","cutters":["knife"],
                 "pick":uv,"world_picks":[click],"output_prefix":"spatial"});
            picked(&mut s, edit).unwrap();
            assert_eq!(s.revision(), before + 1);
            assert_eq!(curve(&s, "source"), expected);
            assert_eq!(curve(&s, "knife"), Curve3D::Line { start: cut_a, end: cut_b });
            let saved = s.export_checkpoint_json().unwrap();
            let mut cold = KernelSessionV2::import_checkpoint_json("spatial-cold", &saved).unwrap();
            assert_eq!(curve(&cold, "source"), expected);
            cold.execute(KernelCommandV2::Undo {}).unwrap();
            assert_eq!(curve(&cold, "source"), Curve3D::Line { start: a, end: b });
            cold.execute(KernelCommandV2::Redo {}).unwrap();
            assert_eq!(curve(&cold, "source"), expected);
        }
    }
}

#[test]
fn spatial_straight_trim_isolates_finite_contacts_and_deduplicates_the_same_station() {
    let rail = |z| p(0., 0., z);
    let mut s = create(vec![
        line("source", rail(-8.), rail(8.)),
        line("low", p(-4., 0., -2.), p(4., 0., -2.)),
        line("low-again", p(0., -4., -2.), p(0., 4., -2.)),
        line("high", p(0., -4., 4.), p(0., 4., 4.)),
        line("skew", p(-4., 0.5, 1.), p(4., 0.5, 1.)),
        line("past", p(1., 0., 5.), p(4., 0., 5.)),
    ]);
    let edit = |cutters: &[&str], click: Vec3| json!({"operation":"trim_picked","chart":xy(),
        "curve":"source","cutters":cutters,"pick":[0.,0.],"world_picks":[click],"output_prefix":"spatial"});
    let before = s.export_checkpoint_json().unwrap();
    for bad in [edit(&["skew","past"], rail(1.)), edit(&["low","high"], rail(-2.))] {
        assert!(picked(&mut s, bad).is_err());
        assert_eq!(s.export_checkpoint_json().unwrap(), before);
    }
    picked(&mut s, edit(&["high","skew","low","past","low-again"], rail(1.))).unwrap();
    assert_eq!(curve(&s, "source"), Curve3D::Line { start: rail(-8.), end: rail(-2.) });
    assert_eq!(curve(&s, "spatial:1"), Curve3D::Line { start: rail(4.), end: rail(8.) });
}

#[test]
fn spatial_straight_trim_legacy_uv_only_needs_unique_projected_source_parameter() {
    let a = p(-6., 0., 2.);
    let b = p(6., 0., 2.);
    let mut s = create(vec![
        line("source", a, b),
        line("knife", p(0., 0., -2.), p(0., 0., 6.)),
    ]);
    picked(&mut s, json!({"operation":"trim_picked","chart":xy(),"curve":"source",
        "cutters":["knife"],"pick":[3.,0.],"output_prefix":"spatial"})).unwrap();
    assert_eq!(curve(&s, "source"), Curve3D::Line { start: a, end: p(0., 0., 2.) });
}

#[test]
fn spatial_straight_trim_all_picks_share_one_edit_and_keep_only_unpicked_intervals() {
    let z = |q| p(0., 0., q);
    for reverse in [false, true] {
        let (a,b) = if reverse { (z(8.),z(-8.)) } else { (z(-8.),z(8.)) };
        let (kept_start,kept_end) = if reverse { (z(4.),z(-2.)) } else { (z(-2.),z(4.)) };
        let knife0 = (p(-4., 0., -2.), p(4., 0., -2.));
        let knife1 = (p(0., -4., 4.), p(0., 4., 4.));
        let mut s = create(vec![line("rail", a, b), line("low", knife0.0, knife0.1), line("high", knife1.0, knife1.1)]);
        let revision = s.revision();
        let edit = |points: &[Vec3], extra: &[[f64;2]]| json!({
            "operation":"trim_picked","chart":xy(),"curve":"rail","cutters":["high","low"],
            "pick":[0.,0.],"additional_picks":extra,"world_picks":points,"output_prefix":"trim"
        });
        picked(&mut s, edit(&[z(-5.),z(6.),z(-5.)], &[[0.,0.],[0.,0.]])).unwrap();
        assert_eq!(s.revision(), revision + 1);
        assert_eq!(curve(&s,"rail"), Curve3D::Line { start: kept_start, end: kept_end });
        assert!(s.entity(&id("trim:1")).is_none());
        s.execute(KernelCommandV2::Undo {}).unwrap();
        assert_eq!(curve(&s,"rail"), Curve3D::Line { start: a, end: b });
        let before = s.export_checkpoint_json().unwrap();
        for (bad,reason) in [
            (edit(&[z(-5.),z(-2.)], &[[0.,0.]]), "ambiguous pick at split node"),
            (edit(&[z(-5.),z(9.)], &[[0.,0.]]), "pick outside the trimmed source"),
            (edit(&[z(-5.)], &[[0.,0.]]), "expected one world point per trim pick"),
        ] {
            let error = picked(&mut s,bad).unwrap_err().to_string();
            assert!(error.contains(reason), "{error}");
            assert_eq!(s.export_checkpoint_json().unwrap(), before);
        }
        let revision = s.revision();
        picked(&mut s, edit(&[z(-5.),z(1.),z(6.)], &[[0.,0.],[0.,0.]])).unwrap();
        assert_eq!(s.revision(), revision+1);
        assert!(s.entity(&id("rail")).is_none());
        assert_eq!(curve(&s,"low"), Curve3D::Line { start: knife0.0, end: knife0.1 });
        assert_eq!(curve(&s,"high"), Curve3D::Line { start: knife1.0, end: knife1.1 });
        s.execute(KernelCommandV2::Undo {}).unwrap();
        assert_eq!(curve(&s,"rail"), Curve3D::Line { start: a, end: b });
    }
}

#[test]
fn through_point_uses_finite_rails_on_non_dyadic_named_layer_offsets() {
    let knots = [vec![0.,0.,0.5,1.,1.],vec![0.,0.,1.,2.,3.,4.,4.]];
    let controls = [
        [0.,3.,4.,1.], [3.7,3.0822,4.1096,2.], [3.133,4.3422,5.7896,0.5],
        [-0.567,4.26,5.68,1.5], [0.,3.,4.,1.],
    ];
    for closed in [false,true] {
        for rotated in [false,true] {
            let orient = |v:Vec3|if rotated {p(v.y,v.z,v.x)} else {v};
            let anchor=orient(p(0.,3.,4.));
            let x=orient(p(1.,0.,0.));
            let y=orient(p(0.,0.6,0.8));
            let n=orient(p(0.,-0.8,0.6));
            let origin=orient(if rotated {p(-0.125,2.75,3.875)} else {p(0.13,3.001,4.001)});
            let chart=KernelLocalPlaneV2 {origin,x_axis:x,y_axis:y,normal:n};
            let local = |w:Vec3| {let v=w-anchor;p(v.dot(x),v.dot(y),v.dot(n))};
            let source=id("source");
            let output=id("through:1");
            let mut s=KernelSessionV2::new("native-offset-through-finite").unwrap();
            s.execute(KernelCommandV2::NurbsCurve {
                id:source.clone(), degree:1, knots:knots[usize::from(closed)].clone(), closed,
                controls:controls[..if closed {5} else {3}].iter().map(|[a,b,c,w]|{
                    let v=orient(p(*a,*b,*c)); [v.x,v.y,v.z,*w]
                }).collect(),
            }).unwrap();
            let mut s=attach_source(s,false);
            let original=curve(&s,"source");
            let original_graph=s.document_graph().unwrap().clone();
            let before=s.export_checkpoint_json().unwrap();
            let old=local(origin);
            // Enter at the real source junction and slightly behind the first
            // rail. Neither is an unambiguous interior perpendicular foot.
            for [u,v] in [[3.7,0.137],[-0.5,-0.5]] {
                let command=serde_json::from_value::<KernelCommandV2>(json!({
                    "type":"curve_edit","edits":[{"operation":"offset_picked","curve":"source",
                    "chart":chart,"distance":null,"pick":[u-old.x,v-old.y],"output_prefix":"through"}]
                })).unwrap();
                let revision=s.revision();
                assert!(s.execute_at(revision,KernelCommandV2::Preview {
                    owner:"ambiguous-through".into(),base_revision:revision,edit:Box::new(command),
                }).is_err());
                assert_eq!(s.export_checkpoint_json().unwrap(),before);
            }
            for (v,corner) in [(0.625,"sharp"),(-0.625,"round")] {
                let rev=s.revision();
                let before=s.export_checkpoint_json().unwrap();
                let command = |distance:Option<f64>, pick:[f64;2], both:bool| {
                    serde_json::from_value::<KernelCommandV2>(json!({
                        "type":"curve_edit","edits":[{"operation":"offset_picked","curve":"source",
                        "chart":chart,"distance":distance,"pick":pick,"output_prefix":"through",
                        "corner":corner,"both_sides":both}]
                    })).unwrap()
                };
                let preview=|s:&mut KernelSessionV2,edit| s.execute_at(rev,KernelCommandV2::Preview {
                    owner:"finite-through".into(),base_revision:rev,edit:Box::new(edit),
                }).unwrap();
                let pick=[2.,v];
                let old=local(origin);
                let q=p(pick[0]+old.x,pick[1]+old.y,0.);
                let u=p(3.7,0.137,0.)*(1./3.7_f64.hypot(0.137));
                let signed=u.x*q.y-u.y*q.x;
                assert_eq!(signed.signum(),v.signum());
                let read=|s:&KernelSessionV2,lease:&crate::brep::v2::command::PreviewLeaseV2| {
                    let Some(KernelEntityV2::Curve {curve:Curve3D::NurbsCurve {curve},..})=
                        s.preview_entity(lease,&output).unwrap()
                    else {panic!("missing native through-point rail");};
                    curve.clone()
                };
                let KernelOutputV2::Preview {lease:fixed_lease,..} =
                    preview(&mut s,command(Some(signed.abs()),pick,false)).output
                else {panic!("fixed-distance control");};
                let fixed=read(&s,&fixed_lease);
                s.execute_at(rev,KernelCommandV2::CancelPreview {lease:fixed_lease}).unwrap();

                let KernelOutputV2::Preview {lease,change} =
                    preview(&mut s,command(None,pick,false)).output
                else {panic!("through-point preview");};
                assert_eq!(change.upserted,[output.clone()]);
                assert!(change.removed.is_empty());
                let ghost=read(&s,&lease);
                assert_eq!(ghost.closed,closed);
                assert_eq!(ghost.degree,if corner=="sharp" {1} else {2});
                assert_eq!(ghost.knots,fixed.knots);
                assert_eq!(ghost.control_points.len(),fixed.control_points.len());
                assert!(ghost.control_points.iter().zip(&fixed.control_points).all(|(a,b)|
                    a.pos.distance(b.pos)<GEOMETRY_TOLERANCE && (a.weight-b.weight).abs()<GEOMETRY_TOLERANCE));
                assert!(ghost.control_points.iter().all(|c|local(c.pos).z.abs()<GEOMETRY_TOLERANCE));
                assert_eq!(ghost.control_points.iter().any(|c|c.weight!=1.),corner=="round");
                let a=local(ghost.control_points[0].pos);
                let b=local(ghost.control_points[ghost.degree].pos);
                let t=(q-a).dot(b-a)/(b-a).dot(b-a);
                assert!(t>0. && t<1.);
                assert!(q.distance(a+(b-a)*t)<GEOMETRY_TOLERANCE);
                let staged=s.preview_document_graph(&lease).unwrap().unwrap();
                assert!(staged.objects.contains(&original_graph.objects[0]));
                let source_row=&original_graph.objects[0];
                let added=staged.objects.iter().find(|r|r.id!=source_row.id).unwrap();
                assert_eq!(added.layer,source_row.layer);
                assert_eq!(added.owner,source_row.owner);
                assert_eq!(added.material_source,source_row.material_source);
                assert_eq!(s.export_checkpoint_json().unwrap(),before);
                s.execute_at(rev,KernelCommandV2::CancelPreview {lease}).unwrap();
                assert_eq!(s.export_checkpoint_json().unwrap(),before);

                let KernelOutputV2::Preview {lease,..} = preview(&mut s,command(None,pick,false)).output
                else {panic!("repeat the native preview");};
                assert_eq!(read(&s,&lease),ghost);
                assert_eq!(s.execute_at(rev,KernelCommandV2::CommitPreview {lease}).unwrap().revision,rev+1);
                assert_eq!(curve(&s,"through:1"),Curve3D::NurbsCurve {curve:ghost.clone()});
                assert_eq!(curve(&s,"source"),original);
                let mut cold=KernelSessionV2::import_checkpoint_json(
                    "offset-finite-cold",&s.export_checkpoint_json().unwrap(),
                ).unwrap();
                cold.execute_at(rev+1,KernelCommandV2::Undo {}).unwrap();
                assert!(cold.entity(&output).is_none());
                assert_eq!(cold.document_graph(),Some(&original_graph));
                assert_eq!(curve(&cold,"source"),original);
                cold.execute_at(rev+2,KernelCommandV2::Redo {}).unwrap();
                assert_eq!(curve(&cold,"through:1"),Curve3D::NurbsCurve {curve:ghost});
                // The next orientation/side starts with original authoring state.
                s=KernelSessionV2::import_checkpoint_json("offset-finite-reset",&before).unwrap();
            }
        }
    }
}

#[test]
fn through_point_preserves_nonzero_source_side_and_millimetre_endpoint_feet() {
    let chart = KernelLocalPlaneV2 {
        origin:p(0.,0.,0.),x_axis:p(1.,0.,0.),y_axis:p(0.,1.,0.),normal:p(0.,0.,1.),
    };
    for authored in [false,true] {
        for length in [6.,1e12] {
            let mut scene=KernelSessionV2::new("offset-finite-endpoint").unwrap();
            scene.execute(KernelCommandV2::NurbsCurve {
                id:id("source"),degree:1,knots:vec![0.,0.,1.,2.,2.],
                controls:vec![[0.,0.,3.,1.],[length,0.,3.,2.],[length,4.,3.,0.5]],closed:false,
            }).unwrap();
            let mut s=if authored {attach_source(scene,false)} else {scene};
            let base=s.revision();
            let before=s.export_checkpoint_json().unwrap();
            let source=curve(&s,"source");
            let make = |pick:[f64;2],distance:Option<f64>| serde_json::from_value::<KernelCommandV2>(json!({
                "type":"curve_edit","edits":[{"operation":"offset_picked","curve":"source",
                "chart":chart,"distance":distance,"pick":pick,"output_prefix":"through"}]
            })).unwrap();
            let draft = |edit| KernelCommandV2::Preview {
                owner:"through-endpoint".into(),base_revision:base,edit:Box::new(edit),
            };
            // Source lies on z=3, not the supplied z=0 CPlane. The source-chart
            // strict helper can produce zero-distance rails, but must not publish.
            assert!(s.execute_at(base,draft(make([2.,0.],None))).is_err());
            assert!(s.execute_at(base,make([2.,0.],None)).is_err());
            assert_eq!(s.export_checkpoint_json().unwrap(),before);
            let output=id("through:1");
            assert!(s.entity(&output).is_none());
            for (pick,sign) in [([0.001,0.125],1.),([length-0.001,-0.125],-1.)] {
                let KernelOutputV2::Preview {lease:fixed,..} =
                    s.execute_at(base,draft(make(pick,Some(0.125)))).unwrap().output
                else {panic!("fixed-distance control");};
                let fixed_geometry=s.preview_entity(&fixed,&output).unwrap().unwrap().clone();
                s.execute_at(base,KernelCommandV2::CancelPreview {lease:fixed}).unwrap();
                let KernelOutputV2::Preview {lease,..} =
                    s.execute_at(base,draft(make(pick,None))).unwrap().output
                else {panic!("finite through-point endpoint preview");};
                let result=s.preview_entity(&lease,&output).unwrap().unwrap();
                assert_eq!(result,&fixed_geometry);
                let KernelEntityV2::Curve {curve:Curve3D::NurbsCurve {curve:rail},..}=result
                else {panic!("native offset rail");};
                let a=rail.control_points[0].pos;
                let b=rail.control_points[1].pos;
                assert!(a.x<pick[0] && pick[0]<b.x);
                assert_eq!((a.y,b.y,a.z,b.z),(sign*0.125,sign*0.125,3.,3.));
                s.execute_at(base,KernelCommandV2::CancelPreview {lease}).unwrap();
                assert_eq!(s.export_checkpoint_json().unwrap(),before);
                assert_eq!(curve(&s,"source"),source);
            }
        }
    }
}

#[test]
fn through_point_certifies_late_emitted_rounded_rail_and_concave_trim_corner() {
    let chart=KernelLocalPlaneV2 {
        origin:p(0.13,3.001,4.001),x_axis:p(1.,0.,0.),y_axis:p(0.,0.6,0.8),normal:p(0.,-0.8,0.6),
    };
    let open=&[[0.,0.],[3.7,0.137],[3.133,2.237]][..];
    let concave=&[[0.,0.],[6.,0.],[6.,5.],[3.,2.5],[0.,5.],[0.,0.]][..];
    for (points,closed,rail,station,signed,span) in [
        (open,false,1,0.5,-0.3,3),
        (concave,true,2,0.111,0.2,2),
        (concave,true,3,0.25,0.2,4),
    ] {
        let mut s=KernelSessionV2::new("through-late-rounded-rail").unwrap();
        let lift=|[u,v]:[f64;2]|p(u,3.+0.6*v,4.+0.8*v);
        let local=|w:Vec3|{let q=w-p(0.,3.,4.);[q.x,0.6*q.y+0.8*q.z]};
        let shift=local(chart.origin);
        let authored_pick=|q:[f64;2]|[q[0]-shift[0],q[1]-shift[1]];
        s.execute(KernelCommandV2::NurbsCurve {
            id:id("source"),degree:1,closed,
            knots:std::iter::once(0.).chain((0..points.len()).map(|i|i as f64))
                .chain(std::iter::once((points.len()-1) as f64)).collect(),
            controls:points.iter().enumerate().map(|(i,&q)| {
                let w=lift(q); [w.x,w.y,w.z,if i==1 {2.} else {1.}]
            }).collect(),
        }).unwrap();
        let a=points[rail];
        let [u,v]=[points[rail+1][0]-a[0],points[rail+1][1]-a[1]];
        let length=u.hypot(v);
        let q=[a[0]+u*station-v/length*signed,a[1]+v*station+u/length*signed];
        let edit=|q,distance:Option<f64>| serde_json::from_value::<KernelCommandV2>(json!({
            "type":"curve_edit","edits":[{"operation":"offset_picked","curve":"source",
            "chart":chart,"distance":distance,"pick":authored_pick(q),"corner":"round",
            "output_prefix":"through"}]
        })).unwrap();
        let preview=|s:&mut KernelSessionV2,e| s.execute_at(1,KernelCommandV2::Preview {
            owner:"through-late-rounded".into(),base_revision:1,edit:Box::new(e),
        });
        let before=s.export_checkpoint_json().unwrap();
        if closed {
            // Equal interior offsets of the +Y wall and the descending
            // diagonal at their inner miter: neither rail owns this pick.
            let miter=[5.8,5.-(0.2+0.2*2.5/3_f64.hypot(2.5))/(3./3_f64.hypot(2.5))];
            assert!(preview(&mut s,edit(miter,None)).is_err());
            assert_eq!(s.export_checkpoint_json().unwrap(),before);
        }
        let KernelOutputV2::Preview {lease,..}=preview(&mut s,edit(q,None)).unwrap().output
        else {panic!("positive retained rail preview");};
        let Some(KernelEntityV2::Curve {curve:Curve3D::NurbsCurve {curve:rounded},..})=
            s.preview_entity(&lease,&id("through:1")).unwrap()
        else {panic!("native rounded rail");};
        assert_eq!(rounded.degree,2);
        assert!(rounded.control_points.iter().any(|c|c.weight<1.));
        let a=rounded.control_points[span*2].pos;
        let b=rounded.control_points[span*2+2].pos;
        let w=lift(q);
        let t=(w-a).dot(b-a)/(b-a).dot(b-a);
        assert!(t>0. && t<1.);
        assert!(rounded.evaluate(span as f64+t).distance(w)<GEOMETRY_TOLERANCE);
        s.execute_at(1,KernelCommandV2::CancelPreview {lease}).unwrap();
        assert_eq!(s.export_checkpoint_json().unwrap(),before);
    }
}

#[test]
fn through_point_keeps_small_exact_signed_width_on_a_long_diagonal() {
    let chart=KernelLocalPlaneV2 {
        origin:p(0.,0.,0.),x_axis:p(1.,0.,0.),y_axis:p(0.,1.,0.),normal:p(0.,0.,1.),
    };
    let mut s=KernelSessionV2::new("through-exact-small-side").unwrap();
    s.execute(KernelCommandV2::NurbsCurve {
        id:id("source"),degree:1,knots:vec![0.,0.,1.,2.,2.],closed:false,
        controls:vec![[0.,0.,3.,1.],[1e10,1e10,3.,2.],[1e10+1e6,1e10-1e6,3.,0.5]],
    }).unwrap();
    let mut s=attach_source(s,false);
    let rev=s.revision();
    let before=s.export_checkpoint_json().unwrap();
    let source=curve(&s,"source");
    let step=1./65536.;
    let out=id("through:1");
    for sign in [0.,-1.,1.] {
        let pick=[0.75e10-sign*step,0.75e10+sign*step];
        let preview=|s:&mut KernelSessionV2,distance:Option<f64>| {
            let edit=serde_json::from_value::<KernelCommandV2>(json!({
                "type":"curve_edit","edits":[{"operation":"offset_picked","curve":"source",
                "chart":chart,"distance":distance,"pick":pick,"output_prefix":"through"}]
            })).unwrap();
            s.execute_at(rev,KernelCommandV2::Preview {
                owner:"through-long-diagonal".into(),base_revision:rev,edit:Box::new(edit),
            })
        };
        if sign==0. {
            assert!(preview(&mut s,None).is_err());
            assert_eq!(s.export_checkpoint_json().unwrap(),before);
            assert!(s.entity(&out).is_none());
            continue;
        }
        let KernelOutputV2::Preview {lease:fixed,..} =
            preview(&mut s,Some(2.*step/2_f64.sqrt())).unwrap().output
        else {panic!("fixed-width long diagonal control");};
        s.execute_at(rev,KernelCommandV2::CancelPreview {lease:fixed}).unwrap();
        let KernelOutputV2::Preview {lease,..}=preview(&mut s,None).unwrap().output
        else {panic!("representable signed ThroughPoint");};
        let Some(KernelEntityV2::Curve {curve:Curve3D::NurbsCurve {curve:offset},..})=
            s.preview_entity(&lease,&out).unwrap()
        else {panic!("native offset line chain");};
        let a=offset.control_points[0].pos;
        let b=offset.control_points[1].pos;
        assert_eq!((a.z,b.z),(3.,3.));
        assert!(a.x<pick[0] && pick[0]<b.x);
        assert!((a.y-a.x-sign*2.*step).abs()<GEOMETRY_TOLERANCE);
        assert_eq!(b.y-b.x,pick[1]-pick[0]);
        assert_eq!(s.revision(),rev);
        s.execute_at(rev,KernelCommandV2::CancelPreview {lease}).unwrap();
        assert_eq!(s.export_checkpoint_json().unwrap(),before);
        assert_eq!(curve(&s,"source"),source);
    }
}
