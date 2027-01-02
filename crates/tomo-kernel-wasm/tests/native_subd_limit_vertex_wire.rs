//! Native stable cage IDs and actual smooth/flat displayed vertex positions.
use serde_json::{json,Value};
use tomo_kernel_wasm::session_v2::{run_session_command_v2,KernelDocumentRegistryV2};
fn p(x:f64,y:f64,z:f64)->Value{json!({"x":x,"y":y,"z":z})}
#[test]
fn native_display_limit_vertex_ids_are_authoritative_and_deterministic(){
    let mut reg=KernelDocumentRegistryV2::default();let mut rev=0u64;
    let mut doc="smooth-pick-native".to_owned();
    fn call(reg:&mut KernelDocumentRegistryV2,doc:&str,rev:&mut u64,op:&str,args:Value)->Value{
        let mut q=json!({"protocolVersion":2,"documentId":doc,"op":op});
        if op!="open"&&op!="stage_open"{q["expectedRevision"]=json!(*rev);}
        q.as_object_mut().unwrap().extend(args.as_object().unwrap().clone());
        let r:Value=serde_json::from_str(&run_session_command_v2(reg,&q.to_string())).unwrap();
        assert_eq!(r["ok"],true,"{q}: {r}");*rev=r["revision"].as_u64().unwrap();r["result"].clone()
    }
    call(&mut reg,&doc,&mut rev,"open",json!({}));let c=3_f64.sqrt()/2.;
    call(&mut reg,&doc,&mut rev,"execute",json!({"command":{"type":"extra_subd_op","output_prefix":"sphere",
        "op":{"op":"sphere","placement":{"origin":p(12.15,-4.23,7.75),"x_axis":p(c,0.5,0.),"y_axis":p(-0.5,c,0.),"normal":p(0.,0.,1.)},
        "radius":2.0,"segments":2,"flat":false}}}));
    let read=|reg:&mut KernelDocumentRegistryV2,doc:&str,rev:&mut u64|call(reg,doc,rev,"read",json!({"entityId":"sphere_1","chordTolerance":0.02}))["views"][0]["display"].clone();
    let smooth=read(&mut reg,&doc,&mut rev);assert_eq!(smooth["bodyClass"],"subd");assert_eq!(smooth["subdFlat"],false);
    assert_eq!(smooth["subdCage"],json!({"vertexCount":26,"faceCount":24,"edgeCount":48}));
    let xyz=|v:&Value|[v[0].as_f64().unwrap(),v[1].as_f64().unwrap(),v[2].as_f64().unwrap()];
    let gap=|a:[f64;3],b:[f64;3]|a.iter().zip(b).map(|(x,y)|(x-y).powi(2)).sum::<f64>().sqrt();
    let verify=|d:&Value,flat:bool|{
        let authored=d["topologyVertices"].as_array().unwrap();let displayed=d["subdLimitVertices"].as_array().unwrap();
        assert_eq!(authored.len(),displayed.len());
        for (i,(a,b)) in authored.iter().zip(displayed).enumerate(){
            assert_eq!(a["id"],b["id"]);
            if flat{assert!(d["positions"].as_array().unwrap().contains(&b["position"]));}else{assert_eq!(b["position"],d["positions"][i]);}
            let g=gap(xyz(&a["position"]),xyz(&b["position"]));
            if flat{assert!(g<1e-6);}else{assert!(g>0.25&&g<0.4,"{g}");}
        }
    };
    verify(&smooth,false);
    let before=call(&mut reg,&doc,&mut rev,"checkpoint",json!({}))["archive"].clone();let initial_rev=rev;
    assert_eq!(read(&mut reg,&doc,&mut rev),smooth);
    assert_eq!(rev,initial_rev);assert_eq!(call(&mut reg,&doc,&mut rev,"checkpoint",json!({}))["archive"],before);
    call(&mut reg,&doc,&mut rev,"execute",json!({"command":{"type":"extra_subd_op","output_prefix":"flat","op":{"op":"display","sources":["sphere_1"],"flat":true}}}));
    let flat=read(&mut reg,&doc,&mut rev);verify(&flat,true);
    assert_eq!(flat["topologyVertices"],smooth["topologyVertices"]);assert_eq!(flat["subdCage"],smooth["subdCage"]);
    call(&mut reg,&doc,&mut rev,"execute",json!({"command":{"type":"undo"}}));assert_eq!(read(&mut reg,&doc,&mut rev),smooth);
    call(&mut reg,&doc,&mut rev,"execute",json!({"command":{"type":"redo"}}));assert_eq!(read(&mut reg,&doc,&mut rev),flat);
    let archive=call(&mut reg,&doc,&mut rev,"checkpoint",json!({}))["archive"].clone();let expected_rev=rev;
    doc="smooth-pick-native-cold".to_owned();call(&mut reg,&doc,&mut rev,"stage_open",json!({"archive":archive}));assert_eq!(rev,expected_rev);
    assert_eq!(read(&mut reg,&doc,&mut rev),flat);assert_eq!(call(&mut reg,&doc,&mut rev,"checkpoint",json!({}))["archive"],archive);
}
