//! The actual production host preview/read/commit/cold-open path for large JoinCurves.
use serde_json::{json, Value};
use tomo_geom::Vec3;
use tomo_kernel_wasm::session_v2::{run_session_command_v2, KernelDocumentRegistryV2};
use tomo_nurbs::brep::v2::{
    command::{EntityIdV2, KernelEntityV2},
    session::KernelSessionV2,
    Curve3D,
};
fn call(r: &mut KernelDocumentRegistryV2, doc: &str, mut req: Value) -> Value {
    req["protocolVersion"] = json!(2);
    req["documentId"] = json!(doc);
    let reply: Value = serde_json::from_str(&run_session_command_v2(r, &req.to_string())).unwrap();
    assert_eq!(reply["ok"], true, "host failure {:?}", reply["error"]);
    reply
}
fn point(i: usize) -> Vec3 {
    Vec3::new(i as f64, (i % 2) as f64, 0.)
}
fn archive(r: &mut KernelDocumentRegistryV2, doc: &str, rev: u64) -> String {
    call(r, doc, json!({"op":"checkpoint","expectedRevision":rev}))["result"]["archive"]
        .as_str()
        .unwrap()
        .into()
}
fn write(r: &mut KernelDocumentRegistryV2, doc: &str, rev: u64, command: Value) -> Value {
    call(
        r,
        doc,
        json!({"op":"execute","expectedRevision":rev,"command":command}),
    )
}
fn read_join(r: &mut KernelDocumentRegistryV2, doc: &str, rev: u64, lease: Option<Value>) -> Value {
    let mut req =
        json!({"op":"read","expectedRevision":rev,"chordTolerance":0.001,"entityId":"joined"});
    if let Some(lease) = lease {
        req["previewLease"] = lease;
    }
    call(r, doc, req)["result"]["views"][0].clone()
}
fn assert_display(row: &Value, n: usize) {
    assert_eq!(row["entityId"], "joined");
    let d = &row["display"];
    assert_eq!(d["status"], "ready", "{d}");
    assert_eq!(d["representation"], "nurbs_polyline");
    let p = d["positions"].as_array().unwrap();
    assert_eq!(p.len(), n + 1);
    for (i, v) in p.iter().enumerate() {
        assert_eq!(v, &json!([i as f64, (i % 2) as f64, 0.]));
    }
}
fn exercise(n: usize) {
    let entities = (0..n)
        .map(|i| KernelEntityV2::Curve {
            id: EntityIdV2(format!("line-{i}")),
            curve: Curve3D::Line {
                start: point(i),
                end: point(i + 1),
            },
        })
        .collect::<Vec<_>>();
    let ids = entities.iter().map(KernelEntityV2::id).collect::<Vec<_>>();
    let mut original = KernelSessionV2::new("source-chain").unwrap();
    original.import_entities_atomic_at(0, entities).unwrap();
    let source = original.export_checkpoint_json_compact().unwrap();
    let mut r = KernelDocumentRegistryV2::default();
    let doc = "large-join";
    assert_eq!(
        call(&mut r, doc, json!({"op":"stage_open","archive":source}))["revision"],
        1
    );
    let command = json!({"type":"curve_edit","edits":[{"operation":"join_curves","pieces":ids,"result":"joined","closed":false,"chart":{"origin":{"x":0.,"y":0.,"z":0.},"x_axis":{"x":1.,"y":0.,"z":0.},"y_axis":{"x":0.,"y":1.,"z":0.},"normal":{"x":0.,"y":0.,"z":1.}}}]});
    let staged = write(
        &mut r,
        doc,
        1,
        json!({"type":"preview","owner":"large-join-ghost","base_revision":1,"edit":command}),
    );
    assert_eq!(staged["revision"], 1);
    let out = &staged["result"]["reply"]["output"];
    assert_eq!(out["change"]["upserted"], json!(["joined"]));
    assert_eq!(out["change"]["removed"], json!([]));
    let preview = read_join(&mut r, doc, 1, Some(out["lease"].clone()));
    assert_display(&preview, n);
    write(
        &mut r,
        doc,
        1,
        json!({"type":"cancel_preview","lease":out["lease"]}),
    );
    let result = write(&mut r, doc, 1, command);
    assert_eq!(result["revision"], 2);
    let committed = read_join(&mut r, doc, 2, None);
    assert_display(&committed, n);
    assert_eq!(preview, committed);
    let saved = archive(&mut r, doc, 2);
    let mut cold = KernelDocumentRegistryV2::default();
    let doc = "cold-joined";
    assert_eq!(
        call(&mut cold, doc, json!({"op":"stage_open","archive":saved}))["revision"],
        2
    );
    assert_eq!(read_join(&mut cold, doc, 2, None), committed);
    let undone = write(&mut cold, doc, 2, json!({"type":"undo"}));
    assert_eq!(undone["revision"], 3);
    assert_eq!(
        undone["result"]["reply"]["output"]["change"]["removed"],
        json!(["joined"])
    );
    if n <= 1024 {
        let rows = call(
            &mut cold,
            doc,
            json!({"op":"read","expectedRevision":3,"chordTolerance":0.001}),
        );
        assert_eq!(rows["result"]["views"].as_array().unwrap().len(), n);
    }
    assert_eq!(
        write(&mut cold, doc, 3, json!({"type":"redo"}))["revision"],
        4
    );
    assert_eq!(read_join(&mut cold, doc, 4, None), committed);
}
#[test]
fn native_host_257_lines_preview_and_replay() {
    exercise(257);
}
#[test]
fn native_host_1024_lines_preview_and_replay() {
    exercise(1024);
}

#[test]
fn native_host_complete_display_capacity_preview_and_replay() {
    exercise(32768);
}
