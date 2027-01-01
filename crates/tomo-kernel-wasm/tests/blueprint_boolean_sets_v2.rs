use serde_json::{json, Value};
use tomo_kernel_wasm::{evaluate_exact_blueprint_v2, exact_blueprint_body_ports_v2, session_v2::{run_session_command_v2, KernelDocumentRegistryV2}};

fn box_node(id:&str, center:[f64;3], size:[f64;3])->Value {
    json!({"id":id,"kind":"solid.box","position":[0,0],"params":{
        "center":{"kind":"Vec3","value":{"x":center[0],"y":center[1],"z":center[2]}},
        "width":{"kind":"Float","value":size[0]},"depth":{"kind":"Float","value":size[1]},
        "height":{"kind":"Float","value":size[2]}}})
}
fn wire(id:&str,a:&str,p:&str,b:&str,q:&str)->Value {
    json!({"id":id,"from_node":a,"from_pin":p,"to_node":b,"to_pin":q})
}
fn partition(operation:&str)->Value {
    json!({"version":"1","name":"Exact native partition","description":"","nodes":[
        box_node("stock",[6.15,0.73,2.],[12.,1.,4.]),box_node("c1",[3.65,0.73,2.],[1.,3.,6.]),box_node("c2",[8.65,0.73,2.],[1.,3.,6.]),
        {"id":"collect","kind":"list.collect_geometry","position":[0,0],"params":{}},
        {"id":"result","kind":"solid.boolean_sets","position":[0,0],"params":{"operation":{"kind":"String","value":operation}}}
    ],"wires":[wire("w1","c1","geometry","collect","g0"),wire("w2","c2","geometry","collect","g1"),
        wire("w3","stock","geometry","result","a"),wire("w4","collect","list","result","b")]})
}
fn dispatch(host:&mut KernelDocumentRegistryV2,doc:&str,op:&str,fields:Value)->Value {
    let mut q=json!({"protocolVersion":2,"documentId":doc,"op":op});
    q.as_object_mut().unwrap().extend(fields.as_object().unwrap().clone());
    serde_json::from_str(&run_session_command_v2(host,&q.to_string())).unwrap()
}
fn checkpoint(host:&mut KernelDocumentRegistryV2,doc:&str,rev:u64)->Value {
    let r=dispatch(host,doc,"checkpoint",json!({"expectedRevision":rev}));
    assert_eq!(r["ok"],true,"{r}");
    r["result"]["archive"].clone()
}
#[test]
fn all_native_split_products_preview_and_bake_cold_through_wire_protocol() {
    let catalog:Value=serde_json::from_str(&exact_blueprint_body_ports_v2()).unwrap();
    assert_eq!(catalog["solid.boolean_many"],json!(["geometry"]));
    assert_eq!(catalog["solid.boolean_sets"],json!(["geometry"]));
    assert_eq!(catalog["list.collect_geometry"],json!(["list","geometry"]));
    assert!(!catalog["arch.level_stack"].as_array().unwrap().contains(&json!("list")));
    let graph=partition("split");
    let mut host=KernelDocumentRegistryV2::default();
    assert_eq!(dispatch(&mut host,"doc","open",json!({}))["ok"],true);
    let initial=checkpoint(&mut host,"doc",0);
    let preview:Value=serde_json::from_str(&evaluate_exact_blueprint_v2(&json!({
        "graph":graph,"outputs":[{"node":"result","port":"geometry","body":"preview"}],"chordTolerance":0.01
    }).to_string())).unwrap();
    assert_eq!(preview["ok"],true,"{preview}");
    assert_eq!(preview["groups"][0]["members"],json!(["preview:item:0","preview:item:1","preview:item:2","preview:item:3","preview:item:4"]));
    assert_eq!(preview["views"].as_array().unwrap().len(),5);
    assert!(preview["views"].as_array().unwrap().iter().all(|v| v["display"]["kind"]=="body" && v["display"]["status"]=="ready"));
    assert_eq!(checkpoint(&mut host,"doc",0),initial);
    let outputs=(0..5).map(|i|json!({"node":"result","port":"geometry","item":i,"body":format!("part-{i}")})).collect::<Vec<_>>();
    let partial=dispatch(&mut host,"doc","bake_blueprint_exact",json!({"expectedRevision":0,"blueprint":{"graph":graph,"outputs":[outputs[0]]}}));
    assert_eq!(partial["error"]["code"],"blueprintRejected","{partial}");
    assert_eq!(checkpoint(&mut host,"doc",0),initial);
    let baked=dispatch(&mut host,"doc","bake_blueprint_exact",json!({"expectedRevision":0,"blueprint":{"graph":graph,"outputs":outputs}}));
    assert_eq!(baked["revision"],1,"{baked}");
    let after=checkpoint(&mut host,"doc",1);
    assert_eq!(dispatch(&mut host,"cold","stage_open",json!({"archive":after}))["revision"],1);
    let mut volumes=(0..5).map(|i| {
        let r=dispatch(&mut host,"cold","execute",json!({"expectedRevision":1,"command":{"type":"mass_properties","entity":format!("part-{i}")}}));
        r["result"]["reply"]["output"]["value"]["volume"].as_f64().expect("native part volume")
    }).collect::<Vec<_>>();
    volumes.sort_by(f64::total_cmp);
    for (a,e) in volumes.iter().zip([4.,4.,12.,12.,16.]) {assert!((a-e).abs()<1e-6,"{volumes:?}");}
    assert_eq!(dispatch(&mut host,"cold","execute",json!({"expectedRevision":1,"command":{"type":"undo"}}))["revision"],2);
    let read = dispatch(&mut host,"cold","read",json!({"expectedRevision":2,"chordTolerance":0.01}));
    assert_eq!(read["ok"],true,"{read}");
    assert_eq!(read["result"]["views"].as_array().unwrap().len(),0);
    assert_eq!(dispatch(&mut host,"cold","execute",json!({"expectedRevision":2,"command":{"type":"redo"}}))["revision"],3);
    let read = dispatch(&mut host,"cold","read",json!({"expectedRevision":3,"chordTolerance":0.01}));
    assert_eq!(read["ok"],true,"{read}");
    assert_eq!(read["result"]["views"].as_array().unwrap().len(),5);
}
