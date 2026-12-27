use serde_json::{json,Value};
use tomo_kernel_wasm::session_v2::{KernelDocumentRegistryV2,run_session_command_v2};
struct Scene{r:KernelDocumentRegistryV2,id:String,rev:u64}
impl Scene{
 fn call(&mut self,op:&str,fields:Value,ok:bool)->Value{
    let mut q=json!({"op":op,"documentId":self.id,"protocolVersion":2});
    if !matches!(op,"open"|"stage_open"){q["expectedRevision"]=json!(self.rev);}
    q.as_object_mut().unwrap().extend(fields.as_object().unwrap().clone());
    let a:Value=serde_json::from_str(&run_session_command_v2(&mut self.r,&q.to_string())).unwrap();
    assert_eq!(a["ok"],ok,"{q} {a}");if ok{self.rev=a["revision"].as_u64().unwrap();}a
 }
 fn exec(&mut self,c:Value)->Value{self.call("execute",json!({"command":c}),true)}
 fn doc(&mut self,kind:&str,edit:Value){self.exec(json!({"type":"document_edit","edit":{"kind":kind,"edit":edit}}));}
 fn read(&mut self)->Value{self.call("read",json!({"chordTolerance":0.001}),true)["result"].clone()}
 fn cp(&mut self)->Value{self.call("checkpoint",json!({}),true)["result"]["archive"].clone()}
}
fn id(n:u8)->String{format!("00000000-0000-0000-0000-{n:012x}")}
fn pt(x:i32,y:i32,z:i32)->Value{json!({"x":x,"y":y,"z":z})}
fn layer(n:u8,par:Value)->Value{json!({"id":id(n),"name":format!("Layer {n}"),"parent":par,"material":null,"color":[12,23,34,0],"plot_color":[10,10,10,0],"plot_weight_mm":0.25,"visible":true,"locked":false,"expanded":true})}
fn mat(n:u8)->Value{json!({"id":id(n),"name":format!("Material {n}"),"plugin_id":null,"ambient":[0,0,0,0],"diffuse":[89,33,22,0],"emission":[0,0,0,0],"specular":[0,0,0,0],"reflection":[0,0,0,0],"transparent":[0,0,0,0],"ior":1.5,"reflectivity":0.0,"shine":0.0,"transparency":0.0,"shareable":true,"disable_lighting":false,"fresnel":false,"reflection_glossiness":0.0,"refraction_glossiness":0.0,"fresnel_ior":1.5,"render_material_id":null,"use_texture_alpha":false})}
fn edit(both:bool)->Value{json!({"type":"curve_edit","edits":[{"operation":"offset_picked","curve":"rail","chart":{"origin":pt(0,0,0),"x_axis":pt(1,0,0),"y_axis":pt(0,1,0),"normal":pt(0,0,1)},"pick":[3,4],"distance":2,"both_sides":both,"output_prefix":"pair"}]})}
fn prepared(s:&mut Scene)->Value{s.exec(json!({"type":"preview","owner":"pair","base_revision":s.rev,"edit":edit(true)}))["result"]["reply"]["output"].clone()}
fn fixture(by_object:bool)->Scene{
 let mut s=Scene{r:KernelDocumentRegistryV2::default(),id:"bound".into(),rev:0};s.call("open",json!({}),true);
 s.doc("initialize",layer(1,Value::Null));s.doc("layer",json!([{"kind":"create","layer":layer(2,json!(id(1)))}]));
 s.doc("create_material",mat(11));s.doc("create_material",mat(12));s.doc("layer",json!([{"kind":"set_material","id":id(2),"material":id(11)}]));
 for (n,key,y) in [(21,"rail",0),(22,"keep",6)]{s.doc("create_on_layer",json!({"object_id":id(n),"layer":id(2),"geometry":{"type":"line","id":key,"start":pt(0,y,0),"end":pt(8,y,0)}}));}
 if by_object{s.doc("properties",json!([{"type":"set_material","target":id(21),"binding":{"kind":"object","material":id(12)}}]));}
 s.doc("group",json!({"op":"group","id":id(31),"name":"Owners","members":[id(21),id(22)]}));s
}
#[test]
fn bound_two_identifier_preview_does_not_publish_until_confirmed_and_preserves_authored_rows_cold(){
 for obj in [false,true]{
  let mut s=fixture(obj);let before=s.read();let cp=s.cp();let base=s.rev;
  let first=prepared(&mut s);let l=first["lease"].clone();
  assert_eq!(first["change"]["document_upserted"].as_array().unwrap().len(),2);
  assert_eq!(s.cp(),cp);assert_eq!(s.read(),before);
  let targeted=|l:&Value|json!({"chordTolerance":0.001,"entityIds":["pair:1","pair:2"],"previewLease":l});
  let t=s.call("read",targeted(&l),true);let b=&t["result"]["offsetPairBinding"];
  assert_eq!(b["previewLease"],l);assert_eq!(b["source"]["id"],id(21));assert_eq!(b["source"]["layer"],id(2));
  for (i,row) in b["outputs"].as_array().unwrap().iter().enumerate(){
    assert_eq!(row["geometry"]["id"],format!("pair:{}",i+1));assert_eq!(row["material_source"],if obj{"object"}else{"layer"});
    assert_eq!(row["material"],if obj{json!(id(12))}else{Value::Null});assert_eq!(row["layer"],id(2));
    assert!(first["change"]["document_upserted"].as_array().unwrap().contains(&row["id"]));
  }
  assert_ne!(b["outputs"][0]["id"],b["outputs"][1]["id"]);assert_eq!(t["result"]["views"].as_array().unwrap().len(),2);assert!(t["result"].get("documentGraph").is_none());
  let subset=s.call("read",json!({"chordTolerance":0.001,"entityId":"pair:1","previewLease":l}),true);
  assert!(subset["result"].get("offsetPairBinding").is_none());
  s.exec(json!({"type":"cancel_preview","lease":l}));s.call("read",targeted(&l),false);assert_eq!(s.cp(),cp);
  let second=prepared(&mut s);let l=second["lease"].clone();let r=s.call("read",targeted(&l),true);
  let change=s.exec(json!({"type":"commit_preview","lease":l}))["result"]["reply"]["output"]["change"].clone();
  assert_eq!(change,second["change"]);assert_eq!(s.rev,base+1);
  let after=s.read();let g=&after["documentGraph"];
  for key in ["layers","materials","groups","instances","definitions"]{assert_eq!(g[key],before["documentGraph"][key]);}
  let rows=g["objects"].as_array().unwrap();assert_eq!(rows.len(),4);assert_eq!(&rows[..2],before["documentGraph"]["objects"].as_array().unwrap());
  for (i,row) in rows[2..].iter().enumerate(){assert_eq!(row["id"],r["result"]["offsetPairBinding"]["outputs"][i]["id"]);assert_eq!(row["entityId"],format!("pair:{}",i+1));}
  let saved=s.cp();s.id="cold-bound".into();s.call("stage_open",json!({"archive":saved}),true);assert_eq!(s.cp(),saved);assert_eq!(s.read()["documentGraph"],*g);
  s.exec(json!({"type":"undo"}));let undone=s.read();assert_eq!(undone["documentGraph"],before["documentGraph"]);assert_eq!(undone["views"],before["views"]);
  s.exec(json!({"type":"redo"}));let redone=s.read();assert_eq!(redone["documentGraph"],*g);assert_eq!(redone["views"],after["views"]);
 }
}
// #1038 added a certified single-sided authored preview. It must not
// acquire the two-output binding or publish anything before confirmation.
#[test]
fn bound_single_preview_keeps_original_graph_until_confirm_and_reopens_cold(){
 for obj in [false,true]{
  let mut s=fixture(obj);let before=s.read();let cp=s.cp();let rev=s.rev;
  let command=json!({"type":"preview","owner":"single","base_revision":rev,"edit":edit(false)});
  let first=s.exec(command.clone())["result"]["reply"]["output"].clone();
  assert_eq!(first["change"]["upserted"],json!(["pair:1"]));
  assert_eq!(first["change"]["removed"],json!([]));
  assert_eq!(first["change"]["document_upserted"].as_array().unwrap().len(),1);
  assert_eq!(s.rev,rev);assert_eq!(s.cp(),cp);assert_eq!(s.read(),before);
  let target=|l:&Value|json!({"chordTolerance":0.001,"entityIds":["pair:1"],"previewLease":l});
  let lease=&first["lease"];
  assert_eq!(lease["owner"],"single");assert_eq!(lease["base_revision"],rev);
  let preview=s.call("read",target(lease),true)["result"].clone();
  assert!(preview.get("offsetPairBinding").is_none());
  let views=preview["views"].as_array().unwrap();assert_eq!(views.len(),1);
  let view=&views[0];assert_eq!(view["entityId"],"pair:1");
  assert_eq!(view["display"]["representation"],"line");
  assert_eq!(view["display"]["placement"]["origin"],json!({"x":0.,"y":2.,"z":0.}));
  assert_eq!(view["display"]["positions"],json!([[0.,0.,0.],[8.,0.,0.]]));
  s.exec(json!({"type":"cancel_preview","lease":lease}));
  s.call("read",target(lease),false);assert_eq!(s.cp(),cp);assert_eq!(s.read(),before);
  let next=s.exec(command)["result"]["reply"]["output"].clone();
  let change=s.exec(json!({"type":"commit_preview","lease":next["lease"]}))["result"]["reply"]["output"]["change"].clone();
  assert_eq!(change,next["change"]);assert_eq!(s.rev,rev+1);
  let after=s.read();let graph=&after["documentGraph"];
  for key in ["layers","materials","groups","instances","definitions"]{assert_eq!(graph[key],before["documentGraph"][key]);}
  let rows=graph["objects"].as_array().unwrap();assert_eq!(rows.len(),3);
  assert_eq!(&rows[..2],before["documentGraph"]["objects"].as_array().unwrap());
  assert_eq!(rows[2]["entityId"],"pair:1");
  assert_eq!(rows[2]["id"],change["document_upserted"][0]);
  for key in ["layer","material","material_source"]{assert_eq!(rows[2][key],rows[0][key]);}
  assert_eq!(rows[2]["material_source"],if obj{"object"}else{"layer"});
  assert_eq!(rows[2]["layer"],id(2));
  assert_eq!(rows[2]["material"],if obj{json!(id(12))}else{Value::Null});
  assert!(after["views"].as_array().unwrap().contains(view));
  let saved=s.cp();s.id="cold-single".into();s.call("stage_open",json!({"archive":saved}),true);
  assert_eq!(s.cp(),saved);assert_eq!(s.read(),after);
  s.exec(json!({"type":"undo"}));let undone=s.read();
  assert_eq!(undone["views"],before["views"]);assert_eq!(undone["documentGraph"],before["documentGraph"]);
  s.exec(json!({"type":"redo"}));let redone=s.read();
  assert_eq!(redone["views"],after["views"]);assert_eq!(redone["documentGraph"],*graph);
 }
}

#[test]
fn no_graph_preview_permission_for_mixed_or_locked(){
 let mut s=fixture(false);let mut mixed=edit(true);mixed["edits"].as_array_mut().unwrap().push(json!({"operation":"offset_picked","curve":"keep","chart":edit(true)["edits"][0]["chart"],"pick":[4,8],"distance":1,"both_sides":true,"output_prefix":"other"}));
 let cp=s.cp();let rev=s.rev;let er=s.call("execute",json!({"command":{"type":"preview","owner":"pair","base_revision":rev,"edit":mixed}}),false);
 assert_eq!(er["error"]["code"],"notPreviewable");assert_eq!(s.cp(),cp);
 s.doc("layer",json!([{"kind":"set_locked","id":id(1),"locked":true}]));let cp=s.cp();let rev=s.rev;
 for both in [false,true]{
  s.call("execute",json!({"command":{"type":"preview","owner":"pair","base_revision":rev,"edit":edit(both)}}),false);assert_eq!(s.cp(),cp);
 }
}
