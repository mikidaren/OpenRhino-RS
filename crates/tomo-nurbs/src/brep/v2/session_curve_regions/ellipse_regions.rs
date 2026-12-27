//! One authored affine ellipse and one finite line in its actual world plane.
use super::*;
use crate::brep::v2::curve_2d::curve_events::{intersect_curves, PairEvents};

pub(super) struct Plan {
    pub(super) boundaries: Vec<Curve3D>,
    // None keeps the ellipse; Some([]) consumes it.
    pub(super) ellipse_remainder: Option<Vec<Curve3D>>,
    pub(super) knife_interval: Option<[f64; 2]>,
}

struct Ellipse {
    plane: RigidPlacement,
    radii: [f64; 2],
}

impl Ellipse {
    fn point(&self, t:f64, weight:f64) -> Result<Vec3> {
        let (s,c)=angles::sin_cos(t);
        world(self.plane,[self.radii[0]*c/weight,self.radii[1]*s/weight])
    }

    fn arc(&self, [lo,hi]:[f64;2], chord:bool) -> Result<Curve3D> {
        let count=((hi-lo)/FRAC_PI_2).ceil() as usize;
        let first=self.point(lo,1.)?;
        let mut poles=vec![ControlPoint::new(first,1.)];
        let mut a=lo;
        for i in 1..=count {
            let b=if i==count {hi} else {(hi-lo).mul_add(i as f64/count as f64,lo)};
            let half=(b-a)*0.5;
            let w=angles::sin_cos(half).1;
            poles.push(ControlPoint::new(self.point(a+half,w)?,w));
            poles.push(ControlPoint::new(self.point(b,1.)?,1.));
            a=b;
        }
        if chord {
            let last=poles.last().unwrap().pos;
            poles.push(ControlPoint::new(last+(first-last)*0.5,1.));
            poles.push(ControlPoint::new(first,1.));
        }
        let n=(poles.len()-1)/2;
        let mut knots=vec![0.;3];
        for i in 1..n {knots.extend([i as f64;2]);}
        knots.extend([n as f64;3]);
        Ok(Curve3D::NurbsCurve {curve:NurbsCurve::unchecked(2,knots,poles,chord)})
    }

    fn normalized(&self,p:[f64;2])->[f64;2] {
        [p[0]/self.radii[0],p[1]/self.radii[1]]
    }

    fn contains_pick(&self,p:[f64;2],source_error:f64)->bool {
        let [x,y]=self.normalized(p);
        if !(x*x+y*y<1.) {return false;}
        ellipse_clearance(p,self.radii)>GEOMETRY_TOLERANCE+source_error
    }
}

// Ellipse authoring persists the affine image of the nine-point unit
// rational circle. All poles must certify this image, not just the four
// extremities, weights or display classification.
pub(super) fn basis(source: &Curve3D) -> Option<(Plane,[f64;2],f64)> {
    let curve=match source {
        Curve3D::Ellipse {frame,radius_x,radius_y} => return Some((*frame,[*radius_x,*radius_y],0.)),
        Curve3D::NurbsCurve {curve} if curve.degree==2 && curve.closed && curve.control_points.len()==9 => curve,
        _ => return None,
    };
    if rational_span::spans(curve).is_some() {return None;} // Keep the existing circular path.
    let poles=&curve.control_points;
    let gauge=poles[0].weight;
    if poles[0]!=poles[8] || !(gauge>0.) || poles.iter().enumerate().any(|(i,p)|
        p.weight/gauge != if i%2==0 {1.} else {std::f64::consts::FRAC_1_SQRT_2})
    {return None;}
    let k=&curve.knots;
    if k[..3]!=[k[2];3] || k[10..]!=[k[10];2]
        || !(0..4).all(|i|k[2+i*2]<k[3+i*2] && k[3+i*2]==k[4+i*2]) {return None;}
    let origin=poles[0].pos.lerp(poles[4].pos,0.5);
    let u=(poles[0].pos-poles[4].pos)*0.5;
    let v=(poles[2].pos-poles[6].pos)*0.5;
    let x_axis=u.normalize();
    let normal=u.cross(v).normalize();
    let y_axis=normal.cross(x_axis).normalize();
    let frame=Plane{origin,x_axis,y_axis,normal:x_axis.cross(y_axis)};
    RigidPlacement::try_from(frame).ok()?;
    let radii=[u.length(),v.dot(y_axis)];
    let expected=[[1.,0.],[1.,1.],[0.,1.],[-1.,1.],[-1.,0.],[-1.,-1.],[0.,-1.],[1.,-1.],[1.,0.]];
    let error=poles.iter().zip(expected).map(|(p,[x,y])|
        p.pos.distance(frame.point_at(x*radii[0],y*radii[1]))).fold(0.,f64::max);
    (error<=GEOMETRY_TOLERANCE).then_some((frame,radii,error))
}

fn rational_arc(curve:&NurbsCurve, [lo,hi]:[f64;2], chord:bool)->Result<Curve3D> {
    let (a,b)=curve.domain();
    let sub=|u,v|curve.subcurve(u,v).map_err(BrepV2Error::from);
    let mut result=if hi<=b {sub(lo,hi)?}
    else {
        let mut tail=sub(lo,b)?;
        let head=sub(a,a+(hi-b))?;
        tail.knots.pop();
        tail.knots.extend(head.knots.into_iter().skip(3).map(|t| (t-a)+b));
        tail.control_points.extend(head.control_points.into_iter().skip(1));
        tail
    };
    if chord {
        let first=result.control_points[0];
        let last=*result.control_points.last().unwrap();
        let (u,v)=result.domain();
        result.knots.pop();
        result.knots.extend([v+(v-u);3]);
        result.control_points.push(ControlPoint::new(last.pos.lerp(first.pos,0.5),1.));
        result.control_points.push(first);
        result.closed=true;
    }
    Ok(Curve3D::NurbsCurve{curve:result})
}

fn difference_of_products(a:f64,b:f64,c:f64,d:f64)->f64 {
    let cd=c*d;
    a.mul_add(b,-cd)+(-c).mul_add(d,cd)
}

// A line equation evaluated on original homogeneous Bernstein poles is
// itself quadratic. Positive weights preserve its sign and roots.
fn rational_crossings(
    curve:&NurbsCurve, plane:RigidPlacement, a:[f64;2], axis:[f64;2],
)->Result<Vec<[f64;2]>> {
    let side=|p:[f64;2]|difference_of_products(axis[0],p[1]-a[1],axis[1],p[0]-a[0]);
    let mut coeff=Vec::new();
    for p in &curve.control_points {coeff.push(side(uv(plane,p.pos)?)*p.weight);}
    let mut roots=Vec::new();
    for i in 0..4 {
        let j=2*i;
        let [h0,h1,h2]=[coeff[j],coeff[j+1],coeff[j+2]];
        let lo=curve.knots[j+2];
        let hi=curve.knots[j+3];
        // A knot on the line is a crossing only if its one-sided signs
        // differ. In particular a literal tangent is not two roots.
        if h0==0. {
            let previous=(j+8)%8;
            let sign=|u:f64,v:f64|if u==0. {v} else {u};
            let before=sign(coeff[(previous+7)%8],coeff[(previous+6)%8]);
            let after=sign(h1,h2);
            if before!=0. && after!=0. && (before>0.)!=(after>0.) {roots.push(lo);}
        }
        if [h0,h1,h2].iter().all(|&h|h>=0.) || [h0,h1,h2].iter().all(|&h|h<=0.) {continue;}
        // z=t/(1-t) turns the Bernstein polynomial into
        // h2*z²+2*h1*z+h0 without subtracting close power coefficients.
        let mut push=|z:f64| {
            if z.is_finite() && z>0. {
                let t=if z>1. {1./(1.+1./z)} else {z/(1.+z)};
                let parameter=(hi-lo).mul_add(t,lo);
                if lo<parameter && parameter<hi {roots.push(parameter);}
            }
        };
        if h2==0. {
            push(-0.5*h0/h1);
        } else {
            let disc=difference_of_products(h1,h1,h0,h2);
            if disc>0. {
                let q=-h1-disc.sqrt().copysign(h1);
                push(q/h2);
                push(h0/q);
            }
        }
    }
    let len=angles::radial_distance(axis[0],axis[1]);
    let mut finite=Vec::new();
    for u in roots {
        let p=uv(plane,curve.point_at(u))?;
        let t=(axis[0]/len).mul_add(p[0]-a[0],(axis[1]/len)*(p[1]-a[1]))/len;
        if (0. ..=1.).contains(&t) {
            if side(p).abs()/len>GEOMETRY_TOLERANCE {
                return Err(unsupported("rational ellipse crossing exceeds model precision"));
            }
            finite.push([t,u]);
        }
    }
    finite.sort_by(|a,b|a[0].total_cmp(&b[0]));
    Ok(finite)
}

// Euclidean distance from an interior point to the ellipse in model metres.
// The nearest point is in the same quadrant. With a>=b and y>0, its
// Lagrange multiplier lies above -b² and gives a monotone scalar equation.
fn ellipse_clearance([mut x,mut y]:[f64;2], [mut a,mut b]:[f64;2])->f64 {
    if b>a {std::mem::swap(&mut a,&mut b);std::mem::swap(&mut x,&mut y);}
    let (x,y)=(x.abs(),y.abs());
    if a==b {return a-angles::radial_distance(x,y);}
    let r=b/a;
    let gap=(1.-r)*(1.+r);
    let (u,v)=if y==0. {
        let u=((x/a)/gap).min(1.);
        (u,((1.-u)*(1.+u)).sqrt())
    } else {
        let (mut lo,mut hi)=(0.,1.);
        loop {
            let m=lo+(hi-lo)*0.5;
            let (u,v)=((x/a)/(gap+r*r*m),(y/b)/m);
            let value=u.mul_add(u,v*v);
            if value==1. || m==lo || m==hi {break (u,v);}
            if value>1. {lo=m;} else {hi=m;}
        }
    };
    angles::radial_distance(u.mul_add(a,-x),v.mul_add(b,-y))
}

pub(super) fn plan(
    source:&Curve3D, (frame,radii,source_error):(Plane,[f64;2],f64),
    start:Vec3, end:Vec3, picks:&[Vec3],
    combine:bool, delete:RegionDeleteInput,
)->Result<Plan> {
    let plane=RigidPlacement::try_from(frame).map_err(BrepV2Error::from)?;
    let ellipse=Ellipse{plane,radii};
    let (a,b)=(uv(plane,start)?,uv(plane,end)?);
    let axis=[b[0]-a[0],b[1]-a[1]];
    let length=angles::radial_distance(axis[0],axis[1]);
    let side=|p:[f64;2]| {
        (axis[0]/length).mul_add(p[1]-a[1], -(axis[1]/length)*(p[0]-a[0]))
    };
    let rational=if let Curve3D::NurbsCurve {curve}=source {Some(curve)} else {None};
    let (roots,period)=if let Some(curve)=rational {
        let (lo,hi)=curve.domain();
        (rational_crossings(curve,plane,a,axis)?,hi-lo)
    } else {
        let line=Curve2D::Line{start:ellipse.normalized(a),end:ellipse.normalized(b)};
        let circle=Curve2D::Circle{center:[0.,0.],radius:1.,sense:CurveSense2D::Forward};
        let PairEvents::Points(roots)=intersect_curves(line,circle)? else {unreachable!()};
        let mut crossings=Vec::new();
        for root in roots.into_iter().filter(|r|!r.tangent) {
            let [t,theta]=root.parameters;
            if distance(start.lerp(end,t),ellipse.point(theta,1.)?)?>GEOMETRY_TOLERANCE {
                return Err(unsupported("ellipse crossing cannot be represented in the source plane"));
            }
            crossings.push([t,theta]);
        }
        (crossings,TAU)
    };
    let cuts=match roots.as_slice() {
        []|[_]=>None,
        [first,last]=>{
            let mut ends=[first[1],last[1]];
            ends.sort_by(f64::total_cmp);
            if first[0]>=last[0] || ends[0]>=ends[1] {
                return Err(unsupported("ellipse crossings cannot be distinguished"));
            }
            Some(([[ends[0],ends[1]],[ends[1],ends[0]+period]],[first[0],last[0]]))
        }
        _=>return Err(unsupported("source does not bound a two-cell ellipse cut")),
    };
    let point=|t| {
        if let Some(curve)=rational {Ok(curve.point_at(t))}
        else {ellipse.point(t,1.)}
    };
    let boundary=|arc,chord| {
        if let Some(curve)=rational {rational_arc(curve,arc,chord)}
        else {ellipse.arc(arc,chord)}
    };

    let mut selected=[false;2];
    let open_side=if let Some((arcs,_))=cuts {
        Some(side(uv(plane,point(arcs[0][0]+(arcs[0][1]-arcs[0][0])*0.5)?)?)>0.)
    } else {None};
    for &pick in picks {
        let q=plane.local_point(pick).map_err(BrepV2Error::from)?;
        let p=[q.x,q.y];
        if !ellipse.contains_pick(p,source_error) {continue;}
        let i=if let Some(open_side)=open_side {
            let s=side(p);
            if s.abs()<=GEOMETRY_TOLERANCE {continue;}
            usize::from((s>0.)!=open_side)
        } else {0};
        selected[i]=!selected[i];
    }

    let mut result=Plan {boundaries:Vec::new(),ellipse_remainder:None,knife_interval:None};
    if !selected[0]&&!selected[1] {return Ok(result);}
    let used=delete==RegionDeleteInput::Used;
    match cuts {
        Some((arcs,knife)) if !(combine&&selected[0]&&selected[1]) => {
            for (arc,selected) in arcs.into_iter().zip(selected) {
                if selected {result.boundaries.push(boundary(arc,true)?);}
            }
            if used {
                result.knife_interval=Some(knife);
                let mut remaining=Vec::new();
                for (arc,selected) in arcs.into_iter().zip(selected) {
                    if !selected {remaining.push(boundary(arc,false)?);}
                }
                result.ellipse_remainder=Some(remaining);
            }
        }
        _ => {
            result.boundaries.push(source.clone());
            if used {result.ellipse_remainder=Some(Vec::new());}
        }
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_finite_two_root_knife_divides_an_ellipse() {
        let frame=Plane::xy();
        let source=Curve3D::Ellipse {frame,radius_x:5.,radius_y:3.};
        let basis=basis(&source).unwrap();
        for (start,end) in [([-8.,3.],[8.,3.]),([-8.,4.],[8.,4.]),([-8.,1.5],[0.,1.5])] {
            let result=plan(&source,basis,frame.point_at(start[0],start[1]),frame.point_at(end[0],end[1]),
                &[frame.origin],true,RegionDeleteInput::Used).unwrap();
            assert!(matches!(result.boundaries.as_slice(),[Curve3D::Ellipse{..}]));
            assert!(result.ellipse_remainder.unwrap().is_empty() && result.knife_interval.is_none());
        }
        let y=3.-1e-5;
        let result=plan(&source,basis,frame.point_at(-8.,y),frame.point_at(8.,y),
            &[frame.point_at(0.,(y+3.)*0.5)],true,RegionDeleteInput::Used).unwrap();
        assert!(matches!(result.boundaries.as_slice(),[Curve3D::NurbsCurve{..}]));
        let [a,b]=result.knife_interval.unwrap();
        let x=5.*((1.-y/3.)*(1.+y/3.)).sqrt();
        assert!((16.*(b-a)-2.*x).abs()<=GEOMETRY_TOLERANCE);
        assert!(plan(&source,basis,frame.point_at(-8.,1.5),frame.point_at(8.,1.5)+Vec3::new(0.,0.,0.01),
            &[frame.origin],true,RegionDeleteInput::No).is_err());
    }

    #[test]
    fn true_rational_roots_survive_near_tangency_without_using_proxy_radial_error() {
        let mut curve=NurbsCurve::circle_on_plane(Plane::xy(),1.).unwrap();
        for p in &mut curve.control_points {p.pos.x*=5.;p.pos.y*=3.;}
        curve.control_points[6].pos.y-=1e-9;
        let plane=RigidPlacement::try_from(Plane::xy()).unwrap();
        for y in [3.,3.+2.5e-10] {
            assert!(rational_crossings(&curve,plane,[-1.,y],[2.,0.]).unwrap().is_empty());
        }
        let y=3.-2.5e-10;
        let roots=rational_crossings(&curve,plane,[-1.,y],[2.,0.]).unwrap();
        assert_eq!(roots.len(),2);
        let x=5.*((1.-y/3.)*(1.+y/3.)).sqrt();
        assert!((2.*roots[0][0]-1.+x).abs()<=GEOMETRY_TOLERANCE);
        assert!((2.*roots[1][0]-1.-x).abs()<=GEOMETRY_TOLERANCE);
    }

    #[test]
    fn authored_edit_of_one_control_does_not_get_an_ellipse_certificate() {
        let mut curve=NurbsCurve::circle_on_plane(Plane::xy(),1.).unwrap();
        for p in &mut curve.control_points {p.pos.x*=5.;p.pos.y*=3.;}
        assert!(basis(&Curve3D::NurbsCurve{curve:curve.clone()}).is_some());
        curve.control_points[1].pos.y+=0.001;
        assert!(basis(&Curve3D::NurbsCurve{curve}).is_none());
    }
}
