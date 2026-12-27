//! Cyclic analytic Round Offset math. The session adapter supplies a certified
//! rigid source-relative plane and the actual (nonempty) linear knot spans.
use crate::brep::v2::{
    curve_2d::{curve_events::{intersect_curves, PairEvents}, Curve2D, CurveSense2D},
    deterministic_curve_angles as angles,
    projection::Dyadic,
};
use tomo_geom::Vec3;
use std::f64::consts::TAU;

type P = [f64; 2];

#[derive(Debug, PartialEq)]
pub(super) enum ClosedRoundError {
    InvalidRing,
    Unrepresentable,
    ConsumedRail,
    IntersectingRails,
}
type R<T> = Result<T, ClosedRoundError>;

fn sub([x, y]: P, [u, v]: P) -> P { [x-u, y-v] }
fn add([x, y]: P, [u, v]: P) -> P { [x+u, y+v] }
fn scale([x, y]: P, s: f64) -> P { [x*s, y*s] }
fn dot([x, y]: P, [u, v]: P) -> f64 { x.mul_add(u,y*v) }
fn cross([x, y]: P, [u, v]: P) -> f64 {
    let yu=y*u;
    x.mul_add(v,-yu)+(-y).mul_add(u,yu)
}
fn line(start:P,end:P)->Curve2D {Curve2D::Line{start,end}}

fn for_events(curve:Curve2D)->Vec<Curve2D> {
    match curve {
        Curve2D::Arc{center,radius,min,max,sense} if max>TAU => vec![
            Curve2D::Arc{center,radius,min,max:TAU,sense},
            Curve2D::Arc{center,radius,min:0.,max:max-TAU,sense},
        ],
        _=>vec![curve],
    }
}

// Both boxes enclose the complete finite curve. For circular geometry
// the whole disk is a conservative bound even at the angular seam; round
// center ± radius outward so floating-point cancellation cannot hide contact.
fn bounds(curve:Curve2D)->[P;2] {
    match curve {
        Curve2D::Line{start:a,end:b}=>[
            [a[0].min(b[0]),a[1].min(b[1])],[a[0].max(b[0]),a[1].max(b[1])],
        ],
        Curve2D::Arc{center,radius,..}|Curve2D::Circle{center,radius,..}=>[
            center.map(|v|(v-radius).next_down()),
            center.map(|v|(v+radius).next_up()),
        ],
    }
}

fn disjoint([a0,a1]:[P;2], [b0,b1]:[P;2])->bool {
    (0..2).any(|axis|a1[axis]<b0[axis] || b1[axis]<a0[axis])
}

fn certify_simple(spans:&[Curve2D])->R<()> {
    let count=spans.len();
    let boxes=spans.iter().copied().map(bounds).collect::<Vec<_>>();
    for (i,&first) in spans.iter().enumerate() {
        for (j,&last) in spans.iter().enumerate().skip(i+2) {
            if i==0&&j+1==count {continue;} // circular adjacency
            if disjoint(boxes[i],boxes[j]) {continue;}
            for a in for_events(first) {for b in for_events(last) {
                let contact=match intersect_curves(a,b).map_err(|_|ClosedRoundError::Unrepresentable)? {
                    PairEvents::Points(hits)=>!hits.is_empty(),
                    PairEvents::SharedSupport=>match (a,b) {
                        (Curve2D::Line{start:p,end:q},Curve2D::Line{start:r,end:s})=>{
                            let k=usize::from((p[1]-q[1]).abs()>(p[0]-q[0]).abs());
                            p[k].min(q[k]).max(r[k].min(s[k])) <= p[k].max(q[k]).min(r[k].max(s[k]))
                        }
                        (Curve2D::Arc{min:a,max:b,..},Curve2D::Arc{min:c,max:d,..})=>
                            a.max(c)<=b.min(d) || (a==0.&&d==TAU) || (c==0.&&b==TAU),
                        _=>true,
                    },
                };
                if contact {return Err(ClosedRoundError::IntersectingRails);}
            }}
        }
    }
    Ok(())
}

// Recognize redundancy before conversion to the local frame. Exact world
// float values, not a modeling distance, decide whether there is a turn.
fn joins_straight_forward(a:Vec3,b:Vec3,c:Vec3)->Option<bool>{
    let d=|x:f64,y:f64|Dyadic::from_f64(x).ok()?.sub(Dyadic::from_f64(y).ok()?).ok();
    let u=[d(b.x,a.x)?,d(b.y,a.y)?,d(b.z,a.z)?];
    let v=[d(c.x,b.x)?,d(c.y,b.y)?,d(c.z,b.z)?];
    let k=u.iter().position(|t|t.significand!=0)?;
    if v[k].significand==0 || u[k].significand.signum()!=v[k].significand.signum() {
        return Some(false);
    }
    for i in (0..3).filter(|&i|i!=k) {
        if u[k].mul(v[i]).ok()?.sub(u[i].mul(v[k]).ok()?).ok()?.significand!=0 {
            return Some(false);
        }
    }
    Some(true)
}

/// Collapse only interior points on a proven straight, same-direction world
/// support. Retain a literal seam and never bridge a genuine change of direction.
pub(super) fn coalesce_straight_closed(points:Vec<Vec3>)->Vec<Vec3>{
    if points.len()<4 || points.first()!=points.last() {return points;}
    let n=points.len()-1;
    let mut kept=Vec::with_capacity(points.len());
    for i in 0..n {
        if joins_straight_forward(points[(i+n-1)%n], points[i], points[(i+1)%n])!=Some(true) {
            kept.push(points[i]);
        }
    }
    if kept.len()<3 {return points;}
    kept.push(kept[0]);
    kept
}

/// Closed simple ring, with its literal first vertex repeated. The signed
/// distance is to the traversal's left; the caller retains native side-pick
/// and document authority. Offset output is lines and unwrapped circular arcs.
pub(super) fn closed_round_parts(points:&[P], distance:f64, model_tolerance:f64)->R<Vec<Curve2D>> {
    if points.len()<4 || points.first()!=points.last() || !distance.is_finite() ||
        points.iter().flatten().any(|v|!v.is_finite()) {
        return Err(ClosedRoundError::InvalidRing);
    }
    let n=points.len()-1;
    let source=points.windows(2).map(|p|line(p[0],p[1])).collect::<Vec<_>>();
    certify_simple(&source)?;
    if distance==0. {return Ok(source);}
    let verify=|p:P,origin:P,tangent:P| {
        if (cross(tangent,sub(p,origin))-distance).abs()<=model_tolerance {Ok(())}
        else {Err(ClosedRoundError::Unrepresentable)}
    };
    let mut rails=Vec::with_capacity(n);
    let mut directions=Vec::with_capacity(n);
    for p in points.windows(2) {
        let raw=sub(p[1],p[0]);
        let length=angles::radial_distance(raw[0],raw[1]);
        if !(length>0.&&length.is_finite()) {return Err(ClosedRoundError::InvalidRing);}
        let tangent=scale(raw,1./length);
        let normal=scale([-tangent[1],tangent[0]],distance);
        let shifted=[add(p[0],normal),add(p[1],normal)];
        if shifted[0]==p[0] || shifted[1]==p[1] {return Err(ClosedRoundError::Unrepresentable);}
        verify(shifted[0],p[0],tangent)?;
        verify(shifted[1],p[1],tangent)?;
        directions.push((raw,tangent,normal));
        rails.push(shifted);
    }

    let mut arcs=vec![None;n];
    for i in 0..n {
        let j=(i+1)%n;
        let center=points[i+1]; // points[n] is precisely the next rail's first point
        let (u0,u,du)=directions[i];
        let (v0,v,dv)=directions[j];
        let (turn,sin,cos)=(cross(u0,v0),cross(u,v).abs(),dot(u,v));
        if turn==0. {
            if cos<=0. {return Err(ClosedRoundError::InvalidRing);}
            let seam=rails[i][1];
            verify(seam,center,v)?;
            rails[j][0]=seam;
        } else if turn*distance>0. {
            let half=if cos>=0. {sin/(1.+cos)} else {(1.-cos)/sin};
            let seam=add(rails[i][1],scale(u,-distance.abs()*half));
            verify(seam,center,u)?;
            verify(seam,center,v)?;
            rails[i][1]=seam;
            rails[j][0]=seam;
        } else {
            let (dir,sense)=if turn>0. {(du,CurveSense2D::Forward)} else {(dv,CurveSense2D::Reversed)};
            let phase=angles::bearing(dir[0],dir[1]).rem_euclid(TAU);
            let min=if phase==TAU {0.} else {phase};
            let max=min+angles::bearing(cos,sin);
            if !(max>min) {return Err(ClosedRoundError::Unrepresentable);}
            for (t,p) in if sense==CurveSense2D::Forward {
                [(min,rails[i][1]),(max,rails[j][0])]
            } else {[(max,rails[i][1]),(min,rails[j][0])]} {
                let (s,c)=angles::sin_cos(t);
                let on=add(center,[distance.abs()*c,distance.abs()*s]);
                let error=sub(on,p);
                if angles::radial_distance(error[0],error[1])>model_tolerance {
                    return Err(ClosedRoundError::Unrepresentable);
                }
            }
            arcs[i]=Some(Curve2D::Arc{center,radius:distance.abs(),min,max,sense});
        }
    }
    let mut parts=Vec::with_capacity(n*2);
    for (([a,b],(_,u,_)),arc) in rails.into_iter().zip(directions).zip(arcs) {
        if !(dot(sub(b,a),u)>0.) {return Err(ClosedRoundError::ConsumedRail);}
        parts.push(line(a,b));
        parts.extend(arc);
    }
    certify_simple(&parts)?;
    Ok(parts)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a:P,b:P) {assert!(angles::radial_distance(a[0]-b[0],a[1]-b[1])<=1e-9,"{a:?} != {b:?}");}

    #[test]
    fn noncardinal_closed_triangle_has_three_tangent_arcs_including_the_last_to_first_corner() {
        let h=3_f64.sqrt();
        let vertices=[[0.,0.],[4.,0.],[2.,2.*h],[0.,0.]];
        for (points,distance,sense) in [
            (vertices,-1.,CurveSense2D::Forward),
            ([vertices[3],vertices[2],vertices[1],vertices[0]],1.,CurveSense2D::Reversed),
        ] {
            let parts=closed_round_parts(&points,distance,1e-9).unwrap();
            assert_eq!(parts.len(),6);
            let mut total_turn=0.;
            for i in 0..3 {
                let Curve2D::Line{start:p,end:q}=parts[2*i] else{panic!("rail");};
                let Curve2D::Arc{center,radius,min,max,sense:arc_sense}=parts[2*i+1] else {panic!("arc");};
                let Curve2D::Line{start:r,end:s}=parts[(2*i+2)%6] else {panic!("neighbor");};
                assert_eq!(center,points[i+1]);
                assert_eq!(radius,1.);
                assert_eq!(arc_sense,sense);
                total_turn+=max-min;
                let sign=if sense==CurveSense2D::Forward {1.} else {-1.};
                let [a,b]=if sign>0. {[min,max]} else {[max,min]};
                for (t,seam,tangent) in [(a,q,sub(q,p)),(b,r,sub(s,r))] {
                    let (y,x)=angles::sin_cos(t);
                    close(add(center,[x,y]),seam);
                    close([-y*sign,x*sign],scale(tangent,1./angles::radial_distance(tangent[0],tangent[1])));
                }
            }
            assert!((total_turn-TAU).abs()<=1e-12);
        }
    }

    #[test]
    fn only_literal_world_collinearity_can_coalesce_a_closed_seam_or_internal_vertex() {
        let a=Vec3::new(0.,0.,7.);
        let b=Vec3::new(1.3,0.,7.);
        let c=Vec3::new(4.,0.,7.);
        let d=Vec3::new(4.,4.,7.);
        let e=Vec3::new(0.,4.,7.);
        assert_eq!(coalesce_straight_closed(vec![a,b,c,d,e,a]),vec![a,c,d,e,a]);
        assert_eq!(coalesce_straight_closed(vec![b,c,d,e,a,b]),vec![c,d,e,a,c]);
        let almost=Vec3::new(1.3,-f64::EPSILON,7.);
        assert_eq!(coalesce_straight_closed(vec![a,almost,c,d,e,a]),vec![a,almost,c,d,e,a]);
        // This parallel turn is in Z and would be invisible in an XY projection.
        let lifted=Vec3::new(1.3,0.,7.+f64::EPSILON*4.);
        assert_eq!(coalesce_straight_closed(vec![a,lifted,c,d,e,a]),vec![a,lifted,c,d,e,a]);
        assert_eq!(joins_straight_forward(c,b,c),Some(false));
    }

    #[test]
    fn finite_disjoint_supports_do_not_hide_a_near_tangent_crossing() {
        let arc=Curve2D::Arc{center:[0.,0.],radius:1.,min:0.,
            max:std::f64::consts::FRAC_PI_2,sense:CurveSense2D::Forward};
        let y=1.-2_f64.powi(-20);
        let remote=line([2.,y],[3.,y]);
        let crossing=line([-0.1,y],[0.1,y]);
        let filler_a=line([4.,-2.],[5.,-2.]);
        let filler_b=line([4.,-3.],[5.,-3.]);
        assert!(disjoint(bounds(arc),bounds(remote)));
        assert!(!disjoint(bounds(arc),bounds(crossing)));
        assert_eq!(certify_simple(&[arc,filler_a,remote,filler_b]),Ok(()));
        assert_eq!(certify_simple(&[arc,filler_a,crossing,filler_b]),Err(ClosedRoundError::IntersectingRails));
    }

    #[test]
    fn inside_each_triangle_rail_meets_in_a_true_miter_and_collapse_is_not_hidden() {
        let h=3_f64.sqrt();
        let d=0.5;
        let points=[[0.,0.],[4.,0.],[2.,2.*h],[0.,0.]];
        let parts=closed_round_parts(&points,d,1e-9).unwrap();
        assert_eq!(parts.len(),3);
        let vertices=[[h*d,d],[4.-h*d,d],[2.,2.*h-2.*d]];
        for (i,part) in parts.into_iter().enumerate() {
            let Curve2D::Line{start,end}=part else{panic!("inside miter");};
            close(start,vertices[i]);
            close(end,vertices[(i+1)%3]);
        }
        assert_eq!(closed_round_parts(&points,1.5,1e-9),Err(ClosedRoundError::ConsumedRail));
    }
}
