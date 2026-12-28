use serde_json::{json, Value};
use tomo_kernel_wasm::{
    evaluate_exact_blueprint_v2,
    session_v2::{run_session_command_v2, KernelDocumentRegistryV2},
};

#[test]
fn tilted_chord_loft_preview_bakes_one_exact_face_and_survives_cold_history() {
    let section = |id: &str, a: [f64; 3], b: [f64; 3]| {
        let point = |[x, y, z]: [f64; 3]| json!({"kind":"Vec3", "value":{"x":x,"y":y,"z":z}});
        json!({"id":id,"kind":"curve.line","position":[0,0],
            "params":{"start":point(a),"end":point(b)}})
    };
    let wires = ["a", "b", "c"].map(|id| {
        json!({"id":id,"from_node":id,"from_pin":"curve",
            "to_node":"list","to_pin":format!("c{}", (id.as_bytes()[0] - b'a'))})
    });
    let input = json!({
        "graph":{"version":"1","name":"Tilted chord loft","description":"","nodes":[
            section("a", [0.,0.,0.], [4.,0.,0.]),
            section("b", [-0.5,4.,1.25], [5.5,4.,2.125]),
            section("c", [1.,12.,-1.], [3.75,12.,-0.375]),
            {"id":"list","kind":"list.collect_curves","position":[1,0],"params":{}},
            {"id":"loft","kind":"nurbs.loft","position":[2,0],
                "params":{"chord_length":{"kind":"Bool","value":true}}}
        ],"wires":[wires[0],wires[1],wires[2],
            {"id":"loft","from_node":"list","from_pin":"curves","to_node":"loft","to_pin":"curves"}]},
        "outputs":[{"node":"loft","port":"geometry","body":"chord-body"}]
    });
    let mut host = KernelDocumentRegistryV2::default();
    let mut send = |doc: &str, op: &str, fields: Value| -> Value {
        let mut q = json!({"protocolVersion":2,"documentId":doc,"op":op});
        q.as_object_mut()
            .unwrap()
            .extend(fields.as_object().unwrap().clone());
        let r: Value = serde_json::from_str(&run_session_command_v2(&mut host, &q.to_string())).unwrap();
        assert_eq!(r["ok"], true, "{r}");
        r
    };
    send("original", "open", json!({}));
    let checkpoint = json!({"expectedRevision":0});
    let blank = send("original", "checkpoint", checkpoint.clone());
    let mut preview_input = input.clone();
    preview_input["chordTolerance"] = json!(0.001);
    let preview: Value = serde_json::from_str(&evaluate_exact_blueprint_v2(&preview_input.to_string())).unwrap();
    assert_eq!(preview["views"][0]["display"]["status"], "ready", "{preview}");
    assert_eq!(send("original", "checkpoint", checkpoint), blank);
    let bake = send("original", "bake_blueprint_exact", json!({"expectedRevision":0,"blueprint":input}));
    assert_eq!(bake["revision"], 1);
    let read = |revision| json!({"expectedRevision":revision,"chordTolerance":0.001});
    let actual = send("original", "read", read(1));
    assert_eq!(actual["result"]["views"], preview["views"]);
    assert_eq!(actual["result"]["undoDepth"], 1);
    let undo = send("original", "execute", json!({"expectedRevision":1,"command":{"type":"undo"}}));
    assert_eq!(undo["revision"], 2);
    assert_eq!(send("original", "read", read(2))["result"]["views"], json!([]));
    let saved = send("original", "checkpoint", json!({"expectedRevision":2}));
    assert_eq!(send("cold", "stage_open", json!({"archive":saved["result"]["archive"]}))["revision"], 2);
    let redo = send("cold", "execute", json!({"expectedRevision":2,"command":{"type":"redo"}}));
    assert_eq!(redo["revision"], 3);
    assert_eq!(send("cold", "read", read(3))["result"]["views"], actual["result"]["views"]);
    let step = send("cold", "execute", json!({"expectedRevision":3,"command":{
        "type":"export_step","entity":"chord-body","schema":"ap242"}}));
    let text = step["result"]["reply"]["output"]["text"].as_str().unwrap();
    assert!(text.contains("ADVANCED_FACE") && text.contains("B_SPLINE_SURFACE_WITH_KNOTS"));
    assert!(!text.contains("FACETED_BREP"));
}
