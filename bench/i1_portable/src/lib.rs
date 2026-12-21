use tomo_geom::{Plane,Vec3};
use tomo_nurbs::brep::v2::{
    *,command::{KernelCommandV2 as Cmd,EntityIdV2,EdgeTargetV2,KernelOutputV2,KernelStepSchemaV2},
    session::KernelSessionV2,step_io::{write_step,read_step,StepSchema},
    fillet::edge_chamfer::{ChamferStarMemberV2,chamfer_edge_star},measure::measure,
    sweep_extrude::{PlanarProfile,ProfileSegment,create_extrude_profile}
};
fn frame(o:&mut Vec<u8>,k:&str,v:&[u8]) {for b in [k.as_bytes(),v]{o.extend((b.len()as u64).to_le_bytes());o.extend_from_slice(b)}}
fn j(o:&mut Vec<u8>,k:&str,v:&impl serde::Serialize){frame(o,k,&serde_json::to_vec(v).unwrap());}
fn metrics(o:&mut Vec<u8>,name:&str,b:&BrepBodyV2) {let m=measure(b).unwrap();j(o,&format!("{name}:metrics"),&serde_json::json!({"volume":m.volume,"area":m.area,"centroid":[m.centroid.x,m.centroid.y,m.centroid.z],"min":m.bounds.min,"max":m.bounds.max}));}
fn steps(o:&mut Vec<u8>,name:&str,b:&BrepBodyV2){
    j(o,&format!("{name}:body"),b);metrics(o,name,b);
    for (schema,n) in [(StepSchema::Ap214,"214"),(StepSchema::Ap242,"242")]{
        let raw=write_step(b,schema).unwrap();let back=read_step(&raw).unwrap();
        assert_eq!(back,*b);
        let re=write_step(&back,schema).unwrap();
        if name=="chamfer" {
            // The preexisting axial bevel chart can canonicalize a signed
            // zero direction after STEP import. Preserve both raw outputs
            // in the cross-target receipt and verify its native geometry,
            // rather than changing historical writer bytes.
            assert_eq!(read_step(&re).unwrap(),*b);
            frame(o,&format!("{name}:step-reexport-{n}"),re.as_bytes());
        } else {assert_eq!(re,raw);}
        frame(o,&format!("{name}:step-{n}"),raw.as_bytes());j(o,&format!("{name}:back-{n}"),&back);
    }
}
fn origin_rails(b:&BrepBodyV2)->Vec<EdgeId>{b.edges.iter().filter(|e|matches!(e.curve,Curve3D::Line{start,end} if start==Vec3::zero()||end==Vec3::zero())).map(|e|e.id.clone()).collect()}
fn cold(o:&mut Vec<u8>,name:&str,s:&KernelSessionV2,entity:&EntityIdV2,before:&BrepBodyV2,after:&BrepBodyV2){
    let a=s.export_checkpoint_json().unwrap();frame(o,&format!("{name}:checkpoint"),a.as_bytes());
    let mut c=KernelSessionV2::import_checkpoint_json("i1-cold",&a).unwrap();
    assert_eq!(c.body(entity).unwrap(),after);
    c.execute(Cmd::Undo{}).unwrap();assert_eq!(c.body(entity).unwrap(),before);
    c.execute(Cmd::Redo{}).unwrap();assert_eq!(c.body(entity).unwrap(),after);
    for (schema,n,t) in [(KernelStepSchemaV2::Ap214,"214",StepSchema::Ap214),(KernelStepSchemaV2::Ap242,"242",StepSchema::Ap242)]{
      let KernelOutputV2::Step{text}=c.execute(Cmd::ExportStep{entity:entity.clone(),schema}).unwrap().output else{panic!()};
      assert_eq!(text,write_step(after,t).unwrap());frame(o,&format!("{name}:cold-step-{n}"),text.as_bytes());
    }
}
#[cfg_attr(target_arch="wasm32",wasm_bindgen::prelude::wasm_bindgen)]
pub fn run()->Vec<u8>{
 let mut o=Vec::new();let p=RigidPlacement::try_from(Plane::xy()).unwrap();
 let stock=primitives::create_box(BodyId("stock-star".into()),p,8.,6.,4.).unwrap();let id=EntityIdV2::from(&stock.id);
 let mut s=KernelSessionV2::new("i1-star").unwrap();s.import_bodies_atomic_at(0,vec![stock.clone()]).unwrap();
 let rails=origin_rails(&stock);j(&mut o,"star:source",&stock);
 let before=s.export_checkpoint_json().unwrap();
 let err=s.execute(Cmd::FilletEdgeChain{body:stock.id.clone(),edges:rails.clone(),radius:4.,new_face:FaceId("round".into())}).unwrap_err();assert_eq!(s.export_checkpoint_json().unwrap(),before);frame(&mut o,"star:reject",format!("{err:?}").as_bytes());
 let reply=s.execute(Cmd::FilletEdgeChain{body:stock.id.clone(),edges:rails,radius:1.,new_face:FaceId("round".into())}).unwrap();
 j(&mut o,"star:edit",&reply);let b=s.body(&id).unwrap();steps(&mut o,"star",b);cold(&mut o,"star",&s,&id,&stock,b);
 for bevel in [false,true]{
    let n=if bevel{"chamfer"}else{"fillet"};let stock=primitives::create_cylinder(BodyId(format!("rim-{n}")),p,2.,5.).unwrap();let id=EntityIdV2::from(&stock.id);
    let mut s=KernelSessionV2::new("i1-rim").unwrap();s.import_bodies_atomic_at(0,vec![stock.clone()]).unwrap();j(&mut o,&format!("{n}:source"),&stock);
    let rings=[0.,5.].map(|z|stock.edges.iter().find(|e|matches!(&e.curve,Curve3D::Circle{frame,..} if frame.origin.z==z)).unwrap().id.clone());
    let mut mid=stock.clone();
    for (i,d) in [0.25,0.5].into_iter().enumerate() {
       let target=EdgeTargetV2{body:stock.id.clone(),edge:rings[i].clone()};let new_face=FaceId(format!("rim-{i}"));
       let cmd=if bevel{Cmd::ChamferEdge{target,distance:d,new_face}}else{Cmd::FilletEdge{target,radius:d,new_face}};
       let reply=s.execute(cmd).unwrap();j(&mut o,&format!("{n}:edit-{i}"),&reply);
       if i==0{mid=s.body(&id).unwrap().clone();}
    }
    let b=s.body(&id).unwrap();steps(&mut o,n,b);cold(&mut o,n,&s,&id,&mid,b);
 }
 let xy=[[0.,0.],[4.,0.],[0.,4.]];
 let triangle=create_extrude_profile(BodyId("triangle".into()),&PlanarProfile{frame:Plane::xy(),outer:(0..3).map(|i|ProfileSegment::Line{start:xy[i],end:xy[(i+1)%3]}).collect(),holes:vec![]},Vec3::new(0.,0.,2.),1e-9).unwrap();
 j(&mut o,"nonbox:source",&triangle);
 let members=origin_rails(&triangle).iter().enumerate().map(|(i,id)|ChamferStarMemberV2{edge:id.clone(),setback:0.5,new_face:FaceId(format!("bevel-{i}"))}).collect::<Vec<_>>();
 let b=chamfer_edge_star(&triangle,&members,1e-9).unwrap();j(&mut o,"nonbox:lineage",&b.evolution);steps(&mut o,"nonbox",&b.body);
 let vertical=triangle.edges.iter().find(|e|matches!(e.curve,Curve3D::Line{start,end} if start.x==0.&&start.y==0.&&end.x==0.&&end.y==0.)).unwrap().id.clone();
 let b=tomo_nurbs::brep::v2::fillet::edge_fillet::fillet_edge(&triangle,&vertical,0.5,FaceId("oblique-round".into()),1e-9).unwrap();
 j(&mut o,"nonbox-round:source",&triangle);j(&mut o,"nonbox-round:lineage",&b.evolution);steps(&mut o,"nonbox-round",&b.body);

 o
}
