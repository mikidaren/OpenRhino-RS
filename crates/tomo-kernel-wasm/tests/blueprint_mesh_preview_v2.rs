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

#[test]
fn protocol_reports_real_same_preview_solver_metrics_without_bake_or_second_solve() {
    let points = json!([
        {"x":-3.,"y":0.,"z":4.}, {"x":0.,"y":0.,"z":5.}, {"x":3.,"y":0.,"z":4.}
    ]);
    let faces = json!([{"path":[0],"items":[0.,1.,2.]}]);
    let mut graph = json!({"version":"1","name":"Cabled canopy","description":"","nodes":[
        {"id":"anchor","kind":"physics.anchor","position":[0,0],"params":{"indices":{"kind":"FloatList","value":[0.,2.]}}},
        {"id":"springs","kind":"physics.spring","position":[0,0],"params":{"a":{"kind":"FloatList","value":[0.,1.]},"b":{"kind":"FloatList","value":[1.,2.]},"rest_lengths":{"kind":"FloatList","value":[2.]},"stiffness":{"kind":"Float","value":8.}}},
        {"id":"load","kind":"physics.load","position":[0,0],"params":{"indices":{"kind":"FloatList","value":[1.]},"force":{"kind":"Vec3","value":{"x":0.,"y":0.,"z":-2.}}}},
        {"id":"merge","kind":"physics.merge_goals","position":[0,0],"params":{}},
        {"id":"solve","kind":"physics.solve","position":[0,0],"params":{"points":{"kind":"Vec3List","value":points}}},
        {"id":"mesh","kind":"physics.mesh_display","position":[0,0],"params":{"faces":{"kind":"FloatTree","value":faces}}},
        {"id":"line","kind":"curve.line","position":[0,0],"params":{"start":{"kind":"Vec3","value":{"x":0.,"y":0.,"z":0.}},"end":{"kind":"Vec3","value":{"x":1.,"y":0.,"z":0.}}}}
    ],"wires":[
        {"id":"a","from_node":"anchor","from_pin":"goals","to_node":"merge","to_pin":"a"},
        {"id":"b","from_node":"springs","from_pin":"goals","to_node":"merge","to_pin":"b"},
        {"id":"c","from_node":"load","from_pin":"goals","to_node":"merge","to_pin":"c"},
        {"id":"g","from_node":"merge","from_pin":"goals","to_node":"solve","to_pin":"goals"},
        {"id":"p","from_node":"solve","from_pin":"points","to_node":"mesh","to_pin":"points"}
    ]});
    let pins=json!([
        {"node":"mesh","port":"display","body":"mesh-preview"},
        {"node":"solve","port":"points","body":"point-preview"}
    ]);
    let evaluate = |graph: &Value, outputs: &Value| -> Value {
        serde_json::from_str(&evaluate_exact_blueprint_v2(&json!({"graph":graph,"outputs":outputs,"chordTolerance":0.001}).to_string())).unwrap()
    };
    for n in [0, 1, 1200] {
        graph["nodes"][4]["params"]["max_iterations"] = json!({"kind":"Int","value":n});
        let response=evaluate(&graph,&pins);
        assert_eq!(response["ok"],true,"{response}");
        assert!(response.get("diagnostics").is_none(),"{response}");
        assert_eq!(response["views"].as_array().unwrap().len(),2);
        let mesh=&response["views"][0]["display"];
        let points=&response["views"][1]["display"];
        assert_eq!(mesh["kind"],"blueprint_mesh");
        assert_eq!(points["kind"],"blueprint_points");
        assert_eq!(mesh["points"],points["points"]);
        let reports=response["physicsReports"].as_array().unwrap();
        assert_eq!(reports.len(),1);
        let report=&reports[0];
        assert_eq!(report["node"],"solve");
        let metrics=&report["metrics"];
        assert_eq!(metrics["particleCount"],3);
        if n<2 {
            assert_eq!(report["status"],"iteration_limit");
            assert_eq!(metrics["iterations"],n);
            assert!(metrics["maxFreeForce"].as_f64().unwrap()>1e-6);
        } else {
            assert_eq!(report["status"],"equilibrium");
            assert!(metrics["iterations"].as_u64().unwrap()>1);
            assert!(metrics["maxFreeForce"].as_f64().unwrap()<=1e-6);
            assert!(metrics["maxDistanceError"].as_f64().unwrap()>0.);
        }
        assert_eq!(evaluate(&graph,&json!([pins[0].clone()]))["physicsReports"],response["physicsReports"]);
        println!("preview budget {n}: {report}");
    }
    graph["nodes"][4]["params"]["force_tolerance"]=json!({"kind":"Float","value":0.});
    let invalid=evaluate(&graph,&pins);
    assert_eq!(invalid["ok"],true);
    assert_eq!(invalid["views"].as_array().unwrap().len(),0);
    assert_eq!(invalid["diagnostics"].as_array().unwrap().len(),2);
    assert_eq!(invalid["physicsReports"],json!([{"node":"solve","status":"invalid"}]));
    let unrelated=evaluate(&graph,&json!([{"node":"line","port":"curve","body":"line-preview"}]));
    assert_eq!(unrelated["ok"],true);
    assert_eq!(unrelated["views"].as_array().unwrap().len(),1);
    assert!(unrelated.get("physicsReports").is_none());
}
