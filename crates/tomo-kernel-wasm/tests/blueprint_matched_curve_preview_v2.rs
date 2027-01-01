use serde_json::{json,Value};
use tomo_kernel_wasm::{evaluate_exact_blueprint_v2,session_v2::{run_session_command_v2,KernelDocumentRegistryV2}};
fn n(id:&str,kind:&str,params:Value)->Value{json!({"id":id,"kind":kind,"position":[0,0],"params":params})}
fn p(x:f64,y:f64,z:f64)->Value{json!({"kind":"Vec3","value":{"x":x,"y":y,"z":z}})}
fn f(v:f64)->Value{json!({"kind":"Float","value":v})}
fn wire(a:&str,ap:&str,b:&str,bp:&str)->Value{json!({"id":format!("{a}.{ap}/{b}.{bp}"),"from_node":a,"from_pin":ap,"to_node":b,"to_pin":bp})}
fn pin(node:&str,port:&str,body:&str)->Value{json!({"node":node,"port":port,"body":body})}
fn graph(nodes:Vec<Value>,wires:Vec<Value>)->Value{json!({"version":"1","name":"native matched curves","description":"","nodes":nodes,"wires":wires})}
fn preview(g:&Value,pins:&Value)->Value{serde_json::from_str(&evaluate_exact_blueprint_v2(&json!({"graph":g,"outputs":pins,"chordTolerance":0.001}).to_string())).unwrap()}
fn display<'a>(r:&'a Value,id:&str)->&'a Value{&r["views"].as_array().unwrap().iter().find(|v|v["entityId"]==id).unwrap()["display"]}
fn call(reg:&mut KernelDocumentRegistryV2,op:&str,fields:Value)->Value{
 let mut q=json!({"protocolVersion":2,"documentId":"native-curve-visual","op":op});
 q.as_object_mut().unwrap().extend(fields.as_object().unwrap().clone());
 serde_json::from_str(&run_session_command_v2(reg,&q.to_string())).unwrap()
}
#[test]
fn matched_line_move_is_one_visual_port_two_real_curves_and_two_native_open_sheets(){
 let mut g=graph(vec![n("line","curve.line",json!({"start":p(1.,2.,3.),"end":p(1.,4.,3.)})),
 n("move","transform.move",json!({"offset":{"kind":"Vec3List","value":[{"x":-2.,"y":0.,"z":0.},{"x":5.,"y":0.,"z":0.}]}})),
 n("extrude","solid.extrude",json!({"direction":p(0.,0.,2.),"cap":{"kind":"Bool","value":false}}))],
 vec![wire("line","curve","move","geometry"),wire("move","geometry","extrude","curve")]);
 let pins=json!([pin("move","geometry","curves"),pin("extrude","geometry","sheets")]);
 let mut reg=KernelDocumentRegistryV2::default();assert_eq!(call(&mut reg,"open",json!({}))["ok"],true);
 let before=call(&mut reg,"checkpoint",json!({"expectedRevision":0}));
 let r=preview(&g,&pins);assert_eq!(r["ok"],true,"{r}");assert!(r.get("diagnostics").is_none(),"{r}");
 let visual=display(&r,"curves");assert_eq!(visual["kind"],"blueprint_curves");
 let curves=visual["curves"].as_array().unwrap();assert_eq!(curves.len(),2);
 for (i,row) in curves.iter().enumerate(){
   assert_eq!(row["entityId"],format!("curves:curve:{i}"));
   assert_eq!(row["display"]["kind"],"curve");
   assert_eq!(row["display"]["placement"]["origin"],json!({"x":if i==0{-1.}else{6.},"y":2.,"z":3.}));
   assert_eq!(row["display"]["positions"],json!([[0.,0.,0.],[0.,2.,0.]]));
 }
 let group=r["groups"].as_array().unwrap().iter().find(|group|group["body"]=="sheets").unwrap();
 assert_eq!(group["members"],json!(["sheets:item:0","sheets:item:1"]));
 for item in group["members"].as_array().unwrap(){let d=display(&r,item.as_str().unwrap());assert_eq!(d["kind"],"body");assert_eq!(d["openShell"],true);}
 assert_eq!(call(&mut reg,"checkpoint",json!({"expectedRevision":0})),before);
 let refused=call(&mut reg,"bake_blueprint_exact",json!({"expectedRevision":0,"blueprint":{"graph":g,"outputs":[pin("move","geometry","forbidden")]}}));
 assert_eq!(refused["ok"],false);assert_eq!(call(&mut reg,"checkpoint",json!({"expectedRevision":0})),before);
 g["nodes"][1]["params"]["offset"]=json!({"kind":"Vec3List","value":[]});
 let empty=preview(&g,&json!([pin("move","geometry","curves")]));assert_eq!(empty["ok"],true,"{empty}");assert_eq!(display(&empty,"curves")["curves"],json!([]));
}
#[test]
fn matched_closed_rectangles_keep_brep_and_geometry_as_the_same_native_group(){
 let g=graph(vec![n("rect","curve.rectangle",json!({"width":f(4.),"depth":f(2.)})),
 n("move","transform.move",json!({"offset":{"kind":"Vec3List","value":[{"x":1.,"y":0.,"z":0.},{"x":8.,"y":0.,"z":0.}]}})),
 n("extrude","nurbs.extrude",json!({"direction":p(0.,0.,3.)}))],
 vec![wire("rect","curve","move","geometry"),wire("move","geometry","extrude","curve")]);
 let r=preview(&g,&json!([pin("extrude","geometry","g"),pin("extrude","brep","b")]));
 assert_eq!(r["ok"],true,"{r}");assert!(r.get("diagnostics").is_none(),"{r}");
 assert_eq!(r["views"].as_array().unwrap().len(),2);
 assert_eq!(r["groups"][0]["aliases"],json!(["geometry","brep"]));assert_eq!(r["groups"][1]["aliasOf"],"g");
 for row in r["views"].as_array().unwrap(){assert_eq!(row["display"]["kind"],"body");assert_eq!(row["display"]["openShell"],false);}
 let mixed=preview(&g,&json!([pin("extrude","geometry","g"),pin("missing","geometry","bad"),pin("extrude","brep","b")]));
 assert_eq!(mixed["ok"],true,"{mixed}");assert_eq!(mixed["partial"],true);
 assert_eq!(mixed["views"],r["views"]);assert_eq!(mixed["groups"],r["groups"]);
 assert_eq!(mixed["diagnostics"].as_array().unwrap().len(),1);
 assert_eq!(mixed["diagnostics"][0]["body"],"bad");
}
#[test]
fn scalar_extrude_aliases_cannot_double_author_but_explicit_same_port_copies_remain_atomic(){
    let g=graph(vec![n("profile","curve.rectangle",json!({"width":f(4.),"depth":f(2.)})),
        n("extrude","nurbs.extrude",json!({"direction":p(0.,0.,3.)}))],
        vec![wire("profile","curve","extrude","curve")]);
    let mut reg=KernelDocumentRegistryV2::default();
    assert_eq!(call(&mut reg,"open",json!({}))["ok"],true);
    let before=call(&mut reg,"checkpoint",json!({"expectedRevision":0}));
    let duplicate=call(&mut reg,"bake_blueprint_exact",json!({"expectedRevision":0,"blueprint":{"graph":g,
        "outputs":[pin("extrude","geometry","duplicate-a"),pin("extrude","brep","duplicate-b")]}}));
    assert_eq!(duplicate["ok"],false,"{duplicate}");
    assert!(duplicate["error"]["message"].as_str().unwrap_or("").contains("duplicate requested Blueprint output alias"),"{duplicate}");
    assert_eq!(call(&mut reg,"checkpoint",json!({"expectedRevision":0})),before);
    // Distinct explicitly requested same-port IDs retain the established copy
    // contract. Both publish together, not a second edit of the alias output.
    let committed=call(&mut reg,"bake_blueprint_exact",json!({"expectedRevision":0,"blueprint":{"graph":g,
        "outputs":[pin("extrude","geometry","copy-a"),pin("extrude","geometry","copy-b")]}}));
    assert_eq!(committed["ok"],true,"{committed}");assert_eq!(committed["revision"],1);
    let read=call(&mut reg,"read",json!({"expectedRevision":1,"chordTolerance":0.001}));
    assert_eq!(read["result"]["views"].as_array().unwrap().len(),2);
    for id in ["copy-a","copy-b"]{assert!(read["result"]["views"].as_array().unwrap().iter().any(|v|v["entityId"]==id&&v["display"]["kind"]=="body"));}
    let undone=call(&mut reg,"execute",json!({"expectedRevision":1,"command":{"type":"undo"}}));
    assert_eq!(undone["revision"],2,"{undone}");
    assert_eq!(call(&mut reg,"read",json!({"expectedRevision":2,"chordTolerance":0.001}))["result"]["views"],json!([]));
    let redone=call(&mut reg,"execute",json!({"expectedRevision":2,"command":{"type":"redo"}}));
    assert_eq!(redone["revision"],3,"{redone}");
    assert_eq!(call(&mut reg,"read",json!({"expectedRevision":3,"chordTolerance":0.001}))["result"]["views"].as_array().unwrap().len(),2);
}
