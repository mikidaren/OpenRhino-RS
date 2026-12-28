//! One real native registry journal replayed through the generated WASM.
use serde_json::{json,Value};
use tomo_kernel_wasm::session_v2::{run_session_command_v2,KernelDocumentRegistryV2};
use tomo_nurbs::brep::v2::{command::EntityIdV2,session::KernelSessionV2,Surface3D};

fn xyz(x:f64,y:f64,z:f64)->Value{json!({"x":x,"y":y,"z":z})}
fn frame(x:f64,y:f64,z:f64)->Value{json!({"origin":xyz(x,y,z),"x_axis":xyz(1.,0.,0.),"y_axis":xyz(0.,1.,0.),"normal":xyz(0.,0.,1.)})}
struct Host {r:KernelDocumentRegistryV2,revision:u64}
impl Host {
 fn rpc(&mut self,op:&str,fields:Value)->Value{
    let mut q=json!({"protocolVersion":2,"documentId":"wave5-parity","op":op});
    if op!="open" {q["expectedRevision"]=json!(self.revision);}
    q.as_object_mut().unwrap().extend(fields.as_object().unwrap().clone());
    let input=q.to_string();let raw=run_session_command_v2(&mut self.r,&input);
    let out:Value=serde_json::from_str(&raw).unwrap();assert_eq!(out["ok"],true,"{input}: {raw}");
    if std::env::var_os("TOMO_WAVE5_WIRE").is_some(){println!("WAVE5_WIRE {}",json!([input,raw]));}
    self.revision=out["revision"].as_u64().unwrap();out["result"].clone()
 }
 fn exec(&mut self,c:Value)->Value{self.rpc("execute",json!({"command":c}))}
 fn archive(&mut self)->String{self.rpc("checkpoint",json!({}))["archive"].as_str().unwrap().into()}
 fn views(&mut self)->Value{self.rpc("read",json!({"chordTolerance":0.01}))["views"].clone()}
 fn preview_commit(&mut self,command:Value){
    let before=self.archive();let views=self.views();let base=self.revision;
    let stage=self.exec(json!({"type":"preview","owner":"wave5-proof","base_revision":base,"edit":command}));
    assert_eq!(self.revision,base);
    let output=&stage["reply"]["output"];let lease=output["lease"].clone();let ids=output["change"]["upserted"].clone();
    assert!(!ids.as_array().unwrap().is_empty());
    let staged=self.rpc("read",json!({"chordTolerance":0.01,"previewLease":lease,"entityIds":ids}));
    let items=staged["views"].as_array().unwrap();assert_eq!(items.len(),ids.as_array().unwrap().len());
    for item in items {let d=&item["display"];assert_eq!(d["status"],"ready");if d["kind"]=="body"{assert!(!d["edges"].as_array().unwrap().is_empty());assert!(!d["edgeSegmentIds"].as_array().unwrap().is_empty());}}
    assert_eq!(self.archive(),before);
    let committed=self.exec(json!({"type":"commit_preview","lease":lease}));assert_eq!(self.revision,base+1);
    assert_eq!(committed["reply"]["output"]["change"],output["change"]);
    let after=self.views();assert_ne!(after,views);
    self.exec(json!({"type":"undo"}));assert_eq!(self.views(),views);
    self.exec(json!({"type":"redo"}));assert_eq!(self.views(),after);self.archive();
 }
}
fn grid(prefix:&str,x:f64,y:f64,z:f64,slope:f64)->Value{
 let points=(0..4).flat_map(|iu|(0..4).map(move |iv|{let u=iu as f64/3.;let v=iv as f64/3.;xyz(x+2.*u,y+3.*v,z+slope*u*u)})).collect::<Vec<_>>();
 json!({"type":"extra_surface_op","output_prefix":prefix,"op":{"op":"srf_pt_grid","u_count":4,"v_count":4,"degree_u":3,"degree_v":3,"points":points}})
}
fn surface(prefix:&str,op:Value)->Value{json!({"type":"extra_surface_op","output_prefix":prefix,"op":op})}
#[test]
fn wave5_native_preview_and_read_replay(){
 let mut h=Host{r:KernelDocumentRegistryV2::default(),revision:0};h.rpc("open",json!({}));
 for c in [grid("ma",0.,0.,0.,0.12),grid("mb",2.2,0.,0.3,0.4),grid("ja",-6.,0.,0.,0.),grid("jb",-4.,0.,0.,0.42),json!({"type":"box","id":"box","placement":frame(0.,-4.,0.),"width":2.,"depth":2.,"height":2.}),json!({"type":"circle","id":"seam","placement":frame(7.,3.,2.),"radius":2.})]{h.exec(c);}
 h.preview_commit(surface("match",json!({"op":"match_srf","a":"ma_1","b":"mb_1","edge_a":"ma_1:e1","edge_b":"mb_1:e3","continuity":2,"average":true})));
 h.preview_commit(surface("merged",json!({"op":"merge_srf","a":"ja_1","b":"jb_1","edge_a":"ja_1:e1","edge_b":"jb_1:e3","smooth":true})));
 h.preview_commit(surface("field",json!({"op":"heightfield","plane":frame(3.,6.,1.2),"width":4.3,"depth":3.2,"u_count":4,"v_count":4,"height":1.25,"heights":[]})));
 h.preview_commit(surface("degree",json!({"op":"change_surface_degree","targets":["field_1"],"degree_u":4,"degree_v":5})));
 h.preview_commit(surface("rebuild",json!({"op":"rebuild_surface","targets":["field_1"],"u_count":5,"v_count":6,"degree_u":3,"degree_v":3})));
 h.preview_commit(json!({"type":"extra_curve_op","output_prefix":"seam-preview","op":{"op":"crv_seam","source":"seam","fraction":0.37}}));
 let saved=h.archive();let native=KernelSessionV2::import_checkpoint_json("wave5-readback",&saved).unwrap();
 let body=native.body(&EntityIdV2("box".into())).unwrap();
 let top=body.faces.iter().find_map(|f|match f.surface{Surface3D::Plane{frame} if frame.origin.z==2. && frame.normal.z.abs()==1.=>Some(f.id.0.clone()),_=>None}).unwrap();
 h.preview_commit(surface("move",json!({"op":"move_face_to_boundary","target":{"body":"box","face":top},"point":xyz(1.,-3.,3.25)})));
 let before=h.archive();let revision=h.revision;
 let r=h.rpc("query_surface_curvature",json!({"bodyIds":["field_1","merged_1","box"],"chordTolerance":0.01}));
 assert_eq!(r["bodies"].as_array().unwrap().len(),3);assert_eq!(h.revision,revision);assert_eq!(h.archive(),before);
}
