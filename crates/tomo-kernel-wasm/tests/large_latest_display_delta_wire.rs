//! Real native staged copies must not turn the immediately following viewport
//! refresh into a full project read solely because the dirty set exceeds the
//! ordinary multi-revision journal's soft retention budget.
use serde_json::{json, Value};
use tomo_geom::Vec3;
use tomo_kernel_wasm::session_v2::{run_session_command_v2, KernelDocumentRegistryV2};
use tomo_nurbs::brep::v2::{
    command::{EntityIdV2, KernelEntityV2},
    session::KernelSessionV2,
};

fn uuid(station: usize, i: usize) -> String {
    format!("00000000-00{station:02}-4000-8000-{i:012x}")
}
fn call(registry: &mut KernelDocumentRegistryV2, op: &str, fields: Value) -> Value {
    let mut request = json!({"protocolVersion":2,"documentId":"actual","op":op});
    request.as_object_mut().unwrap().extend(fields.as_object().unwrap().clone());
    let response: Value =
        serde_json::from_str(&run_session_command_v2(registry, &request.to_string())).unwrap();
    assert_eq!(response["ok"], true, "{op}: {}", response["error"]);
    response["result"].clone()
}
fn read(registry: &mut KernelDocumentRegistryV2, revision: u64, base: u64) -> Value {
    call(registry, "read", json!({"expectedRevision":revision,"baseRevision":base,
        "baseChordTolerance":0.001,"chordTolerance":0.001}))
}

#[test]
fn latest_large_staged_copy_undo_and_redo_return_each_native_change_once() {
    let mut native = KernelSessionV2::new("fixture").unwrap();
    let source: Vec<_> = (0..4096).map(|i| uuid(0, i)).collect();
    native.import_entities_atomic_at(0, source.iter().enumerate().map(|(i, id)| {
        KernelEntityV2::Point { id: EntityIdV2(id.clone()), point: Vec3::new(i as f64, 0., 0.) }
    }).collect()).unwrap();
    let mut registry = KernelDocumentRegistryV2::default();
    call(&mut registry, "stage_open", json!({"archive":native.export_checkpoint_json().unwrap()}));

    let targets: Vec<_> = source.iter().map(|id| json!({"kind":"entity","id":id})).collect();
    let destinations: Vec<_> = (1..=2).flat_map(|station| (0..source.len()).map(move |i| uuid(station, i))).collect();
    let outputs: Vec<_> = destinations.iter().map(|id| json!({"kind":"entity","entity_id":id})).collect();
    let copy = call(&mut registry, "execute", json!({"expectedRevision":1,"copyReceiptId":"large-delta",
        "command":{"type":"array_batch","targets":targets,"outputs":outputs,
        "pattern":{"kind":"translations","world_displacements":[{"x":0,"y":2,"z":0},{"x":0,"y":4,"z":0}]}}}));
    assert_eq!(copy["copyReceipt"]["revision"], 2);

    let after = read(&mut registry, 2, 1);
    assert_eq!(after["baseRevision"], 1, "the latest native edit must not fall back to full");
    assert_eq!(after["removedEntityIds"], json!([]));
    let rows = after["views"].as_array().unwrap();
    assert_eq!(rows.len(), 8192);
    for (i, row) in rows.iter().enumerate() {
        assert_eq!(row["entityId"], destinations[i]);
        assert_eq!(row["display"]["point"], json!(Vec3::new((i%4096) as f64, ((i/4096+1)*2) as f64, 0.)));
    }
    let full = call(&mut registry, "read", json!({"expectedRevision":2,"chordTolerance":0.001}));
    let copied: Vec<_> = full["views"].as_array().unwrap().iter()
        .filter(|row| row["entityId"].as_str().is_some_and(|id| destinations.binary_search_by(|dest| dest.as_str().cmp(id)).is_ok()))
        .cloned().collect();
    assert_eq!(copied.as_slice(), rows.as_slice());

    call(&mut registry, "execute", json!({"expectedRevision":2,"command":{"type":"undo"}}));
    let undone = read(&mut registry, 3, 2);
    assert_eq!(undone["baseRevision"], 2);
    assert_eq!(undone["views"], json!([]));
    assert_eq!(undone["removedEntityIds"], json!(destinations));
    assert!(read(&mut registry, 3, 1).get("baseRevision").is_none(),
        "an unavailable older span must restart from a full read");
    call(&mut registry, "execute", json!({"expectedRevision":3,"command":{"type":"redo"}}));
    let redone = read(&mut registry, 4, 3);
    assert_eq!(redone["baseRevision"], 3);
    assert_eq!(redone["views"], after["views"]);
    assert_eq!(redone["removedEntityIds"], json!([]));

    call(&mut registry, "execute", json!({"expectedRevision":4,"command":{"type":"point","id":"fresh","point":{"x":0,"y":6,"z":0}}}));
    let small = read(&mut registry, 5, 4);
    assert_eq!(small["baseRevision"], 4);
    assert_eq!(small["views"].as_array().unwrap().len(), 1);
    assert_eq!(small["views"][0]["entityId"], "fresh");
    assert!(read(&mut registry, 5, 3).get("baseRevision").is_none());
}

#[test]
fn single_native_root_can_use_more_than_4096_valid_stations() {
    let mut registry = KernelDocumentRegistryV2::default();
    call(&mut registry, "open", json!({}));
    call(&mut registry, "execute", json!({"expectedRevision":0,"command":{
        "type":"point","id":"source","point":{"x":0,"y":1,"z":2}
    }}));
    let count = 4097;
    let steps: Vec<_> = (1..=count).map(|i| Vec3::new(i as f64, 0., 0.)).collect();
    let outputs: Vec<_> = (0..count).map(|i| json!({"kind":"entity","entity_id":uuid(1,i)})).collect();
    let copy = call(&mut registry, "execute", json!({"expectedRevision":1,"copyReceiptId":"many-stations",
        "command":{"type":"array_batch","targets":[{"kind":"entity","id":"source"}],"outputs":outputs,
        "pattern":{"kind":"translations","world_displacements":steps}}}));
    assert_eq!(copy["reply"]["output"]["change"]["upserted"].as_array().unwrap().len(), count);
    let after = read(&mut registry, 2, 1);
    let views = after["views"].as_array().unwrap();
    assert_eq!(views.len(), count);
    assert_eq!(views.last().unwrap()["display"]["point"], json!(Vec3::new(count as f64, 1., 2.)));
    call(&mut registry, "execute", json!({"expectedRevision":2,"command":{"type":"undo"}}));
    assert_eq!(read(&mut registry, 3, 2)["removedEntityIds"].as_array().unwrap().len(), count);
}
