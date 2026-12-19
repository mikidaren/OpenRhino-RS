use serde_json::{json, Value};
use tomo_kernel_wasm::{evaluate_exact_blueprint_v2, session_v2::{run_session_command_v2, KernelDocumentRegistryV2}};

fn input(width: f64) -> Value {
    json!({
        "graph":{"version":"1","name":"Exact slider","description":"wire test","nodes":[
          {"id":"slider","kind":"input.float_slider","position":[0,0],"params":{"value":{"kind":"Float","value":width}}},
          {"id":"box","kind":"solid.box","position":[300,0],"params":{"width":{"kind":"Float","value":99},"depth":{"kind":"Float","value":3},"height":{"kind":"Float","value":2},"center":{"kind":"Vec3","value":{"x":0,"y":5,"z":0}}}}
        ],"wires":[{"id":"slider/box","from_node":"slider","from_pin":"value","to_node":"box","to_pin":"width"}]},
        "outputs":[{"node":"box","port":"geometry","body":"body-A"},{"node":"box","port":"geometry","body":"body-B"}]
    })
}

fn dispatch(host: &mut KernelDocumentRegistryV2, doc: &str, op: &str, fields: Value) -> Value {
    let mut q=json!({"protocolVersion":2,"documentId":doc,"op":op});
    q.as_object_mut().unwrap().extend(fields.as_object().unwrap().clone());
    let out: Value=serde_json::from_str(&run_session_command_v2(host,&q.to_string())).unwrap();
    out
}

#[test]
fn slider_preview_no_write_then_bake_is_one_undoable_brep_batch() {
    let mut host=KernelDocumentRegistryV2::default();
    assert_eq!(dispatch(&mut host,"one","open",json!({}))["ok"],true);
    let archive=|host:&mut KernelDocumentRegistryV2,doc,rev|{
        let r=dispatch(host,doc,"checkpoint",json!({"expectedRevision":rev}));
        assert_eq!(r["ok"],true,"{r}"); r["result"]["archive"].clone()
    };
    let blank=archive(&mut host,"one",0);
    for width in [2.,4.,7.] {
        let mut q=input(width);
        q["chordTolerance"]=json!(0.01);
        let r:Value=serde_json::from_str(&evaluate_exact_blueprint_v2(&q.to_string())).unwrap();
        assert_eq!(r["ok"],true,"{r}");
        assert_eq!(r["views"].as_array().unwrap().len(),2);
        assert!(r["views"].as_array().unwrap().iter().all(|v| v["display"]["kind"]=="body"&&v["display"]["status"]=="ready"));
    }
    assert_eq!(archive(&mut host,"one",0),blank);
    let mut bad=input(4.);bad["outputs"][1]["port"]=json!("no-such-port");
    assert_eq!(dispatch(&mut host,"one","bake_blueprint_exact",json!({"expectedRevision":0,"blueprint":bad}))["error"]["code"],"blueprintRejected");
    assert_eq!(archive(&mut host,"one",0),blank);
    let baked=dispatch(&mut host,"one","bake_blueprint_exact",json!({"expectedRevision":0,"blueprint":input(4.)}));
    assert_eq!(baked["revision"],1,"{baked}");
    let after=archive(&mut host,"one",1);
    let r=dispatch(&mut host,"one","execute",json!({"expectedRevision":1,"command":{"type":"mass_properties","entity":"body-B"}}));
    assert_eq!(r["result"]["reply"]["output"]["value"]["volume"],24.);
    assert_eq!(dispatch(&mut host,"one","bake_blueprint_exact",json!({"expectedRevision":0,"blueprint":input(7.)}))["error"]["code"],"staleRevision");
    assert_eq!(archive(&mut host,"one",1),after);
    assert_eq!(dispatch(&mut host,"one","execute",json!({"expectedRevision":1,"command":{"type":"undo"}}))["revision"],2);
    let undone=archive(&mut host,"one",2);
    assert_eq!(dispatch(&mut host,"cold","stage_open",json!({"archive":undone}))["revision"],2);
    assert_eq!(dispatch(&mut host,"cold","execute",json!({"expectedRevision":2,"command":{"type":"redo"}}))["revision"],3);
    let state=dispatch(&mut host,"cold","read",json!({"expectedRevision":3,"chordTolerance":0.01}));
    assert_eq!(state["result"]["undoDepth"],1);
    assert_eq!(state["result"]["views"].as_array().unwrap().len(),2);
    let step=dispatch(&mut host,"cold","execute",json!({"expectedRevision":3,"command":{"type":"export_step","entity":"body-A","schema":"ap242"}}));
    assert!(step["result"]["reply"]["output"]["text"].as_str().is_some_and(|s|s.contains("ADVANCED_FACE")&&!s.contains("FACETED_BREP")),"{step}");
}
