//! Native registry witness for mixed authored control-net editing, display,
//! atomic history and checkpoint. Replay the same requests through WASM.
use serde_json::{json, Value};
use tomo_kernel_wasm::session_v2::{run_session_command_v2, KernelDocumentRegistryV2};

fn p(x:f64,y:f64,z:f64)->Value { json!({"x":x,"y":y,"z":z}) }
struct Host { registry:KernelDocumentRegistryV2, document:String, revision:u64 }
impl Host {
    fn new(document:&str)->Self { Self{registry:KernelDocumentRegistryV2::default(),document:document.into(),revision:0} }
    fn call(&mut self,op:&str,data:Value)->Value {
        let mut q=json!({"protocolVersion":2,"documentId":self.document,"op":op});
        if op!="open" && op!="stage_open" {q["expectedRevision"]=json!(self.revision);}
        q.as_object_mut().unwrap().extend(data.as_object().unwrap().clone());
        let input=q.to_string();
        let raw=run_session_command_v2(&mut self.registry,&input);
        let reply:Value=serde_json::from_str(&raw).unwrap();
        assert_eq!(reply["ok"],true,"{input}: {raw}");
        if std::env::var_os("TOMO_CONTROL_WIRE").is_some(){println!("CONTROL_WIRE {}",json!([input,raw]));}
        self.revision=reply["revision"].as_u64().unwrap();
        reply["result"].clone()
    }
    fn exec(&mut self,c:Value)->Value {self.call("execute",json!({"command":c}))}
    fn archive(&mut self)->String {self.call("checkpoint",json!({}))["archive"].as_str().unwrap().into()}
    fn views(&mut self)->Value{self.call("read",json!({"chordTolerance":0.01}))["views"].clone()}
    fn controls(&mut self,ids:&[&str])->Value{self.call("query_control_lattice",json!({"entityIds":ids}))["lattices"].clone()}
    fn edit(&mut self,edits:Value)->Value{
        let before=self.archive();let views=self.views();let base=self.revision;
        let command=json!({"type":"control_edit","edits":edits});
        let draft=self.exec(json!({"type":"preview","owner":"control-witness","base_revision":base,"edit":command}));
        assert_eq!(self.revision,base);
        let output=&draft["reply"]["output"];
        let lease=output["lease"].clone();let ids=output["change"]["upserted"].clone();
        assert!(output["change"]["removed"].as_array().unwrap().is_empty());
        let preview=self.call("read",json!({"chordTolerance":0.01,"entityIds":ids,"previewLease":lease}))["views"].clone();
        for row in preview.as_array().unwrap(){
            let d=&row["display"];assert_eq!(d["status"],"ready");
            if d["kind"]=="body"{assert!(!d["edgeSegmentIds"].as_array().unwrap().is_empty());}
        }
        assert_eq!(self.archive(),before);
        self.exec(json!({"type":"commit_preview","lease":lease}));
        assert_eq!(self.revision,base+1);
        let after=self.views();
        for row in preview.as_array().unwrap(){assert!(after.as_array().unwrap().contains(row));}
        self.exec(json!({"type":"undo"}));assert_eq!(self.views(),views);
        self.exec(json!({"type":"redo"}));assert_eq!(self.views(),after);
        after
    }
}
fn target(id:&str,face:Option<&str>)->Value {
    let mut v=json!({"entity":id});if let Some(f)=face{v["face"]=json!(f);}v
}
fn edit(target:Value,action:Value)->Value{json!({"target":target,"action":action})}
fn move_to(index:usize,point:Value,edit_points:bool)->Value{
    json!({"operation":"move","points":[{"index":index,"point":point}],"edit_points":edit_points})
}
fn cage()->Value{
    let mut offsets=vec![p(0.,0.,0.);64];offsets[1+4*(1+4)]=p(0.15,-0.2,0.8);
    json!({"operation":"cage","bounds_min":p(-1.,-1.,-1.),"bounds_max":p(8.,8.,5.),"counts":[4,4,4],"offsets":offsets})
}
#[test]
fn native_control_net_mixed_preview_insert_remove_cage_and_cold_history(){
    let mut h=Host::new("pack3-control-witness");h.call("open",json!({}));
    let layer="00000000-0000-4000-8000-000000000031";
    h.exec(json!({"type":"document_edit","edit":{"kind":"initialize","edit":{
        "id":layer,"name":"Native control workshop","parent":null,"material":null,
        "color":[80,90,100,255],"plot_color":[0,0,0,255],"plot_weight_mm":0.1,
        "visible":true,"locked":false,"expanded":true
    }}}));
    h.exec(json!({"type":"document_edit","edit":{"kind":"create_on_layer","edit":{
        "layer":layer,"object_id":"00000000-0000-4000-8000-000000000032",
        "geometry":{"type":"nurbs_curve","id":"rail","degree":2,"knots":[0.,0.,0.,0.4,1.,1.,1.],
        "controls":[[0.15,0.23,1.,1.5],[1.,2.,3.,0.75],[3.,2.,1.,2.],[4.,0.,1.,1.]],"closed":false}
    }}}));
    let points=(0..4).flat_map(|iu|(0..4).map(move|iv|p(2.15+iu as f64,0.23+iv as f64,1.2+0.18*(iu*iv) as f64))).collect::<Vec<_>>();
    h.exec(json!({"type":"extra_surface_op","output_prefix":"s","layer":layer,
        "object_ids":["00000000-0000-4000-8000-000000000033"],
        "op":{"op":"srf_pt_grid","u_count":4,"v_count":4,"degree_u":3,"degree_v":3,"points":points}}));
    let curve=target("rail",None);let sheet=target("s_1",Some("s_1:face0"));
    let initial=h.controls(&["rail","s_1"]);assert_eq!(initial.as_array().unwrap().len(),2);
    let baseline=h.call("read",json!({"chordTolerance":0.01}));
    h.edit(json!([edit(curve.clone(),move_to(1,p(1.2,-0.7,4.25),false)),
        edit(sheet.clone(),move_to(5,p(3.6,1.37,3.2),false))]));
    let changed=h.controls(&["rail","s_1"]);assert_ne!(initial,changed);
    let actual=h.call("read",json!({"chordTolerance":0.01}));
    assert_eq!(actual["documentGraph"],baseline["documentGraph"]);
    h.edit(json!([edit(curve.clone(),json!({"operation":"insert","direction":"u","parameter":0.23})),
        edit(sheet.clone(),json!({"operation":"insert","direction":"v","parameter":0.37}))]));
    let inserted=h.controls(&["rail","s_1"]);
    for (old,new) in changed.as_array().unwrap().iter().zip(inserted.as_array().unwrap()){
        let dim=|x:&Value|x["controls"].as_array().unwrap().len();
        assert!(dim(new)>dim(old));
    }
    h.edit(json!([edit(curve.clone(),json!({"operation":"remove","direction":"u","index":1})),
        edit(sheet.clone(),json!({"operation":"remove","direction":"v","index":1}))]));
    h.edit(json!([edit(curve,cage()),edit(sheet,cage())]));
    let saved=h.archive();let last=h.views();let revision=h.revision;
    h.document="pack3-control-cold".into();
    h.call("stage_open",json!({"archive":saved}));
    assert_eq!(h.revision,revision);assert_eq!(h.views(),last);
    assert_eq!(h.archive(),saved);
}
