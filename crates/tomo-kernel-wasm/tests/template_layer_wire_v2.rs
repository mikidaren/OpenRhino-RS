use serde_json::{json, Value};
use tomo_kernel_wasm::session_v2::{run_session_command_v2, KernelDocumentRegistryV2};
use tomo_nurbs::brep::v2::session::KernelSessionV2;

const LAYER_01: &str = "00000000-0000-0000-0000-000000000071";
const LAYER_02: &str = "00000000-0000-0000-0000-000000000072";
const OBJECT_01: &str = "00000000-0000-0000-0000-000000000073";
const OBJECT_02: &str = "00000000-0000-0000-0000-000000000074";

fn send(host: &mut KernelDocumentRegistryV2, doc: &str, op: &str, args: Value) -> Value {
    let mut q = json!({"protocolVersion":2,"documentId":doc,"op":op});
    q.as_object_mut().unwrap().extend(args.as_object().unwrap().clone());
    serde_json::from_str(&run_session_command_v2(host, &q.to_string())).unwrap()
}

fn exec(host: &mut KernelDocumentRegistryV2, doc: &str, r: u64, cmd: Value) -> Value {
    let reply = send(host, doc, "execute", json!({"expectedRevision":r,"command":cmd}));
    assert_eq!(reply["ok"], true, "{reply}");
    reply
}

fn checkpoint(host: &mut KernelDocumentRegistryV2, doc: &str, r: u64) -> Value {
    let reply = send(host, doc, "checkpoint", json!({"expectedRevision":r}));
    assert_eq!(reply["ok"], true, "{reply}");
    reply["result"]["archive"].clone()
}

fn read(host: &mut KernelDocumentRegistryV2, doc: &str, r: u64) -> Value {
    let reply = send(host, doc, "read", json!({"expectedRevision":r,"chordTolerance":0.001}));
    assert_eq!(reply["ok"], true, "{reply}");
    reply["result"].clone()
}

fn open(host: &mut KernelDocumentRegistryV2, doc: &str) {
    let reply = send(host, doc, "open", json!({}));
    assert_eq!(reply["revision"], 0, "{reply}");
}

fn template(id: &str, name: &str, color: [u8; 4]) -> Value {
    json!({"id":id,"name":name,"parent":null,"material":null,"color":color,
        "plot_color":[0,0,0,0],"plot_weight_mm":0.25,"visible":true,"locked":false,"expanded":true})
}

fn line(id: &str, y: f64) -> Value {
    json!({"type":"line","id":id,"start":{"x":1.25,"y":y,"z":7},
        "end":{"x":4.5,"y":y+0.5,"z":7}})
}

fn create(layer: &Value, object: &str, id: &str, y: f64) -> Value {
    json!({"type":"document_edit","edit":{"kind":"create_on_new_layer","edit":{
        "layer":layer,"object_id":object,"geometry":line(id,y)
    }}})
}

fn assert_line_on(state: &Value, layer: &Value, object: &str, id: &str) {
    let graph = &state["documentGraph"];
    assert!(graph["layers"].as_array().unwrap().contains(layer), "{graph}");
    let row = graph["objects"].as_array().unwrap().iter().find(|r| r["id"] == object).unwrap();
    assert_eq!(row["entityId"], id);
    assert_eq!(row["layer"], layer["id"]);
    assert_eq!(row["material_source"], "layer");
    let view = state["views"].as_array().unwrap().iter().find(|r| r["entityId"] == id).unwrap();
    assert_eq!(view["display"]["kind"], "curve");
    assert_eq!(view["display"]["status"], "ready");
}

#[test]
fn template_layer_and_first_line_preview_commit_undo_and_cold_redo_together() {
    let doc = "template-first";
    let mut h = KernelDocumentRegistryV2::default();
    open(&mut h, doc);
    let blank = checkpoint(&mut h, doc, 0);
    let row = template(LAYER_01, "Layer 01", [140, 165, 195, 0]);
    let command = create(&row, OBJECT_01, "first-line", -2.);
    let preview = json!({"type":"preview","owner":"template-line-preview","base_revision":0,"edit":command});
    let staged = exec(&mut h, doc, 0, preview.clone());
    assert_eq!(staged["revision"], 0);
    let result = &staged["result"]["reply"]["output"];
    let lease = result["lease"].clone();
    assert_eq!(result["change"]["upserted"], json!(["first-line"]));
    assert_eq!(result["change"]["document_upserted"], json!([OBJECT_01]));
    let display = send(&mut h, doc, "read", json!({"expectedRevision":0,"chordTolerance":0.001,
        "previewLease":lease,"entityId":"first-line"}));
    assert_eq!(display["result"]["views"][0]["display"]["status"], "ready", "{display}");
    assert_eq!(checkpoint(&mut h, doc, 0), blank);
    exec(&mut h, doc, 0, json!({"type":"cancel_preview","lease":lease}));
    let staged = exec(&mut h, doc, 0, preview);
    let applied = exec(&mut h, doc, 0, json!({"type":"commit_preview",
        "lease":staged["result"]["reply"]["output"]["lease"]}));
    assert_eq!(applied["revision"], 1);
    let stored = read(&mut h, doc, 1);
    assert_line_on(&stored, &row, OBJECT_01, "first-line");
    assert_eq!(stored["views"][0]["display"], display["result"]["views"][0]["display"]);
    assert_eq!(stored["undoDepth"], 1);
    assert_eq!(stored["documentGraph"]["layers"], json!([row]));
    exec(&mut h, doc, 1, json!({"type":"undo"}));
    let undo = read(&mut h, doc, 2);
    assert!(undo["documentGraph"].is_null());
    assert_eq!(undo["views"], json!([]));
    assert_eq!(undo["undoDepth"], 0);
    let saved = checkpoint(&mut h, doc, 2);
    let mut cold = KernelDocumentRegistryV2::default();
    let reopened = send(&mut cold, "cold-template", "stage_open", json!({"archive":saved}));
    assert_eq!(reopened["revision"], 2, "{reopened}");
    exec(&mut cold, "cold-template", 2, json!({"type":"redo"}));
    let restored = read(&mut cold, "cold-template", 3);
    assert_eq!(restored["documentGraph"], stored["documentGraph"]);
    assert_eq!(restored["views"], stored["views"]);
}

#[test]
fn a_second_template_line_preserves_existing_layer_metadata_geometry_and_history() {
    let doc = "template-second";
    let mut h = KernelDocumentRegistryV2::default();
    open(&mut h, doc);
    let one = template(LAYER_01, "Layer 01", [19, 65, 193, 0]);
    let two = template(LAYER_02, "Layer 02", [120, 125, 135, 0]);
    exec(&mut h, doc, 0, create(&one, OBJECT_01, "first-line", -2.));
    let first = read(&mut h, doc, 1);
    exec(&mut h, doc, 1, create(&two, OBJECT_02, "second-line", 9.));
    let both = read(&mut h, doc, 2);
    assert_line_on(&both, &one, OBJECT_01, "first-line");
    assert_line_on(&both, &two, OBJECT_02, "second-line");
    assert_eq!(both["documentGraph"]["layers"], json!([one, two]));
    assert!(both["views"].as_array().unwrap().contains(&first["views"][0]));
    assert_eq!(both["undoDepth"], 2);

    let saved = checkpoint(&mut h, doc, 2);
    let native = KernelSessionV2::import_checkpoint_json("two-layer-compact-source", saved.as_str().unwrap()).unwrap();
    let compact = native.export_checkpoint_json_compact().unwrap();
    let mut cold = KernelDocumentRegistryV2::default();
    let reopened = send(&mut cold, "cold-two", "stage_open", json!({"archive":compact}));
    assert_eq!(reopened["revision"], 2, "{reopened}");
    exec(&mut cold, "cold-two", 2, json!({"type":"undo"}));
    let after = read(&mut cold, "cold-two", 3);
    assert_eq!(after["documentGraph"], first["documentGraph"]);
    assert_eq!(after["views"], first["views"]);
    exec(&mut cold, "cold-two", 3, json!({"type":"redo"}));
    assert_eq!(read(&mut cold, "cold-two", 4)["documentGraph"], both["documentGraph"]);
}

#[test]
fn provisioning_after_loose_geometry_does_not_relayer_or_erase_the_existing_entity() {
    let doc = "template-after-default";
    let mut h = KernelDocumentRegistryV2::default();
    open(&mut h, doc);
    exec(&mut h, doc, 0, line("existing-loose", 3.));
    let before = read(&mut h, doc, 1);
    assert!(before["documentGraph"].is_null());
    let row = template(LAYER_02, "Layer 02", [120, 125, 135, 0]);
    exec(&mut h, doc, 1, create(&row, OBJECT_02, "later-line", 9.));
    let after = read(&mut h, doc, 2);
    assert_line_on(&after, &row, OBJECT_02, "later-line");
    assert_eq!(after["documentGraph"]["objects"].as_array().unwrap().len(), 1);
    assert!(after["views"].as_array().unwrap().contains(&before["views"][0]));
    exec(&mut h, doc, 2, json!({"type":"undo"}));
    let undo = read(&mut h, doc, 3);
    assert!(undo["documentGraph"].is_null());
    assert_eq!(undo["views"], before["views"]);
}

#[test]
fn no_layer_only_write_from_a_collapsed_line_and_cold_proof_rejects_recoloring_the_old_layer() {
    let doc = "template-atomic-negative";
    let mut h = KernelDocumentRegistryV2::default();
    open(&mut h, doc);
    let one = template(LAYER_01, "Layer 01", [140, 165, 195, 0]);
    let two = template(LAYER_02, "Layer 02", [120, 125, 135, 0]);
    exec(&mut h, doc, 0, create(&one, OBJECT_01, "first-line", -2.));
    let prior = checkpoint(&mut h, doc, 1);
    let mut collapsed = create(&two, OBJECT_02, "second-line", 3.);
    let geom = &mut collapsed["edit"]["edit"]["geometry"];
    geom["end"] = geom["start"].clone();
    assert_eq!(send(&mut h, doc, "execute", json!({"expectedRevision":1,"command":collapsed}))["ok"], false);
    assert_eq!(checkpoint(&mut h, doc, 1), prior);

    exec(&mut h, doc, 1, create(&two, OBJECT_02, "second-line", 3.));
    let good = checkpoint(&mut h, doc, 2);
    let mut forged: Value = serde_json::from_str(good.as_str().unwrap()).unwrap();
    assert_eq!(forged["edits"][1]["document"]["layers"][0]["id"], LAYER_01);
    forged["edits"][1]["document"]["layers"][0]["color"][0] = json!(141);
    let altered = forged.to_string();
    let error = KernelSessionV2::import_checkpoint_json("forged-direct", &altered)
        .err().expect("retained layer metadata must not change in this edit");
    assert!(error.to_string().contains("layer provisioning must append exactly one layer"), "{error}");
    let mut cold = KernelDocumentRegistryV2::default();
    let rejected = send(&mut cold, "forged-template", "stage_open", json!({"archive":altered}));
    assert_eq!(rejected["ok"], false, "{rejected}");
    assert_eq!(rejected["error"]["code"], "invalidCheckpoint", "{rejected}");
}

#[test]
fn a_first_blueprint_bake_provisions_the_selected_layer_with_all_outputs_in_one_undo() {
    let doc = "template-bake-first";
    let mut h = KernelDocumentRegistryV2::default();
    open(&mut h, doc);
    let blank = checkpoint(&mut h, doc, 0);
    const OBJECT_03: &str = "00000000-0000-0000-0000-000000000075";
    let row = template(LAYER_02, "Layer 02", [17, 129, 201, 0]);
    let graph = json!({"version":"1","name":"Three exact bodies","description":"","nodes":[
        {"id":"left","kind":"solid.box","position":[0,0],"params":{}},
        {"id":"right","kind":"solid.box","position":[250,0],"params":{"center":{"kind":"Vec3","value":{"x":6,"y":0,"z":0}}}},
        {"id":"top","kind":"solid.box","position":[500,0],"params":{"center":{"kind":"Vec3","value":{"x":3,"y":6,"z":2}}}}
    ],"wires":[]});
    let outputs = json!([{"node":"left","port":"geometry","body":"left-body"},
        {"node":"right","port":"geometry","body":"right-body"},
        {"node":"top","port":"geometry","body":"top-body"}]);
    let preview: Value = serde_json::from_str(&tomo_kernel_wasm::evaluate_exact_blueprint_v2(
        &json!({"graph":graph,"outputs":outputs,"chordTolerance":0.001}).to_string())).unwrap();
    assert_eq!(preview["views"].as_array().unwrap().len(), 3);
    assert!(preview["views"].as_array().unwrap().iter().all(|v| v["display"]["status"] == "ready"));
    assert_eq!(checkpoint(&mut h, doc, 0), blank, "native preview must not allocate a layer or body");
    assert_eq!(read(&mut h, doc, 0)["undoDepth"], 0);
    let q = json!({"expectedRevision":0,"blueprint":{"graph":graph,"outputs":outputs,
        "layer":{"id":LAYER_02,"objects":[OBJECT_01,OBJECT_02,OBJECT_03],"create":row}}});
    let mut failed = q.clone();
    failed["blueprint"]["outputs"][2]["port"] = json!("missing");
    assert_eq!(send(&mut h,doc,"bake_blueprint_exact",failed)["ok"],false);
    assert_eq!(checkpoint(&mut h,doc,0), blank);

    let mut different_layer = q.clone();
    different_layer["blueprint"]["layer"]["id"] = json!(LAYER_01);
    assert_eq!(send(&mut h,doc,"bake_blueprint_exact",different_layer)["ok"],false);
    assert_eq!(checkpoint(&mut h,doc,0), blank);

    let receipt = send(&mut h,doc,"bake_blueprint_exact",q);
    assert_eq!(receipt["revision"],1,"{receipt}");
    assert_eq!(receipt["result"]["reply"]["output"]["change"]["document_upserted"],json!([OBJECT_01,OBJECT_02,OBJECT_03]));
    let stored=read(&mut h,doc,1);
    assert_eq!(stored["documentGraph"]["layers"],json!([row]));
    let objects=stored["documentGraph"]["objects"].as_array().unwrap();
    assert_eq!(objects.len(),3);
    for (name,id) in [("left-body",OBJECT_01),("right-body",OBJECT_02),("top-body",OBJECT_03)] {
        assert!(objects.iter().any(|r| r["id"]==id&&r["entityId"]==name&&r["layer"]==LAYER_02));
        let view = |v: &Value| v.as_array().unwrap().iter().find(|x| x["entityId"]==name).unwrap()["display"].clone();
        assert_eq!(view(&stored["views"]),view(&preview["views"]));
    }
    assert_eq!(stored["undoDepth"],1);
    assert_eq!(exec(&mut h,doc,1,json!({"type":"undo"}))["revision"],2);
    let undone=read(&mut h,doc,2);
    assert!(undone["documentGraph"].is_null());
    assert_eq!(undone["views"],json!([]));
    assert_eq!(undone["undoDepth"],0);
    assert_eq!(undone["redoDepth"],1);
    let cp=checkpoint(&mut h,doc,2);
    let mut cold=KernelDocumentRegistryV2::default();
    assert_eq!(send(&mut cold,"cold-bake","stage_open",json!({"archive":cp}))["revision"],2);
    assert_eq!(exec(&mut cold,"cold-bake",2,json!({"type":"redo"}))["revision"],3);
    let redone=read(&mut cold,"cold-bake",3);
    assert_eq!(redone["documentGraph"],stored["documentGraph"]);
    assert_eq!(redone["views"],stored["views"]);
    assert_eq!(redone["undoDepth"],1);
    assert_eq!(redone["redoDepth"],0);

    let line= json!({"type":"document_edit","edit":{"kind":"create_on_layer","edit":{
        "layer":LAYER_02,"object_id":"00000000-0000-0000-0000-000000000079","geometry":line("on-same-layer",1.)
    }}});
    assert_eq!(exec(&mut cold,"cold-bake",3,line)["revision"],4);
    assert_eq!(read(&mut cold,"cold-bake",4)["documentGraph"]["layers"],stored["documentGraph"]["layers"]);
}

const POINT_IDS: [&str; 3] = ["point-a", "point-b", "point-c"];
const POINT_OBJECTS: [&str; 3] = [
    "00000000-0000-0000-0000-000000000081",
    "00000000-0000-0000-0000-000000000082",
    "00000000-0000-0000-0000-000000000083",
];
const POINTS: [[f64; 3]; 3] = [[1., 2., 3.], [4., 5., 6.], [1., 2., 3.]];

fn point_batch_on_new_layer(layer: &Value) -> Value {
    let objects: Vec<_> = (0..POINT_IDS.len()).map(|i| {
        let [x, y, z] = POINTS[i];
        json!({"object_id":POINT_OBJECTS[i],"geometry":{
            "type":"point","id":POINT_IDS[i],"point":{"x":x,"y":y,"z":z}
        }})
    }).collect();
    json!({"type":"document_edit","edit":{"kind":"create_on_new_layer_batch","edit":{
        "layer":layer,"objects":objects
    }}})
}

fn assert_points_on(state: &Value, layer: &Value) {
    let graph = &state["documentGraph"];
    assert!(graph["layers"].as_array().unwrap().contains(layer), "{graph}");
    for (i, entity) in POINT_IDS.iter().enumerate() {
        let row = graph["objects"].as_array().unwrap().iter().find(|r| r["id"] == POINT_OBJECTS[i]).unwrap();
        assert_eq!(row["entityId"], *entity);
        assert_eq!(row["layer"], layer["id"]);
        let view = state["views"].as_array().unwrap().iter().find(|r| r["entityId"] == *entity).unwrap();
        let [x, y, z] = POINTS[i];
        assert_eq!(view["display"], json!({"kind":"point","status":"ready","point":{"x":x,"y":y,"z":z}}));
    }
}

#[test]
fn preview_and_first_template_points_share_one_native_undo_and_cold_redo() {
    let doc = "template-first-points";
    let mut h = KernelDocumentRegistryV2::default();
    open(&mut h, doc);
    let blank = checkpoint(&mut h, doc, 0);
    let layer = template(LAYER_02, "Layer 02", [120, 125, 135, 0]);
    let command = point_batch_on_new_layer(&layer);
    let staged = exec(&mut h, doc, 0, json!({"type":"preview","owner":"template-points",
        "base_revision":0,"edit":command}));
    let output = &staged["result"]["reply"]["output"];
    assert_eq!(staged["revision"], 0);
    assert_eq!(output["change"]["upserted"], json!(POINT_IDS));
    assert_eq!(output["change"]["document_upserted"], json!(POINT_OBJECTS));
    let lease = &output["lease"];
    let preview = send(&mut h, doc, "read", json!({"expectedRevision":0,"chordTolerance":0.001,
        "previewLease":lease,"entityIds":POINT_IDS}));
    assert_eq!(preview["ok"], true, "{preview}");
    assert_eq!(preview["result"]["views"].as_array().unwrap().len(), POINT_IDS.len());
    assert_eq!(checkpoint(&mut h, doc, 0), blank);
    assert_eq!(exec(&mut h, doc, 0, json!({"type":"cancel_preview","lease":lease}))["revision"], 0);
    assert_eq!(checkpoint(&mut h, doc, 0), blank);

    let mut bad_last_object = command.clone();
    bad_last_object["edit"]["edit"]["objects"][2]["object_id"] = json!(POINT_OBJECTS[0]);
    let rejected = send(&mut h, doc, "execute", json!({"expectedRevision":0,"command":bad_last_object}));
    assert_eq!(rejected["ok"], false, "{rejected}");
    assert_eq!(checkpoint(&mut h, doc, 0), blank);

    let committed = exec(&mut h, doc, 0, command);
    assert_eq!(committed["revision"], 1);
    assert_eq!(committed["result"]["reply"]["output"]["change"]["document_upserted"], json!(POINT_OBJECTS));
    let stored = read(&mut h, doc, 1);
    assert_eq!(stored["documentGraph"]["layers"], json!([layer]));
    assert_eq!(stored["documentGraph"]["objects"].as_array().unwrap().len(), POINT_IDS.len());
    assert_eq!(stored["views"], preview["result"]["views"]);
    assert_points_on(&stored, &layer);
    assert_eq!(stored["undoDepth"], 1);
    assert_eq!(exec(&mut h, doc, 1, json!({"type":"undo"}))["revision"], 2);
    let undone = read(&mut h, doc, 2);
    assert!(undone["documentGraph"].is_null());
    assert_eq!(undone["views"], json!([]));
    assert_eq!(undone["undoDepth"], 0);
    assert_eq!(undone["redoDepth"], 1);

    let saved = checkpoint(&mut h, doc, 2);
    let mut cold = KernelDocumentRegistryV2::default();
    let reopened = send(&mut cold, "cold-template-points", "stage_open", json!({"archive":saved}));
    assert_eq!(reopened["revision"], 2, "{reopened}");
    assert_eq!(exec(&mut cold, "cold-template-points", 2, json!({"type":"redo"}))["revision"], 3);
    let restored = read(&mut cold, "cold-template-points", 3);
    assert_eq!(restored["documentGraph"], stored["documentGraph"]);
    assert_eq!(restored["views"], stored["views"]);
    assert_eq!(restored["undoDepth"], 1);
}

#[test]
fn a_template_point_batch_appends_layer_two_without_touching_the_real_layer_one() {
    let doc = "append-points-on-template-two";
    let mut h = KernelDocumentRegistryV2::default();
    open(&mut h, doc);
    let first = template(LAYER_01, "Layer 01", [140, 165, 195, 0]);
    let second = template(LAYER_02, "Layer 02", [120, 125, 135, 0]);
    exec(&mut h, doc, 0, create(&first, OBJECT_01, "line-on-one", 8.));
    let original = read(&mut h, doc, 1);
    assert_eq!(exec(&mut h, doc, 1, point_batch_on_new_layer(&second))["revision"], 2);
    let combined = read(&mut h, doc, 2);
    assert_eq!(combined["documentGraph"]["layers"], json!([first, second]));
    assert_eq!(combined["documentGraph"]["objects"].as_array().unwrap().len(), 4);
    assert!(combined["documentGraph"]["objects"].as_array().unwrap().contains(&original["documentGraph"]["objects"][0]));
    assert!(combined["views"].as_array().unwrap().contains(&original["views"][0]));
    assert_points_on(&combined, &second);
    assert_eq!(combined["undoDepth"], 2);

    exec(&mut h, doc, 2, json!({"type":"undo"}));
    let undone = read(&mut h, doc, 3);
    assert_eq!(undone["documentGraph"], original["documentGraph"]);
    assert_eq!(undone["views"], original["views"]);
    assert_eq!(undone["undoDepth"], 1);
    exec(&mut h, doc, 3, json!({"type":"redo"}));
    let restored = read(&mut h, doc, 4);
    assert_eq!(restored["documentGraph"], combined["documentGraph"]);
    assert_eq!(restored["views"], combined["views"]);
}
