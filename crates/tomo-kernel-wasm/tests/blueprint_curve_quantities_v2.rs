use serde_json::{json,Value};
use tomo_kernel_wasm::evaluate_exact_blueprint_v2;
#[test]
fn native_curve_quantity_reply_keeps_methods_and_drives_geometry(){
    let vec3=|x:f64,y:f64,z:f64|json!({"kind":"Vec3","value":{"x":x,"y":y,"z":z}});
    let f=|v:f64|json!({"kind":"Float","value":v});
    let n=|id:&str,kind:&str,params:Value|json!({"id":id,"kind":kind,"position":[0,0],"params":params});
    let w=|a:&str,x:&str,b:&str,y:&str|json!({"id":format!("{a}.{x}/{b}.{y}"),"from_node":a,"from_pin":x,"to_node":b,"to_pin":y});
    let graph=json!({"version":"1","name":"Quantity-driven outline","description":"",
        "nodes":[n("line","curve.line",json!({"start":vec3(0.,0.,0.),"end":vec3(3.,4.,0.)})),n("length","curve.length",json!({})),
          n("rect","curve.rectangle",json!({"width":f(6.),"depth":f(4.)})),n("section","math.section_props_2d",json!({})),
          n("box","solid.box",json!({"depth":f(2.),"height":f(3.)}))],
        "wires":[w("line","curve","length","curve"),w("rect","curve","section","curve"),w("length","length","box","width")]});
    let request=json!({"graph":graph,"outputs":[{"node":"length","port":"curve_quantity_report","body":"length-report"},
        {"node":"section","port":"curve_quantity_report","body":"section-report"},{"node":"box","port":"geometry","body":"derived"}],"chordTolerance":0.001});
    let answer:Value=serde_json::from_str(&evaluate_exact_blueprint_v2(&request.to_string())).unwrap();
    assert_eq!(answer["ok"],true,"{answer}");assert!(answer["diagnostics"].is_null(),"{answer}");
    let views=answer["views"].as_array().unwrap();
    let get=|id:&str|&views.iter().find(|v|v["entityId"]==id).unwrap()["display"];
    let length=get("length-report");assert_eq!(length["kind"],"blueprint_curve_quantities");assert_eq!(length["status"],"ready");
    assert_eq!(length["rows"][0]["lengthM"],json!({"method":"analytic_numeric","value":5.0}));
    assert_eq!(length["rows"][0]["areaM2"],json!({"method":"not_applicable"}));
    assert_eq!(length["rows"][0]["perimeterM"],json!({"method":"not_applicable"}));
    let section=&get("section-report")["rows"][0];
    assert!((section["areaM2"]["value"].as_f64().unwrap()-24.).abs()<1e-9);
    assert!((section["perimeterM"]["value"].as_f64().unwrap()-20.).abs()<1e-9);
    assert_eq!(get("derived")["kind"],"body");assert_eq!(get("derived")["status"],"ready");
}
