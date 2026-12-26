//! Exact polyline Explode through the production JSON session, not display samples.
use serde_json::{json, Value};
use tomo_geom::Vec3;
use tomo_kernel_wasm::session_v2::{run_session_command_v2, KernelDocumentRegistryV2};
use tomo_nurbs::brep::v2::{
    command::{EntityIdV2, KernelEntityV2}, session::KernelSessionV2, Curve3D,
};

fn call(r: &mut KernelDocumentRegistryV2, doc: &str, mut req: Value) -> Value {
    req["protocolVersion"] = json!(2);
    req["documentId"] = json!(doc);
    let raw = req.to_string();
    let response = run_session_command_v2(r, &raw);
    println!("EXPLODE_CURVE_WIRE {}", json!([raw, response]));
    let reply: Value = serde_json::from_str(&response).unwrap();
    assert_eq!(reply["ok"], true, "{reply}");
    reply
}
fn write(r: &mut KernelDocumentRegistryV2, doc: &str, rev: u64, command: Value) -> Value {
    call(r, doc, json!({"op":"execute","expectedRevision":rev,"command":command}))
}
fn read(r: &mut KernelDocumentRegistryV2, doc: &str, rev: u64) -> Value {
    call(r, doc, json!({"op":"read","expectedRevision":rev,"chordTolerance":0.001}))["result"].clone()
}
fn archive(r: &mut KernelDocumentRegistryV2, doc: &str, rev: u64) -> String {
    call(r, doc, json!({"op":"checkpoint","expectedRevision":rev}))["result"]["archive"]
        .as_str().unwrap().to_owned()
}
fn explode(sources: &[&str]) -> Value {
    json!({"type":"replace_exact","edit":{"operation":"explode_curves","sources":sources,"output_prefix":"part"}})
}
fn assert_line(s: &KernelSessionV2, id: &str, a: Vec3, b: Vec3) {
    assert_eq!(s.entity(&EntityIdV2(id.into())).unwrap(), &KernelEntityV2::Curve {
        id: EntityIdV2(id.into()), curve: Curve3D::Line { start: a, end: b },
    });
}

#[test]
fn explode_authored_closed_polyline_keeps_group_layer_and_cold_undo_redo() {
    let mut r = KernelDocumentRegistryV2::default();
    let doc = "authored-explode";
    let layer = "00000000-0000-4000-8000-000000000001";
    let loop_id = "00000000-0000-4000-8000-000000000002";
    let line_id = "00000000-0000-4000-8000-000000000003";
    let group = "00000000-0000-4000-8000-000000000004";
    let points = [Vec3::new(10., 1., 3.), Vec3::new(13., 4., 2.), Vec3::new(8., 5., 6.)];
    call(&mut r, doc, json!({"op":"open"}));
    write(&mut r, doc, 0, json!({"type":"document_edit","edit":{"kind":"initialize","edit":{
        "id":layer,"name":"Projected roof","parent":null,"material":null,
        "color":[20,30,50,0],"plot_color":[0,0,0,0],"plot_weight_mm":0.25,
        "visible":true,"locked":false,"expanded":true
    }}}));
    for (rev, object_id, geometry) in [
        (1, loop_id, json!({"type":"polyline","id":"loop","points":points,"closed":true})),
        (2, line_id, json!({"type":"line","id":"single","start":points[0],"end":points[1]})),
    ] {
        write(&mut r, doc, rev, json!({"type":"document_edit","edit":{"kind":"create_on_layer","edit":{
            "layer":layer,"object_id":object_id,"geometry":geometry
        }}}));
    }
    write(&mut r, doc, 3, json!({"type":"document_edit","edit":{"kind":"group","edit":{
        "op":"group","id":group,"name":"Roof edge","members":[loop_id,line_id]
    }}}));
    let before = read(&mut r, doc, 4);
    let unchanged = write(&mut r, doc, 4, explode(&["single"]));
    assert_eq!(unchanged["revision"], 4);
    assert_eq!(read(&mut r, doc, 4), before);

    let written = write(&mut r, doc, 4, explode(&["loop", "single"]));
    assert_eq!(written["revision"], 5);
    let change = &written["result"]["reply"]["output"]["change"];
    assert_eq!(change["removed"], json!(["loop"]));
    assert_eq!(change["upserted"], json!(["part:0:0","part:0:1","part:0:2"]));
    let after = read(&mut r, doc, 5);
    assert_eq!(after["undoDepth"], before["undoDepth"].as_u64().unwrap() + 1);
    let graph = &after["documentGraph"];
    assert_eq!(graph["groups"][0]["id"], group);
    let rows = graph["objects"].as_array().unwrap();
    assert_eq!(rows.len(), 4);
    assert!(rows.iter().all(|row| row["layer"] == layer));
    assert!(rows.iter().all(|row| graph["groups"][0]["members"].as_array().unwrap().contains(&row["id"])));

    let saved = archive(&mut r, doc, 5);
    let decoded = KernelSessionV2::import_checkpoint_json("explode-cold-proof", &saved).unwrap();
    for (i, &a) in points.iter().enumerate() {
        assert_line(&decoded, &format!("part:0:{i}"), a, points[(i + 1) % points.len()]);
    }
    assert_line(&decoded, "single", points[0], points[1]);
    assert!(decoded.entity(&EntityIdV2("loop".into())).is_none());
    let cold = "authored-cold";
    assert_eq!(call(&mut r, cold, json!({"op":"stage_open","archive":saved}))["revision"], 5);
    assert_eq!(write(&mut r, cold, 5, json!({"type":"undo"}))["revision"], 6);
    let undone = read(&mut r, cold, 6);
    assert_eq!(undone["documentGraph"], before["documentGraph"]);
    assert_eq!(undone["views"], before["views"]);
    assert_eq!(write(&mut r, cold, 6, json!({"type":"redo"}))["revision"], 7);
    let redone = read(&mut r, cold, 7);
    assert_eq!(redone["documentGraph"], after["documentGraph"]);
    assert_eq!(redone["views"], after["views"]);
}

#[test]
fn weighted_spatial_polyline_preview_is_read_only_and_preserves_authored_span_order() {
    let mut r = KernelDocumentRegistryV2::default();
    let doc = "weighted-explode";
    call(&mut r, doc, json!({"op":"open"}));
    let points = [Vec3::new(1., 2., 3.), Vec3::new(5., -2., 4.), Vec3::new(6., 3., 12.)];
    write(&mut r, doc, 0, json!({"type":"nurbs_curve","id":"weighted","degree":1,"closed":false,
        "knots":[0.,0.,2.,5.,5.],"controls":[[1.,2.,3.,1.],[5.,-2.,4.,3.],[6.,3.,12.,2.]]
    }));
    let before = archive(&mut r, doc, 1);
    let command = explode(&["weighted"]);
    let staged = write(&mut r,doc,1,json!({"type":"preview","owner":"explode","base_revision":1,"edit":command}));
    let lease = &staged["result"]["reply"]["output"]["lease"];
    let shown = call(&mut r, doc, json!({"op":"read","expectedRevision":1,"previewLease":lease,
        "entityIds":["part:0:0","part:0:1"],"chordTolerance":0.001}));
    assert!(shown["result"]["views"].as_array().unwrap().iter()
        .all(|row| row["display"]["kind"] == "curve" && row["display"]["status"] == "ready"));
    write(&mut r,doc,1,json!({"type":"cancel_preview","lease":lease}));
    assert_eq!(archive(&mut r, doc, 1), before);
    write(&mut r, doc, 1, command);
    let saved = archive(&mut r, doc, 2);
    let decoded = KernelSessionV2::import_checkpoint_json("weighted-cold-proof", &saved).unwrap();
    assert_line(&decoded, "part:0:0", points[0], points[1]);
    assert_line(&decoded, "part:0:1", points[1], points[2]);
}

#[test]
fn explode_257_authored_segments_is_one_cold_undoable_edit() {
    let mut r = KernelDocumentRegistryV2::default();
    let doc = "many-authored-segments";
    let layer = "00000000-0000-4000-8000-000000000001";
    let object = "00000000-0000-4000-8000-000000000002";
    let points: Vec<_> = (0..=257).map(|i| Vec3::new(f64::from(i), f64::from(i % 2), 3.)).collect();
    call(&mut r, doc, json!({"op":"open"}));
    write(&mut r, doc, 0, json!({"type":"document_edit","edit":{"kind":"initialize","edit":{
        "id":layer,"name":"Long survey chain","parent":null,"material":null,
        "color":[20,30,50,0],"plot_color":[0,0,0,0],"plot_weight_mm":0.25,
        "visible":true,"locked":false,"expanded":true
    }}}));
    write(&mut r, doc, 1, json!({"type":"document_edit","edit":{"kind":"create_on_layer","edit":{
        "layer":layer,"object_id":object,"geometry":{"type":"polyline","id":"chain","points":points,"closed":false}
    }}}));
    let before = read(&mut r, doc, 2);
    let applied = write(&mut r, doc, 2, explode(&["chain"]));
    assert_eq!(applied["revision"], 3);
    let change = &applied["result"]["reply"]["output"]["change"];
    assert_eq!(change["removed"], json!(["chain"]));
    assert_eq!(change["upserted"].as_array().unwrap().len(), 257);
    let after = read(&mut r, doc, 3);
    assert_eq!(after["undoDepth"], before["undoDepth"].as_u64().unwrap() + 1);
    let objects = after["documentGraph"]["objects"].as_array().unwrap();
    assert_eq!(objects.len(), 257);
    assert!(objects.iter().all(|row| row["layer"] == layer));

    let saved = archive(&mut r, doc, 3);
    let mut opened = KernelSessionV2::import_checkpoint_json("large-explode-cold", &saved).unwrap();
    assert!(opened.entity(&EntityIdV2("chain".into())).is_none());
    for (i, pair) in points.windows(2).enumerate() {
        assert_line(&opened, &format!("part:0:{i}"), pair[0], pair[1]);
    }
    opened.execute(tomo_nurbs::brep::v2::command::KernelCommandV2::Undo {}).unwrap();
    assert!(opened.entity(&EntityIdV2("chain".into())).is_some());
    assert_eq!(opened.document_graph().unwrap().objects.len(), 1);
    for i in 0..257 {
        assert!(opened.entity(&EntityIdV2(format!("part:0:{i}"))).is_none());
    }
    opened.execute(tomo_nurbs::brep::v2::command::KernelCommandV2::Redo {}).unwrap();
    assert_eq!(opened.document_graph().unwrap().objects.len(), 257);
    assert_line(&opened, "part:0:256", points[256], points[257]);
}
