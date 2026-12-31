//! Native protocol witness for graph-local, non-authoring topology previews.
use serde_json::{json,Value};
use std::collections::BTreeSet;
use tomo_kernel_wasm::{evaluate_exact_blueprint_v2,session_v2::{run_session_command_v2,KernelDocumentRegistryV2}};
fn f(v:f64)->Value{json!({"kind":"Float","value":v})}
fn p(x:f64,y:f64,z:f64)->Value{json!({"kind":"Vec3","value":{"x":x,"y":y,"z":z}})}
fn n(id:&str,kind:&str,params:Value)->Value{json!({"id":id,"kind":kind,"position":[0,0],"params":params})}
fn w(a:&str,ap:&str,b:&str,bp:&str)->Value{json!({"id":format!("{a}.{ap}/{b}.{bp}"),"from_node":a,"from_pin":ap,"to_node":b,"to_pin":bp})}
fn graph(nodes:Vec<Value>,wires:Vec<Value>)->Value{json!({"version":"1","name":"Native topology preview","description":"","nodes":nodes,"wires":wires})}
fn pin(node:&str,port:&str,body:&str)->Value{json!({"node":node,"port":port,"body":body})}
fn preview(g:&Value,outputs:&Value)->Value {serde_json::from_str(&evaluate_exact_blueprint_v2(&json!({"graph":g,"outputs":outputs,"chordTolerance":0.001}).to_string())).unwrap()}
fn display<'a>(r:&'a Value,id:&str)->&'a Value{&r["views"].as_array().unwrap().iter().find(|v|v["entityId"]==id).unwrap()["display"]}
fn call(r:&mut KernelDocumentRegistryV2,op:&str,fields:Value)->Value{
 let mut q=json!({"protocolVersion":2,"documentId":"topology-preview","op":op});
 q.as_object_mut().unwrap().extend(fields.as_object().unwrap().clone());
 serde_json::from_str(&run_session_command_v2(r,&q.to_string())).unwrap()
}
fn stock()->Value{n("box","solid.box",json!({"width":f(4.),"depth":f(3.),"height":f(2.),"center":p(0.15,0.23,0.75)}))}
fn xyz(v:&Value)->[f64;3]{[v["x"].as_f64().unwrap(),v["y"].as_f64().unwrap(),v["z"].as_f64().unwrap()]}
fn tuple(v:&Value)->[f64;3]{[v[0].as_f64().unwrap(),v[1].as_f64().unwrap(),v[2].as_f64().unwrap()]}
fn world(placement:&Value,q:[f64;3])->[f64;3]{
 let o=xyz(&placement["origin"]);let a=xyz(&placement["x_axis"]);let b=xyz(&placement["y_axis"]);let c=xyz(&placement["normal"]);
 std::array::from_fn(|i|o[i]+q[0]*a[i]+q[1]*b[i]+q[2]*c[i])
}
fn ids(body:&Value,key:&str)->BTreeSet<String>{body[key].as_array().unwrap().iter().map(|v|v.as_str().unwrap().into()).collect()}
#[test]
fn rotated_decimal_box_edges_faces_and_vertices_are_source_qualified_exact_topology() {
 let mut g=graph(vec![stock(),n("rot","transform.rotate_z",json!({"angle_deg":f(30.)})),n("parts","brep.deconstruct_topology",json!({})),
 n("edge","brep.select_edges",json!({"direction":p(0.,0.,1.)})),n("face","brep.select_faces",json!({"direction":p(0.,0.,1.)}))],
 vec![w("box","geometry","rot","geometry"),w("rot","geometry","parts","geometry"),
 w("parts","edges","edge","edges"),w("parts","faces","face","faces")]);
 let pins=json!([pin("rot","geometry","body-display"),pin("edge","edges","selected-edges"),pin("face","faces","selected-face"),pin("parts","vertices","original-vertices")]);
 let mut reg=KernelDocumentRegistryV2::default();assert_eq!(call(&mut reg,"open",json!({}))["ok"],true);
 let before=call(&mut reg,"checkpoint",json!({"expectedRevision":0}));
 let first=preview(&g,&pins);assert_eq!(first["ok"],true,"{first}");assert!(first.get("diagnostics").is_none(),"{first}");
 let body=display(&first,"body-display");
 let edge_ids=ids(body,"edgeSegmentIds");let face_ids=ids(body,"triangleFaceIds");
 let edges=display(&first,"selected-edges");assert_eq!(edges["kind"],"blueprint_topology");assert_eq!(edges["topologyKind"],"edge");
 let edge= &edges["members"][0];assert_eq!(edge["sourceNode"],"rot");assert_eq!(edge["sourcePort"],"geometry");assert_eq!(edge["item"],0);assert_eq!(edge["placement"],body["placement"]);
 let items=edge["items"].as_array().unwrap();assert_eq!(items.len(),4);
 for item in items {
   assert!(edge_ids.contains(item["topologyId"].as_str().unwrap()));
   let points=item["positions"].as_array().unwrap();assert_eq!(points.len(),2);assert_eq!(item["indices"],json!([]));
   let a=world(&edge["placement"],tuple(&points[0]));let b=world(&edge["placement"],tuple(&points[1]));
   assert!((a[0]-b[0]).abs()<1e-9&&(a[1]-b[1]).abs()<1e-9&&((a[2]-b[2]).abs()-2.).abs()<1e-9);
 }
 let face=display(&first,"selected-face");assert_eq!(face["topologyKind"],"face");let fm=&face["members"][0];assert_eq!(fm["sourceNode"],"rot");
 let faces=fm["items"].as_array().unwrap();assert_eq!(faces.len(),1);
 let top=&faces[0];assert!(face_ids.contains(top["topologyId"].as_str().unwrap()));
 assert_eq!(top["indices"].as_array().unwrap().len(),6);let points=top["positions"].as_array().unwrap();
 let zs:Vec<f64>=points.iter().map(|q|world(&fm["placement"],tuple(q))[2]).collect();
 assert!(zs.iter().all(|z|(z-zs[0]).abs()<1e-9));
 let vertices=display(&first,"original-vertices");assert_eq!(vertices["topologyKind"],"vertex");let vm=&vertices["members"][0];assert_eq!(vm["items"].as_array().unwrap().len(),8);
 for item in vm["items"].as_array().unwrap(){
   let native=body["topologyVertices"].as_array().unwrap().iter().find(|v|v["id"]==item["topologyId"]).unwrap();
   assert_eq!(item["positions"],json!([native["position"]]));
 }
 g["nodes"][0]["params"]["height"]=f(5.);let second=preview(&g,&pins);assert_eq!(second["ok"],true,"{second}");
 let updated=&display(&second,"selected-edges")["members"][0];for item in updated["items"].as_array().unwrap(){
   let positions=item["positions"].as_array().unwrap();let a=world(&updated["placement"],tuple(&positions[0]));let b=world(&updated["placement"],tuple(&positions[1]));
   assert!(((a[2]-b[2]).abs()-5.).abs()<1e-9);
 }
 assert_eq!(call(&mut reg,"checkpoint",json!({"expectedRevision":0})),before);
 let refusal=call(&mut reg,"bake_blueprint_exact",json!({"expectedRevision":0,"blueprint":{"graph":g,"outputs":pins}}));
 assert_eq!(refusal["ok"],false,"{refusal}");assert_eq!(call(&mut reg,"checkpoint",json!({"expectedRevision":0})),before);
}
#[test]
fn two_array_members_keep_distinct_source_item_native_ids_and_world_placement(){
 let g=graph(vec![stock(),n("array","transform.linear_array",json!({"count":{"kind":"Int","value":2},"step":p(6.,0.,0.)})),n("parts","brep.deconstruct_topology",json!({})),n("edge","brep.select_edges",json!({"indices":{"kind":"FloatList","value":[0]}}))],
 vec![w("box","geometry","array","geometry"),w("array","geometry","parts","geometry"),w("parts","edges","edge","edges")]);
 let r=preview(&g,&json!([pin("array","geometry","bodies"),pin("edge","edges","edges")]));assert_eq!(r["ok"],true,"{r}");assert!(r.get("diagnostics").is_none(),"{r}");
 let refs_display=display(&r,"edges");let members=refs_display["members"].as_array().unwrap();assert_eq!(members.len(),2);
 let body_members=r["groups"].as_array().unwrap().iter().find(|g|g["body"]=="bodies").unwrap()["members"].as_array().unwrap();assert_eq!(body_members.len(),2);
 for (i,m) in members.iter().enumerate(){assert_eq!(m["item"],i);assert_eq!(m["sourceNode"],"array");assert_eq!(m["sourcePort"],"geometry");assert_eq!(m["items"].as_array().unwrap().len(),1);
 let body=display(&r,body_members[i].as_str().unwrap());assert!(ids(body,"edgeSegmentIds").contains(m["items"][0]["topologyId"].as_str().unwrap()));assert_eq!(m["placement"],body["placement"]);}
 assert_ne!(members[0]["items"][0]["topologyId"],members[1]["items"][0]["topologyId"]);
 let q=|m:&Value|world(&m["placement"],tuple(&m["items"][0]["positions"][0]));
 let (a,b)=(q(&members[0]),q(&members[1]));assert!((b[0]-a[0]-6.).abs()<1e-9);assert_eq!(a[1..],b[1..]);
}
#[test]
fn circular_edges_sample_native_trim_and_empty_selection_is_a_ready_empty_overlay(){
 let g=graph(vec![n("cylinder","solid.cylinder",json!({"radius":f(2.),"height":f(4.)})),n("parts","brep.deconstruct_topology",json!({})),n("edges","brep.select_edges",json!({"direction":p(1.,1.,1.)}))],
 vec![w("cylinder","geometry","parts","geometry"),w("parts","edges","edges","edges")]);
 let r=preview(&g,&json!([pin("parts","edges","all"),pin("edges","edges","empty")]));assert_eq!(r["ok"],true,"{r}");assert!(r.get("diagnostics").is_none(),"{r}");
 let d=display(&r,"all");let items=d["members"][0]["items"].as_array().unwrap();
 let circular=items.iter().find(|i|i["positions"].as_array().unwrap().len()>4).unwrap();
 let points=circular["positions"].as_array().unwrap();assert!(points.len()>4);
 for q in points{let p=tuple(q);assert!((p[0].hypot(p[1])-2.).abs()<1e-9);}
 assert_eq!(display(&r,"empty")["members"],json!([]));
}
