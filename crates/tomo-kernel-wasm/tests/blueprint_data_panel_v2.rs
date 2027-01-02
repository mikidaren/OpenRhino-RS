use serde_json::{json,Value};
use tomo_kernel_wasm::{evaluate_exact_blueprint_v2,session_v2::{run_session_command_v2,KernelDocumentRegistryV2}};
fn n(id:&str,kind:&str,params:Value)->Value{json!({"id":id,"kind":kind,"position":[0,0],"params":params})}
fn w(a:&str,p:&str,b:&str,q:&str)->Value{json!({"id":format!("{a}{p}{b}{q}"),"from_node":a,"from_pin":p,"to_node":b,"to_pin":q})}
fn pin(node:&str,port:&str)->Value{json!({"node":node,"port":port,"body":format!("{node}:{port}")})}
fn graph(nodes:Vec<Value>,wires:Vec<Value>)->Value{json!({"version":"1","name":"Live data","description":"","nodes":nodes,"wires":wires})}
fn preview(g:&Value,pins:&Value)->Value{serde_json::from_str(&evaluate_exact_blueprint_v2(&json!({"graph":g,"outputs":pins,"chordTolerance":0.001}).to_string())).unwrap()}
fn report<'a>(r:&'a Value,who:&str)->&'a Value{
    assert_eq!(r["ok"],true,"{r}");assert!(r.get("diagnostics").is_none(),"{r}");
    let d=&r["views"].as_array().unwrap().iter().find(|v|v["entityId"]==format!("{who}:report")).unwrap()["display"];
    assert_eq!(d["kind"],"blueprint_data_panel");&d["report"]
}
fn call(reg:&mut KernelDocumentRegistryV2,op:&str,fields:Value)->Value{
    let mut q=json!({"protocolVersion":2,"documentId":"data-only","op":op});q.as_object_mut().unwrap().extend(fields.as_object().unwrap().clone());
    serde_json::from_str(&run_session_command_v2(reg,&q.to_string())).unwrap()
}
#[test]
fn live_series_panel_and_two_shared_inspectors_are_read_only_and_truncated() {
    let mut g=graph(vec![
        n("count","input.int_slider",json!({"value":{"kind":"Int","value":4}})),
        n("series","list.series",json!({"start":{"kind":"Float","value":1.5},"step":{"kind":"Float","value":0.25}})),
        n("panel","output.data_panel",json!({"user_text":{"kind":"String","value":"stale"}})),
        n("also","output.data_panel",json!({})),
    ],vec![w("count","value","series","count"),w("series","values","panel","panel"),w("series","values","also","panel")]);
    let pins=json!([pin("panel","report"),pin("also","report")]);
    let mut reg=KernelDocumentRegistryV2::default();assert_eq!(call(&mut reg,"open",json!({}))["ok"],true);
    let before=call(&mut reg,"checkpoint",json!({"expectedRevision":0}));
    for count in [4,6,140] {
        g["nodes"][0]["params"]["value"]["value"]=json!(count);
        let r=preview(&g,&pins);let d=report(&r,"panel");
        assert_eq!(d,report(&r,"also"));assert_eq!(d["valueKind"],"FloatList");
        assert_eq!(d["totalItems"],count);assert_eq!(d["totalBranches"],0);
        assert_eq!(d["truncated"],count>128);
        let items=d["rows"][0]["items"].as_array().unwrap();
        assert_eq!(items.len(),count.min(128) as usize);
        for (i,item) in items.iter().enumerate(){assert_eq!(item,&json!({"kind":"Float","value":1.5+0.25*i as f64}));}
        assert_eq!(call(&mut reg,"checkpoint",json!({"expectedRevision":0})),before);
    }
    assert_eq!(call(&mut reg,"bake_blueprint_exact",json!({"expectedRevision":0,"blueprint":{"graph":g,"outputs":pins}}))["ok"],false);
    assert_eq!(call(&mut reg,"checkpoint",json!({"expectedRevision":0})),before);
}
#[test]
fn ordered_tree_paths_empty_branch_vectors_and_points_stay_typed() {
    let g=graph(vec![
      n("tree","input.float_tree",json!({"values":{"kind":"FloatTree","value":[{"path":[8,4,9],"items":[0.25,4.]},{"path":[8,1,9],"items":[]},{"path":[8,7,9],"items":[-3.]}]}})),
      n("tree_panel","output.data_panel",json!({})),
      n("pt","math.make_vec3",json!({"x":{"kind":"Float","value":3.},"y":{"kind":"Float","value":4.},"z":{"kind":"Float","value":5.}})),
      n("point_panel","output.data_panel",json!({})),
      n("axis","vector.unit_z",json!({"factor":{"kind":"Float","value":-2.}})),
      n("axis_panel","output.data_panel",json!({})),
    ],vec![w("tree","values","tree_panel","panel"),w("pt","vec","point_panel","panel"),w("axis","vec","axis_panel","panel")]);
    let r=preview(&g,&json!([pin("tree_panel","report"),pin("point_panel","report"),pin("axis_panel","report"),pin("pt","vec")]));
    let t=report(&r,"tree_panel");assert_eq!(t["valueKind"],"FloatTree");assert_eq!(t["totalBranches"],3);assert_eq!(t["totalItems"],3);
    assert_eq!(t["rows"],json!([{"path":[8,4,9],"count":2,"items":[{"kind":"Float","value":0.25},{"kind":"Float","value":4.}]},{"path":[8,1,9],"count":0,"items":[]},{"path":[8,7,9],"count":1,"items":[{"kind":"Float","value":-3.}]}]));
    for (id,v) in [("point_panel",[3.,4.,5.]),("axis_panel",[0.,0.,-2.])]{
      let d=report(&r,id);assert_eq!(d["valueKind"],"Vec3");
      assert_eq!(d["rows"][0]["items"][0],json!({"kind":"Vec3","value":{"x":v[0],"y":v[1],"z":v[2]}}));
    }
    assert_eq!(r["views"].as_array().unwrap().iter().find(|v|v["entityId"]=="pt:vec").unwrap()["display"]["point"],json!({"x":3.,"y":4.,"z":5.}));
}
