use serde_json::{json, Value};
use tomo_kernel_wasm::session_v2::{run_session_command_v2, KernelDocumentRegistryV2};
use tomo_geom::Plane;
use tomo_nurbs::brep::v2::RigidPlacement;

fn call(reg: &mut KernelDocumentRegistryV2, input: Value) -> Value {
    serde_json::from_str(&run_session_command_v2(reg, &input.to_string())).unwrap()
}
fn open(reg: &mut KernelDocumentRegistryV2, doc: &str) -> Value {
    call(reg, json!({"protocolVersion":2,"op":"open","documentId":doc}))
}
fn read(reg: &mut KernelDocumentRegistryV2, doc: &str, rev: u64) -> Value {
    call(reg, json!({"protocolVersion":2,"op":"read","documentId":doc,
        "expectedRevision":rev,"chordTolerance":0.001}))
}
fn exec(reg: &mut KernelDocumentRegistryV2, doc: &str, rev: u64, command: Value) -> Value {
    call(reg, json!({"protocolVersion":2,"op":"execute","documentId":doc,
        "expectedRevision":rev,"command":command}))
}
fn close(reg: &mut KernelDocumentRegistryV2, doc: &str, rev: u64) -> Value {
    call(reg, json!({"protocolVersion":2,"op":"close","documentId":doc,"expectedRevision":rev}))
}
fn model() -> Value {
    json!({"type":"box","id":"solid","placement":RigidPlacement::try_from(Plane::xy()).unwrap(),
        "width":4.0,"depth":3.0,"height":2.0})
}

#[test]
fn box_display_cas_and_rust_history() {
    let mut r = KernelDocumentRegistryV2::default();
    assert_eq!(open(&mut r,"a")["revision"], 0);
    assert_eq!(exec(&mut r,"a",0,model())["result"]["reply"]["output"]["kind"], "edited");
    let b = read(&mut r,"a",1);
    assert_eq!(b["result"]["undoDepth"], 1);
    let d = &b["result"]["views"][0];
    assert_eq!(d["entityId"], "solid");
    assert_eq!(d["display"]["status"], "ready");
    let p = &d["display"];
    assert_eq!(p["indices"].as_array().unwrap().len(), 36);
    assert_eq!(p["triangleFaceIds"].as_array().unwrap().len(), 12);
    assert_eq!(p["edgeSegmentIds"].as_array().unwrap().len(), 12);
    assert_eq!(p["edges"].as_array().unwrap().len(), 24);
    assert_eq!(exec(&mut r,"a",0,json!({"type":"undo"}))["error"]["code"], "staleRevision");
    assert_eq!(read(&mut r,"a",1), b);
    assert_eq!(exec(&mut r,"a",1,json!({"type":"undo"}))["revision"], 2);
    let empty = read(&mut r,"a",2);
    assert_eq!(empty["result"]["views"], json!([]));
    assert_eq!(empty["result"]["redoDepth"], 1);
    assert_eq!(exec(&mut r,"a",2,json!({"type":"redo"}))["revision"], 3);
    assert_eq!(read(&mut r,"a",3)["result"]["views"], b["result"]["views"]);
}

#[test]
fn rejects_malformed_envelopes_and_isolates_document_incarnations() {
    let mut r = KernelDocumentRegistryV2::default();
    let invalid = |r: &mut KernelDocumentRegistryV2, s| -> Value {
        serde_json::from_str(&run_session_command_v2(r,s)).unwrap()
    };
    for input in [
        r#"{"protocolVersion":2,"op":"open","documentId":"a","documentId":"b"}"#,
        r#"{"protocolVersion":2,"op":"open","documentId":"a","checkpoint":{}}"#,
        r#"{"protocolVersion":1,"op":"open","documentId":"a"}"#,
    ] {
        assert!(["invalidRequest","unsupportedProtocol"].contains(&invalid(&mut r,input)["error"]["code"].as_str().unwrap()));
    }
    assert_eq!(open(&mut r,"a")["ok"], true);
    assert_eq!(open(&mut r,"b")["ok"], true);
    let mut invalid_command = model();
    invalid_command["legacyMesh"] = json!({});
    assert_eq!(exec(&mut r,"a",0,invalid_command)["error"]["code"], "invalidRequest");
    assert_eq!(exec(&mut r,"a",0,model())["revision"], 1);
    assert_eq!(read(&mut r,"b",0)["result"]["views"], json!([]));
    assert_eq!(close(&mut r,"a",0)["error"]["code"], "staleRevision");
    assert_eq!(close(&mut r,"a",1)["ok"], true);
    assert_eq!(open(&mut r,"a")["error"]["code"], "documentRetired");
    assert_eq!(exec(&mut r,"a",1,json!({"type":"undo"}))["error"]["code"], "documentNotOpen");
    assert_eq!(exec(&mut r,"b",0,model())["revision"], 1);
}
