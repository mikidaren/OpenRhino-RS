use serde_json::{json, Value};
use tomo_kernel_wasm::{
    evaluate_exact_blueprint_v2,
    session_v2::{run_session_command_v2, KernelDocumentRegistryV2},
};

fn graph(values: &[f64]) -> Value {
    json!({"version":"1","name":"Native Reverse Number List","description":"","nodes":[
        {"id":"numbers","kind":"input.float_list","position":[0,0],"params":{"values":{"kind":"FloatList","value":values}}},
        {"id":"reverse","kind":"list.reverse_float","position":[180,0],"params":{}},
        {"id":"point","kind":"math.make_vec3","position":[360,0],"params":{}},
        {"id":"sphere","kind":"solid.sphere","position":[540,0],"params":{"radius":{"kind":"Float","value":0.25}}}
    ],"wires":[
        {"id":"base","from_node":"numbers","from_pin":"values","to_node":"reverse","to_pin":"values"},
        {"id":"ordered","from_node":"reverse","from_pin":"values","to_node":"point","to_pin":"z"},
        {"id":"centers","from_node":"point","from_pin":"vec","to_node":"sphere","to_pin":"center"}
    ]})
}

fn preview(graph: &Value, zs: &[f64]) {
    let input = json!({"graph":graph,"outputs":[{"node":"sphere","port":"geometry","body":"reverse-preview"}],"chordTolerance":0.001});
    let p: Value = serde_json::from_str(&evaluate_exact_blueprint_v2(&input.to_string())).unwrap();
    assert_eq!(p["ok"],true,"{p}");
    assert!(p.get("diagnostics").is_none(),"{}",p["diagnostics"]);
    let ids: Vec<_> = (0..zs.len()).map(|i| format!("reverse-preview:item:{i}")).collect();
    assert_eq!(p["groups"],json!([{"body":"reverse-preview","members":ids}]));
    let observations = p["views"].as_array().unwrap();
    assert_eq!(observations.len(),zs.len());
    for (i,(view,z)) in observations.iter().zip(zs).enumerate() {
        assert_eq!(view["entityId"], ids[i]);
        assert_eq!(view["display"]["status"],"ready");
        assert_eq!(view["display"]["placement"]["origin"]["z"],*z);
    }
}

fn call(host: &mut KernelDocumentRegistryV2, id: &str, op: &str, fields: Value) -> Value {
    let mut req = json!({"protocolVersion":2,"documentId":id,"op":op});
    req.as_object_mut().unwrap().extend(fields.as_object().unwrap().clone());
    serde_json::from_str(&run_session_command_v2(host,&req.to_string())).unwrap()
}

#[test]
fn reversed_original_six_ordinals_drive_native_output_and_cold_redo() {
    let original = graph(&[0.,10.,20.,30.,40.,50.]);
    let desired = [50.,40.,30.,20.,10.,0.];
    preview(&original,&desired);
    preview(&graph(&[1.25,7.,1.25,-4.]),&[-4.,1.25,7.,1.25]);
    let empty = graph(&[]);
    preview(&empty,&[]);

    let mut host = KernelDocumentRegistryV2::default();
    let id = "reordered";
    assert_eq!(call(&mut host,id,"open",json!({}))["ok"],true);
    let archive = |host: &mut KernelDocumentRegistryV2,rev| {
        call(host,id,"checkpoint",json!({"expectedRevision":rev}))["result"]["archive"].clone()
    };
    let before = archive(&mut host,0);
    let outputs: Vec<_> = (0..6).map(|item| json!({"node":"sphere","port":"geometry","item":item,"body":format!("reverse-body-{item}")})).collect();
    let bake = |host: &mut KernelDocumentRegistryV2, graph: &Value, outputs: &[Value]| {
        call(host,id,"bake_blueprint_exact",json!({"expectedRevision":0,"blueprint":{"graph":graph,"outputs":outputs}}))
    };
    assert_eq!(bake(&mut host,&empty,&outputs)["error"]["code"],"blueprintRejected");
    assert_eq!(bake(&mut host,&original,&outputs[..5])["error"]["code"],"blueprintRejected");
    assert_eq!(archive(&mut host,0),before);
    let published = bake(&mut host,&original,&outputs);
    assert_eq!(published["ok"],true,"{published}");
    assert_eq!(published["revision"],1);
    let read = |host: &mut KernelDocumentRegistryV2, doc, rev| {
        call(host,doc,"read",json!({"expectedRevision":rev,"chordTolerance":0.001}))["result"].clone()
    };
    let before_close = read(&mut host,id,1);
    assert_eq!(before_close["undoDepth"],1);
    let views = before_close["views"].as_array().unwrap();
    assert_eq!(views.len(),6);
    for (i,z) in desired.into_iter().enumerate() {
        let body = views.iter().find(|v| v["entityId"]==format!("reverse-body-{i}")).unwrap();
        assert_eq!(body["display"]["placement"]["origin"]["z"],z);
    }
    assert_eq!(call(&mut host,id,"execute",json!({"expectedRevision":1,"command":{"type":"undo"}}))["revision"],2);
    assert_eq!(read(&mut host,id,2)["views"],json!([]));
    let undone = archive(&mut host,2);
    let mut cold = KernelDocumentRegistryV2::default();
    assert_eq!(call(&mut cold,"cold-reversed","stage_open",json!({"archive":undone}))["revision"],2);
    assert_eq!(call(&mut cold,"cold-reversed","execute",json!({"expectedRevision":2,"command":{"type":"redo"}}))["revision"],3);
    assert_eq!(read(&mut cold,"cold-reversed",3)["views"],before_close["views"]);
}
