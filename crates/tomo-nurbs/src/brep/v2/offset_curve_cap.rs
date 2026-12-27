//! Exact analytic caps between the two offset rails of an authored open curve.
use crate::brep::v2::{
    curve_2d::{Curve2D, CurveSense2D},
    deterministic_curve_angles as angles,
};
use std::f64::consts::{PI, TAU};

type P = [f64; 2];

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Cap {
    Flat,
    Round,
}

#[derive(Debug, PartialEq)]
pub(super) enum CapError {
    InvalidRail,
    Unrepresentable,
}

fn sub([a,b]:P,[x,y]:P)->P {[a-x,b-y]}
fn add([a,b]:P,[x,y]:P)->P {[a+x,b+y]}
fn norm([x,y]:P)->f64 {angles::radial_distance(x,y)}
fn line(start:P,end:P)->Curve2D {Curve2D::Line{start,end}}

pub(super) fn end_cap(center:P,start:P,end:P,distance:f64,cap:Cap,tolerance:f64)
    ->Result<Curve2D,CapError>
{
    if cap==Cap::Flat { return Ok(line(start,end)); }
    let [x,y]=sub(end,center);
    let phase=angles::bearing(x,y).rem_euclid(TAU);
    let min=if phase==TAU {0.} else {phase};
    let max=min+PI;
    for (t,p) in [(min,end),(max,start)] {
        let (s,c)=angles::sin_cos(t);
        if norm(sub(add(center,[c*distance,s*distance]),p))>tolerance {
            return Err(CapError::Unrepresentable);
        }
    }
    Ok(Curve2D::Arc {center,radius:distance,min,max,sense:CurveSense2D::Reversed})
}

/// A conservative finite-span box. Quadrant extrema are exact. The
/// endpoint padding covers the fixed Taylor evaluation and reduction roundoff
/// on the bounded [0, 2 TAU] cap phases; it cannot enlarge contact topology.
pub(super) fn bounds(curve:Curve2D)->[P;2] {
    let (center,radius,min,max)=match curve {
        Curve2D::Line {start,end}=>return [
            [start[0].min(end[0]),start[1].min(end[1])],
            [start[0].max(end[0]),start[1].max(end[1])],
        ],
        Curve2D::Arc {center,radius,min,max,..}=>(center,radius,min,max),
        Curve2D::Circle {center,radius,..}=>return [
            center.map(|x|(x-radius).next_down()),center.map(|x|(x+radius).next_up()),
        ],
    };
    let error=64.*f64::EPSILON;
    let (s0,c0)=angles::sin_cos(min);
    let (s1,c1)=angles::sin_cos(max);
    let mut lo=[(c0.min(c1)-error).max(-1.),(s0.min(s1)-error).max(-1.)];
    let mut hi=[(c0.max(c1)+error).min(1.),(s0.max(s1)+error).min(1.)];
    for q in 0..=8 {
        let phase=q as f64*std::f64::consts::FRAC_PI_2;
        if phase<min-error||phase>max+error {continue;}
        match q%4 {0=>hi[0]=1.,1=>hi[1]=1.,2=>lo[0]=-1.,_=>lo[1]=-1.}
    }
    [
        std::array::from_fn(|i|radius.mul_add(lo[i],center[i]).next_down()),
        std::array::from_fn(|i|radius.mul_add(hi[i],center[i]).next_up()),
    ]
}

/// Clockwise closed analytic outline. Round ends lie on the original
/// endpoint circles, not on a sampled rail or a fitted control polygon.
pub(super) fn line_cap(
    start:P, end:P, distance:f64, cap:Cap, model_tolerance:f64,
)->Result<[Curve2D;4],CapError> {
    let [x,y]=sub(end,start);
    let length=norm([x,y]);
    if !(length>0. && length.is_finite() && distance>0. && distance.is_finite()) {
        return Err(CapError::InvalidRail);
    }
    let u=[x/length,y/length];
    let n=[-u[1],u[0]];
    let [nx,ny]=n;
    let shift=[nx*distance,ny*distance];
    let [a,b,c,d]=[add(start,shift), add(end,shift), sub(end,shift), sub(start,shift)];
    for (p,o,sign) in [(a,start,1.),(b,end,1.),(c,end,-1.),(d,start,-1.)] {
        let delta=sub(p,o);
        let normal=n[0].mul_add(delta[0],n[1]*delta[1]);
        let along=u[0].mul_add(delta[0],u[1]*delta[1]);
        if p==o || norm([normal-sign*distance,along])>model_tolerance {
            return Err(CapError::Unrepresentable);
        }
    }
    Ok([line(a,b),end_cap(end,b,c,distance,cap,model_tolerance)?,
        line(c,d),end_cap(start,d,a,distance,cap,model_tolerance)?])
}

/// Concentric rails in the source's own rigid, center-local frame.
pub(super) fn arc_cap(radius:f64,min:f64,max:f64,distance:f64,cap:Cap,tolerance:f64)
    ->Result<[Curve2D;4],CapError>
{
    let inner=radius-distance;
    let outer=radius+distance;
    if !(inner>0. && outer.is_finite()) {return Err(CapError::InvalidRail);}
    if inner==radius || outer==radius {return Err(CapError::Unrepresentable);}
    let sweep=max-min;
    let phase=min.rem_euclid(TAU);
    let min=if phase==TAU {0.} else {phase};
    let max=min+sweep;
    let point=|r,t|{let(s,c)=angles::sin_cos(t);[r*c,r*s]};
    let arc=|radius,sense|Curve2D::Arc {center:[0.,0.],radius,min,max,sense};
    Ok([
        arc(inner,CurveSense2D::Forward),
        end_cap(point(radius,max),point(inner,max),point(outer,max),distance,cap,tolerance)?,
        arc(outer,CurveSense2D::Reversed),
        end_cap(point(radius,min),point(outer,min),point(inner,min),distance,cap,tolerance)?,
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flat_caps_have_only_finite_linear_rails_and_round_caps_have_true_g1_end_arcs() {
        let a=[4.,7.];
        let b=[10.,15.];
        let flat=line_cap(a,b,2.,Cap::Flat,1e-9).unwrap();
        let round=line_cap(a,b,2.,Cap::Round,1e-9).unwrap();
        assert_eq!(flat[0],round[0]);
        assert_eq!(flat[2],round[2]);
        assert!(flat.iter().all(|c|matches!(c,Curve2D::Line{..})));
        for (j,(center,away)) in [(b,[0.6,0.8]),(a,[-0.6,-0.8])].into_iter().enumerate() {
            let i=2*j+1;
            let Curve2D::Arc{center:o,radius,min,max,sense:CurveSense2D::Reversed}=round[i] else {panic!("native arc");};
            assert_eq!(o,center);
            assert_eq!(radius,2.);
            assert!((max-min-PI).abs()<1e-15);
            let (y,x)=angles::sin_cos(min+(max-min)*0.5);
            assert!(norm(sub([x,y],away))<1e-14);
            let Curve2D::Line {start:p,end:q}=flat[i] else {panic!("flat cap");};
            assert!((norm(sub(q,p))-4.).abs()<1e-14);
            for (t,neighbor) in [(max,(i+3)%4),(min,(i+1)%4)] {
                let Curve2D::Line{start,end}=round[neighbor] else {panic!("native rail");};
                let (s,c)=angles::sin_cos(t);
                let direction=sub(end,start);
                assert!(norm(sub([s,-c],[direction[0]/10.,direction[1]/10.]))<1e-14);
            }
        }
    }

    #[test]
    fn radius_is_not_a_maximum_or_angle_gate() {
        for cap in [Cap::Flat,Cap::Round] {
            assert!(line_cap([0.,0.],[1.,0.],10.,cap,1e-9).is_ok());
            assert_eq!(line_cap([0.,0.],[0.,0.],1.,cap,1e-9),Err(CapError::InvalidRail));
        }
    }
}
