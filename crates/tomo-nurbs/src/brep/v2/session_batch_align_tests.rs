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
