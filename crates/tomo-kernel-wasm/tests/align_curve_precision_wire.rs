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

fn views_by_id(views: &Value) -> std::collections::BTreeMap<&str, &Value> {
    let views = views.as_array().unwrap();
    let by_id: std::collections::BTreeMap<_,_> = views.iter().map(|row| {
        (row["entityId"].as_str().unwrap(), row)
    }).collect();
    assert_eq!(by_id.len(), views.len(), "duplicate native display identity");
    by_id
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

#[test]
fn cardinal_align_polylines_previews_exact_vertices_and_preserves_archive_and_layer() {
    let mut h = KernelDocumentRegistryV2::default();
    let doc = "align-native-polylines";
    let ids = ["open-polyline", "closed-weighted-polyline"];
    let layer = "00000000-0000-0000-0000-000000000041";
    ok(send(&mut h, doc, "open", json!({})));
    ok(edit(&mut h, doc, 0, json!({"type":"document_edit","edit":{
        "kind":"initialize","edit":{"id":layer,"name":"Native polylines","parent":null,"material":null,
        "color":[140,165,195,0],"plot_color":[0,0,0,0],"plot_weight_mm":0,"visible":true,"locked":false,"expanded":true}
    }})));
    let a = json!({"type":"polyline","id":ids[0],"closed":false,"points":[
        {"x":5.,"y":2.,"z":3.},{"x":8.,"y":4.,"z":3.},{"x":6.,"y":1.,"z":4.}
    ]});
    let b = json!({"type":"nurbs_curve","id":ids[1],"closed":true,"degree":1,"knots":[0.,0.,0.25,1.75,4.,4.],
        "controls":[[9.,2.,3.,1.25],[16.,4.,3.,0.75],[10.,1.,4.,1.5],[9.,2.,3.,1.25]]});
    for (i, geometry) in [a, b].into_iter().enumerate() {
        let object_id = format!("00000000-0000-0000-0000-{:012x}", 0x42 + i);
        assert_eq!(ok(edit(&mut h, doc, i as u64 + 1, json!({"type":"document_edit","edit":{
            "kind":"create_on_layer","edit":{"layer":layer,"object_id":object_id,"geometry":geometry}
        }})))["revision"], i as u64 + 2);
    }
    let original = archive(&mut h, doc, 3);
    let before = read(&mut h, doc, 3);
    let align = |x| json!({"type":"transform_batch","targets":[{"kind":"entity","id":ids[0]},{"kind":"entity","id":ids[1]}],
        "transform":{"kind":"align","anchor":"min","world_axis":"x","world_coordinate":x}});
    let preview = |x| json!({"type":"preview","owner":"align-polylines","base_revision":3,"edit":align(x)});
    let staged = ok(edit(&mut h, doc, 3, preview(0.9)));
    assert_eq!(staged["revision"], 3);
    let lease = staged["result"]["reply"]["output"]["lease"].clone();
    let drawn = ok(send(&mut h, doc, "read", json!({"expectedRevision":3,"chordTolerance":0.001,
        "previewLease":lease,"entityIds":ids})))["result"]["views"].clone();
    assert_eq!(drawn.as_array().unwrap().len(), 2);
    assert!(drawn.as_array().unwrap().iter().all(|d| d["display"]["status"] == "ready"));
    ok(edit(&mut h, doc, 3, json!({"type":"cancel_preview","lease":lease})));
    assert_eq!(archive(&mut h, doc, 3), original);
    for cmd in [preview(2f64.powi(54)), align(2f64.powi(54))] {
        assert_eq!(edit(&mut h, doc, 3, cmd)["ok"], false);
        assert_eq!(archive(&mut h, doc, 3), original);
    }
    assert_eq!(ok(edit(&mut h, doc, 3, align(0.9)))["revision"], 4);
    let after = read(&mut h, doc, 4);
    assert_eq!(views_by_id(&after["views"]), views_by_id(&drawn));
    assert_eq!(after["documentGraph"], before["documentGraph"]);
    assert_eq!(after["undoDepth"], 4);
    let saved = archive(&mut h, doc, 4);
    let snapshots = |v: &Value, id: &str| {
        let view: Value = serde_json::from_str(v.as_str().unwrap()).unwrap();
        view["current"].as_array().unwrap().iter().map(|i| &view["snapshots"][i.as_u64().unwrap() as usize])
            .find(|row| row["id"] == id).unwrap().clone()
    };
    for id in ids {
        let a = snapshots(&original, id);
        let b = snapshots(&saved, id);
        for k in ["kind", "id", "degree", "knots", "closed"] { assert_eq!(a[k], b[k]); }
        let start = a["controls"][0][0].as_f64().unwrap();
        let (aa, bb) = (a["controls"].as_array().unwrap(), b["controls"].as_array().unwrap());
        assert_eq!(aa.len(), bb.len());
        for (a, b) in aa.iter().zip(bb) {
            assert!((b[0].as_f64().unwrap() - (0.9 + (a[0].as_f64().unwrap() - start))).abs() <= 1e-9);
            for j in 1..4 { assert_eq!(a[j], b[j]); }
        }
    }
    let cold = "cold-align-polylines";
    assert_eq!(ok(send(&mut h, cold, "stage_open", json!({"archive":saved})))["revision"], 4);
    assert_eq!(read(&mut h, cold, 4), after);
    assert_eq!(ok(edit(&mut h, cold, 4, json!({"type":"undo"})))["revision"], 5);
    assert_eq!(read(&mut h, cold, 5)["views"], before["views"]);
    assert_eq!(ok(edit(&mut h, cold, 5, json!({"type":"redo"})))["revision"], 6);
    assert_eq!(read(&mut h, cold, 6)["views"], after["views"]);
}

#[test]
fn cardinal_align_trimmed_arcs_keep_native_charts_and_one_history_entry() {
    let mut h = KernelDocumentRegistryV2::default();
    let doc = "align-native-arcs";
    // Explicitly request the two IDs in reverse canonical order.
    let ids = ["z-trim-end-arc", "a-trim-interior-arc"];
    let layer = "00000000-0000-0000-0000-000000000051";
    ok(send(&mut h, doc, "open", json!({})));
    ok(edit(&mut h, doc, 0, json!({"type":"document_edit","edit":{
        "kind":"initialize","edit":{"id":layer,"name":"Native arcs","parent":null,"material":null,
        "color":[140,165,195,0],"plot_color":[0,0,0,0],"plot_weight_mm":0,"visible":true,"locked":false,"expanded":true}
    }})));
    for (i, (id, min, max)) in [(ids[0],0.4,1.2),(ids[1],5.9,6.6)].into_iter().enumerate() {
        let object_id = format!("00000000-0000-0000-0000-{:012x}", 0x52 + i);
        let tilt = i == 1;
        let frame = json!({"origin":{"x":7.+i as f64,"y":4.,"z":3.},
            "x_axis":{"x":if tilt {0.6} else {1.},"y":0.,"z":if tilt {0.8} else {0.}},
            "y_axis":{"x":0.,"y":1.,"z":0.},
            "normal":{"x":if tilt {-0.8} else {0.},"y":0.,"z":if tilt {0.6} else {1.}}});
        assert_eq!(ok(edit(&mut h, doc, i as u64 + 1, json!({"type":"document_edit","edit":{
            "kind":"create_on_layer","edit":{"layer":layer,"object_id":object_id,"geometry":{
            "type":"arc","id":id,"placement":frame,"radius":2.,"angles":{"min":min,"max":max}}}
        }})))["revision"], i as u64 + 2);
    }
    let original = archive(&mut h, doc, 3);
    let before = read(&mut h, doc, 3);
    let align = |x| json!({"type":"transform_batch","targets":[{"kind":"entity","id":ids[0]},{"kind":"entity","id":ids[1]}],
        "transform":{"kind":"align","anchor":"max","world_axis":"x","world_coordinate":x}});
    let preview = |x| json!({"type":"preview","owner":"align-trimmed-arcs","base_revision":3,"edit":align(x)});
    let staged = ok(edit(&mut h, doc, 3, preview(0.9)));
    assert_eq!(staged["revision"], 3);
    let lease = staged["result"]["reply"]["output"]["lease"].clone();
    let drawn = ok(send(&mut h, doc, "read", json!({"expectedRevision":3,"chordTolerance":0.001,
        "previewLease":lease,"entityIds":ids})))["result"]["views"].clone();
    assert_eq!(drawn.as_array().unwrap().len(), 2);
    assert!(drawn.as_array().unwrap().iter().all(|d| d["display"]["status"] == "ready"));
    ok(edit(&mut h, doc, 3, json!({"type":"cancel_preview","lease":lease})));
    assert_eq!(archive(&mut h, doc, 3), original);
    for cmd in [preview(2f64.powi(54)), align(2f64.powi(54))] {
        assert_eq!(edit(&mut h, doc, 3, cmd)["ok"], false);
        assert_eq!(archive(&mut h, doc, 3), original);
    }
    assert_eq!(ok(edit(&mut h, doc, 3, align(0.9)))["revision"], 4);
    let after = read(&mut h, doc, 4);
    assert_eq!(views_by_id(&after["views"]), views_by_id(&drawn));
    assert_eq!(after["documentGraph"], before["documentGraph"]);
    assert_eq!(after["undoDepth"], 4);
    let saved = archive(&mut h, doc, 4);
    let snapshot = |v: &Value, id: &str| {
        let view: Value = serde_json::from_str(v.as_str().unwrap()).unwrap();
        view["current"].as_array().unwrap().iter().map(|i| &view["snapshots"][i.as_u64().unwrap() as usize])
            .find(|row| row["id"] == id).unwrap().clone()
    };
    for (id, support) in ids.into_iter().zip([2. * 0.4_f64.cos(), 1.2]) {
        let a = snapshot(&original, id);
        let b = snapshot(&saved, id);
        assert_eq!(b["kind"], "arc");
        for k in ["kind", "id", "radius", "angles"] { assert_eq!(a[k], b[k]); }
        let (a, b) = (a["frame"].as_array().unwrap(), b["frame"].as_array().unwrap());
        assert_eq!(a[1..], b[1..]);
        assert_eq!(a[0][1], b[0][1]);
        assert_eq!(a[0][2], b[0][2]);
        assert!((b[0][0].as_f64().unwrap() + support - 0.9).abs() <= 1e-9);
    }
    let cold = "cold-align-trimmed-arcs";
    assert_eq!(ok(send(&mut h, cold, "stage_open", json!({"archive":saved})))["revision"], 4);
    assert_eq!(read(&mut h, cold, 4), after);
    assert_eq!(ok(edit(&mut h, cold, 4, json!({"type":"undo"})))["revision"], 5);
    assert_eq!(read(&mut h, cold, 5)["views"], before["views"]);
    assert_eq!(ok(edit(&mut h, cold, 5, json!({"type":"redo"})))["revision"], 6);
    assert_eq!(read(&mut h, cold, 6)["views"], after["views"]);
}
