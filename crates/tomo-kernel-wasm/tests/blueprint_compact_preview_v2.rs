use serde_json::{json, Value};
use tomo_kernel_wasm::evaluate_exact_blueprint_v2;

const PROFILE: &str = "blueprint_preview_mesh_v1";

fn request() -> Value {
    json!({
        "graph": {"version":"1","name":"Compact exact preview","description":"","nodes":[
            {"id":"box","kind":"solid.box","position":[0,0],"params":{"width":{"kind":"Float","value":2.5},"depth":{"kind":"Float","value":3.0},"height":{"kind":"Float","value":4.0},"center":{"kind":"Vec3","value":{"x":2.25,"y":-3.5,"z":1.25}}}},
            {"id":"box-two","kind":"solid.box","position":[0,0],"params":{}},
            {"id":"line","kind":"curve.line","position":[0,0],"params":{"start":{"kind":"Vec3","value":{"x":1,"y":2,"z":3}},"end":{"kind":"Vec3","value":{"x":4,"y":6,"z":8}}}}
        ],"wires":[]},
        "outputs":[{"node":"box","port":"geometry","body":"first"},{"node":"box-two","port":"geometry","body":"second"},{"node":"line","port":"curve","body":"line"}],
        "chordTolerance":0.001
    })
}
fn evaluate(q: &Value) -> Value {
    serde_json::from_str(&evaluate_exact_blueprint_v2(&q.to_string())).unwrap()
}

#[test]
fn compact_profile_preserves_native_geometry_ids_and_non_body_visuals() {
    let mut q = request();
    let full = evaluate(&q);
    assert_eq!(full["ok"], true, "{full}");
    q["displayProfile"] = json!(PROFILE);
    let compact = evaluate(&q);
    assert_eq!(compact["ok"], true, "{compact}");
    let full_views = full["views"].as_array().unwrap();
    let compact_views = compact["views"].as_array().unwrap();
    assert_eq!(full_views.len(), 3);
    assert_eq!(compact_views.len(), full_views.len());
    for (a, b) in full_views.iter().zip(compact_views) {
        assert_eq!(a["entityId"], b["entityId"]);
        let (a,b)=(&a["display"],&b["display"]);
        if a["kind"] != "body" {
            assert_eq!(a,b);
            continue;
        }
        assert_eq!(b["kind"], PROFILE);
        for key in ["status","placement","positions","normals","indices","edges","triangleFaceIds","edgeSegmentIds"] {
            assert_eq!(b[key],a[key],"{key}");
        }
        assert!(a["topologyVertices"].is_array() && a["topologyEdgeSnaps"].is_array());
        for key in ["topologyVertices","topologyEdgeSnaps","rimQuadrants","insertFaceIds","panelFaceIds","openShell","planarSheet","planarSheetNormal"] {
            assert!(b.get(key).is_none(),"{key} should not be a compact preview field");
        }
        assert_eq!(b.as_object().unwrap().len(),9);
    }
    for key in ["groups","diagnostics","physicsReports","partial"] {
        assert_eq!(compact.get(key),full.get(key),"{key}");
    }
    assert!(compact.to_string().len() < full.to_string().len());
}
#[test]
fn unknown_profile_is_rejected_without_changing_legacy_default() {
    let mut q = request();
    let before = evaluate(&q);
    q["displayProfile"]=json!("unrecognized_preview_profile");
    let invalid = evaluate(&q);
    assert_eq!(invalid["ok"],false);
    assert_eq!(invalid["error"]["code"],"blueprintRejected");
    q.as_object_mut().unwrap().remove("displayProfile");
    assert_eq!(evaluate(&q),before);
}
