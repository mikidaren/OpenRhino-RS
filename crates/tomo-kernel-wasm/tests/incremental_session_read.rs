use serde_json::{json, Value};
use tomo_geom::Plane;
use tomo_kernel_wasm::session_v2::{run_session_command_v2, KernelDocumentRegistryV2};
use tomo_nurbs::brep::v2::RigidPlacement;

const DOC: &str = "incremental-read";
const CHORD: f64 = 0.001;

fn call(reg: &mut KernelDocumentRegistryV2, id: &str, op: &str, fields: Value) -> Value {
    let mut input = json!({"protocolVersion":2,"documentId":id,"op":op});
    input.as_object_mut().unwrap().extend(fields.as_object().unwrap().clone());
    serde_json::from_str(&run_session_command_v2(reg, &input.to_string())).unwrap()
}

fn open(reg: &mut KernelDocumentRegistryV2) {
    assert_eq!(call(reg, DOC, "open", json!({}))["revision"], 0);
}

fn edit(reg: &mut KernelDocumentRegistryV2, rev: u64, command: Value) -> Value {
    let result = call(reg, DOC, "execute", json!({"expectedRevision":rev,"command":command}));
    assert_eq!(result["ok"], true, "{result}");
    result
}

fn read(reg: &mut KernelDocumentRegistryV2, rev: u64, base: Option<(u64, f64)>) -> Value {
    let mut fields = json!({"expectedRevision":rev,"chordTolerance":CHORD});
    if let Some((base, tolerance)) = base {
        fields["baseRevision"] = json!(base);
        fields["baseChordTolerance"] = json!(tolerance);
    }
    let result = call(reg, DOC, "read", fields);
    assert_eq!(result["ok"], true, "{result}");
    assert_eq!(result["revision"], rev);
    result["result"].clone()
}

fn make_box(id: &str) -> Value {
    json!({"type":"box","id":id,
        "placement":RigidPlacement::try_from(Plane::xy()).unwrap(),
        "width":4.0,"depth":3.0,"height":2.0})
}

fn line(id: &str) -> Value {
    json!({"type":"line","id":id,"start":{"x":0,"y":0,"z":0},"end":{"x":1,"y":0,"z":0}})
}

#[test]
fn incremental_view_for_thousand_body_scene_matches_exact_full_rows() {
    let mut reg = KernelDocumentRegistryV2::default();
    open(&mut reg);
    for i in 0..1000 {
        edit(&mut reg, i, make_box(&format!("body-{i:04}")));
    }
    edit(&mut reg, 1000, line("line"));
    let base = read(&mut reg, 1001, None);
    assert_eq!(base["supportsDelta"], true);
    assert_eq!(base["views"].as_array().unwrap().len(), 1001);

    edit(&mut reg, 1001, json!({"type":"move","body":"body-0100",
        "world_displacement":{"x":16,"y":0,"z":0}}));
    edit(&mut reg, 1002, json!({"type":"remove","entity":"line"}));
    let start = std::time::Instant::now();
    let delta = read(&mut reg, 1003, Some((1001, CHORD)));
    let delta_time = start.elapsed();
    let start = std::time::Instant::now();
    let full = read(&mut reg, 1003, None);
    let full_time = start.elapsed();
    let rows = full["views"].as_array().unwrap();
    let only_changed_body = rows.iter().find(|row| row["entityId"] == "body-0100").unwrap();
    assert_eq!(delta["baseRevision"], 1001);
    assert_eq!(delta["views"], json!([only_changed_body]));
    assert_eq!(delta["removedEntityIds"], json!(["line"]));
    assert_eq!(delta["undoDepth"], full["undoDepth"]);
    assert_eq!(delta["redoDepth"], full["redoDepth"]);
    assert_ne!(only_changed_body, &base["views"][100]);
    let (delta_bytes, full_bytes) = (delta.to_string().len(), full.to_string().len());
    assert!(delta_bytes * 500 < full_bytes);
    eprintln!("1,000 committed bodies: delta {delta_bytes} B / {delta_time:?}; full {full_bytes} B / {full_time:?}");
    assert_eq!(read(&mut reg, 1003, Some((0, CHORD))), full); // evicted base
}

#[test]
fn incremental_view_merges_undo_redo_and_keeps_preview_out_of_committed_views() {
    let mut reg = KernelDocumentRegistryV2::default();
    open(&mut reg);
    edit(&mut reg, 0, make_box("a"));
    edit(&mut reg, 1, make_box("b"));
    let full = read(&mut reg, 2, None);
    let staged = edit(&mut reg, 2, json!({"type":"preview","owner":"drag","base_revision":2,
        "edit":{"type":"move","body":"a","world_displacement":{"x":2,"y":0,"z":0}}}));
    assert_eq!(staged["revision"], 2);
    let lease = &staged["result"]["reply"]["output"]["lease"];
    let target = call(&mut reg, DOC, "read", json!({"expectedRevision":2,"chordTolerance":CHORD,
        "baseRevision":2,"baseChordTolerance":CHORD,"entityId":"a","previewLease":lease}));
    assert_eq!(target["ok"], true, "{target}");
    assert!(target["result"].get("baseRevision").is_none());
    assert!(target["result"].get("supportsDelta").is_none());
    assert_ne!(target["result"]["views"][0], full["views"][0]);
    assert_eq!(read(&mut reg, 2, Some((2, CHORD)))["views"], json!([]));
    edit(&mut reg, 2, json!({"type":"commit_preview","lease":lease}));
    edit(&mut reg, 3, json!({"type":"remove","entity":"b"}));
    edit(&mut reg, 4, json!({"type":"undo"}));
    let undo = read(&mut reg, 5, Some((4, CHORD)));
    assert_eq!(undo["views"], json!([full["views"][1]]));
    assert_eq!(undo["redoDepth"], 1);
    edit(&mut reg, 5, json!({"type":"redo"}));
    let settled = read(&mut reg, 6, Some((2, CHORD)));
    assert_eq!(settled["views"], target["result"]["views"]);
    assert_eq!(settled["removedEntityIds"], json!(["b"]));
    assert_eq!(settled["redoDepth"], 0);
}

#[test]
fn incremental_view_preserves_graph_import_undo_redo_and_tolerance_fallback() {
    let mut reg = KernelDocumentRegistryV2::default();
    open(&mut reg);
    let bytes = include_bytes!("../../tomo-nurbs/src/brep/v2/testdata/stage2_mixed_mm.3dm").as_slice();
    edit(&mut reg, 0, json!({"type":"import_3dm_document","bytes":bytes}));
    let merged = read(&mut reg, 1, Some((0, CHORD)));
    let full = read(&mut reg, 1, None);
    assert_eq!(merged["baseRevision"], 0);
    assert_eq!(merged["documentGraph"], full["documentGraph"]);
    assert_eq!(merged["documentGraph"]["status"], "ready");
    assert_eq!(merged["views"], full["views"]);
    assert_eq!(read(&mut reg, 1, Some((0, CHORD * 2.0))), full);
    assert_eq!(read(&mut reg, 1, Some((2, CHORD))), full);

    edit(&mut reg, 1, json!({"type":"undo"}));
    let undo = read(&mut reg, 2, Some((1, CHORD)));
    assert_eq!(undo.get("documentGraph"), Some(&Value::Null));
    assert_eq!(undo["removedEntityIds"].as_array().unwrap().len(), 4);
    edit(&mut reg, 2, json!({"type":"redo"}));
    assert_eq!(read(&mut reg, 3, Some((2, CHORD)))["documentGraph"], full["documentGraph"]);

    let archive = call(&mut reg, DOC, "checkpoint", json!({"expectedRevision":3}))["result"]["archive"].clone();
    let stage = call(&mut reg, "cold", "stage_open", json!({"archive":archive}));
    assert_eq!(stage["revision"], 3, "{stage}");
    let restored = call(&mut reg, "cold", "read", json!({"expectedRevision":3,"chordTolerance":CHORD,
        "baseRevision":2,"baseChordTolerance":CHORD}));
    assert_eq!(restored["ok"], true, "{restored}");
    assert!(restored["result"].get("baseRevision").is_none());
    assert_eq!(restored["result"]["documentGraph"], full["documentGraph"]);

    let layer = &full["documentGraph"]["layers"][0]["id"];
    edit(&mut reg, 3, json!({"type":"document_edit","edit":{"kind":"layer",
        "edit":[{"kind":"rename","id":layer,"name":"Renamed delta layer"}]}}));
    let metadata = read(&mut reg, 4, Some((3, CHORD)));
    assert_eq!(metadata["documentGraph"]["layers"][0]["name"], "Renamed delta layer");
    assert_eq!(metadata["views"], json!([]));
    assert_eq!(metadata["removedEntityIds"], json!([]));
}
