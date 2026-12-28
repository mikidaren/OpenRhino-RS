use serde_json::{json, Value};
use tomo_kernel_wasm::{
    evaluate_exact_blueprint_v2,
    session_v2::{run_session_command_v2, KernelDocumentRegistryV2},
};

fn graph() -> Value {
    let sets: [(&str, &[f64]); 2] = [("three", &[0., 3., 11.]), ("five", &[0., 2., 6., 9., 13.])];
    let (mut nodes, mut wires, mut outputs) = (Vec::new(), Vec::new(), Vec::new());
    for (name, levels) in sets {
        let collect = format!("{name}/sections");
        let loft = format!("{name}/loft");
        for (i, &y) in levels.iter().enumerate() {
            let section = format!("{name}/{i}");
            let points = [
                [-y / 32., y, y / 18.],
                [2. + y / 12., y, 0.6 - y / 21. + y * y / 500.],
                [4. + y / 10., y, -y / 25.],
            ];
            nodes.push(json!({"id":section,"kind":"nurbs.curve_high_degree","position":[0,0],"params":{
                "degree":{"kind":"Int","value":2},
                "points_json":{"kind":"String","value":serde_json::to_string(&points).unwrap()},
                "weights_json":{"kind":"String","value":"[1,0.75,1]"}
            }}));
            wires.push(json!({"id":section,"from_node":section,"from_pin":"curve",
                "to_node":collect,"to_pin":format!("c{i}")}));
        }
        nodes.push(json!({"id":collect,"kind":"list.collect_curves","position":[1,0],"params":{}}));
        nodes.push(json!({"id":loft,"kind":"nurbs.loft","position":[2,0],"params":{
            "chord_length":{"kind":"Bool","value":true}
        }}));
        wires.push(json!({"id":loft,"from_node":collect,"from_pin":"curves","to_node":loft,"to_pin":"curves"}));
        outputs.push(json!({"node":loft,"port":"geometry","body":format!("{name}-body")}));
    }
    outputs.reverse();
    json!({"graph":{"version":"1","name":"Common-weight rational lofts","description":"",
        "nodes":nodes,"wires":wires},"outputs":outputs})
}

#[test]
fn rational_chord_lofts_preview_and_bake_together_and_replay_cold() {
    let input = graph();
    let mut host = KernelDocumentRegistryV2::default();
    let mut send = |doc: &str, op: &str, fields: Value| -> Value {
        let mut request = json!({"protocolVersion":2,"documentId":doc,"op":op});
        request.as_object_mut().unwrap().extend(fields.as_object().unwrap().clone());
        let reply: Value =
            serde_json::from_str(&run_session_command_v2(&mut host, &request.to_string())).unwrap();
        assert_eq!(reply["ok"], true, "{reply}");
        reply
    };
    send("original", "open", json!({}));
    let blank = send("original", "checkpoint", json!({"expectedRevision":0}));
    let mut preview_input = input.clone();
    preview_input["chordTolerance"] = json!(0.01);
    let preview: Value =
        serde_json::from_str(&evaluate_exact_blueprint_v2(&preview_input.to_string())).unwrap();
    let views = preview["views"].as_array().expect("native preview");
    assert_eq!(views.len(), 2, "{preview}");
    assert!(views.iter().all(|v| v["display"]["status"] == "ready"));
    assert_eq!(send("original", "checkpoint", json!({"expectedRevision":0})), blank);
    let bake = send("original", "bake_blueprint_exact", json!({"expectedRevision":0,"blueprint":input}));
    assert_eq!(bake["revision"], 1);
    let read = |rev| json!({"expectedRevision":rev,"chordTolerance":0.01});
    let after = send("original", "read", read(1));
    assert_eq!(after["result"]["views"], preview["views"]);
    assert_eq!(after["result"]["undoDepth"], 1);
    send("original", "execute", json!({"expectedRevision":1,"command":{"type":"undo"}}));
    assert_eq!(send("original", "read", read(2))["result"]["views"], json!([]));
    let save = send("original", "checkpoint", json!({"expectedRevision":2}));
    assert_eq!(send("cold", "stage_open", json!({"archive":save["result"]["archive"]}))["revision"], 2);
    assert_eq!(send("cold", "execute", json!({"expectedRevision":2,"command":{"type":"redo"}}))["revision"], 3);
    assert_eq!(send("cold", "read", read(3))["result"]["views"], after["result"]["views"]);
    for entity in ["three-body", "five-body"] {
        let step = send("cold", "execute", json!({"expectedRevision":3,"command":{
            "type":"export_step","schema":"ap242","entity":entity
        }}));
        let text = step["result"]["reply"]["output"]["text"].as_str().unwrap();
        assert!(text.contains("RATIONAL_B_SPLINE_SURFACE(") && !text.contains("FACETED_BREP("));
    }
}
