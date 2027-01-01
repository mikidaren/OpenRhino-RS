use super::*;
use crate::ControlPoint;

fn make(p:usize,knots:Vec<f64>,data:&[[f64;3]])->NurbsCurve{
    NurbsCurve::new(p,knots,data.iter().map(|&[x,y,w]|
        ControlPoint::new(Vec3::new(x,y,0.),w)).collect(),false).unwrap()
}
fn clamped(p:usize,t:f64,data:&[[f64;3]])->NurbsCurve{
    make(p,[vec![0.;p+1],vec![t;p+1]].concat(),data)
}
fn expect_ends(c:&NurbsCurve,tangent:Vec3,k:Vec3){
    for (curve,end) in [(c.clone(),false),(c.reverse(),true)]{
        let Stationary::Finite{tangent:t,curvature} = stationary_jet(&curve,end)
            else{panic!("expected an exact finite endpoint germ")};
        assert!(t.distance(tangent)<1e-14);
        assert!(curvature.distance(k)<1e-14);
    }
}
#[test]
fn true_cusp_and_finite_or_zero_stationary_curvature_have_distinct_jets(){
    let cusp=clamped(3,1.,&[[0.,0.,1.],[0.,0.,1.],[1.,0.,1.],[3.,1.,1.]]);
    assert_eq!(stationary_jet(&cusp,false),Stationary::Divergent{leading:2,transverse:3});
    assert_eq!(stationary_jet(&cusp.reverse(),true),Stationary::Divergent{leading:2,transverse:3});
    let finite=[[0.,0.,1.],[0.,0.,1.],[0.5,0.,1.],[1.5,0.,1.],[3.,9.,1.]];
    // Common gauges cover exact dyadic binaries with an extremely short
    // physical knot interval. The same geometry has the same jet.
    for t in [1.,1e-155]{
        expect_ends(&clamped(4,t,&finite),Vec3::unit_x(),Vec3::unit_y()*2.);
    }
    let flat=clamped(5,1.,&[[0.,0.,1.],[0.,0.,1.],[1.,0.,1.],[3.,0.,1.],[6.,0.,1.],[10.,100.,1.]]);
    expect_ends(&flat,Vec3::unit_x(),Vec3::zero());
    // A line germ need not remain monotone across the entire active span.
    let turn_later=clamped(3,1.,&[[0.,0.,1.],[0.,0.,1.],[1.,0.,1.],[-2.,0.,1.]]);
    expect_ends(&turn_later,Vec3::unit_x(),Vec3::zero());
    let constant=make(2,vec![0.,0.,0.,0.5,0.5,1.,1.,1.],&[
        [0.,0.,1.],[0.,0.,1.],[0.,0.,1.],[1.,0.,1.],[3.,1.,1.]
    ]);
    assert_eq!(stationary_jet(&constant,false),Stationary::Constant);
}
#[test]
fn weighted_and_nondyadic_knot_ratios_keep_exact_finite_curvature(){
    let rational=clamped(4,1.,&[
        [0.,0.,1.],[0.,0.,1.25],[14.,0.,1.5],[36.,0.,1.75],[63.,7938.,2.]
    ]);
    expect_ends(&rational,Vec3::unit_x(),Vec3::unit_y()*2.);
    // The two inserted knots are dyadic, but local Cox/de Boor ratios
    // include 1/3. The control net is the exact same polynomial.
    let inserted=make(4,vec![0.,0.,0.,0.,0.,0.25,0.75,1.,1.,1.,1.,1.],&[
        [0.,0.,1.],[0.,0.,1.],[3./32.,0.,1.],[19./32.,0.,1.],[51./32.,27./16.,1.],
        [21./8.,27./4.,1.],[3.,9.,1.]
    ]);
    expect_ends(&inserted,Vec3::unit_x(),Vec3::unit_y()*2.);
    let diagonal=clamped(4,1.,&[
        [0.,0.,1.],[0.,0.,1.],[0.5,0.5,1.],[1.5,1.5,1.],[3.,12.,1.]
    ]);
    expect_ends(&diagonal,Vec3::new(1.,1.,0.)*(1./2_f64.sqrt()),Vec3::new(-0.5,0.5,0.));
}
