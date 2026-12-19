use super::*;
use tomo_geom::Plane;
use tomo_nurbs::brep::v2::Curve3D;

fn rpc(registry: &mut KernelDocumentRegistryV2, request: Value) -> Value {
    serde_json::from_str(&run_session_command_v2(registry, &request.to_string())).unwrap()
}
fn open(registry: &mut KernelDocumentRegistryV2, id: &str) {
    assert_eq!(
        rpc(registry, json!({"protocolVersion":2,"documentId":id,"op":"open"}))["ok"],
        true
    );
}
fn execute(registry: &mut KernelDocumentRegistryV2, id: &str, revision: u64, command: Value) -> Value {
    rpc(registry, json!({"protocolVersion":2,"documentId":id,"op":"execute",
        "expectedRevision":revision,"command":command}))
}
fn read(registry: &mut KernelDocumentRegistryV2, id: &str, revision: u64) -> Value {
    let data=rpc(registry, json!({"protocolVersion":2,"documentId":id,"op":"read",
        "expectedRevision":revision,"chordTolerance":0.001}));
    assert_eq!(data["ok"],true,"{data}");
    data["result"]["views"].clone()
}

#[test]
fn exact_line_display_keeps_rust_owner_and_anchored_offset_across_replay() {
    let mut registry=KernelDocumentRegistryV2::default();
    open(&mut registry,"line-author");
    let start=json!({"x":40_000_000.0,"y":-5_000_000.0,"z":3.0});
    let end=json!({"x":40_000_000.125,"y":-5_000_000.25,"z":3.5});
    let command=json!({"type":"line","id":"survey-line","start":start,"end":end});
    assert_eq!(execute(&mut registry,"line-author",0,command.clone())["revision"],1);
    let row=read(&mut registry,"line-author",1);
    assert_eq!(row,json!([{"entityId":"survey-line","display":{
        "kind":"curve","status":"ready","representation":"line",
        "placement":{"origin":start,"x_axis":{"x":1.0,"y":0.0,"z":0.0},
            "y_axis":{"x":0.0,"y":1.0,"z":0.0},"normal":{"x":0.0,"y":0.0,"z":1.0}},
        "positions":[[0.0,0.0,0.0],[0.125,-0.25,0.5]],
    }}]));
    let saved=rpc(&mut registry,json!({"protocolVersion":2,"documentId":"line-author","op":"checkpoint","expectedRevision":1}));
    let archive=saved["result"]["archive"].as_str().unwrap();
    let journal:Value=serde_json::from_str(archive).unwrap();
    assert_eq!(journal["edits"].as_array().unwrap().len(),1);
    let line=&journal["snapshots"][0];
    assert_eq!(line["kind"],"line");
    assert_eq!(line["id"],command["id"]);
    for point in ["start","end"] {
        assert_eq!(line[point],json!([command[point]["x"],command[point]["y"],command[point]["z"]]));
    }
    let mut cold=KernelDocumentRegistryV2::default();
    let opened=rpc(&mut cold,json!({"protocolVersion":2,"documentId":"line-cold","op":"stage_open","archive":archive}));
    assert_eq!(opened["revision"],1);
    assert_eq!(read(&mut cold,"line-cold",1),row);
    assert_eq!(execute(&mut cold,"line-cold",1,json!({"type":"undo"}))["revision"],2);
    assert_eq!(read(&mut cold,"line-cold",2),json!([]));
    assert_eq!(execute(&mut cold,"line-cold",2,json!({"type":"redo"}))["revision"],3);
    assert_eq!(read(&mut cold,"line-cold",3),row);
}

#[test]
fn exact_line_display_failure_does_not_drop_authority_or_activate_other_curves() {
    let mut registry=KernelDocumentRegistryV2::default();
    open(&mut registry,"huge");
    let command=json!({"type":"line","id":"too-wide-for-display",
        "start":{"x":0.0,"y":0.0,"z":0.0},"end":{"x":1.0e50,"y":0.0,"z":0.0}});
    assert_eq!(execute(&mut registry,"huge",0,command)["revision"],1);
    assert_eq!(read(&mut registry,"huge",1),json!([{"entityId":"too-wide-for-display","display":{
        "kind":"curve","status":"unavailable","code":"lineDisplayUnrepresentable"}}]));
    let saved=rpc(&mut registry,json!({"protocolVersion":2,"documentId":"huge","op":"checkpoint","expectedRevision":1}));
    let archive=saved["result"]["archive"].as_str().unwrap();
    let snapshot:Value=serde_json::from_str(archive).unwrap();
    let persisted=&snapshot["snapshots"][0];
    assert_eq!(persisted["kind"],"line");
    assert_eq!(persisted["id"],"too-wide-for-display");
    assert_eq!(persisted["end"][0].as_f64(),Some(1.0e50));

    let id=EntityIdV2("unsupported-circle".into());
    let entity=KernelEntityV2::Curve {id:id.clone(),curve:Curve3D::Circle{frame:Plane::xy(),radius:1.0}};
    assert_eq!(display(&id,&entity,0.001),json!({"entityId":"unsupported-circle","display":{
        "kind":"curve","status":"unavailable","code":"curveDisplayUnsupported"}}));
}
