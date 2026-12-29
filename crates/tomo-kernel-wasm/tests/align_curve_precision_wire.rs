use serde_json::{json, Value};
use tomo_kernel_wasm::session_v2::{run_session_command_v2, KernelDocumentRegistryV2};

fn send(h: &mut KernelDocumentRegistryV2, doc: &str, op: &str, fields: Value) -> Value {
    let mut q = json!({"protocolVersion": 2, "documentId": doc, "op": op});
    q.as_object_mut().unwrap().extend(fields.as_object().unwrap().clone());
    serde_json::from_str(&run_session_command_v2(h, &q.to_string())).unwrap()
}

fn ok(reply: Value) -> Value {
    assert_eq!(reply["ok"], true, "{reply}");
    reply
}

fn edit(h: &mut KernelDocumentRegistryV2, doc: &str, rev: u64, command: Value) -> Value {
    send(h, doc, "execute", json!({"expectedRevision": rev, "command": command}))
}

fn read(h: &mut KernelDocumentRegistryV2, doc: &str, rev: u64) -> Value {
    ok(send(h, doc, "read", json!({"expectedRevision": rev, "chordTolerance": 0.001})))["result"].clone()
}

fn archive(h: &mut KernelDocumentRegistryV2, doc: &str, rev: u64) -> Value {
    ok(send(h, doc, "checkpoint", json!({"expectedRevision": rev})))["result"]["archive"].clone()
}

#[test]
fn decimal_align_previews_both_layer_curves_and_keeps_one_native_history() {
    let mut h = KernelDocumentRegistryV2::default();
    let doc = "align-one-write";
    let layer = "00000000-0000-0000-0000-000000000031";
    ok(send(&mut h, doc, "open", json!({})));
    assert_eq!(ok(edit(&mut h, doc, 0, json!({"type": "document_edit", "edit": {
        "kind": "initialize", "edit": {"id": layer, "name": "Align sources", "parent": null,
            "material": null, "color": [140, 165, 195, 0], "plot_color": [0, 0, 0, 0],
            "plot_weight_mm": 0, "visible": true, "locked": false, "expanded": true}
    }})))["revision"], 1);
    for (i, (entity, x, y)) in [("left-line", 1., -2.), ("right-line", 5., 2.)].into_iter().enumerate() {
        let object = format!("00000000-0000-0000-0000-{:012x}", 0x32 + i);
        let rev = i as u64 + 1;
        assert_eq!(ok(edit(&mut h, doc, rev, json!({"type": "document_edit", "edit": {
            "kind": "create_on_layer", "edit": {"layer": layer, "object_id": object, "geometry": {
                "type": "line", "id": entity, "start": {"x": x, "y": y, "z": 3.},
                "end": {"x": x + 3., "y": y, "z": 3.}
            }}
        }})))["revision"], rev + 1);
    }
    let before = read(&mut h, doc, 3);
    let original = archive(&mut h, doc, 3);
    assert!(before["documentGraph"]["objects"].as_array().unwrap().iter().all(|o| o["layer"] == layer));
    let align = |x| json!({"type": "transform_batch",
        "targets": [{"kind": "entity", "id": "left-line"}, {"kind": "entity", "id": "right-line"}],
        "transform": {"kind": "align", "anchor": "min", "world_axis": "x", "world_coordinate": x}});
    let peek = |x| json!({"type": "preview", "owner": "align", "base_revision": 3, "edit": align(x)});

    let mut decimal_views = Value::Null;
    for x in [0.875, 0.9] {
        let preview = ok(edit(&mut h, doc, 3, peek(x)));
        assert_eq!(preview["revision"], 3);
        let lease = preview["result"]["reply"]["output"]["lease"].clone();
        let ready = ok(send(&mut h, doc, "read", json!({"expectedRevision": 3,
            "chordTolerance": 0.001, "previewLease": lease, "entityIds": ["left-line", "right-line"]})));
        let views = &ready["result"]["views"];
        assert_eq!(views.as_array().unwrap().len(), 2);
        for (entity, y) in [("left-line", -2.), ("right-line", 2.)] {
            let d = &views.as_array().unwrap().iter().find(|v| v["entityId"] == entity).unwrap()["display"];
            assert_eq!(d["status"], "ready");
            assert_eq!(d["representation"], "line");
            assert_eq!(d["placement"]["origin"], json!({"x": x, "y": y, "z": 3.}));
            let positions = &d["positions"];
            assert_eq!(positions[0], json!([0., 0., 0.]));
            assert!((positions[1][0].as_f64().unwrap() - 3.).abs() < 1e-12);
            assert_eq!(positions[1][1], 0.);
            assert_eq!(positions[1][2], 0.);
        }
        decimal_views = views.clone();
        ok(edit(&mut h, doc, 3, json!({"type": "cancel_preview", "lease": lease})));
        assert_eq!(archive(&mut h, doc, 3), original);
    }

    let unresolvable = 2f64.powi(54);
    assert_eq!(edit(&mut h, doc, 3, peek(unresolvable))["ok"], false);
    assert_eq!(edit(&mut h, doc, 3, align(unresolvable))["ok"], false);
    assert_eq!(archive(&mut h, doc, 3), original);

    assert_eq!(ok(edit(&mut h, doc, 3, align(0.9)))["revision"], 4);
    let aligned = read(&mut h, doc, 4);
    assert_eq!(aligned["views"], decimal_views);
    assert_eq!(aligned["documentGraph"], before["documentGraph"]);
    assert_eq!(aligned["undoDepth"], 4);
    let saved = archive(&mut h, doc, 4);
    assert_eq!(ok(send(&mut h, "cold", "stage_open", json!({"archive": saved})))["revision"], 4);
    assert_eq!(read(&mut h, "cold", 4), aligned);
    assert_eq!(ok(edit(&mut h, "cold", 4, json!({"type": "undo"})))["revision"], 5);
    let undone = read(&mut h, "cold", 5);
    assert_eq!(undone["views"], before["views"]);
    assert_eq!(undone["documentGraph"], before["documentGraph"]);
    assert_eq!(ok(edit(&mut h, "cold", 5, json!({"type": "redo"})))["revision"], 6);
    let redone = read(&mut h, "cold", 6);
    assert_eq!(redone["views"], aligned["views"]);
    assert_eq!(redone["documentGraph"], aligned["documentGraph"]);
}
