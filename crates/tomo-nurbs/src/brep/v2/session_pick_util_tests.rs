use super::*;
fn p(x:f64,y:f64)->Vec3 {Vec3::new(x,y,0.)}
#[test]
fn pick_close_bridge_and_simplify_preserve_exact_line_locus(){
    let c=polyline(vec![p(0.,0.),p(2.,0.),p(4.,0.),p(4.,3.)],false).unwrap();
    let closed=close_pick_curve(&c).unwrap();
    let Curve3D::NurbsCurve{curve:n}=closed else{panic!("closed chain")};
    assert!(n.closed);assert_eq!(n.control_points.first(),n.control_points.last());
    assert_eq!(n.knots,vec![0.,0.,1.,2.,3.,4.,4.]);
    let s=simplify_pick_curve(&c).unwrap();
    assert_eq!(line_points(&s).unwrap(),vec![p(0.,0.),p(4.,0.),p(4.,3.)]);
    let line=polyline(vec![p(0.,0.),p(2.,0.),p(4.,0.)],false).unwrap();
    assert_eq!(simplify_pick_curve(&line).unwrap(),Curve3D::Line{start:p(0.,0.),end:p(4.,0.)});
    assert!(close_pick_curve(&line).is_err());
}
#[test]
fn pick_division_metric_remainder_and_cardinal(){
    let line=Curve3D::Line{start:p(0.,0.),end:p(2.,2.)};
    assert_eq!(divide_pick_curve(&line,&PickDivideV2::Count{count:2}).unwrap(),vec![p(0.,0.),p(1.,1.),p(2.,2.)]);
    assert!(divide_pick_curve(&line,&PickDivideV2::Length{length:1.}).is_err());
    let chain=polyline(vec![p(0.,0.),p(4.,0.),p(4.,3.)],false).unwrap();
    assert_eq!(divide_pick_curve(&chain,&PickDivideV2::Length{length:2.}).unwrap(),
        vec![p(0.,0.),p(2.,0.),p(4.,0.),p(4.,2.),p(4.,3.)]);
    let circle=Curve3D::Circle{frame:tomo_geom::Plane::xy(),radius:2.};
    assert_eq!(divide_pick_curve(&circle,&PickDivideV2::Count{count:4}).unwrap(),
        vec![p(2.,0.),p(0.,2.),p(-2.,0.),p(0.,-2.),p(2.,0.)]);
    assert!(divide_pick_curve(&circle,&PickDivideV2::Count{count:3}).is_err());
}
#[test]
fn pick_projection_raw_noncardinal_exact_and_rational_controls(){
    let c=Curve3D::Line{start:Vec3::new(3.,1.,5.),end:Vec3::new(5.,1.,6.)};
    assert_eq!(project_pick_curve(&c,Vec3::zero(),p(1.,1.)).unwrap(),
        Curve3D::Line{start:Vec3::new(1.,-1.,5.),end:Vec3::new(2.,-2.,6.)});
    let bad=Curve3D::Line{start:p(1.,0.),end:p(5.,0.)};
    assert!(project_pick_curve(&bad,Vec3::zero(),p(1.,2.)).is_err());
    let c=Curve3D::NurbsCurve{curve:NurbsCurve::new(2,vec![0.,0.,0.,1.,1.,1.],
        vec![ControlPoint::new(Vec3::new(1.,2.,3.),1.),ControlPoint::new(Vec3::new(3.,2.,4.),0.5),
             ControlPoint::new(Vec3::new(4.,3.,5.),2.)],false).unwrap()};
    let s=project_pick_curve(&c,Vec3::zero(),Vec3::unit_z()).unwrap();
    let (Curve3D::NurbsCurve{curve:a},Curve3D::NurbsCurve{curve:b})=(c,s) else{panic!()};
    assert_eq!(a.knots,b.knots);
    for (p,q) in a.control_points.iter().zip(b.control_points){assert_eq!(p.weight,q.weight);assert_eq!(q.pos,Vec3::new(p.pos.x,p.pos.y,0.));}
}
#[test]
fn pick_projection_real_bounded_face_and_escape(){
    use crate::brep::v2::sweep_extrude::{PlanarProfile,ProfileSegment,create_planar_srf};
    let corners=[[0.,0.],[6.,0.],[6.,4.],[0.,4.]];
    let profile=PlanarProfile{frame:tomo_geom::Plane{origin:Vec3::new(0.,0.,4.),..tomo_geom::Plane::xy()},
        outer:(0..4).map(|i|ProfileSegment::Line{start:corners[i],end:corners[(i+1)%4]}).collect(),holes:vec![]};
    let target=create_planar_srf(BodyId("target".into()),&profile,GEOMETRY_TOLERANCE).unwrap();
    let face=&target.faces[0].id;
    let source=Curve3D::Line{start:p(1.,1.),end:p(2.,2.)};
    assert_eq!(project_pick_face(&source,&target,face,Vec3::new(1.,0.,4.)).unwrap(),
        Curve3D::Line{start:Vec3::new(2.,1.,4.),end:Vec3::new(3.,2.,4.)});
    assert!(project_pick_face(&source,&target,face,-Vec3::unit_z()).is_err());
    assert!(project_pick_face(&source,&target,face,Vec3::new(6.,0.,4.)).is_err());
}
