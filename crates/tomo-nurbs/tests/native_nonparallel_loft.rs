//! Independent nonparallel closed native loft fixtures. Expected moments
//! are from rational polynomial integration of the authored station frames,
//! not display triangles or the new kernel's own quadrature.
use std::collections::{BTreeMap,BTreeSet};
use tomo_geom::Vec3;
use tomo_nurbs::brep::v2::{BodyId,BrepBodyV2,ShellKind,Surface3D,
    command::{EntityIdV2,KernelCommandV2},session::KernelSessionV2,
    ruled_tower::create_from_rings,measure::volume_centroid,tessellate::tessellate,validate::validate};
const T:f64=1e-9;
fn p(x:f64,y:f64,z:f64)->Vec3{Vec3::new(x,y,z)}
fn frames()->[[Vec3;3];3]{
    [
        [p(0.,0.,0.),p(6.,0.,0.),p(0.,4.,0.)],
        [p(0.5,0.25,3.),p(4.,0.,0.6),p(0.,3.,-0.3)],
        [p(-0.2,0.6,7.),p(3.,0.6,-0.3),p(-0.5,2.5,0.8)]
    ]
}
fn rings(quad:bool)->Vec<Vec<Vec3>>{
    let corners=[[0.,0.],[1.,0.],[1.,1.],[0.,1.]];
    frames().into_iter().map(|[origin,u,v]|corners[..if quad{4}else{3}].iter()
        .map(|[x,y]|origin+u* *x+v* *y).collect()).collect()
}
fn check_closed_display(b:&BrepBodyV2,n:usize){
    assert_eq!(b.shells[0].kind,ShellKind::Outer);
    assert_eq!(b.shells[0].id.0,"ruled:affine-loft");
    assert_eq!((b.vertices.len(),b.edges.len(),b.faces.len()),(3*n,5*n,2*n+2));
    assert!(b.coedges.iter().all(|c|c.twin.is_some()));
    for face in &b.faces[..2*n]{
        let Surface3D::NurbsSurface{surface}=&face.surface else{panic!("authored bilinear support")};
        assert_eq!((surface.degree_u,surface.degree_v,surface.num_u,surface.num_v),(1,1,2,2));
    }
    let Surface3D::Plane{frame:low}=&b.faces[2*n].surface else{panic!("first cap")};
    let Surface3D::Plane{frame:high}=&b.faces[2*n+1].surface else{panic!("last cap")};
    assert!(low.normal.dot(high.normal).abs()<0.99,"cap planes are truly nonparallel");
    let d=tessellate(b,0.001).unwrap();
    assert_eq!(d.triangle_face_ids.iter().collect::<BTreeSet<_>>().len(),2*n+2);
    assert_eq!(d.edge_segment_ids.iter().collect::<BTreeSet<_>>().len(),5*n);
    let bits=|i:u32|d.mesh.positions[i as usize].map(|v|if v==0.{0}else{v.to_bits()});
    let mut edge_uses=BTreeMap::new();
    for t in d.mesh.indices.chunks_exact(3){
        for i in 0..3{
           let(a,b)=(bits(t[i]),bits(t[(i+1)%3]));
           let (edge,sign)=if a<b{((a,b),1)}else{((b,a),-1)};
           let counts=edge_uses.entry(edge).or_insert((0,0));counts.0+=1;counts.1+=sign;
        }
    }
    assert!(edge_uses.values().all(|v|*v==(2,0)),"actual display is not packed closed oriented manifold");
}
fn verify(quad:bool,reverse:bool,map:impl Fn(Vec3)->Vec3){
    let n=if quad{4}else{3};
    let mut source=rings(quad).into_iter().map(|r|r.into_iter().map(&map).collect()).collect::<Vec<Vec<_>>>();
    if reverse{source.reverse();}
    let b=create_from_rings(BodyId("independent-stations".into()),&source,T).unwrap();
    validate(&b,T).unwrap();
    check_closed_display(&b,n);
    for &q in source.iter().flatten(){
        assert!(b.vertices.iter().any(|v|b.placement.world_point(v.position).unwrap().distance(q)<T),"{q:?}");
    }
    let (v,c)=if quad{
        (96.169,p(111401111./46161120.,22073767./11540280.,4480263./1538704.))
    }else{
        (47.94825,p(36907679./11507580.,4265267./3068688.,65034559./23015160.))
    };
    let m=volume_centroid(&b,T).unwrap();
    assert!((m.volume-v).abs()<1e-8,"{} != {v}",m.volume);
    assert!(m.centroid.distance(map(c))<1e-8,"{:?} != {:?}",m.centroid,map(c));
    let mut doc=KernelSessionV2::new("independent-stations").unwrap();
    doc.import_bodies_atomic_at(0,vec![b.clone()]).unwrap();
    doc.execute(KernelCommandV2::Undo{}).unwrap();
    assert_eq!(doc.entities().count(),0);
    doc.execute(KernelCommandV2::Redo{}).unwrap();
    let saved=doc.export_checkpoint_json().unwrap();
    let cold=KernelSessionV2::import_checkpoint_json("independent-cold",&saved).unwrap();
    let restored=cold.body(&EntityIdV2("independent-stations".into())).unwrap();
    assert_eq!(restored,&b);
    assert_eq!(cold.export_checkpoint_json().unwrap(),saved);
}
#[test]fn true_nonparallel_quadrilaterals_closed_native_volume(){verify(true,false,|p|p)}
#[test]fn true_nonparallel_triangles_closed_native_volume(){verify(false,false,|p|p)}
#[test]fn nonparallel_descending_and_globally_rotated_frames(){
    let angle=31f64.to_radians();let (s,c)=angle.sin_cos();
    verify(true,true,|v|p(12.+c*v.x+s*v.z,-2.5+v.y,0.15-s*v.x+c*v.z));
}
#[test]fn folded_corner_order_and_invalid_station_plane_are_not_closed_lofts(){
    let mut r=rings(true);r[1].swap(1,2);
    assert!(create_from_rings(BodyId("fold".into()),&r,T).is_err());
    let mut r=rings(true);r[1][0].z+=0.2;
    assert!(create_from_rings(BodyId("nonplanar".into()),&r,T).is_err());
}
