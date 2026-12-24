use serde_json::{json, Value};
use tomo_geom::Plane;
use tomo_kernel_wasm::session_v2::{run_session_command_v2, KernelDocumentRegistryV2};
use tomo_nurbs::brep::v2::RigidPlacement;

fn uid(i: u32) -> String {
    format!("00000000-0000-0000-0000-{i:012x}")
}
fn call(r: &mut KernelDocumentRegistryV2, doc: &str, op: &str, fields: Value) -> Value {
    let mut request = json!({"protocolVersion":2,"documentId":doc,"op":op});
    request
        .as_object_mut()
        .unwrap()
        .extend(fields.as_object().unwrap().clone());
    let input = request.to_string();
    let output = run_session_command_v2(r, &input);
    if std::env::var_os("TOMO_LAYER_CREATE_WITNESS").is_some() {
        println!("LAYER_CREATE_WITNESS {}", json!([input, output]));
    }
    serde_json::from_str(&output).unwrap()
}
fn execute(r: &mut KernelDocumentRegistryV2, doc: &str, revision: u64, command: Value) -> Value {
    call(
        r,
        doc,
        "execute",
        json!({"expectedRevision":revision,"command":command}),
    )
}
fn edit(r: &mut KernelDocumentRegistryV2, doc: &str, revision: u64, command: Value) -> Value {
    let reply = execute(r, doc, revision, command);
    assert_eq!(reply["ok"], true, "{reply}");
    reply
}
fn layer(i: u32, parent: Option<u32>) -> Value {
    json!({"id":uid(i),"name":format!("Layer {i}"),"parent":parent.map(uid),"material":null,
        "color":[1,2,3,0],"plot_color":[0,0,0,0],"plot_weight_mm":0.25,
        "visible":true,"locked":false,"expanded":true})
}
fn doc_edit(kind: &str, payload: Value) -> Value {
    json!({"type":"document_edit","edit":{"kind":kind,"edit":payload}})
}
fn create(object: u32, target: u32, geometry: Value) -> Value {
    doc_edit(
        "create_on_layer",
        json!({"object_id":uid(object),"layer":uid(target),"geometry":geometry}),
    )
}
fn checkpoint(r: &mut KernelDocumentRegistryV2, doc: &str, rev: u64) -> String {
    let reply = call(r, doc, "checkpoint", json!({"expectedRevision":rev}));
    assert_eq!(reply["ok"], true, "{reply}");
    reply["result"]["archive"].as_str().unwrap().into()
}
fn read(r: &mut KernelDocumentRegistryV2, doc: &str, rev: u64) -> Value {
    let reply = call(
        r,
        doc,
        "read",
        json!({"expectedRevision":rev,"chordTolerance":0.001}),
    );
    assert_eq!(reply["ok"], true, "{reply}");
    reply["result"].clone()
}
fn assert_same_scene(a: &Value, b: &Value) {
    assert_eq!(a["views"], b["views"]);
    assert_eq!(a["documentGraph"], b["documentGraph"]);
}
#[test]
fn layered_create_is_one_native_transaction_with_cold_history_and_preview() {
    let mut r = KernelDocumentRegistryV2::default();
    let doc = "layer-create-proof";
    let cold = "layer-create-cold";
    let line = create(
        20,
        11,
        json!({"type":"line","id":"line-on-layer",
        "start":{"x":0.,"y":0.,"z":0.},"end":{"x":2.,"y":0.,"z":0.}}),
    );
    let block = create(
        21,
        11,
        json!({"type":"box","id":"box-on-layer",
        "placement":RigidPlacement::try_from(Plane::xy()).unwrap(),"width":2.,"depth":3.,"height":4.}),
    );
    assert_eq!(call(&mut r, doc, "open", json!({}))["revision"], 0);
    let empty = checkpoint(&mut r, doc, 0);
    assert_eq!(execute(&mut r, doc, 0, line.clone())["ok"], false);
    assert_eq!(checkpoint(&mut r, doc, 0), empty);
    assert_eq!(
        edit(&mut r, doc, 0, doc_edit("initialize", layer(10, None)))["revision"],
        1
    );
    assert_eq!(
        edit(
            &mut r,
            doc,
            1,
            doc_edit(
                "layer",
                json!([{"kind":"create","layer":layer(11,Some(10))}])
            )
        )["revision"],
        2
    );
    let base = read(&mut r, doc, 2);
    let born = edit(&mut r, doc, 2, line.clone());
    assert_eq!(born["revision"], 3);
    let change = &born["result"]["reply"]["output"]["change"];
    assert_eq!(change["upserted"], json!(["line-on-layer"]));
    assert_eq!(change["document_upserted"], json!([uid(20)]));
    assert_eq!(change["document_changed"], true);
    let after_line = read(&mut r, doc, 3);
    assert_eq!(after_line["undoDepth"], 3);
    assert_eq!(after_line["documentGraph"]["objects"][0]["id"], uid(20));
    assert_eq!(after_line["documentGraph"]["objects"][0]["layer"], uid(11));
    assert_eq!(
        after_line["documentGraph"]["objects"][0]["material_source"],
        "layer"
    );
    let archive = checkpoint(&mut r, doc, 3);
    assert_eq!(
        call(&mut r, cold, "stage_open", json!({"archive":archive}))["revision"],
        3
    );
    assert_eq!(read(&mut r, cold, 3), after_line);
    assert_eq!(checkpoint(&mut r, cold, 3), archive);
    assert_eq!(edit(&mut r, cold, 3, json!({"type":"undo"}))["revision"], 4);
    assert_same_scene(&read(&mut r, cold, 4), &base);
    let undone = checkpoint(&mut r, cold, 4);
    assert_eq!(execute(&mut r, cold, 4, line.clone())["ok"], false);
    assert_eq!(checkpoint(&mut r, cold, 4), undone);
    assert_eq!(edit(&mut r, cold, 4, json!({"type":"redo"}))["revision"], 5);
    assert_same_scene(&read(&mut r, cold, 5), &after_line);
    assert_eq!(checkpoint(&mut r, doc, 3), archive);

    let preview_cmd = json!({"type":"preview","owner":"pointer","base_revision":3,"edit":block});
    let previewed = edit(&mut r, doc, 3, preview_cmd.clone());
    assert_eq!(previewed["revision"], 3);
    assert_eq!(
        previewed["result"]["reply"]["output"]["change"]["document_upserted"],
        json!([uid(21)])
    );
    let lease = previewed["result"]["reply"]["output"]["lease"].clone();
    let target = json!({"expectedRevision":3,"chordTolerance":0.001,"entityIds":["box-on-layer"],"previewLease":lease});
    let p = call(&mut r, doc, "read", target.clone());
    assert_eq!(p["ok"], true, "{p}");
    assert!(p["result"].get("documentGraph").is_none());
    assert_eq!(p["result"]["views"][0]["display"]["status"], "ready");
    assert_eq!(read(&mut r, doc, 3), after_line);
    assert_eq!(
        edit(
            &mut r,
            doc,
            3,
            json!({"type":"cancel_preview","lease":lease})
        )["revision"],
        3
    );
    assert_eq!(
        call(&mut r, doc, "read", target)["error"]["code"],
        "stalePreview"
    );
    assert_eq!(checkpoint(&mut r, doc, 3), archive);
    let again = edit(&mut r, doc, 3, preview_cmd);
    let lease = again["result"]["reply"]["output"]["lease"].clone();
    assert_eq!(
        edit(
            &mut r,
            doc,
            3,
            json!({"type":"commit_preview","lease":lease})
        )["revision"],
        4
    );
    let committed = read(&mut r, doc, 4);
    assert_eq!(committed["undoDepth"], 4);
    let g = &committed["documentGraph"];
    assert_eq!(g["objects"][1]["id"], uid(21));
    assert_eq!(g["objects"][1]["layer"], uid(11));
    let resident = committed["views"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["entityId"] == "box-on-layer")
        .unwrap();
    assert_eq!(resident, &p["result"]["views"][0]);
    let delta = call(
        &mut r,
        doc,
        "read",
        json!({"expectedRevision":4,"chordTolerance":0.001,
        "baseRevision":3,"baseChordTolerance":0.001}),
    );
    assert_eq!(delta["result"]["views"], p["result"]["views"]);
    assert_eq!(delta["result"]["documentGraph"], *g);
    assert_eq!(edit(&mut r, doc, 4, json!({"type":"undo"}))["revision"], 5);
    assert_same_scene(&read(&mut r, doc, 5), &after_line);
    assert_eq!(edit(&mut r, doc, 5, json!({"type":"redo"}))["revision"], 6);
    assert_same_scene(&read(&mut r, doc, 6), &committed);
    let point = create(
        23,
        11,
        json!({"type":"point","id":"point-on-layer","point":{"x":6.,"y":7.,"z":8.}}),
    );
    assert_eq!(
        edit(
            &mut r,
            doc,
            6,
            doc_edit(
                "layer",
                json!([{"kind":"set_locked","id":uid(10),"locked":true}])
            )
        )["revision"],
        7
    );
    let locked = checkpoint(&mut r, doc, 7);
    assert_eq!(execute(&mut r, doc, 7, point.clone())["ok"], false);
    assert_eq!(checkpoint(&mut r, doc, 7), locked);
    assert_eq!(edit(&mut r, doc, 7, json!({"type":"undo"}))["revision"], 8);
    assert_eq!(edit(&mut r, doc, 8, point)["revision"], 9);
    assert_eq!(
        edit(
            &mut r,
            doc,
            9,
            create(
                24,
                11,
                json!({"type":"box_mm","id":"mm-on-layer",
        "origin_mm":[10000,0,0],"size_mm":[150,600,3001]})
            )
        )["revision"],
        10
    );
    let all = read(&mut r, doc, 10);
    assert_eq!(all["undoDepth"], 6);
    assert_eq!(all["documentGraph"]["objects"].as_array().unwrap().len(), 4);
    assert!(all["views"]
        .as_array()
        .unwrap()
        .iter()
        .all(|v| v["display"]["status"] == "ready"));
    let existing = checkpoint(&mut r, doc, 10);
    assert_eq!(
        execute(
            &mut r,
            doc,
            10,
            create(
                25,
                99,
                json!({"type":"point","id":"bad-layer",
        "point":{"x":9.,"y":8.,"z":7.}})
            )
        )["ok"],
        false
    );
    assert_eq!(checkpoint(&mut r, doc, 10), existing);
    assert_eq!(
        edit(
            &mut r,
            doc,
            10,
            doc_edit(
                "layer",
                json!([{"kind":"set_visibility","id":uid(10),"visible":false}])
            )
        )["revision"],
        11
    );
    let hidden = checkpoint(&mut r, doc, 11);
    assert_eq!(
        execute(
            &mut r,
            doc,
            11,
            create(
                25,
                11,
                json!({"type":"point","id":"bad-hidden",
        "point":{"x":9.,"y":8.,"z":7.}})
            )
        )["ok"],
        false
    );
    assert_eq!(checkpoint(&mut r, doc, 11), hidden);
}
