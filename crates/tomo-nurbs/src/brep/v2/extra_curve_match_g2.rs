//! Endpoint-local geometric G2 for regular clamped open rational curves.
use super::*;

pub(super) fn clamped_open(c: &NurbsCurve) -> bool {
    let (lo, hi) = c.domain();
    let p = c.degree;
    let n = c.control_points.len();
    !c.closed && p > 0
        && c.knots[..=p].iter().all(|&u| u == lo)
        && c.knots[n..].iter().all(|&u| u == hi)
        && !c.knots[p+1..n].windows(p+1).any(|w| w[0] == w[p])
}

#[derive(Clone, Copy)]
struct End { at_end: bool }
#[derive(Clone, Copy)]
struct Jet { handle: Vec3, tangent: Vec3, curvature: Vec3 }

fn length(v: Vec3) -> f64 { v.x.hypot(v.y).hypot(v.z) }
fn angle(a: Vec3, b: Vec3) -> f64 { length(a.cross(b)) }
fn direction(v: Vec3) -> Option<Vec3> {
    let h = length(v);
    if h <= 0. || !h.is_finite() { return None; }
    Some(Vec3::new(v.x/h,v.y/h,v.z/h))
}
fn normal(t: Vec3, v: Vec3) -> Vec3 { t.cross(v).cross(t) }

// Relative to the two actual handle lengths, the residuals measure a
// transverse displacement of the tangent and osculating parabolic jets.
// Existing model tolerance applies in those local units, never as an ULP
// of the world origin. The roundoff term uses only represented local data.
fn same_jet(actual: Jet, desired: Jet) -> bool {
    let h = length(actual.handle).max(length(desired.handle));
    let curvature = length(actual.curvature - desired.curvature);
    let direction_gap = angle(actual.tangent, desired.tangent);
    let roundoff = 64. * f64::EPSILON;
    // An angular bound in addition to the model displacement bound keeps
    // tiny but perfectly representable handles from passing as perpendicular.
    actual.tangent.dot(desired.tangent)>0.
        && direction_gap<=TOL.max(roundoff)
        && direction_gap*h<=TOL.max(roundoff*h)
        && curvature*h*h<=TOL.max(roundoff * h*h * length(desired.curvature))
}

impl End {
    fn pole(self, c: &NurbsCurve, i: usize) -> usize {
        if self.at_end { c.control_points.len() - 1 - i } else { i }
    }

    fn span(self, c: &NurbsCurve, offset: usize) -> f64 {
        let (lo,hi)=c.domain();
        if self.at_end{
            hi-c.knots[c.knots.len()-1-(c.degree+offset)]
        }else{
            c.knots[c.degree+offset]-lo
        }
    }

    fn factor(self, c: &NurbsCurve) -> f64 {
        let w=|i|c.control_points[self.pole(c,i)].weight;
        (c.degree-1) as f64/c.degree as f64 * (self.span(c,1)/self.span(c,2))
            * (w(0)/w(1)) * (w(2)/w(1))
    }

    fn difference(self, c: &NurbsCurve, i: usize) -> Vec3 {
        c.control_points[self.pole(c,i)].pos-c.control_points[self.pole(c,0)].pos
    }

    fn represented(handle: Vec3, second: Vec3, factor: f64) -> Option<Jet> {
        let tangent=direction(handle)?;
        let h=length(handle);
        // K = ((p−1)/p)(h_k/h_k2)(w0*w2/w1²)·proj_normal(d2)/|d1|².
        // All velocity and weight-derivative terms parallel to d1 cancel.
        let n=normal(tangent,second);
        let component=|v:f64| if v==0. {0.} else {(v/h)*(factor/h)};
        let curvature=Vec3::new(component(n.x),component(n.y),component(n.z));
        finite3(curvature).then_some(Jet{handle,tangent,curvature})
    }

    fn read(self,c:&NurbsCurve)->Result<Jet,BrepV2Error>{
        let first=self.difference(c,1);
        if let Some(tangent)=direction(first) {
            if c.degree==1 {
                return Ok(Jet{handle:first,tangent,curvature:Vec3::zero()});
            }
            return Self::represented(first,self.difference(c,2),self.factor(c))
                .ok_or_else(||invalid("match_curve","target curvature is not representable"));
        }
        // A stationary parameter is not a cusp when the complete local
        // positive support is exactly on one ray. Its geometric jet is
        // the first nonzero direction and zero normal curvature.
        let poles=(1..=c.degree).map(|i|self.difference(c,i)).collect::<Vec<_>>();
        if let Some((handle,t))=poles.iter().copied().find_map(|v|direction(v).map(|t|(v,t))) {
            // Exact binary64 collinearity at ordinary coordinate scales is
            // important here: arbitrarily small real transverse terms may
            // still make a parameter-stationary curve's curvature unbounded.
            let determinant_zero=|a:f64,b:f64,c:f64,d:f64|{
                let x=a*b;
                let y=c*d;
                x.is_finite()&&x==y&&
                    (x.is_normal()||(a==0.||b==0.)&&(c==0.||d==0.))&&
                    a.mul_add(b,-x)==c.mul_add(d,-y)
            };
            if poles.iter().all(|&v| v==Vec3::zero()||
                t.dot(v)>0. &&
                determinant_zero(handle.x,v.y,handle.y,v.x)&&
                determinant_zero(handle.y,v.z,handle.z,v.y)&&
                determinant_zero(handle.z,v.x,handle.x,v.z)
            ){
                return Ok(Jet{handle:handle*(1./3.),tangent:t,curvature:Vec3::zero()});
            }
        }
        // Explicit semicuspidal branch: first nonzero power is t² and
        // the cubic coefficient has a transverse component. Geometric
        // curvature diverges; a higher-order stationary jet is not
        // automatically diagnosed as a cusp.
        if c.degree>=3 && poles[0]==Vec3::zero() {
            if let (Some(t),Some(d3))=(direction(poles[1]),direction(poles[2])) {
                if angle(d3,t)>32.*f64::EPSILON {
                    return Err(invalid("match_curve","target cusp has no finite geometric curvature"));
                }
            }
        }
        Err(invalid("match_curve","cannot recover this stationary target endpoint's geometric curvature"))
    }

    fn replace(self,c:&mut NurbsCurve,point:Vec3,jet:Jet)->Result<(),BrepV2Error>{
        let indices=[self.pole(c,0),self.pole(c,1),self.pole(c,2)];
        let old=self.difference(c,1);
        let along=direction(old).map(|t|self.difference(c,2).dot(t));
        let factor=self.factor(c);
        let norm=length(old);
        let (unit,p) = ([jet.tangent.x,jet.tangent.y,jet.tangent.z],[point.x,point.y,point.z]);
        // Estimate a useful world-grid step without altering that grid.
        // Probe each active component, in the inward direction.
        let spacing=(0..3).filter(|&i|unit[i].abs()>TOL).map(|i|{
            let q=if unit[i]>0. {p[i].next_up()}else{p[i].next_down()};
            (q-p[i]).abs()/unit[i].abs()
        }).fold(0.,f64::max);
        let mut handles=vec![jet.tangent*norm,jet.handle];
        // At the old magnitude a requested ray may quantize to the wrong
        // direction. A real target handle often gives the exact available
        // vector; further probes use the local pole scale and world grid,
        // not a fixed limit on coordinates or an arbitrary minimum handle.
        for base in [spacing,norm.max(length(jet.handle))] {
            if !base.is_finite()||base<=0. { continue; }
            for shift in 0..=f64::MANTISSA_DIGITS {
                let h=base*(2_f64.powi(shift as i32));
                if !h.is_finite(){break;}
                handles.push(jet.tangent*h);
            }
        }
        for requested in handles {
            let q1=point+requested;
            if !finite3(q1) { continue; }
            let d1=q1-point;
            let Some(t)=direction(d1)else{continue;};
            if t.dot(jet.tangent)<=0.||angle(t,jet.tangent)>TOL {continue;}
            let h=length(d1);
            let perpendicular=if jet.curvature==Vec3::zero(){Vec3::zero()}else{jet.curvature*h*(h/factor)};
            // Longitudinal acceleration is not part of G2. Retain the
            // original tangent component first. A straight target can be
            // represented by a multiple of the actual binary64 first pole.
            let evaluations=[
                t*along.unwrap_or(2.*h)+perpendicular,
                d1*2.+perpendicular,
                d1+perpendicular,
                perpendicular,
            ];
            let mut store = |q2: Vec3| {
                if !finite3(q2) { return false; }
                let Some(actual)=Self::represented(d1,q2-point,factor)else{return false;};
                if !same_jet(actual,jet) { return false; }
                for (i,p) in indices.into_iter().zip([point,q1,q2]){
                    c.control_points[i].pos=p;
                }
                true
            };
            let cpt = |v:Vec3|[v.x,v.y,v.z];
            let n=cpt(perpendicular);
            let inward=cpt(t);
            let mut axes=[0,1,2];
            // Resolve the free tangential term against the coarsest local
            // grid first. Fine axes then follow from the same curvature,
            // rather than rounding all three coordinates independently.
            let grid = |i:usize| (p[i].next_up()-p[i]).max(p[i]-p[i].next_down());
            axes.sort_by(|&i,&j|grid(j).total_cmp(&grid(i)));
            for d2 in evaluations {
                let q2=point+d2;
                if store(q2){return Ok(());}
                for i in axes.into_iter().filter(|&i|inward[i].abs()>TOL){
                    let coordinate=cpt(q2)[i];
                    for grid_point in [coordinate,coordinate.next_down(),coordinate.next_up()]{
                        let along=((grid_point-p[i])-n[i])/inward[i];
                        let mut candidate=cpt(point+(perpendicular+t*along));
                        candidate[i]=grid_point;
                        if store(Vec3::new(candidate[0],candidate[1],candidate[2])){return Ok(());}
                    }
                }
            }
        }
        Err(invalid("match_curve","cannot represent this G2 joint on its stored control coordinates"))
    }
}

fn independent_jet_handles(mut c: NurbsCurve) -> Result<NurbsCurve, BrepV2Error> {
    if c.degree < 2 || c.control_points.len() < 4 {
        // Three editable end poles must lie inside the first span; in a
        // raised linear chain the fourth pole is the original C0 seam.
        let ends = [c.control_points[0],c.control_points[c.control_points.len()-1]];
        c = crate::curve_ops_r6::nurbs_change_degree(&c,3)
            .map_err(|e| invalid("match_curve",e.to_string()))?;
        c.control_points[0]=ends[0];
        let last=c.control_points.len()-1;
        c.control_points[last]=ends[1];
    }
    Ok(c)
}

pub(super) fn matched(mut a: NurbsCurve, mut b: NurbsCurve, average: bool)
    -> Result<(Curve3D,Option<Curve3D>),BrepV2Error>
{
    let endpoints_a=[a.control_points[0].pos,a.control_points[a.control_points.len()-1].pos];
    let endpoints_b=[b.control_points[0].pos,b.control_points[b.control_points.len()-1].pos];
    let mut best=(f64::INFINITY,1,0);
    for (i,j) in [(1,0),(1,1),(0,0),(0,1)]{
        let d=length(endpoints_a[i]-endpoints_b[j]);
        if d<best.0{best=(d,i,j);}
    }
    let ea=End{at_end:best.1==1};
    let eb=End{at_end:best.2==1};
    let target=eb.read(&b)?;
    let meet=if average{endpoints_a[best.1]*0.5+endpoints_b[best.2]*0.5}else{endpoints_b[best.2]};
    a=independent_jet_handles(a)?;
    let opposite=|j:Jet|Jet{handle:-j.handle,tangent:-j.tangent,..j};
    ea.replace(&mut a,meet,opposite(target))?;
    let b=if average {
        b=independent_jet_handles(b)?;
        eb.replace(&mut b,meet,target)?;
        let joined=opposite(eb.read(&b)?);
        // Test the resulting pair, not two tolerances independently. If
        // moving B changed its representable jet, derive A from that
        // actual B reference before returning the joint.
        if !same_jet(ea.read(&a)?,joined){
            ea.replace(&mut a,meet,joined)?;
        }
        Some(validated_nurbs(b)?)
    }else{None};
    Ok((validated_nurbs(a)?,b))
}
#[cfg(test)]
mod tests {
    use super::*;

    fn v(x: f64, y: f64) -> Vec3 { Vec3::new(x,y,0.) }
    fn curve(degree: usize, knots: Vec<f64>, data: &[(f64,f64,f64)]) -> NurbsCurve {
        NurbsCurve::new(degree, knots,
            data.iter().map(|&(x,y,w)| ControlPoint::new(v(x,y),w)).collect(), false).unwrap()
    }
    fn g2(c: &NurbsCurve, at_end: bool) -> (Vec3,Vec3) {
        let (lo,hi) = c.domain();
        let u = if at_end {hi} else {lo};
        // Independent kernel quotient-rule derivatives, not the solver jet.
        let velocity = c.derivative(u);
        let accel = c.second_derivative(u);
        let t = direction(velocity).unwrap();
        let k = (accel-t*accel.dot(t))*(1./velocity.dot(velocity));
        (if at_end { -t } else { t }, k)
    }
    fn unpack(c: Curve3D) -> NurbsCurve {
        let Curve3D::NurbsCurve { curve } = c else { panic!("expected native NURBS"); };
        curve
    }
    fn check(a: &NurbsCurve, b: &NurbsCurve, a_end: bool, b_end: bool, average: bool) {
        let (a0,b0) = (if a_end {a.end_point()} else {a.start_point()}, if b_end {b.end_point()} else {b.start_point()});
        let meet = if average {(a0+b0)*0.5} else {b0};
        let (a1,b1) = match_curve(
            &Curve3D::NurbsCurve { curve: a.clone() }, &Curve3D::NurbsCurve { curve: b.clone() }, 2, average).unwrap();
        let a1 = unpack(a1);
        assert_eq!(b1.is_some(),average);
        let b1 = b1.map(unpack).unwrap_or_else(|| b.clone());
        assert!((if a_end {a1.end_point()} else {a1.start_point()}).distance(meet) < 1e-13);
        assert!((if b_end {b1.end_point()} else {b1.start_point()}).distance(meet) < 1e-13);
        let (ta,ka) = g2(&a1,a_end);
        let (tb,kb) = g2(&b1,b_end);
        assert!(ta.dot(tb) < 0. && ta.cross(tb).length() < 1e-13);
        assert!(ka.distance(kb) < 1e-12);
        assert!(kb.distance(g2(b,b_end).1) < 1e-12);
        for (old,new,end) in [(a,&a1,a_end),(b,&b1,b_end)] {
            let far_pos = |c:&NurbsCurve| if end {c.start_point()} else {c.end_point()};
            assert_eq!(far_pos(old),far_pos(new));
            assert_eq!(old.domain(),new.domain());
            if old.num_control_points() >= 4 && old.degree >= 2 {
                assert_eq!(old.degree,new.degree);
                assert_eq!(old.knots,new.knots);
                assert_eq!(old.control_points.iter().map(|p|p.weight).collect::<Vec<_>>(),
                           new.control_points.iter().map(|p|p.weight).collect::<Vec<_>>());
            }
        }
    }

    #[test]
    fn weighted_g2_matches_geometric_curvature_for_both_orders_all_endpoint_labels_and_average_modes() {
        let a = curve(3, vec![2.,2.,2.,2.,6.,6.,6.,6.],
            &[(0.,0.,1.),(1.,0.,2.),(1.5,1.,2.),(2.,0.,1.)]);
        let b = curve(3, vec![-1.,-1.,-1.,-1.,1.,1.,1.,1.],
            &[(4.,2.,2.),(4.,3.,3.),(5.,4.,5.),(7.,6.,1.)]);
        assert!(g2(&b,false).1.distance(v(20./27.,0.)) < 1e-13);
        for average in [false,true] {
            for ar in [false,true] {
                for br in [false,true] {
                    let aa = if ar {a.reverse()} else {a.clone()};
                    let bb = if br {b.reverse()} else {b.clone()};
                    check(&aa,&bb,!ar,br,average);
                    check(&bb,&aa,br,!ar,average);
                }
            }
        }
    }

    #[test]
    fn unequal_local_spans_and_exact_short_linear_or_quadratic_elevation_preserve_opposite_end() {
        let short = curve(1, vec![2.,2.,4.,4.], &[(0.,0.,1.),(2.,0.,3.)]);
        let quadratic = curve(2, vec![2.,2.,2.,4.,4.,4.], &[(0.,0.,1.),(1.,0.,2.),(2.,0.,3.)]);
        let b = curve(3, vec![-1.,-1.,-1.,-1.,0.,2.,2.,2.,2.],
            &[(4.,2.,2.),(4.,3.,3.),(5.,4.,5.),(6.,5.,3.),(7.,6.,1.)]);
        for a in [&short,&quadratic] {
            let expanded = independent_jet_handles(a.clone()).unwrap();
            for i in 0..=32 {
                let u = 2. + f64::from(i)/16.;
                assert!(a.evaluate(u).distance(expanded.evaluate(u)) < 1e-13);
            }
            check(a,&b,true,false,false);
            check(a,&b,true,false,true);
            check(&b,a,false,true,true);
        }
    }

    #[test]
    fn g2_chooses_a_representable_joint_handle_at_large_world_coordinates() {
        let x=1e16;
        let knots=vec![0.,0.,0.,0.,1.,1.,1.,1.];
        let a=curve(3,knots.clone(),&[(x,-3.,1.),(x,-2.,1.),(x,-0.125,1.),(x,0.,1.)]);
        let b=curve(3,knots,&[(x,0.,1.),(x+2.,1.,1.),(x+4.,2.,1.),(x+6.,3.,1.)]);
        for average in [false,true] {
            let (updated,target)=match_curve(&Curve3D::NurbsCurve{curve:a.clone()},
                &Curve3D::NurbsCurve{curve:b.clone()},2,average).unwrap();
            let a1=unpack(updated);
            let b1=target.map(unpack).unwrap_or_else(||b.clone());
            let p=a1.control_points[3].pos;
            let first=a1.control_points[2].pos-p;
            let second=a1.control_points[1].pos-p;
            let reference=b1.control_points[1].pos-b1.control_points[0].pos;
            assert_eq!(first.cross(reference),Vec3::zero());
            assert!(first.dot(reference)<0.);
            assert_eq!(first.cross(second),Vec3::zero());
            assert_eq!(p,b1.control_points[0].pos);
            assert_eq!(a1.control_points[0],a.control_points[0]);
            assert_eq!(b1.control_points[3],b.control_points[3]);
        }
    }

    #[test]
    fn g2_solves_nonzero_curvature_on_the_local_world_coordinate_grid() {
        let x=1e16;
        let knots=vec![0.,0.,0.,0.,1.,1.,1.,1.];
        let a=curve(3,knots.clone(),&[(x,-3.,1.),(x,-2.,1.),(x,-0.125,1.),(x,0.,1.)]);
        let b=curve(3,knots,&[(x,0.,1.),(x+2.,1.,1.),(x+4.,4.,1.),(x+6.,8.,1.)]);
        let (a1,_)=match_curve(&Curve3D::NurbsCurve{curve:a.clone()},
            &Curve3D::NurbsCurve{curve:b.clone()},2,false).unwrap();
        let updated=unpack(a1);
        let d1=updated.control_points[2].pos-updated.control_points[3].pos;
        let d2=updated.control_points[1].pos-updated.control_points[3].pos;
        let e1=b.control_points[1].pos-b.control_points[0].pos;
        let e2=b.control_points[2].pos-b.control_points[0].pos;
        assert_eq!(d1,-e1); // no enormously enlarged handle
        // Independent signed moment of the osculating quadratic for equal
        // speeds and reversed tangent: the signed cross has opposite sign.
        assert!((d1.cross(d2)+e1.cross(e2)).length()<1e-12);
        assert_eq!(updated.control_points[0],a.control_points[0]);
    }

    #[test]
    fn g2_matches_the_locus_with_no_absolute_knot_scale() {
        let a=curve(3,vec![0.,0.,0.,0.,1.,1.,1.,1.],
            &[(-4.,1.,1.),(-3.,2.,1.),(-1.,0.,1.),(0.,0.,1.)]);
        let ordinary=curve(2,vec![0.,0.,0.,1.,1.,1.],
            &[(0.,0.,1.),(1.,0.,1.),(2.,1.,1.)]);
        let tiny=curve(2,vec![0.,0.,0.,1e-155,1e-155,1e-155],
            &[(0.,0.,1.),(1.,0.,1.),(2.,1.,1.)]);
        let edited=|b:&NurbsCurve|unpack(match_curve(&Curve3D::NurbsCurve{curve:a.clone()},
            &Curve3D::NurbsCurve{curve:b.clone()},2,false).unwrap().0);
        let ordinary_fit=edited(&ordinary);
        assert_eq!(edited(&tiny),ordinary_fit);
        assert!(g2(&ordinary_fit,true).1.distance(v(0.,0.5))<1e-12);
        let (a1,b1)=match_curve(&Curve3D::NurbsCurve{curve:a.clone()},
            &Curve3D::NurbsCurve{curve:tiny.clone()},2,true).unwrap();
        assert_eq!(unpack(b1.unwrap()).domain(),tiny.domain());
        assert!(g2(&unpack(a1),true).1.distance(v(0.,0.5))<1e-12);
    }

    #[test]
    fn stationary_straight_line_is_recoverable_but_true_cusp_is_not() {
        let a=curve(3,vec![0.,0.,0.,0.,1.,1.,1.,1.],
            &[(-4.,1.,1.),(-3.,2.,1.),(-1.,0.,1.),(0.,0.,1.)]);
        let line=curve(2,vec![0.,0.,0.,1.,1.,1.],
            &[(0.,0.,1.),(0.,0.,1.),(2.,0.,1.)]);
        for average in [false,true] {
            let (a1,b1)=match_curve(&Curve3D::NurbsCurve{curve:a.clone()},
                &Curve3D::NurbsCurve{curve:line.clone()},2,average).unwrap();
            let (t,k)=g2(&unpack(a1),true);
            assert_eq!(t,v(-1.,0.));
            assert_eq!(k,Vec3::zero());
            if let Some(b1)=b1 {
                let b1=unpack(b1);
                assert_eq!(b1.end_point(),line.end_point());
                let (t,k)=g2(&b1,false);
                assert_eq!(t,v(1.,0.));
                assert_eq!(k,Vec3::zero());
            }
        }
        let cusp=curve(3,vec![0.,0.,0.,0.,1.,1.,1.,1.],
            &[(0.,0.,1.),(0.,0.,1.),(1./3.,0.,1.),(1.,1.,1.)]);
        let error=match_curve(&Curve3D::NurbsCurve{curve:a},
            &Curve3D::NurbsCurve{curve:cusp},2,false).unwrap_err();
        assert!(error.to_string().contains("no finite geometric curvature"));
    }

    #[test]
    fn raised_linear_chain_preserves_the_untargeted_spans() {
        let a=curve(1,vec![0.,0.,1.,2.,3.,3.],
            &[(-4.,0.,1.),(-3.,1.,1.),(-2.,-1.,1.),(0.,0.,1.)]);
        let b=curve(2,vec![0.,0.,0.,1.,1.,1.],
            &[(0.,0.,1.),(1.,0.,1.),(2.,1.,1.)]);
        let (a1,_)=match_curve(&Curve3D::NurbsCurve{curve:a.clone()},
            &Curve3D::NurbsCurve{curve:b},2,false).unwrap();
        let a1=unpack(a1);
        assert_eq!(a1.domain(),a.domain());
        for u in [0.,0.25,0.5,1.,1.25,1.75,2.] {
            assert!(a1.evaluate(u).distance(a.evaluate(u))<1e-13);
        }
    }
}
