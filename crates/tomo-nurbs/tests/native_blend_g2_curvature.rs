//! G2 is geometric curvature continuity, not equal second parameter
//! derivatives when the user changes endpoint speed with bulge handles.
use std::f64::consts::FRAC_PI_2;
use tomo_geom::{Plane,Vec3};
use tomo_nurbs::{nurbs_blend_curves,NurbsCurve};
use tomo_nurbs::brep::v2::{Curve3D,ParameterRange,extra_curve_ops::{blend_crv,curve3d_to_nurbs}};

fn v(x:f64,y:f64,z:f64)->Vec3 {Vec3::new(x,y,z)}
fn curvature(c:&NurbsCurve,u:f64)->Vec3{
    let first=c.derivative(u);let speed=first.length();assert!(speed>0.);
    let tangent=first.scale(1./speed);
    let second=c.second_derivative(u);
    (second-tangent*second.dot(tangent)).scale(1./(speed*speed))
}
fn near(actual:Vec3,expected:Vec3){assert!(actual.distance(expected)<1e-9,"{actual:?} vs {expected:?}");}
fn arc(origin:Vec3,radius:f64,min:f64,max:f64)->Curve3D{
    Curve3D::Arc{frame:Plane{origin,..Plane::xy()},radius,angles:ParameterRange{min,max}}
}

#[test]
fn native_arc_blends_keep_both_signed_curvature_vectors_for_all_bulges(){
    for reverse in [false,true]{
        let (a,b,ta,tb)=if reverse{
            (arc(v(0.,0.,0.),2.,FRAC_PI_2,2.*FRAC_PI_2),
             arc(v(0.,9.,0.),3.,-2.*FRAC_PI_2,-FRAC_PI_2),v(1.,0.,0.),v(-1.,0.,0.))
        }else{
            (arc(v(0.,0.,0.),2.,0.,FRAC_PI_2),
             arc(v(0.,9.,0.),3.,-FRAC_PI_2,0.),v(-1.,0.,0.),v(1.,0.,0.))
        };
        for (a_bulge,b_bulge) in [(0.5,2.),(1.,1.),(2.,0.5)]{
            let blend=curve3d_to_nurbs(&blend_crv(&a,&b,true,a_bulge,b_bulge).unwrap()).unwrap();
            assert_eq!(blend.degree,5);
            near(blend.evaluate(0.),v(0.,2.,0.));near(blend.evaluate(1.),v(0.,6.,0.));
            near(blend.tangent(0.),ta);near(blend.tangent(1.),tb);
            near(curvature(&blend,0.),v(0.,-0.5,0.));
            near(curvature(&blend,1.),v(0.,1./3.,0.));
        }
    }
}

#[test]
fn cubic_sources_preserve_speed_curvature_and_default_parameter_c2(){
    let a=NurbsCurve::from_control_points(&[v(0.,0.,0.),v(2.,0.,0.),v(4.,2.,0.),v(6.,2.,0.)],3,false).unwrap();
    let b=NurbsCurve::from_control_points(&[v(8.,4.,0.),v(8.,6.,0.),v(10.,8.,0.),v(12.,8.,0.)],3,false).unwrap();
    for (a_bulge,b_bulge) in [(0.5,2.),(1.,1.),(2.,0.5)]{
        let blend=nurbs_blend_curves(&a,&b,true,a_bulge,b_bulge).unwrap();
        let g1=nurbs_blend_curves(&a,&b,false,a_bulge,b_bulge).unwrap();
        assert_eq!(g1.degree,3);
        for c in [&blend,&g1]{
            near(c.evaluate(0.),a.end_point());near(c.evaluate(1.),b.start_point());
            near(c.derivative(0.),a.derivative(1.)*a_bulge);
            near(c.derivative(1.),b.derivative(0.)*b_bulge);
        }
        near(curvature(&blend,0.),v(0.,-1./3.,0.));
        near(curvature(&blend,1.),v(1./3.,0.,0.));
        near(blend.second_derivative(0.),a.second_derivative(1.)*(a_bulge*a_bulge));
        near(blend.second_derivative(1.),b.second_derivative(0.)*(b_bulge*b_bulge));
    }
}
