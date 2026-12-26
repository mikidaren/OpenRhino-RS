use super::*;
use crate::brep::v2::{measure::measure,primitives::create_box,tessellate::tessellate,
    sweep_extrude::{create_extrude_profile,PlanarProfile,ProfileSegment}};
const T:f64=1e-9;
fn box_body()->BrepBodyV2{
    create_box(BodyId("rim".into()),RigidPlacement::try_from(Plane::xy()).unwrap(),4.,3.,2.).unwrap()
}
fn pick(b:&BrepBodyV2,r:f64)->Vec<(EdgeId,f64,FaceId)>{
    let top=b.vertices.iter().map(|v|v.position.z).fold(f64::NEG_INFINITY,f64::max);
    b.edges.iter().filter(|e|matches!(e.curve,Curve3D::Line{start,end} if (start.z-top).abs()<=T&&(end.z-top).abs()<=T))
        .enumerate().map(|(i,e)|(e.id.clone(),r,FaceId(format!("mitre-{i}")))).collect()
}
fn checked(b:&BrepBodyV2,r:f64)->BrepBodyV2{
    let edges=pick(b,r);assert!(owns_full_rim(b,&edges));
    let out=fillet_rim(b,&edges,T).unwrap().body;
    validate::validate(&out,T).unwrap();
    let proof=certificate(&out,T).unwrap();
    assert!((proof.rim.radius-r).abs()<T);
    for (i,_,f) in &edges{
        assert!(out.edges.iter().all(|e|&e.id!=i));
        assert!(out.faces.iter().any(|x|&x.id==f&&matches!(&x.surface,Surface3D::NurbsSurface{surface:s} if (s.degree_u,s.degree_v,s.num_u,s.num_v)==(2,1,3,2))));
    }
    assert_eq!(out.faces.len(),2*edges.len()+2);
    assert_eq!(out.edges.iter().filter(|e|matches!(e.curve,Curve3D::NurbsCurve{..})).count(),edges.len());
    let d=tessellate(&out,1e-3).unwrap();
    assert_eq!(d.triangle_face_ids.len(),d.mesh.triangle_count());
    assert!(edges.iter().all(|(_,_,f)|d.triangle_face_ids.contains(f)));
    let encoded=serde_json::to_string(&out).unwrap();
    let cold:BrepBodyV2=serde_json::from_str(&encoded).unwrap();
    validate::validate(&cold,T).unwrap();
    assert_eq!(cold,out);
    out
}
#[test]
fn all_four_top_edges_make_true_shared_cylinder_mitre_seams_with_analytic_properties(){
    let b=box_body();let r=0.2;
    let out=checked(&b,r);
    let m=measure(&out).unwrap();
    let expected=24.-14.*r*r*(1.-PI/4.)+4.*r*r*r*(5./3.-PI/2.);
    assert!((m.volume-expected).abs()<T);
    let area=12.+(4.-2.*r)*(3.-2.*r)+14.*(2.-r)+r*((14.-8.*r)*Q+8.*r);
    assert!((m.area-area).abs()<T);
    assert!((m.centroid.x-2.).abs()<T&&(m.centroid.y-1.5).abs()<T&&m.centroid.z<1.);
    // Each shared miter is a native rational quarter ellipse, not a line or
    // approximate circular seam and not an added spherical vertex fillet.
    for e in &out.edges{
        if let Curve3D::NurbsCurve{curve}=&e.curve{
            assert_eq!(curve.control_points.iter().map(|p|p.weight).collect::<Vec<_>>(),[1.,W,1.]);
            assert_eq!(out.coedges.iter().filter(|c|c.edge==e.id).count(),2);
        }
    }
}
#[test]
fn decimal_origin_and_rigid_thirty_degree_box_preserve_local_exact_rim(){
    let mut b=box_body();
    let translated=RigidPlacement::try_from(Plane{origin:Vec3::new(0.15,0.23,0.),..Plane::xy()}).unwrap();
    b.placement=translated;
    let r=0.2;
    let baseline=measure(&checked(&b,r)).unwrap();
    let rotated=transform::rotate_body(&b,Vec3::zero(),Vec3::new(1.,1.,1.),PI/6.,T).unwrap().body;
    let result=measure(&checked(&rotated,r)).unwrap();
    assert!((result.volume-baseline.volume).abs()<T&&(result.area-baseline.area).abs()<T);
}
#[test]
fn genuine_convex_nonrectangular_normal_prism_cap_rim(){
    let p=[[0.,0.],[4.,0.],[3.,2.],[1.,2.]];
    let b=create_extrude_profile(BodyId("trapezoid".into()),&PlanarProfile{frame:Plane::xy(),
        outer:(0..p.len()).map(|i|ProfileSegment::Line{start:p[i],end:p[(i+1)%p.len()]}).collect(),
        holes:vec![]},Vec3::new(0.,0.,3.),T).unwrap();
    let rounded=checked(&b,0.2);
    assert!(measure(&rounded).unwrap().volume<measure(&b).unwrap().volume);
}
#[test]
fn changed_rational_mitre_weight_or_cap_consuming_radius_is_not_a_valid_exact_rim(){
    let b=box_body();
    let mut out=checked(&b,0.2);
    let c=out.edges.iter_mut().find_map(|e|if let Curve3D::NurbsCurve{curve}=&mut e.curve{Some(curve)}else{None}).unwrap();
    c.control_points[1].weight=0.8;
    assert!(validate::validate(&out,T).is_err());
    assert!(fillet_rim(&b,&pick(&b,1.5),T).is_err());
}

#[test]
fn actual_oblique_scale1d_stock_accepts_top_rim_with_engineering_charts(){
    use crate::brep::v2::{command::{EntityIdV2,KernelCommandV2},session::{KernelSessionV2,session_batch_types::{BatchTargetV2,BatchTransformV2}}};
    let b=box_body();
    let id=EntityIdV2(b.id.0.clone());
    let mut s=KernelSessionV2::new("oblique-scale-stock").unwrap();
    s.execute(KernelCommandV2::ImportBrep{archive:serde_json::to_string(&b).unwrap()}).unwrap();
    s.execute(KernelCommandV2::TransformBatch{
        targets:vec![BatchTargetV2::Entity{id:id.clone()}],
        transform:BatchTransformV2::ScaleAxis{
            world_pivot:Vec3::zero(),world_axis:Vec3::new(1.,1.,0.),factor:1.5,
        },
    }).unwrap();
    let stock=s.body(&id).unwrap();
    let dirs=stock.edges.iter().filter_map(|e|match e.curve{
        Curve3D::Line{start,end} if (start.z-2.).abs()<T&&(end.z-2.).abs()<T=>Some((end-start).normalize()),
        _=>None,
    }).collect::<Vec<_>>();
    assert_eq!(dirs.len(),4);
    assert!(dirs.iter().any(|x|dirs.iter().any(|y|{let z=x.dot(*y).abs();z>0.1&&z<0.9})));
    let out=checked(stock,0.2);
    assert!(measure(&out).unwrap().volume<measure(stock).unwrap().volume);
}
