//! Native editable SubD face duplication, not a copied display patch.
use serde_json::{json,Value};
use tomo_kernel_wasm::session_v2::{run_session_command_v2,KernelDocumentRegistryV2};
fn p(x:f64,y:f64,z:f64)->Value{json!({"x":x,"y":y,"z":z})}
struct Host{r:KernelDocumentRegistryV2,doc:String,rev:u64}
impl Host{
    fn new()->Self{Self{r:KernelDocumentRegistryV2::default(),doc:"subd-copy-native".into(),rev:0}}
    fn call(&mut self,op:&str,args:Value)->Value{
        let mut q=json!({"protocolVersion":2,"documentId":self.doc,"op":op});
        if op!="open"&&op!="stage_open"{q["expectedRevision"]=json!(self.rev);}
        q.as_object_mut().unwrap().extend(args.as_object().unwrap().clone());
        let r:Value=serde_json::from_str(&run_session_command_v2(&mut self.r,&q.to_string())).unwrap();
        assert_eq!(r["ok"],true,"{q}: {r}");self.rev=r["revision"].as_u64().unwrap();r["result"].clone()
    }
    fn exec(&mut self,c:Value)->Value{self.call("execute",json!({"command":c}))}
    fn archive(&mut self)->String{self.call("checkpoint",json!({}))["archive"].as_str().unwrap().into()}
    fn read(&mut self,id:&str)->Value{self.call("read",json!({"entityId":id,"chordTolerance":0.02}))["views"][0]["display"].clone()}
}
fn bodies(archive:&str)->Vec<Value>{
    let all:Value=serde_json::from_str(archive).unwrap();
    all["current"].as_array().unwrap().iter().filter_map(|i|{
        let s=&all["snapshots"][i.as_u64().unwrap() as usize];
        (s["kind"]=="body").then(||serde_json::from_str(s["archive"].as_str().unwrap()).unwrap())
    }).collect()
}
fn body(archive:&str,id:&str)->Value{bodies(archive).into_iter().find(|b|b["id"]==id).unwrap()}
fn ring(body:&Value,face:&str)->Vec<usize>{
    let f=body["faces"].as_array().unwrap().iter().find(|f|f["id"]==face).unwrap();
    let ring=body["loops"].as_array().unwrap().iter().find(|l|l["id"]==f["outer_loop"]).unwrap();
    let vs=body["vertices"].as_array().unwrap();
    ring["coedges"].as_array().unwrap().iter().map(|cid|{
        let c=body["coedges"].as_array().unwrap().iter().find(|c|c["id"]==*cid).unwrap();
        let e=body["edges"].as_array().unwrap().iter().find(|e|e["id"]==c["edge"]).unwrap();
        let id=if c["orientation"]=="forward"{&e["start"]}else{&e["end"]};
        vs.iter().position(|v|v["id"]==*id).unwrap()
    }).collect()
}
#[test]
fn native_sharp_and_smooth_face_copies_keep_real_control_geometry_and_crease_weights(){
    for (kind,op) in [
        ("sharp",json!({"op":"box","width":2.2,"depth":1.7,"height":3.1,"x_count":1,"y_count":1,"z_count":1,"flat":false})),
        ("smooth",json!({"op":"sphere","radius":1.4,"segments":2,"flat":false}))
    ]{
        let mut h=Host::new();h.call("open",json!({}));let mut op=op;let c=3_f64.sqrt()/2.;
        op["placement"]=json!({"origin":p(12.15,-4.23,7.75),"x_axis":p(c,0.5,0.),"y_axis":p(-0.5,c,0.),"normal":p(0.,0.,1.)});
        h.exec(json!({"type":"extra_subd_op","output_prefix":"source","op":op}));
        let d=h.read("source_1");assert_eq!(d["bodyClass"],"subd");let face=d["triangleFaceIds"][0].as_str().unwrap().to_owned();
        let before=h.archive();let source=body(&before,"source_1");let indices=ring(&source,&face);
        assert_eq!(indices.len(),4);
        let expected:Vec<Value>=indices.iter().map(|&i|source["vertices"][i]["position"].clone()).collect();
        let source_crease=source["schema"]["tomo.subd/1"]["creases"].as_array().unwrap();
        let mut weights=Vec::new();
        for i in 0..4{
            let j=(i+1)%4;let (a,b)=(indices[i].min(indices[j]),indices[i].max(indices[j]));
            if let Some(w)=source_crease.iter().find(|e|e["a"]==a&&e["b"]==b){
                weights.push(json!({"a":i.min(j),"b":i.max(j),"sharpness":w["sharpness"]}));
            }
        }
        weights.sort_by_key(|w|(w["a"].as_u64().unwrap(),w["b"].as_u64().unwrap()));
        let change=json!({"type":"extract_subobject","source":{"kind":"face","body":"source_1","face":face},"output_id":"face-copy","world_displacement":p(0.37,-0.15,0.23)});
        let revision=h.rev;let preview=h.exec(json!({"type":"preview","owner":"copy-proof","base_revision":revision,"edit":change}));
        let lease=preview["reply"]["output"]["lease"].clone();
        let ghost=h.call("read",json!({"previewLease":lease,"entityIds":["face-copy"],"chordTolerance":0.02}))["views"][0]["display"].clone();
        assert_eq!(ghost["bodyClass"],"subd");assert_eq!(ghost["openShell"],true);
        assert_eq!(ghost["subdCage"],json!({"vertexCount":4,"faceCount":1,"edgeCount":4}));
        assert_eq!(h.rev,revision);assert_eq!(h.archive(),before);
        h.exec(json!({"type":"commit_preview","lease":lease}));assert_eq!(h.rev,revision+1);
        assert_eq!(h.read("face-copy"),ghost);
        let after=h.archive();assert_eq!(body(&after,"source_1"),source);
        let copy=body(&after,"face-copy");
        assert_eq!(copy["schema"]["tomo.subd/1"]["mode"],source["schema"]["tomo.subd/1"]["mode"]);
        assert_eq!(copy["schema"]["tomo.subd/1"]["creases"],json!(weights));
        assert_eq!(copy["vertices"].as_array().unwrap().iter().map(|v|v["position"].clone()).collect::<Vec<_>>(),expected);
        for (axis,delta) in [("x",0.37),("y",-0.15),("z",0.23)]{
            assert!((copy["placement"]["origin"][axis].as_f64().unwrap()-source["placement"]["origin"][axis].as_f64().unwrap()-delta).abs()<1e-12);
        }
        assert!(copy["vertices"].as_array().unwrap().iter().all(|v|v["id"].as_str().unwrap().starts_with("face-copy:subd-")));
        // Edge and vertex copy remain actual control edge/point entities.
        let edge=d["topologyEdgeSnaps"][0]["id"].clone();let vertex=d["topologyVertices"][0]["id"].clone();
        for (out,target,tag) in [
            ("edge-copy",json!({"kind":"edge","body":"source_1","edge":edge}),"curve"),
            ("vertex-copy",json!({"kind":"vertex","body":"source_1","vertex":vertex}),"point")
        ]{
            h.exec(json!({"type":"extract_subobject","source":target,"output_id":out,"world_displacement":p(0.37,-0.15,0.23)}));
            assert_eq!(h.read(out)["kind"],tag);
        }
        // Transformed face copy uses the same native SubD body, not a surface
        // class downgrade. A rotated copy is one atomic transaction.
        h.exec(json!({"type":"copy_transform_subobject","source":{"kind":"face","body":"source_1","face":face},
            "output_id":"turned-copy","transform":{"kind":"rotate_angle","world_pivot":p(11.,-5.,7.),"world_axis":p(0.,0.,1.),"radians":0.25}}));
        let turned=h.read("turned-copy");assert_eq!(turned["bodyClass"],"subd");
        assert_eq!(turned["subdCage"],ghost["subdCage"]);assert_eq!(h.read("source_1"),d);
        h.exec(json!({"type":"undo"}));h.exec(json!({"type":"redo"}));assert_eq!(h.read("turned-copy"),turned);
        let final_archive=h.archive();let final_rev=h.rev;h.doc=format!("cold-{kind}");
        h.call("stage_open",json!({"archive":final_archive}));assert_eq!(h.rev,final_rev);
        assert_eq!(h.archive(),final_archive);assert_eq!(h.read("face-copy"),ghost);assert_eq!(h.read("source_1"),d);
    }
}
