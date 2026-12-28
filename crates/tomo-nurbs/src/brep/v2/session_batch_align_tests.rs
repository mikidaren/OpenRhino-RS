use super::*;
use crate::brep::v2::{primitives,BodyId};
fn pose(f:Plane)->RigidPlacement{RigidPlacement::try_from(f).unwrap()}
fn check_same(a:&BrepBodyV2,b:&BrepBodyV2){
    let mut normalized=b.clone();normalized.placement=a.placement;assert_eq!(a,&normalized);
    assert_eq!(a.placement.frame().x_axis,b.placement.frame().x_axis);
    let bytes=serde_json::to_vec(b).unwrap();assert_eq!(serde_json::from_slice::<BrepBodyV2>(&bytes).unwrap(),*b);
}
#[test]
fn cylinder_true_radii_and_distinct_axial_support_in_turned_frame(){
    // Local Z points toward world -Y; lower/upper along world Y invert.
    let f=Plane{origin:Vec3::new(10.,20.,30.),x_axis:Vec3::unit_x(),y_axis:Vec3::unit_z(),normal:-Vec3::unit_y()};
    let b=primitives::create_cylinder(BodyId("column".into()),pose(f),2.,5.).unwrap();
    for (axis,a,goal,origin) in [
        (KernelTransformAxisV2::X,Anchor::Min,12.,Vec3::new(14.,20.,30.)),
        (KernelTransformAxisV2::Z,Anchor::Max,12.,Vec3::new(10.,20.,10.)),
        (KernelTransformAxisV2::Y,Anchor::Min,12.,Vec3::new(10.,17.,30.)),
        (KernelTransformAxisV2::Y,Anchor::Max,12.,Vec3::new(10.,12.,30.)),
        (KernelTransformAxisV2::Y,Anchor::Center,12.,Vec3::new(10.,14.5,30.))]{
        let out=align(&b,axis,a,goal).unwrap();assert_eq!(out.placement.frame().origin,origin);check_same(&b,&out);
    }
}
#[test]
fn nonrepresentable_old_world_midpoint_is_not_a_reason_to_reject_exact_final_pose(){
    // At 2^53, 2^53+1 is not a binary64 value. A two-metre box centered
    // at world X=1 has the exactly representable final origin zero.
    let b=primitives::create_box(BodyId("box".into()),pose(Plane{origin:Vec3::new(2f64.powi(53),7.,8.),..Plane::xy()}),2.,3.,4.).unwrap();
    let out=align(&b,KernelTransformAxisV2::X,Anchor::Center,1.).unwrap();check_same(&b,&out);
    assert_eq!(out.placement.frame().origin,Vec3::new(0.,7.,8.));
    let normal=primitives::create_box(BodyId("q".into()),pose(Plane::xy()),2.,3.,4.).unwrap();
    assert!(align(&normal,KernelTransformAxisV2::X,Anchor::Center,-2f64.powi(53)).is_err());
}

#[test]
fn cardinal_align_accepts_actual_mouse_reference_on_rotated_decimal_box_with_bounded_residual(){
    let angle=std::f64::consts::PI/6.;let (sin,cos)=angle.sin_cos();
    let f=Plane{origin:Vec3::new(15.6,11.5,0.),x_axis:Vec3::new(cos,sin,0.),y_axis:Vec3::new(-sin,cos,0.),normal:Vec3::unit_z()};
    let b=primitives::create_box(BodyId("site".into()),pose(f),1.,1.,1.).unwrap();
    let goal=12.500000517768102;
    let out=align(&b,KernelTransformAxisV2::Y,Anchor::Center,goal).unwrap();
    check_same(&b,&out);
    let (mut lo,mut hi)=(f64::INFINITY,f64::NEG_INFINITY);
    for v in &out.vertices{let y=out.placement.world_point(v.position).unwrap().y;lo=lo.min(y);hi=hi.max(y);}
    assert!(((lo+hi)*0.5-goal).abs()<=GEOMETRY_TOLERANCE);
    assert_eq!(out.placement.frame().origin.x,f.origin.x);
    assert_eq!(out.placement.frame().origin.z,f.origin.z);
}

#[test]
fn cardinal_align_uses_certified_planar_support_after_oblique_scale(){
    let angle=std::f64::consts::PI/6.;let (si,co)=angle.sin_cos();
    let frame=Plane{origin:Vec3::new(15.6,11.5,0.),x_axis:Vec3::new(co,si,0.),y_axis:Vec3::new(-si,co,0.),normal:Vec3::unit_z()};
    let b=primitives::create_box(BodyId("scaled-site".into()),pose(frame),1.,1.,1.).unwrap();
    let s=transform_batch_body(&b,&BatchTransformV2::ScaleAxis{world_pivot:Vec3::new(14.5,10.5,0.),world_axis:Vec3::new(1.,0.2,0.).normalize(),factor:1.5}).unwrap();
    let goal=12.500000517768102;
    let out=align(&s,KernelTransformAxisV2::Y,Anchor::Center,goal).unwrap();
    check_same(&s,&out);
    let (mut lo,mut hi)=(f64::INFINITY,f64::NEG_INFINITY);
    for v in &out.vertices{let y=out.placement.world_point(v.position).unwrap().y;lo=lo.min(y);hi=hi.max(y);}
    assert!(((lo+hi)*0.5-goal).abs()<=GEOMETRY_TOLERANCE);
}
