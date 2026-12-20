//! All new inspection/export operations borrow the same revision-checked registry.
//! Reading a file or a metric may not consume an undo slot or mutate the checkpoint.
use serde_json::{json, Value};
use tomo_geom::Plane;
use tomo_kernel_wasm::session_v2::{run_session_command_v2, KernelDocumentRegistryV2};
use tomo_nurbs::brep::v2::RigidPlacement;

#[test]
fn pinned_export_and_inspection_never_write_the_exact_document() {
    let mut host = KernelDocumentRegistryV2::default();
    let mut rpc = |op, fields: Value| -> Value {
        let mut q = json!({"protocolVersion":2,"documentId":"read-only","op":op});
        q.as_object_mut()
            .unwrap()
            .extend(fields.as_object().unwrap().clone());
        serde_json::from_str(&run_session_command_v2(&mut host, &q.to_string())).unwrap()
    };
    assert_eq!(rpc("open", json!({}))["ok"], true);
    let place = RigidPlacement::try_from(Plane::xy()).unwrap();
    let created = rpc(
        "execute",
        json!({"expectedRevision":0,"command":{
            "type":"box","id":"selected","placement":place,"width":2.,"depth":3.,"height":4.
        }}),
    );
    assert_eq!(created["revision"], 1);
    let before = rpc("checkpoint", json!({"expectedRevision":1}));
    assert!(before["result"]["archive"].is_string());
    for (op, fields) in [
        ("inspect_mass_properties", json!({"entityId":"selected"})),
        (
            "export_exact",
            json!({"export":{"format":"svg","view":"top"}}),
        ),
        (
            "export_exact",
            json!({"export":{"format":"dxf","view":"front"}}),
        ),
    ] {
        let mut input = fields.clone();
        input["expectedRevision"] = json!(0);
        let stale = rpc(op, input.clone());
        assert_eq!(stale["error"]["code"], "staleRevision");
        input["expectedRevision"] = json!(1);
        let receipt = rpc(op, input);
        assert_eq!(receipt["ok"], true, "{receipt}");
        assert_eq!(receipt["revision"], 1);
        if op == "export_exact" {
            assert!(receipt["result"]["byteLength"].as_u64().unwrap() > 0);
        } else {
            assert_eq!(receipt["result"]["volumeM3"], 24.0);
            assert_eq!(receipt["result"]["areaM2"]["value"], 52.0);
        }
    }
    let graphless = rpc(
        "export_exact",
        json!({"expectedRevision":1,"export":{"format":"3dm","version":8}}),
    );
    assert_eq!(graphless["error"]["code"], "nativeDocumentGraphRequired");
    let missing = rpc(
        "inspect_mass_properties",
        json!({"expectedRevision":1,"entityId":"not-live"}),
    );
    assert_eq!(missing["error"]["code"], "missingEntity");
    assert_eq!(rpc("checkpoint", json!({"expectedRevision":1})), before);
}
