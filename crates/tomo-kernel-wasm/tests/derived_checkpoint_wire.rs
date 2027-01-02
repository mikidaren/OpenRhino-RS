//! Restore the lossless reservation-derived carrier through the same native
//! wire used by Web and desktop projects, retaining retired identities.
use serde_json::{json, Value};
use tomo_kernel_wasm::session_v2::{run_session_command_v2, KernelDocumentRegistryV2};
use tomo_nurbs::brep::v2::{session::KernelSessionV2, RigidPlacement};
use tomo_geom::Plane;

#[test]
fn derived_checkpoint_wire_restores_exact_roots_and_refuses_retired_ids() {
    let mut native=KernelSessionV2::new("derived-source").unwrap();
    let placement=RigidPlacement::try_from(Plane::xy()).unwrap();
    native.execute(serde_json::from_value(json!({
        "type":"box","id":"source", "placement":placement, "width":1., "depth":2., "height":3.
    })).unwrap()).unwrap();
    native.execute(serde_json::from_value(json!({
        "type":"copy_batch","copies":[{"source":{"kind":"entity","id":"source"},
        "destination":{"kind":"entity","entity_id":"retired"}}],
        "transform":{"kind":"move","world_displacement":{"x":2.,"y":0.,"z":0.}}
    })).unwrap()).unwrap();
    native.execute(serde_json::from_value(json!({"type":"undo"})).unwrap()).unwrap();
    native.execute(serde_json::from_value(json!({"type":"point","id":"point","point":{"x":2.,"y":1.,"z":0.}})).unwrap()).unwrap();
    let archive=native.export_checkpoint_json_derived_reservations().unwrap();
    let parsed:Value=serde_json::from_str(&archive).unwrap();
    assert_eq!(parsed["schema"],"tomo.session-history/8");
    assert_eq!(parsed["allocated_topology"].as_array().unwrap().len(),58);
    let mut host=KernelDocumentRegistryV2::default();
    let doc="derived-public-cold";
    let mut send=|op:&str,body:Value|{
        let mut q=json!({"protocolVersion":2,"documentId":doc,"op":op});
        q.as_object_mut().unwrap().extend(body.as_object().unwrap().clone());
        serde_json::from_str::<Value>(&run_session_command_v2(&mut host,&q.to_string())).unwrap()
    };
    assert_eq!(send("stage_open",json!({"archive":archive}))["revision"],4);
    let before=send("read",json!({"expectedRevision":4,"chordTolerance":0.005}));
    assert_eq!(before["ok"],true);
    assert_eq!(before["result"]["views"].as_array().unwrap().len(),2);
    let denied=send("execute",json!({"expectedRevision":4,"copyReceiptId":"retired-id",
        "command":{"type":"copy_batch","copies":[{"source":{"kind":"entity","id":"source"},
          "destination":{"kind":"entity","entity_id":"retired"}}],"transform":null}}));
    assert_eq!(denied["ok"],false);
    assert_eq!(denied["error"]["code"],"duplicateEntity");
    assert_eq!(send("read",json!({"expectedRevision":4,"chordTolerance":0.005})),before);
    let frozen=native.export_checkpoint_json_compact().unwrap();
    let cold=KernelSessionV2::import_checkpoint_json("derived-cold-compare",&archive).unwrap();
    assert_eq!(cold.export_checkpoint_json_compact().unwrap(),frozen);
    assert_eq!(cold.export_checkpoint_json_derived_reservations().unwrap(),archive);
}
