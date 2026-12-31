use serde_json::{json,Value};
use tomo_kernel_wasm::{evaluate_exact_blueprint_v2,session_v2::{run_session_command_v2,KernelDocumentRegistryV2}};
fn call(reg:&mut KernelDocumentRegistryV2,op:&str,fields:Value)->Value{
 let mut req=json!({"protocolVersion":2,"documentId":"mesh-read-only","op":op});
 req.as_object_mut().unwrap().extend(fields.as_object().unwrap().clone());
 serde_json::from_str(&run_session_command_v2(reg,&req.to_string())).unwrap()
}
#[test]
fn mesh_preview_retains_welded_index_connectivity_and_cannot_bake(){
 let graph=json!({"version":"1","name":"Welded panel strip","description":"","nodes":[
  {"id":"weld","kind":"physics.mesh_topology","position":[0,0],"params":{
    "points":{"kind":"Vec3List","value":[{"x":0.,"y":0.,"z":0.},{"x":1.,"y":0.,"z":0.},{"x":1.,"y":1.,"z":0.},{"x":0.,"y":1.,"z":0.},{"x":1.000000001,"y":0.,"z":0.},{"x":2.,"y":0.,"z":0.},{"x":2.,"y":1.,"z":0.},{"x":1.000000001,"y":1.,"z":0.}]},
    "faces":{"kind":"FloatTree","value":[{"path":[7,4],"items":[0.,1.,2.,3.]},{"path":[7,5],"items":[4.,5.,6.,7.]}]},
    "weld_tolerance":{"kind":"Float","value":0.000001}
  }},
  {"id":"view","kind":"physics.mesh_display","position":[400,0],"params":{}}
 ],"wires":[{"id":"p","from_node":"weld","from_pin":"points","to_node":"view","to_pin":"points"},{"id":"f","from_node":"weld","from_pin":"faces","to_node":"view","to_pin":"faces"}]});
 let pins=json!([{"node":"view","port":"display","body":"view-mesh"}]);
 let mut reg=KernelDocumentRegistryV2::default();assert_eq!(call(&mut reg,"open",json!({}))["ok"],true);
 let before=call(&mut reg,"checkpoint",json!({"expectedRevision":0}));
 let r:Value=serde_json::from_str(&evaluate_exact_blueprint_v2(&json!({"graph":graph,"outputs":pins,"chordTolerance":0.001}).to_string())).unwrap();
 assert_eq!(r["ok"],true,"{r}");assert!(r.get("diagnostics").is_none(),"{r}");
 let d=&r["views"][0]["display"];assert_eq!(d["kind"],"blueprint_mesh");assert_eq!(d["status"],"ready");
 assert_eq!(d["triangles"],json!([[0,1,2],[0,2,3],[1,4,5],[1,5,2]]));assert_eq!(d["edges"],json!([[0,1],[1,2],[2,3],[0,3],[1,4],[4,5],[2,5]]));
 assert_eq!(d["points"].as_array().unwrap().len(),6);
 assert_eq!(call(&mut reg,"bake_blueprint_exact",json!({"expectedRevision":0,"blueprint":{"graph":graph,"outputs":pins}}))["ok"],false);
 assert_eq!(call(&mut reg,"checkpoint",json!({"expectedRevision":0})),before);
}
