use serde_json::{json,Value};
use tomo_kernel_wasm::{evaluate_exact_blueprint_v2,session_v2::{run_session_command_v2,KernelDocumentRegistryV2}};
use tomo_nurbs::brep::v2::{BrepBodyV2,ShellKind,Surface3D,measure::volume_centroid};
fn send(host:&mut KernelDocumentRegistryV2,doc:&str,op:&str,fields:Value)->Value{
    let mut q=json!({"protocolVersion":2,"documentId":doc,"op":op});
    q.as_object_mut().unwrap().extend(fields.as_object().unwrap().clone());
    serde_json::from_str(&run_session_command_v2(host,&q.to_string())).unwrap()
}
fn ok(v:Value)->Value{assert_eq!(v["ok"],true,"{v}");v}
fn node(id:&str,kind:&str,params:Value)->Value{json!({"id":id,"kind":kind,"position":[0,0],"params":params})}
fn float(value:f64)->Value{json!({"kind":"Float","value":value})}
fn rect(id:&str,width:f64,depth:f64,z:f64)->Value{
    node(id,"curve.rectangle",json!({"width":float(width),"depth":float(depth),"center":{"kind":"Vec3","value":{"x":0.15,"y":0.23,"z":z}}}))
}
fn w(src:&str,pin:&str)->Value{json!({"id":src,"from_node":src,"from_pin":"curve","to_node":"loft","to_pin":pin})}
#[test]
fn exact_native_loft_bakes_once_with_matching_preview_and_cold_history(){
    let graph=json!({"version":"1","name":"three stations","description":"","nodes":[
        rect("bottom",6.,4.,0.),rect("middle",4.,3.,3.),rect("top",5.,2.,8.),
        node("loft","solid.loft_sections",json!({"cap":{"kind":"Bool","value":true}})),
    ],"wires":[w("bottom","a"),w("middle","b"),w("top","d")]});
    verify_loft_protocol(graph,3,3.*(24.+12.+4.*5.*3.5)/6.+5.*(12.+10.+4.*4.5*2.5)/6.);
}
#[test]
fn independently_tilted_native_loft_preview_bake_and_cold_history(){
    let rings=[
        [[0.,0.,0.],[6.,0.,0.],[6.,4.,0.],[0.,4.,0.]],
        [[0.5,0.25,3.],[4.5,0.25,3.6],[4.5,3.25,3.3],[0.5,3.25,2.7]],
        [[-0.2,0.6,7.],[2.8,1.2,6.7],[2.3,3.7,7.5],[-0.7,3.1,7.8]],
    ];
    let mut nodes=Vec::new();let mut wires=Vec::new();
    for (i,ring) in rings.iter().enumerate(){
        let p=format!("p{i}");let crv=format!("c{i}");
        let axis=|j|json!({"kind":"FloatList","value":ring.iter().map(|q|q[j]).collect::<Vec<_>>()});
        nodes.extend([node(&p,"list.make_vec3",json!({"xs":axis(0),"ys":axis(1),"zs":axis(2)})),
            node(&crv,"list.polyline_from_points",json!({"closed":{"kind":"Bool","value":true}}))]);
        wires.extend([json!({"id":p,"from_node":p,"from_pin":"points","to_node":crv,"to_pin":"points"}),w(&crv,["a","b","d"][i])]);
    }
    nodes.push(node("loft","solid.loft_sections",json!({"cap":{"kind":"Bool","value":true}})));
    verify_loft_protocol(json!({"version":"1","name":"independently tilted stations","description":"","nodes":nodes,"wires":wires}),3,96.169);
}
#[test]
fn six_closed_station_list_bakes_real_non_affine_native_solid_and_reopens(){
    let mut nodes=vec![node("list","list.collect_curves",json!({}))];
    let mut wires=Vec::new();
    for i in 0..6 {
        let sign=if i%2==0{1.}else{-1.};
        let n=i as f64;
        let o=tomo_geom::Vec3::new(0.15+0.2*n,0.23+0.1*sign,3.*n);
        let u=tomo_geom::Vec3::new(6.-0.2*n,0.1*n,0.15*n);
        let v=tomo_geom::Vec3::new(-0.05*n,4.+0.05*n,0.15*sign);
        let points=[o,o+u,o+u*(1.+0.18*sign)+v*(1.-0.24*sign),o+v];
        let input=format!("point{i}");let ring=format!("ring{i}");
        let axis=|a:fn(tomo_geom::Vec3)->f64|json!({"kind":"FloatList","value":points.iter().copied().map(a).collect::<Vec<_>>()});
        nodes.push(node(&input,"list.make_vec3",json!({"xs":axis(|p|p.x),"ys":axis(|p|p.y),"zs":axis(|p|p.z)})));
        nodes.push(node(&ring,"list.polyline_from_points",json!({"closed":{"kind":"Bool","value":true}})));
        wires.push(json!({"id":input,"from_node":input,"from_pin":"points","to_node":ring,"to_pin":"points"}));
        wires.push(json!({"id":ring,"from_node":ring,"from_pin":"curve","to_node":"list","to_pin":format!("c{i}")}));
    }
    nodes.push(node("loft","solid.loft_sections",json!({"cap":{"kind":"Bool","value":true}})));
    wires.push(json!({"id":"sections","from_node":"list","from_pin":"curves","to_node":"loft","to_pin":"sections"}));
    verify_loft_protocol(json!({"version":"1","name":"six non-affine tilted stations","description":"","nodes":nodes,"wires":wires}),6,345.2183484);
}

fn verify_loft_protocol(graph:Value,stations:usize,expected:f64){
    let selected=json!([{"body":"loft","node":"loft","port":"geometry"}]);
    let request=json!({"graph":graph,"outputs":selected,"chordTolerance":0.001});
    let preview:Value=serde_json::from_str(&evaluate_exact_blueprint_v2(&request.to_string())).unwrap();
    assert_eq!(preview["ok"],true,"{preview}");
    assert!(preview.get("diagnostics").is_none_or(|d|d.as_array().is_some_and(Vec::is_empty)),"{preview}");
    let views=&preview["views"];
    assert_eq!(views.as_array().unwrap().len(),1);
    let display=&views[0]["display"];
    assert_eq!(display["status"],"ready");
    assert!(display["indices"].as_array().is_some_and(|x|!x.is_empty()));
    let mut host=KernelDocumentRegistryV2::default();
    ok(send(&mut host,"original","open",json!({})));
    let read=|rev|json!({"expectedRevision":rev,"chordTolerance":0.001});
    let before=ok(send(&mut host,"original","read",read(0)));
    assert_eq!(before["result"]["views"],json!([]));
    let bake=json!({"graph":graph,"outputs":selected});
    assert_eq!(ok(send(&mut host,"original","bake_blueprint_exact",json!({"expectedRevision":0,"blueprint":bake})))["revision"],1);
    let visible=ok(send(&mut host,"original","read",read(1)));
    assert_eq!(visible["result"]["undoDepth"],1);
    assert_eq!(visible["result"]["views"],*views);
    let quantities=ok(send(&mut host,"original","inspect_mass_properties",json!({"expectedRevision":1})));
    let report=&quantities["result"]["report"];
    assert_eq!(report["leafCount"],1);
    let volume=report["totals"]["volumeM3"]["value"].as_f64().expect("certified production volume");
    assert!((volume-expected).abs()<1e-8,"{volume} != {expected}");

    let checkpoint=|host:&mut KernelDocumentRegistryV2,doc:&str,rev|ok(send(host,doc,"checkpoint",json!({"expectedRevision":rev})))["result"]["archive"].clone();
    let first=checkpoint(&mut host,"original",1);
    let archive:Value=serde_json::from_str(first.as_str().unwrap()).unwrap();
    let body:BrepBodyV2=serde_json::from_str(archive["snapshots"][0]["archive"].as_str().unwrap()).unwrap();
    assert_eq!(body.shells[0].kind,ShellKind::Outer);
    assert_eq!((body.vertices.len(),body.edges.len(),body.faces.len()),(4*stations,8*stations-4,4*stations-2));
    assert_eq!(body.faces.iter().filter(|f|matches!(f.surface,Surface3D::Plane{..})).count(),2);
    assert!(body.coedges.iter().all(|c|c.twin.is_some()));
    let v=volume_centroid(&body,1e-9).unwrap().volume;
    assert!((v-expected).abs()<1e-8,"{v} != {expected}");
    assert_eq!(ok(send(&mut host,"original","execute",json!({"expectedRevision":1,"command":{"type":"undo"}})))["revision"],2);
    assert_eq!(ok(send(&mut host,"original","read",read(2)))["result"]["views"],json!([]));
    let undone=checkpoint(&mut host,"original",2);
    assert_eq!(ok(send(&mut host,"cold","stage_open",json!({"archive":undone})))["revision"],2);
    assert_eq!(ok(send(&mut host,"cold","execute",json!({"expectedRevision":2,"command":{"type":"redo"}})))["revision"],3);
    assert_eq!(ok(send(&mut host,"cold","read",read(3)))["result"]["views"],*views);
    let cold=checkpoint(&mut host,"cold",3);
    let reopened:Value=serde_json::from_str(cold.as_str().unwrap()).unwrap();
    assert_eq!(reopened["snapshots"][0]["archive"],archive["snapshots"][0]["archive"]);
}
