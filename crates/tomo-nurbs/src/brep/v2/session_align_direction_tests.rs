use super::*;
use crate::brep::v2::{primitives,BodyId};
fn v(x:f64,y:f64,z:f64)->Vec3{Vec3::new(x,y,z)}
fn close(a:Vec3,b:Vec3){assert!((a-b).length()<1e-8,"{a:?} {b:?}");}
#[test]
fn inclined_points_and_lines_match_an_independent_rational_witness(){
    let goal=v(7.,4.,2.);let w=v(3.,4.,0.);let dir=Direction::new(w,goal).unwrap();
    close(dir.point(v(1.,2.,4.)).unwrap(),v(1.+78./25.,2.+104./25.,4.));
    let line=Curve3D::Line{start:v(-3.,2.,1.),end:v(4.,-2.,3.)};
    let Curve3D::Line{start,end}=dir.curve(&line,Anchor::Min).unwrap() else{panic!()};
    close(start,v(-3.+114./25.,2.+152./25.,1.));
    close(end,v(4.+114./25.,-2.+152./25.,3.));
    let reverse=Direction::new(w*(-2.),goal).unwrap();
    let Curve3D::Line{start:r,end:s}=reverse.curve(&line,Anchor::Max).unwrap() else{panic!()};
    close(start,r);close(end,s);
}
#[test]
fn true_round_cylinder_support_and_irrational_circle_amplitude(){
    let goal=v(7.,4.,0.);let d=Direction::new(v(3.,4.,0.),goal).unwrap();
    let p=RigidPlacement::try_from(Plane{origin:v(3.,-2.,0.),..Plane::xy()}).unwrap();
    let b=primitives::create_cylinder(BodyId("col".into()),p,2.,5.).unwrap();
    let mut out=d.body(&b,Anchor::Min).unwrap();
    close(out.placement.frame().origin,v(3.+138./25.,-2.+184./25.,0.));out.placement=b.placement;assert_eq!(out,b);
    let c=Curve3D::Circle{frame:Plane::xy(),radius:1.};let oblique=Direction::new(v(1.,1.,1.),Vec3::zero()).unwrap();
    let Curve3D::Circle{frame,radius}=oblique.curve(&c,Anchor::Max).unwrap() else{panic!()};
    let a=-2f64.sqrt()/3.;close(frame.origin,v(a,a,a));assert_eq!(radius,1.);assert_eq!(frame.x_axis,Vec3::unit_x());
}
#[test]
fn invalid_direction_and_unresolvable_final_survey_position_do_not_claim_success(){
    assert!(Direction::new(Vec3::zero(),Vec3::zero()).is_err());
    assert!(Direction::new(v(f64::INFINITY,1.,0.),Vec3::zero()).is_err());
    let d=Direction::new(v(1.,1.,0.),v(1e15,2.,0.)).unwrap();
    assert!(d.point(v(1e15,1.99,0.)).is_err());
}
