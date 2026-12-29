use serde_json::{json, Value};
use tomo_kernel_wasm::{
    evaluate_exact_blueprint_v2,
    session_v2::{run_session_command_v2, KernelDocumentRegistryV2},
};

// The actual internally authored half of McNeel Sloped Roof (333409e0…).
// These nodes/wires retain the original dependency IDs; the Box and two Move
// output nodes are independent native witnesses, not replacement sources.
const LINE: &str = "fe00c620-3b08-4ef1-b796-51cf38c023ed";
const DIVIDE: &str = "448611d4-c812-4fad-8267-c01944c04bd2";
const RUNS: &str = "69b0e104-c52a-4a10-9eda-da7e2b61f2fb";
const TIMES: &str = "0fb174c8-a7cd-4ca9-b1ed-58aa21bd2bae";
const MUL: &str = "35ce7cc3-5e6e-476c-bd69-8408cb49dd23";
const MASK: &str = "56b14900-f1ba-4f03-8979-7485b0c1c9ce";
const NORMAL: &str = "ff78ccd4-21dc-46e3-a910-d2384cac81bc";
const INVERTED: &str = "2d2536dc-2bee-44f6-8d9d-e5c0dcb09965";

fn float(value:f64) -> Value { json!({"kind":"Float","value":value}) }
fn boolean(value:bool) -> Value { json!({"kind":"Bool","value":value}) }
fn bools(value:&[bool]) -> Value { json!({"kind":"BoolList","value":value}) }
fn point(x:f64,y:f64,z:f64) -> Value { json!({"kind":"Vec3","value":{"x":x,"y":y,"z":z}}) }
fn n(id:&str,kind:&str,params:Value) -> Value { json!({"id":id,"kind":kind,"params":params,"position":[0,0]}) }
fn w(id:&str, from_node:&str,from_pin:&str,to_node:&str,to_pin:&str) -> Value {
    json!({"id":id,"from_node":from_node,"from_pin":from_pin,"to_node":to_node,"to_pin":to_pin})
}
fn graph() -> Value {
    json!({"name":"Original Roof dependency slice","version":"1","description":"","nodes":[
        n(LINE,"curve.line",json!({"start":point(2.,18.,0.),"end":point(40.,18.,0.)})),
        n(RUNS,"input.float_literal",json!({"value":float(10.)})),
        n(TIMES,"input.float_literal",json!({"value":float(2.)})),
        n(MUL,"math.mul",json!({})),
        n(DIVIDE,"list.curve_divide",json!({"count":{"kind":"Int","value":10},"count_is_segments":boolean(true)})),
        n(MASK,"input.bool_list",json!({"values":bools(&[false,true])})),
        n(NORMAL,"list.cull_bool_points",json!({"pattern":bools(&[false,true])})),
        n(INVERTED,"list.cull_bool_points",json!({"pattern":bools(&[false,true]),"invert":boolean(true)})),
        n("seed","solid.box",json!({"width":float(0.5),"depth":float(0.5),"height":float(0.5)})),
        n("normal","transform.move",json!({})), n("inverted","transform.move",json!({}))
    ],"wires":[
        w("gh_wire_43",LINE,"curve",DIVIDE,"curve"), w("gh_wire_44",MUL,"result",DIVIDE,"count"),
        w("gh_wire_45",RUNS,"value",MUL,"a"), w("gh_wire_46",TIMES,"value",MUL,"b"),
        w("gh_wire_47",DIVIDE,"points",NORMAL,"points"), w("gh_wire_48",MASK,"values",NORMAL,"pattern"),
        w("gh_wire_49",DIVIDE,"points",INVERTED,"points"), w("gh_wire_50",MASK,"values",INVERTED,"pattern"),
        w("normal-points",NORMAL,"points","normal","offset"), w("inverted-points",INVERTED,"points","inverted","offset"),
        w("normal-seed","seed","geometry","normal","geometry"), w("inverted-seed","seed","geometry","inverted","geometry"),
    ]})
}
fn set(graph:&mut Value,id:&str,key:&str,value:Value) {
    graph["nodes"].as_array_mut().unwrap().iter_mut().find(|n|n["id"]==id).unwrap()["params"][key]=value;
}
fn output(label:&str) -> Value {json!({"node":label,"port":"geometry","body":label})}
fn preview(graph:&Value, outputs:&[Value]) -> Value {
    let request=json!({"graph":graph,"outputs":outputs,"chordTolerance":0.001});
    serde_json::from_str(&evaluate_exact_blueprint_v2(&request.to_string())).unwrap()
}
fn verify(result:&Value, label:&str, segments:usize, order:&[usize]) {
    assert_eq!(result["ok"],true,"{result}");
    assert!(result.get("diagnostics").is_none(),"{result}");
    let group=result["groups"].as_array().unwrap().iter().find(|g|g["body"]==label).unwrap();
    let ids:Vec<_>=(0..order.len()).map(|i|format!("{label}:item:{i}")).collect();
    assert_eq!(group["members"],json!(ids));
    for (id,k) in ids.iter().zip(order) {
        let view=result["views"].as_array().unwrap().iter().find(|row|row["entityId"]==id.as_str()).unwrap();
        let p=&view["display"]["placement"]["origin"];
        let x=2. + 38. * (*k as f64 / segments as f64);
        assert!((p["x"].as_f64().unwrap()+0.25-x).abs()<1e-12);
        assert_eq!(p["y"].as_f64().unwrap()+0.25,18.);
        assert_eq!(p["z"].as_f64().unwrap()+0.25,0.);
    }
}
fn call(r:&mut KernelDocumentRegistryV2,doc:&str,op:&str,args:Value) -> Value {
    let mut input=json!({"protocolVersion":2,"documentId":doc,"op":op});
    input.as_object_mut().unwrap().extend(args.as_object().unwrap().clone());
    serde_json::from_str(&run_session_command_v2(r,&input.to_string())).unwrap()
}

#[test]
fn original_shared_source_produces_complementary_exact_branches_and_one_native_bake() {
    let mut g=graph();
    let outputs=[output("normal"),output("inverted")];
    let odd:Vec<_>=(1..=20).step_by(2).collect();
    let even:Vec<_>=(0..=20).step_by(2).collect();
    for mask in [&[false,true][..],&[true,false]] {
        set(&mut g,MASK,"values",bools(mask));
        let r=preview(&g,&outputs);
        let (a,b)=if mask[0]{(&even,&odd)}else{(&odd,&even)};
        verify(&r,"normal",20,a);
        verify(&r,"inverted",20,b);
    }
    set(&mut g,MASK,"values",bools(&[false]));
    let none=preview(&g,&outputs);
    verify(&none,"normal",20,&[]);
    verify(&none,"inverted",20,&(0..=20).collect::<Vec<_>>());
    set(&mut g,MASK,"values",bools(&[]));
    let empty=preview(&g,&outputs);
    verify(&empty,"normal",20,&[]);
    verify(&empty,"inverted",20,&[]);

    set(&mut g,MASK,"values",bools(&[false,true]));
    let mut host=KernelDocumentRegistryV2::default();
    let doc="stock-real-roof";
    assert_eq!(call(&mut host,doc,"open",json!({}))["ok"],true);
    let pins:Vec<_>=[("normal",10),("inverted",11)].into_iter().flat_map(|(node,count)|
        (0..count).map(move|item|json!({"node":node,"port":"geometry","item":item,"body":format!("body-{node}-{item}")}))).collect();
    let bake=call(&mut host,doc,"bake_blueprint_exact",json!({"expectedRevision":0,"blueprint":{"graph":g,"outputs":pins}}));
    assert_eq!(bake["revision"],1,"{bake}");
    let read=|h:&mut KernelDocumentRegistryV2,doc,rev|
        call(h,doc,"read",json!({"expectedRevision":rev,"chordTolerance":0.001}))["result"].clone();
    let initial=read(&mut host,doc,1);
    assert_eq!(initial["undoDepth"],1);
    assert_eq!(initial["views"].as_array().unwrap().len(),21);
    assert_eq!(call(&mut host,doc,"execute",json!({"expectedRevision":1,"command":{"type":"undo"}}))["revision"],2);
    assert_eq!(read(&mut host,doc,2)["views"],json!([]));
    let archive=call(&mut host,doc,"checkpoint",json!({"expectedRevision":2}))["result"]["archive"].clone();
    let mut cold=KernelDocumentRegistryV2::default();
    assert_eq!(call(&mut cold,"cold-roof","stage_open",json!({"archive":archive}))["revision"],2);
    assert_eq!(call(&mut cold,"cold-roof","execute",json!({"expectedRevision":2,"command":{"type":"redo"}}))["revision"],3);
    assert_eq!(read(&mut cold,"cold-roof",3)["views"],initial["views"]);
}

#[test]
fn scope_keeps_live_precedence_and_does_not_apply_the_cad_batch_bound_before_culling() {
    let mut g=graph();
    // The separate real Weaving archive has stored [0,0,1,1] despite its
    // live [1,1,0,0]. Use those actual distinct masks as a precedence control.
    set(&mut g,NORMAL,"pattern",bools(&[false,false,true,true]));
    set(&mut g,MASK,"values",bools(&[true,true,false,false]));
    let ord=(0..=20).filter(|i| i%4<2).collect::<Vec<_>>();
    verify(&preview(&g,&[output("normal")]),"normal",20,&ord);
    set(&mut g,MASK,"values",json!({"kind":"FloatList","value":[1,0]}));
    let malformed=preview(&g,&[output("normal")]);
    assert_eq!(malformed["partial"],true);
    assert_eq!(malformed["views"],json!([]));
    let mut restored=graph();
    set(&mut restored,RUNS,"value",float(128.));
    verify(&preview(&restored,&[output("normal")]),"normal",256,&(1..=256).step_by(2).collect::<Vec<_>>());
    verify(&preview(&restored,&[output("inverted")]),"inverted",256,&(0..=256).step_by(2).collect::<Vec<_>>());
}
