use tomo_geom::Vec3;
use tomo_subd::{SubDMesh,regular_closed_limit_patches,refinement_bound::certified_refinement};
use tomo_nurbs::brep::v2::{*,command::{KernelCommandV2 as Cmd,EntityIdV2},session::KernelSessionV2,subd_limit::{RegularSubdSpan,regular_subd_limit_closed},step_io::{write_step,read_step,StepSchema}};
fn frame(o:&mut Vec<u8>,k:&str,v:&[u8]){for b in [k.as_bytes(),v]{o.extend((b.len()as u64).to_le_bytes());o.extend_from_slice(b)}}
fn j(o:&mut Vec<u8>,k:&str,v:&impl serde::Serialize){frame(o,k,&serde_json::to_vec(v).unwrap())}
fn cage()->SubDMesh {
    let u=[[3.,0.],[0.,3.],[-3.,0.],[0.,-3.]];
    let rz=[[2.75,0.],[2.,0.75],[1.25,0.],[2.,-0.75]];
    let ix=|i,j|4*(i%4)+j%4;
    let mut vertices=vec![];let mut faces=vec![];
    for i in 0..4 {for m in 0..4{
        vertices.push(Vec3::new(u[i][0]*rz[m][0],u[i][1]*rz[m][0],rz[m][1]));
        faces.push(vec![ix(i,m),ix(i+1,m),ix(i+1,m+1),ix(i,m+1)]);
    }}
    SubDMesh{name:"closed-regular-periodic".into(),vertices,faces,creases:Default::default(),reflect_plane:None}
}
fn cube()->SubDMesh {
    let p=[[-1.,-1.,-1.],[1.,-1.,-1.],[1.,1.,-1.],[-1.,1.,-1.],[-1.,-1.,1.],[1.,-1.,1.],[1.,1.,1.],[-1.,1.,1.]];
    SubDMesh{name:"extraordinary".into(),vertices:p.map(|v|Vec3::new(v[0],v[1],v[2])).to_vec(),faces:vec![vec![0,3,2,1],vec![4,5,6,7],vec![0,1,5,4],vec![1,2,6,5],vec![2,3,7,6],vec![3,0,4,7]],creases:Default::default(),reflect_plane:None}
}
#[cfg_attr(target_arch="wasm32",wasm_bindgen::prelude::wasm_bindgen)]
pub fn run()->Vec<u8>{
    let mut o=vec![];let m=cage();
    j(&mut o,"source:cage",&serde_json::json!({"schema":"tomo.subd-cage/1","name":m.name,"vertices":m.vertices,"faces":m.faces,"creases":[],"reflect_plane":null}));
    let p=regular_closed_limit_patches(&m).unwrap();assert_eq!(p.len(),16);j(&mut o,"source:patches",&p);
    let spans=p.iter().map(|p|{let g=p.control_vertex_ids;RegularSubdSpan{source_face:p.source_face,corners:[g[1][1],g[2][1],g[2][2],g[1][2]],controls:p.controls}}).collect::<Vec<_>>();
    let b=regular_subd_limit_closed(BodyId("periodic".into()),&spans,1e-9).unwrap();
    validate::validate(&b,1e-9).unwrap();
    assert_eq!((b.vertices.len(),b.edges.len(),b.faces.len(),b.coedges.len()),(16,32,16,64));
    let mut rev=spans.clone();rev.reverse();assert_eq!(regular_subd_limit_closed(b.id.clone(),&rev,1e-9).unwrap(),b);
    let moment=measure::volume_centroid(&b,1e-9).unwrap();assert!((moment.volume-37.21).abs()<1e-9&&moment.centroid.length()<1e-9);j(&mut o,"result:moments",&[moment.volume,moment.centroid.x,moment.centroid.y,moment.centroid.z]);
    let area=measure::spline_area_bounds(&b,1e-9,0.1).unwrap();assert!(area.lower<=117.33611698822371&&area.upper>=117.33611698822371);j(&mut o,"result:area-interval",&[area.lower,area.upper]);
    let q=measure::spline_bounds(&b,1e-9,1e-6).unwrap();j(&mut o,"result:bounds",&[q.min_lo,q.min_hi,q.max_lo,q.max_hi]);
    j(&mut o,"result:body",&b);
    for (s,n)in[(StepSchema::Ap214,"214"),(StepSchema::Ap242,"242")]{
       let raw=write_step(&b,s).unwrap();let back=read_step(&raw).unwrap();assert_eq!(back,b);assert_eq!(raw,write_step(&back,s).unwrap());frame(&mut o,&format!("result:step-{n}"),raw.as_bytes());j(&mut o,&format!("result:back-{n}"),&back);
    }
    let mut s=KernelSessionV2::new("cli-exact-subd-limit").unwrap();s.import_bodies_atomic_at(0,vec![b.clone()]).unwrap();
    let archive=s.export_checkpoint_json().unwrap();frame(&mut o,"result:checkpoint",archive.as_bytes());
    let mut cold=KernelSessionV2::import_checkpoint_json("cli-exact-subd-cold",&archive).unwrap();
    let id=EntityIdV2::from(&b.id);cold.execute(Cmd::Undo{}).unwrap();assert!(cold.body(&id).is_err());
    cold.execute(Cmd::Redo{}).unwrap();assert_eq!(cold.body(&id).unwrap(),&b);
    let err=regular_subd_limit_closed(BodyId("incomplete".into()),&spans[..15],1e-9).unwrap_err();frame(&mut o,"negative:incomplete",format!("{err:?}").as_bytes());
    let mut altered=spans.clone();altered[0].controls[0][0].x+=0.125;
    let err=regular_subd_limit_closed(BodyId("incoherent".into()),&altered,1e-9).unwrap_err();frame(&mut o,"negative:incoherent",format!("{err:?}").as_bytes());
    let mut crease=m.clone();crease.creases.insert((0,1),0.5);
    let e=regular_closed_limit_patches(&crease).unwrap_err();frame(&mut o,"negative:crease",format!("{e:?}").as_bytes());
    let c=cube();let e=regular_closed_limit_patches(&c).unwrap_err();frame(&mut o,"negative:extraordinary",format!("{e:?}").as_bytes());
    let bound=certified_refinement(&c,0.2,5).unwrap();assert!(bound.reached&&bound.approximation&&bound.level==5);j(&mut o,"extraordinary:bound",&bound);
    let under=certified_refinement(&c,0.1,5).unwrap();assert!(!under.reached&&under.approximation);j(&mut o,"extraordinary:unreached",&under);
    o
}
