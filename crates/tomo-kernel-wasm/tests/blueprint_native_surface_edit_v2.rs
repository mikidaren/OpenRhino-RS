use serde_json::{json,Value};
use tomo_kernel_wasm::{evaluate_exact_blueprint_v2,session_v2::{run_session_command_v2,KernelDocumentRegistryV2}};

fn dispatch(host:&mut KernelDocumentRegistryV2,doc:&str,op:&str,fields:Value)->Value{
    let mut q=json!({"protocolVersion":2,"documentId":doc,"op":op});
    q.as_object_mut().unwrap().extend(fields.as_object().unwrap().clone());
    let r:Value=serde_json::from_str(&run_session_command_v2(host,&q.to_string())).unwrap();
    assert_eq!(r["ok"],true,"{r}");r
}
fn archive(host:&mut KernelDocumentRegistryV2,doc:&str,rev:u64)->Value{
    dispatch(host,doc,"checkpoint",json!({"expectedRevision":rev}))["result"]["archive"].clone()
}
fn read(host:&mut KernelDocumentRegistryV2,doc:&str,rev:u64)->Value{
    dispatch(host,doc,"read",json!({"expectedRevision":rev,"chordTolerance":0.01}))["result"]["views"].clone()
}
fn exercise(graph:Value,outputs:Value,expected_open:&[bool]){
    let mut h=KernelDocumentRegistryV2::default();dispatch(&mut h,"source","open",json!({}));
    let blank=archive(&mut h,"source",0);
    let input=json!({"graph":graph,"outputs":outputs});
    let mut req=input.clone();req["chordTolerance"]=json!(0.01);
    let preview:Value=serde_json::from_str(&evaluate_exact_blueprint_v2(&req.to_string())).unwrap();
    assert_eq!(preview["ok"],true,"{preview}");
    assert!(preview["diagnostics"].is_null(),"{preview}");
    let views=preview["views"].as_array().unwrap();assert_eq!(views.len(),expected_open.len());
    for (view,open) in views.iter().zip(expected_open){
        assert_eq!(view["display"]["kind"],"body");
        assert_eq!(view["display"]["status"],"ready","{view}");
        assert_eq!(view["display"]["openShell"],*open);
        assert!(!view["display"]["positions"].as_array().unwrap().is_empty());
    }
    assert_eq!(archive(&mut h,"source",0),blank);
    assert_eq!(dispatch(&mut h,"source","bake_blueprint_exact",json!({"expectedRevision":0,"blueprint":input}))["revision"],1);
    let published=read(&mut h,"source",1);
    for view in views{
        let live=published.as_array().unwrap().iter().find(|r|r["entityId"]==view["entityId"]).unwrap();
        assert_eq!(view["display"],live["display"]);
    }
    dispatch(&mut h,"source","execute",json!({"expectedRevision":1,"command":{"type":"undo"}}));
    assert_eq!(read(&mut h,"source",2),json!([]));
    let saved=archive(&mut h,"source",2);
    assert_eq!(dispatch(&mut h,"cold","stage_open",json!({"archive":saved}))["revision"],2);
    dispatch(&mut h,"cold","execute",json!({"expectedRevision":2,"command":{"type":"redo"}}));
    assert_eq!(read(&mut h,"cold",3),published);
}
#[test]
fn curved_weighted_uv_line_and_circle_preview_bake_cold_redo(){
    for raw in [include_str!("../../tomo-blueprint/tests/fixtures/weighted-roof-uv-line.orbp"),
        include_str!("../../tomo-blueprint/tests/fixtures/weighted-roof-uv-circle.orbp")] {
        exercise(serde_json::from_str(raw).unwrap(),json!([{"node":"trim","port":"geometry","body":"curved-trim"}]),&[true]);
    }
}
fn node(id:&str,kind:&str,params:Value)->Value{json!({"id":id,"kind":kind,"position":[0,0],"params":params})}
fn wire(a:&str,p:&str,b:&str,q:&str)->Value{json!({"id":format!("{a}-{p}-{b}-{q}"),"from_node":a,"from_pin":p,"to_node":b,"to_pin":q})}
fn polygon(id:&str,lo:[f64;2],hi:[f64;2])->Value{
    let (s,c)=30_f64.to_radians().sin_cos();
    let points=[[lo[0],lo[1]],[hi[0],lo[1]],[hi[0],hi[1]],[lo[0],hi[1]]].map(|[x,y]|[0.15+x,0.23+c*y,0.75+s*y]);
    node(id,"curve.polyline",json!({"points_json":{"kind":"String","value":serde_json::to_string(&points).unwrap()},"closed":{"kind":"Bool","value":true}}))
}
#[test]
fn tilted_trim_and_thickness_preview_bake_cold_redo(){
    for t in [0.5,-0.5] {
        let g=json!({"version":"1","name":"Tilted surface edit","description":"",
          "nodes":[polygon("stock-rim",[-1.,-1.],[5.,4.]),polygon("rim",[0.,0.],[4.,3.]),polygon("hole",[1.,1.],[2.,2.]),
            node("stock","nurbs.planar_trimmed",json!({})),node("trim","nurbs.trim_srf",json!({})),
            node("thick","nurbs.offset_shell",json!({"thickness":{"kind":"Float","value":t}}))],
          "wires":[wire("stock-rim","curve","stock","outer_curve"),wire("stock","brep","trim","surface"),
            wire("rim","curve","trim","outer_curve"),wire("hole","curve","trim","holes"),wire("trim","geometry","thick","brep")]});
        exercise(g,json!([{"node":"trim","port":"geometry","body":"cut-sheet"},{"node":"thick","port":"geometry","body":"thick-solid"}]),&[true,false]);
    }
}
#[test]
fn native_catalog_exposes_each_ownership_port(){
    let p:Value=serde_json::from_str(&tomo_kernel_wasm::exact_blueprint_body_ports_v2()).unwrap();
    for id in ["nurbs.trim_srf","nurbs.offset_shell"]{assert!(p[id].as_array().unwrap().contains(&json!("brep")));assert!(p[id].as_array().unwrap().contains(&json!("geometry")));}
    assert_eq!(p["nurbs.split_surfaces"],json!(["patch_low","patch_high","plane_low","plane_high"]));
}

#[test]
fn axial_revolve_and_radial_thickness_preview_bake_cold_redo() {
    let point = |z| json!({"kind":"Vec3","value":{"x":5,"y":0,"z":z}});
    for (kind, t) in [("solid.revolve", 0.2), ("nurbs.revolve", -0.2)] {
        let g = json!({
            "version":"1","name":"Cylindrical sheet thickness","description":"",
            "nodes":[
                node("meridian","curve.line",json!({"start":point(3),"end":point(0)})),
                node("sheet",kind,json!({"angle_deg":{"kind":"Float","value":90}})),
                node("solid","nurbs.offset_shell",json!({"thickness":{"kind":"Float","value":t}}))
            ],
            "wires":[wire("meridian","curve","sheet","curve"),wire("sheet","geometry","solid","brep")]
        });
        exercise(g, json!([
            {"node":"sheet","port":"geometry","body":"source-sheet"},
            {"node":"solid","port":"geometry","body":"thick-solid"}
        ]), &[true, false]);
    }
}

#[test]
fn analytic_revolution_source_and_thick_shell_inspector_area_agree() {
    for (radius,t,source_area,solid_area) in [
        (5.,0.2,23.561944901923447,50.460172808287965),
        (5.,-0.2,23.561944901923447,52.47079210658543),
        (4.,0.2,22.352823598041226,47.7959063227089),
        (4.,-0.2,22.352823598041226,49.80007697405233),
    ] {
        let point=|r,z|json!({"kind":"Vec3","value":{"x":r,"y":0,"z":z}});
        let graph=json!({"version":"1","name":"analytic area authority","description":"","nodes":[
            node("meridian","curve.line",json!({"start":point(5.,3.),"end":point(radius,0.)})),
            node("sheet","nurbs.revolve",json!({"angle_deg":{"kind":"Float","value":90}})),
            node("solid","nurbs.offset_shell",json!({"thickness":{"kind":"Float","value":t}}))],
            "wires":[wire("meridian","curve","sheet","curve"),wire("sheet","geometry","solid","brep")]});
        let mut h=KernelDocumentRegistryV2::default();dispatch(&mut h,"area","open",json!({}));
        let outputs=json!([{"node":"sheet","port":"geometry","body":"source-sheet"},{"node":"solid","port":"geometry","body":"solid"}]);
        dispatch(&mut h,"area","bake_blueprint_exact",json!({"expectedRevision":0,"blueprint":{"graph":graph,"outputs":outputs}}));
        let report=dispatch(&mut h,"area","inspect_mass_properties",json!({"expectedRevision":1}))["result"]["report"].clone();
        assert_eq!(report["rootCount"],2);assert_eq!(report["coverage"]["areaM2"]["available"],2,"{report}");
        let q=&report["totals"]["areaM2"];let expected=source_area+solid_area;
        if let Some(value)=q["value"].as_f64(){assert!((value-expected).abs()<1e-8,"{q}");}
        else{assert!(q["lower"].as_f64().unwrap()<=expected+1e-10&&q["upper"].as_f64().unwrap()>=expected-1e-10,"{q}");assert!(q["upper"].as_f64().unwrap()-q["lower"].as_f64().unwrap()<1e-8);}
    }
}
