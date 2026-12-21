use tomo_nurbs::brep::v2::{BrepBodyV2,step_io::{read_step,write_step,StepSchema},session::KernelSessionV2,command::KernelEntityV2};
use tomo_blueprint::{node_catalog,PinValue};
use serde_json::{Value,json};
fn frame(o:&mut Vec<u8>,k:&str,v:&[u8]){for b in [k.as_bytes(),v]{o.extend((b.len()as u64).to_le_bytes());o.extend_from_slice(b)}}
fn j(o:&mut Vec<u8>,k:&str,v:&impl serde::Serialize){frame(o,k,&serde_json::to_vec(v).unwrap())}
fn body(o:&mut Vec<u8>,label:&str,b:&BrepBodyV2){
 j(o,&format!("{label}:body"),b);
 for (s,k)in [(StepSchema::Ap214,"214"),(StepSchema::Ap242,"242")]{
  match write_step(b,s){
   Ok(raw)=>{frame(o,&format!("{label}:step-{k}"),raw.as_bytes());match read_step(&raw){Ok(back)=>j(o,&format!("{label}:back-{k}"),&back),Err(e)=>j(o,&format!("{label}:back-error-{k}"),&format!("{e:?}"))}}
   Err(e)=>j(o,&format!("{label}:write-error-{k}"),&format!("{e:?}"))
  }
 }
}
#[cfg_attr(target_arch="wasm32",wasm_bindgen::prelude::wasm_bindgen)]
pub fn run(raw:&str)->Vec<u8>{
 let input:Value=serde_json::from_str(raw).unwrap();let mut out=vec![];
 for r in input["steps"].as_array().unwrap(){
  let name=r["name"].as_str().unwrap();let text=r["text"].as_str().unwrap();
  match read_step(text){Ok(b)=>body(&mut out,name,&b),Err(e)=>j(&mut out,&format!("{name}:read-error"),&format!("{e:?}"))}
 }
 for r in input["checkpoints"].as_array().unwrap(){
  let name=r["name"].as_str().unwrap();let text=r["text"].as_str().unwrap();
  let s=KernelSessionV2::import_checkpoint_json("i5-regression",text).unwrap();
  for (id,e) in s.entities(){if let KernelEntityV2::Body{body:b}=e{body(&mut out,&format!("{name}:{}",id.0),b)}}
 }
 let mut catalog=node_catalog();
 let mut volatile=0;
 for n in &mut catalog{for pin in n.inputs.iter_mut().chain(n.outputs.iter_mut()){
  let mut normalize=|m:&mut tomo_geom::TriMesh|{
   assert!(m.positions.is_empty()&&m.normals.is_empty()&&m.indices.is_empty()&&m.edges.is_empty()&&m.name.is_empty());
   assert_eq!(uuid::Uuid::parse_str(&m.id).unwrap().get_version_num(),4);m.id="<generated-empty-display-uuid-v4>".into();volatile+=1;
  };
  match pin.default_value.as_mut(){Some(PinValue::Geometry(m))=>normalize(m),Some(PinValue::GeometryList(ms))=>for m in ms{normalize(m)},_=>()}
 }}
 assert_eq!(catalog.len(),261);j(&mut out,"catalog:normalized",&json!({"generated_mesh_ids":volatile,"nodes":catalog}));out
}
