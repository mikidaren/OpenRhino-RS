//! TOMO authored model-root identity V1. Only labels and a pure translation are
//! carried in metadata. All surfaces, curves and incidences come from ON_Brep.
//! The digest is an agreement check for this file, not authentication.
use super::*;
use crate::brep::v2::{validate, BodyId, BrepBodyV2, CoedgeId, EdgeId, FaceId, LoopId, RigidPlacement, ShellId, VertexId};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tomo_geom::Plane;

pub(super) const KEY:&str="TOMO3D.Identity.PlanarBrep.1";
pub(super) const MAX_JSON:usize=48*1024;
const MAX_LABELS:usize=4096;

#[derive(Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Identity {
    owner:[u8;16], units:u32, class_sha256:[u8;32], entity:String, translation:[f64;3],
    vertices:Vec<String>, edges:Vec<String>, coedges:Vec<String>, loops:Vec<String>,
    faces:Vec<String>, shells:Vec<String>,
}
fn label(s:&str)->bool {
    (1..=96).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphanumeric()||b"_.:-".contains(&b))
}
fn fail()->BrepV2Error { unsupported("unverified native authored planar B-Rep identity") }
fn check_label_set(ids:&[String])->bool {
    !ids.is_empty() && ids.iter().all(|v|label(v)) && ids.iter().collect::<BTreeSet<_>>().len()==ids.len()
}
fn bounded_body(b:&BrepBodyV2)->bool{
    [b.vertices.len(),b.edges.len(),b.coedges.len(),b.loops.len(),b.faces.len(),b.shells.len()].into_iter()
        .try_fold(0usize,|s,n|s.checked_add(n)).is_some_and(|n|n<=MAX_LABELS)
}
fn shift(p:&mut Vec3,d:Vec3)->R<()>{
    let moved=*p+d;
    if ![moved.x,moved.y,moved.z].into_iter().all(f64::is_finite) || moved-d!=*p {return Err(fail())}
    *p=moved;Ok(())
}
fn translate(b:&mut BrepBodyV2,d:Vec3)->R<()>{
    for v in &mut b.vertices{shift(&mut v.position,d)?;}
    for e in &mut b.edges{
        let Curve3D::Line{start,end}=&mut e.curve else{return Err(fail())};
        shift(start,d)?;shift(end,d)?;
    }
    for f in &mut b.faces{
        let Surface3D::Plane{frame}=&mut f.surface else{return Err(fail())};
        shift(&mut frame.origin,d)?;
    }
    Ok(())
}
pub(super) fn to_world(b:&BrepBodyV2)->R<BrepBodyV2>{
    let f=b.placement.frame();let xy=Plane::xy();
    if !bounded_body(b)||f.x_axis!=xy.x_axis||f.y_axis!=xy.y_axis||f.normal!=xy.normal{return Err(fail())}
    validate::validate(b,1e-9)?;
    let mut world=b.clone();translate(&mut world,f.origin)?;
    world.placement=RigidPlacement::try_from(xy)?;
    validate::validate(&world,1e-9)?;Ok(world)
}
impl Identity{
    pub(super) fn new(b:&BrepBodyV2,owner:[u8;16],units:u32,class:&[u8])->R<Self>{
        if !bounded_body(b){return Err(fail())}
        let t=b.placement.frame().origin;
        macro_rules! ids {($k:ident)=>{b.$k.iter().map(|r|r.id.0.clone()).collect()}}
        let hint=Self{owner,units,class_sha256:Sha256::digest(class).into(),entity:b.id.0.clone(),translation:[t.x,t.y,t.z],
            vertices:ids!(vertices),edges:ids!(edges),coedges:ids!(coedges),loops:ids!(loops),faces:ids!(faces),shells:ids!(shells)};
        hint.check()?;Ok(hint)
    }
    fn check(&self)->R<()> {
        let all=[&self.vertices,&self.edges,&self.coedges,&self.loops,&self.faces,&self.shells];
        if self.owner==[0;16]||!label(&self.entity)||!self.translation.into_iter().all(f64::is_finite)||
            all.iter().map(|v|v.len()).sum::<usize>()>MAX_LABELS||!all.iter().all(|ids|check_label_set(ids)){return Err(fail())}
        Ok(())
    }
    pub(super) fn json(&self)->R<String>{
        let s=serde_json::to_string(self).map_err(|_|fail())?;
        if s.len()>MAX_JSON{return Err(fail())}Ok(s)
    }
    pub(super) fn restore(s:&str,owner:[u8;16],units:u32,class:&[u8],b:&mut BrepBodyV2)->R<String>{
        if s.len()>MAX_JSON||!bounded_body(b){return Err(fail())}
        let h:Self=serde_json::from_str(s).map_err(|_|fail())?;h.check()?;
        let digest:[u8;32]=Sha256::digest(class).into();
        if h.owner!=owner||h.units!=units||h.class_sha256!=digest||b.placement.frame()!=Plane::xy(){return Err(fail())}
        // The class already passed the strict native geometry decoder. Its row
        // order is the writer's actual slot order; never infer a label by shape.
        macro_rules! map {($k:ident,$t:ident)=>{{
            if b.$k.len()!=h.$k.len(){return Err(fail())}
            b.$k.iter().zip(&h.$k).map(|(r,id)|(r.id.clone(),$t(id.clone()))).collect::<BTreeMap<_,_>>()
        }}}
        let vs=map!(vertices,VertexId);let es=map!(edges,EdgeId);let cs=map!(coedges,CoedgeId);
        let ls=map!(loops,LoopId);let fs=map!(faces,FaceId);let ss=map!(shells,ShellId);
        macro_rules! bind {($v:expr,$m:ident)=>{{$v=$m.get(&$v).cloned().ok_or_else(fail)?;}}}
        for v in &mut b.vertices{bind!(v.id,vs);}
        for e in &mut b.edges{bind!(e.id,es);bind!(e.start,vs);bind!(e.end,vs);}
        for c in &mut b.coedges{bind!(c.id,cs);bind!(c.edge,es);if let Some(t)=&mut c.twin{bind!(*t,cs);}}
        for l in &mut b.loops{bind!(l.id,ls);for t in &mut l.coedges{bind!(*t,cs);}}
        for f in &mut b.faces{bind!(f.id,fs);if let Some(i)=&mut f.outer_loop{bind!(*i,ls);}for i in &mut f.inner_loops{bind!(*i,ls);}}
        for sh in &mut b.shells{bind!(sh.id,ss);for f in &mut sh.faces{bind!(*f,fs);}}
        let [x,y,z]=h.translation;translate(b,Vec3::new(-x,-y,-z))?;
        b.placement=RigidPlacement::try_from(Plane{origin:Vec3::new(x,y,z),..Plane::xy()})?;
        b.id=BodyId(h.entity.clone());validate::validate(b,1e-9)?;Ok(h.entity)
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    use crate::brep::v2::{command::KernelCommandV2,primitives::create_box};
    use serde_json::json;
    const OBJ:&str="3fcd3344-5ca3-4858-b891-75327a13550b";
    const LAYER:&str="bf605d11-f64c-4809-82a3-00c10fb876d1";
    fn box_body()->BrepBodyV2{
        create_box(BodyId("body_64283ce8".into()),RigidPlacement::try_from(
            Plane{origin:Vec3::new(-2.,-1.5,-0.125),..Plane::xy()}
        ).unwrap(),4.,3.,0.25).unwrap()
    }
    fn seeded(attach:bool)->KernelSessionV2{
        let mut s=KernelSessionV2::new("authored-mapping").unwrap();
        let shape=box_body();
        s.import_entities_atomic_at(0,vec![KernelEntityV2::Body{body:shape}]).unwrap();
        let mut edit=|v|{let cmd:KernelCommandV2=serde_json::from_value(json!({"type":"document_edit","edit":v})).unwrap();
            s.execute(cmd).unwrap();};
        edit(json!({"kind":"initialize","edit":{"id":LAYER,"name":"QA-Slab-L02","parent":null,"material":null,
            "color":[214,128,64,0],"plot_color":[0,0,0,0],"plot_weight_mm":0.0,"visible":true,"locked":false,"expanded":true}}));
        if attach{edit(json!({"kind":"attach","edit":[{"id":OBJ,"name":"","owner":{"kind":"model"},"mode":"normal",
            "layer":LAYER,"material":null,"material_source":"layer","geometry":{"kind":"session_entity","id":"body_64283ce8"}}]}));}
        s
    }
    #[test]
    fn native_authored_id_attached_world_box_cold_v7_v8(){
        let before=seeded(true);let frozen=before.export_checkpoint_json().unwrap();
        for version in [Native3dmWriteVersion::V7,Native3dmWriteVersion::V8]{
            let bytes=write_native_3dm_document(&before,version).unwrap();
            let mut cold=KernelSessionV2::new("cold-identity").unwrap();
            let (file,_)=import_native_3dm_document_at(&bytes,&mut cold,0).unwrap();
            assert_eq!(file.objects.len(),1);
            assert_eq!(document_mapping::document_id(file.objects[0].id).0,OBJ);
            assert_eq!(cold.entity(&EntityIdV2("body_64283ce8".into())),before.entity(&EntityIdV2("body_64283ce8".into())));
            assert_eq!(cold.document_graph().unwrap().objects,before.document_graph().unwrap().objects);
            assert_eq!(cold.document_graph().unwrap().layers,before.document_graph().unwrap().layers);
        }
        assert_eq!(before.export_checkpoint_json().unwrap(),frozen);
    }
    #[test]
    fn native_authored_id_unattached_no_fabricated_row(){
        let s=seeded(false);let saved=s.export_checkpoint_json().unwrap();
        assert!(write_native_3dm_document(&s,Native3dmWriteVersion::V8).is_err());
        assert_eq!(s.export_checkpoint_json().unwrap(),saved);
    }
    #[test]
    fn native_authored_id_rejects_wrong_owner_geometry_units_duplicate_ids_and_extra_coordinates(){
        let b=box_body();let owner=[1;16];let cls=b"actual-class-bytes";
        let good=Identity::new(&b,owner,4,cls).unwrap().json().unwrap();
        for (o,u,c) in [([2;16],4,&cls[..]),(owner,2,&cls[..]),(owner,4,&b"different"[..])]{
            assert!(Identity::restore(&good,o,u,c,&mut to_world(&b).unwrap()).is_err());
        }
        let mut v:serde_json::Value=serde_json::from_str(&good).unwrap();v["edges"][0]=v["edges"][1].clone();
        assert!(Identity::restore(&v.to_string(),owner,4,cls,&mut to_world(&b).unwrap()).is_err());
        let mut v:serde_json::Value=serde_json::from_str(&good).unwrap();v["replacement_vertices"]=json!([]);
        assert!(Identity::restore(&v.to_string(),owner,4,cls,&mut to_world(&b).unwrap()).is_err());
    }
}
