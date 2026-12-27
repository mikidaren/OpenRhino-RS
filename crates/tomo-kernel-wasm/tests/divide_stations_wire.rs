use serde_json::{json, Value};
use tomo_geom::Vec3;
use tomo_kernel_wasm::session_v2::{run_session_command_v2, KernelDocumentRegistryV2};

fn uid(i: u32) -> String {
    format!("00000000-0000-0000-0000-{i:012x}")
}

fn call(registry: &mut KernelDocumentRegistryV2, doc: &str, op: &str, fields: Value) -> Value {
    let mut request = json!({"protocolVersion":2,"documentId":doc,"op":op});
    request.as_object_mut().unwrap().extend(fields.as_object().unwrap().clone());
    let raw = request.to_string();
    let reply = run_session_command_v2(registry, &raw);
    if std::env::var_os("TOMO_DIVIDE_STATIONS_WITNESS").is_some() {
        println!("DIVIDE_STATIONS_WIRE {}", json!([raw, reply]));
    }
    serde_json::from_str(&reply).unwrap()
}

fn exec(registry: &mut KernelDocumentRegistryV2, doc: &str, rev: u64, command: Value) -> Value {
    call(registry, doc, "execute", json!({"expectedRevision":rev,"command":command}))
}

fn read(registry: &mut KernelDocumentRegistryV2, doc: &str, rev: u64) -> Value {
    let reply = call(registry, doc, "read", json!({"expectedRevision":rev,"chordTolerance":0.001}));
    assert_eq!(reply["ok"], true, "{reply}");
    reply["result"].clone()
}

fn checkpoint(registry: &mut KernelDocumentRegistryV2, doc: &str, rev: u64) -> String {
    let reply = call(registry, doc, "checkpoint", json!({"expectedRevision":rev}));
    assert_eq!(reply["ok"], true, "{reply}");
    reply["result"]["archive"].as_str().unwrap().into()
}

fn document(kind: &str, edit: Value) -> Value {
    json!({"type":"document_edit","edit":{"kind":kind,"edit":edit}})
}

fn layer(id: u32, name: &str) -> Value {
    json!({"id":uid(id),"name":name,"parent":null,"material":null,"color":[1,2,3,0],
        "plot_color":[0,0,0,0],"plot_weight_mm":0.25,"visible":true,"locked":false,"expanded":true})
}

fn point(x: f64, y: f64) -> Vec3 {
    Vec3::new(x, y, 3.)
}

#[test]
fn prepared_divide_stations_author_on_the_explicit_walls_layer_with_one_cold_undo() {
    let doc = "divide-authored";
    let cold = "divide-cold";
    let mut r = KernelDocumentRegistryV2::default();
    assert_eq!(call(&mut r, doc, "open", json!({}))["revision"], 0);
    assert_eq!(exec(&mut r, doc, 0, document("initialize", layer(10, "Default")))["revision"], 1);
    assert_eq!(exec(&mut r, doc, 1, document("layer", json!([
        {"kind":"create","layer":layer(11, "Walls")},
    ])))["revision"], 2);
    assert_eq!(exec(&mut r, doc, 2, document("create_on_layer", json!({
        "layer":uid(10),"object_id":uid(12),"geometry":{"type":"polyline","id":"route","closed":false,
            "points":[point(0.,0.),point(6.,0.),point(6.,2.)]}
    })))["revision"], 3);
    let before = read(&mut r, doc, 3);
    let original = checkpoint(&mut r, doc, 3);
    let prepare = |r: &mut KernelDocumentRegistryV2, expected, sources: &[&str], division, ends| {
        call(r, doc, "prepare_surface_feature", json!({"expectedRevision":expected,"feature":{
            "type":"divide_stations","sources":sources,"outputPrefix":"station","division":division,"markEnds":ends,
        }}))
    };

    let count = json!({"mode":"count","segments":4});
    assert_eq!(prepare(&mut r, 2, &["route"], count.clone(), true)["error"]["code"], "staleRevision");
    assert_eq!(prepare(&mut r, 3, &["route","missing"], count.clone(), true)["ok"], false);
    assert_eq!(prepare(&mut r, 3, &["route","route"], count.clone(), true)["ok"], false);
    let measured = prepare(&mut r, 3, &["route"], json!({"mode":"length","spacing":2.5}), false);
    assert_eq!(measured["ok"], true, "{measured}");
    assert_eq!(measured["result"]["command"], json!({"type":"point_batch","points":[
        {"id":"station:1","point":point(2.5,0.)},
        {"id":"station:2","point":point(5.,0.)},
        {"id":"station:3","point":point(6.,1.5)},
    ]}));
    let prepared = prepare(&mut r, 3, &["route"], count, true);
    assert_eq!(prepared["ok"], true, "{prepared}");
    assert_eq!(prepared["revision"], 3);
    let prepared = &prepared["result"]["command"];
    assert_eq!(prepared["type"], "point_batch");
    let stations = prepared["points"].as_array().unwrap();
    let points = [point(0.,0.),point(2.,0.),point(4.,0.),point(6.,0.),point(6.,2.)];
    assert_eq!(stations.len(), points.len());
    let ids = (1..=points.len()).map(|i| format!("station:{i}")).collect::<Vec<_>>();
    let object_ids = (20..25).map(uid).collect::<Vec<_>>();
    for ((station, id), expected) in stations.iter().zip(&ids).zip(points) {
        assert_eq!(station, &json!({"id":id,"point":expected}));
    }
    assert_eq!(checkpoint(&mut r, doc, 3), original); // no geometry, history or ID reservation

    // Same boundary as exactLayerCreationV2: carry the native preparation's
    // coordinates/IDs unchanged into one host-selected authored point batch.
    let walls = before["documentGraph"]["layers"].as_array().unwrap().iter()
        .find(|l| l["name"] == "Walls").unwrap()["id"].clone();
    let objects = stations.iter().zip(&object_ids).map(|(s,id)| json!({
        "object_id":id,"geometry":{"type":"point","id":s["id"],"point":s["point"]},
    })).collect::<Vec<_>>();
    let authored = document("create_on_layer_batch",json!({"layer":walls,"objects":objects}));
    let mut duplicate = authored.clone();
    duplicate["edit"]["edit"]["objects"][1]["object_id"] = json!(object_ids[0]);
    assert_eq!(exec(&mut r, doc, 3, duplicate)["ok"], false);
    assert_eq!(checkpoint(&mut r, doc, 3), original);

    let preview = exec(&mut r, doc, 3, json!({"type":"preview","owner":"divide-preview",
        "base_revision":3,"edit":authored}));
    assert_eq!(preview["ok"], true, "{preview}");
    assert_eq!(preview["revision"], 3);
    let pending = &preview["result"]["reply"]["output"];
    assert_eq!(pending["change"]["upserted"], json!(ids));
    assert_eq!(pending["change"]["document_upserted"], json!(object_ids));
    let lease = pending["lease"].clone();
    let display = call(&mut r, doc, "read", json!({"expectedRevision":3,"chordTolerance":0.001,
        "previewLease":lease,"entityIds":ids}));
    assert_eq!(display["ok"], true, "{display}");
    let ghosts = display["result"]["views"].as_array().unwrap();
    assert_eq!(ghosts.len(), points.len());
    for (view, expected) in ghosts.iter().zip(points) {
        assert_eq!(view["display"], json!({"kind":"point","status":"ready","point":expected}));
    }
    assert_eq!(read(&mut r, doc, 3), before);
    assert_eq!(checkpoint(&mut r, doc, 3), original);

    let committed = exec(&mut r, doc, 3, json!({"type":"commit_preview","lease":lease}));
    assert_eq!(committed["ok"], true, "{committed}");
    assert_eq!(committed["revision"], 4);
    assert_eq!(exec(&mut r, doc, 3, authored)["error"]["code"], "staleRevision");
    let after = read(&mut r, doc, 4);
    assert_eq!(after["undoDepth"], 4);
    let rows = after["documentGraph"]["objects"].as_array().unwrap();
    assert_eq!(rows.len(), 6);
    let source = rows.iter().find(|row| row["entityId"] == "route").unwrap();
    assert_eq!(source["layer"], uid(10));
    for (id, object_id) in ids.iter().zip(&object_ids) {
        let row = rows.iter().find(|row| row["entityId"] == id.as_str()).unwrap();
        assert_eq!(row["id"], object_id.as_str());
        assert_eq!(row["layer"], walls);
        let resident = after["views"].as_array().unwrap().iter().find(|v| v["entityId"] == id.as_str()).unwrap();
        assert_eq!(resident, ghosts.iter().find(|v| v["entityId"] == id.as_str()).unwrap());
    }

    let archive = checkpoint(&mut r, doc, 4);
    assert_eq!(call(&mut r, cold, "stage_open", json!({"archive":archive}))["revision"], 4);
    assert_eq!(read(&mut r, cold, 4), after);
    assert_eq!(exec(&mut r, cold, 4, json!({"type":"undo"}))["revision"], 5);
    let undone = read(&mut r, cold, 5);
    assert_eq!(undone["documentGraph"], before["documentGraph"]);
    assert_eq!(undone["views"], before["views"]);
    assert_eq!(exec(&mut r, cold, 5, json!({"type":"redo"}))["revision"], 6);
    let redone = read(&mut r, cold, 6);
    assert_eq!(redone["documentGraph"], after["documentGraph"]);
    assert_eq!(redone["views"], after["views"]);
}
