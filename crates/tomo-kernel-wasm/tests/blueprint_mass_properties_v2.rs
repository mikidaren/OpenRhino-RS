use serde_json::{json,Value};
use tomo_kernel_wasm::{evaluate_exact_blueprint_v2,session_v2::{run_session_command_v2,KernelDocumentRegistryV2}};
fn graph(height:f64)->Value {
    let node=|id:&str,kind:&str,params:Value|json!({"id":id,"kind":kind,"position":[0,0],"params":params});
    let float=|v:f64|json!({"kind":"Float","value":v});
    let wire=|a:&str,ap:&str,b:&str,bp:&str|json!({"id":format!("{a}.{ap}/{b}.{bp}"),"from_node":a,"from_pin":ap,"to_node":b,"to_pin":bp});
    json!({"version":"1","name":"mass props","description":"",
        "nodes":[node("box","solid.box",json!({"width":float(2.),"depth":float(3.),"height":float(height)})),
            node("q","math.brep_mass_props",json!({"density":float(2400.)})),
            node("div","math.div",json!({"b":float(6.)})),
            node("derived","solid.box",json!({"depth":float(2.),"height":float(3.)}))],
        "wires":[wire("box","geometry","q","geometry"),wire("q","volume","div","a"),wire("div","result","derived","width")]})
}
#[test]
fn actual_native_preview_report_and_geometry_drive_no_document_writes(){
    let mut registry=KernelDocumentRegistryV2::default();
    let document="mass-properties-no-writes";
    let opened:Value=serde_json::from_str(&run_session_command_v2(&mut registry,&json!({"protocolVersion":2,"documentId":document,"op":"open"}).to_string())).unwrap();
    assert_eq!(opened["ok"],true,"{opened}");
    for (h,vol,area) in [(4.,24.,52.),(5.,30.,62.)] {
        let request=json!({"graph":graph(h),"outputs":[{"node":"q","port":"quantity_report","body":"quantity"},{"node":"derived","port":"geometry","body":"driven"},{"node":"q","port":"centroid","body":"center"}],"chordTolerance":0.001});
        let answer:Value=serde_json::from_str(&evaluate_exact_blueprint_v2(&request.to_string())).unwrap();
        assert_eq!(answer["ok"],true,"{answer}");assert!(answer["diagnostics"].is_null(),"{answer}");
        let views=answer["views"].as_array().unwrap();
        let report=&views.iter().find(|v|v["entityId"]=="quantity").unwrap()["display"];
        assert_eq!(report["kind"],"blueprint_mass_properties");assert_eq!(report["status"],"ready");
        let row=&report["rows"][0];assert_eq!(row["volumeM3"]["method"],"analytic_numeric");
        assert!((row["volumeM3"]["value"].as_f64().unwrap()-vol).abs()<1e-9);
        assert!((row["areaM2"]["value"].as_f64().unwrap()-area).abs()<1e-9);
        assert!((row["massKg"]["value"].as_f64().unwrap()-vol*2400.).abs()<1e-7);
        assert_eq!(row["densityKgM3"],2400.);
        let driven=&views.iter().find(|v|v["entityId"]=="driven").unwrap()["display"];
        assert_eq!(driven["kind"],"body");assert_eq!(driven["status"],"ready");
        let center=&views.iter().find(|v|v["entityId"]=="center").unwrap()["display"];
        assert_eq!(center["kind"],"point");assert_eq!(center["status"],"ready");
    }
    let refused:Value=serde_json::from_str(&run_session_command_v2(&mut registry,&json!({"protocolVersion":2,"documentId":document,"op":"bake_blueprint_exact","expectedRevision":0,"blueprint":{"graph":graph(4.),"outputs":[{"node":"q","port":"quantity_report","body":"not-a-body"}]}}).to_string())).unwrap();
    assert_eq!(refused["ok"],false,"quantity report is not Bake geometry: {refused}");
    let after:Value=serde_json::from_str(&run_session_command_v2(&mut registry,&json!({"protocolVersion":2,"documentId":document,"op":"inspect_mass_properties","expectedRevision":0}).to_string())).unwrap();
    assert_eq!(after["ok"],true,"{after}");assert_eq!(after["result"]["report"]["rootCount"],0);
}
