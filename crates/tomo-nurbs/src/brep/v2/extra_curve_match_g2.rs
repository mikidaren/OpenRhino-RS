//! Endpoint-local geometric G2 for clamped open rational curves.
use super::*;

#[path = "extra_curve_match_stationary.rs"]
mod stationary;
use stationary::{stationary_jet, Stationary};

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
        match stationary_jet(c, self.at_end) {
            Stationary::Finite { tangent, curvature } => {
                // The vanishing parameter speed is not a geometric G2
                // constraint. Use an actual local pole scale as a preferred
                // handle, then solve on the represented coordinate grid.
                let scale = (2..=c.degree)
                    .map(|i| length(self.difference(c, i)))
                    .find(|&h| h > 0. && h.is_finite())
                    .unwrap_or(0.);
                Ok(Jet { handle: tangent * (scale / 3.), tangent, curvature })
            }
            Stationary::Divergent { .. } =>
                Err(invalid("match_curve", "target cusp has no finite geometric curvature")),
            Stationary::Constant =>
                Err(invalid("match_curve", "target endpoint span is constant and has no one-sided tangent")),
            Stationary::Unrepresentable =>
                Err(invalid("match_curve", "target stationary geometric curvature is not representable")),
        }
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
        // At an already shared point the curved stationary target has
        // the desired intrinsic jet. Preserve its original locus and
        // parameterization rather than making its speed nonzero.
        if meet != endpoints_b[best.2] || eb.difference(&b, 1) != Vec3::zero()
            || target.curvature == Vec3::zero()
        {
            b=independent_jet_handles(b)?;
            eb.replace(&mut b,meet,target)?;
        }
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
    fn g2_opens_the_actual_unclamped_boundary_not_its_outer_pole() {
        let a = curve(3, (-3..=4).map(f64::from).collect(),
            &[(-3.,0.,1.),(-2.,0.,1.),(-1.,0.,1.),(0.,0.,1.)]);
        let b = curve(3, vec![0.,0.,0.,0.,1.,1.,1.,1.],
            &[(0.,0.,1.),(1.,0.,1.),(2.,0.,1.),(3.,0.,1.)]);
        assert!(a.end_point().distance(v(-1.,0.)) < 1e-14);
        assert_eq!(a.control_points.last().unwrap().pos, b.start_point());
        let (fitted, target) = match_curve(&Curve3D::NurbsCurve{curve:a.clone()},
            &Curve3D::NurbsCurve{curve:b.clone()}, 2, false).unwrap();
        let fitted = unpack(fitted);
        assert!(target.is_none());
        assert!(fitted.end_point().distance(b.start_point()) < 1e-14);
        assert!(fitted.start_point().distance(a.start_point()) < 1e-14);
        assert_eq!(fitted.domain(), a.domain());
        let (t,k) = g2(&fitted, true);
        assert_eq!(t, v(-1.,0.));
        assert_eq!(k, Vec3::zero());
    }

    #[test]
    fn g2_unclamped_weighted_end_jets_keep_domain_and_untouched_spans() {
        let knots = (-3..=8).map(f64::from).collect::<Vec<_>>();
        let a = curve(3, knots.clone(), &[(-8.,1.,1.),(-7.,1.,2.),(-6.,2.,1.),
            (-5.,0.,2.),(-4.,0.,1.),(-3.,1.,2.),(-2.,1.,1.),(-1.,0.,2.)]);
        let b = curve(3, knots, &[(-1.,1.,1.),(0.,0.,2.),(1.,0.4,1.),
            (2.,0.8,2.),(3.,1.,1.),(4.,1.,2.),(5.,1.5,1.),(6.,2.,2.)]);

        for original in [&a, &b] {
            let clamped = crate::brep::v2::nurbs_endpoint_clamp::clamp_curve_ends(original).unwrap();
            assert_eq!(clamped.domain(), original.domain());
            assert_eq!(clamped.degree, original.degree);
            assert!(clamped_open(&clamped));
            for i in 0..=80 {
                let u = f64::from(i) / 16.;
                assert!(clamped.evaluate(u).distance(original.evaluate(u)) < 1e-13);
            }
        }

        let (_, expected_k) = g2(&b, false);
        assert!(expected_k.length() > 0.1);
        for average in [false, true] {
            let p = if average { (a.end_point() + b.start_point()) * 0.5 } else { b.start_point() };
            let (fitted_a, fitted_b) = match_curve(&Curve3D::NurbsCurve{curve:a.clone()},
                &Curve3D::NurbsCurve{curve:b.clone()}, 2, average).unwrap();
            assert_eq!(fitted_b.is_some(), average);
            let (aa,bb) = (unpack(fitted_a), fitted_b.map(unpack).unwrap_or_else(|| b.clone()));
            assert!(aa.end_point().distance(p) < 1e-13 && bb.start_point().distance(p) < 1e-13);
            assert_eq!(aa.domain(), a.domain());
            assert_eq!(bb.domain(), b.domain());
            let (ta,ka) = g2(&aa, true);
            let (tb,kb) = g2(&bb, false);
            assert!(ta.dot(tb) < 0. && ta.cross(tb).length() < 1e-13);
            assert!(ka.distance(expected_k) < 1e-12 && kb.distance(expected_k) < 1e-12);
            for i in 0..=24 {
                let u = f64::from(i) / 16.;
                assert!(aa.evaluate(u).distance(a.evaluate(u)) < 1e-13);
                assert!(bb.evaluate(5.-u).distance(b.evaluate(5.-u)) < 1e-13);
            }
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

#[cfg(test)]
mod stationary_integration {
    use super::*;

    fn profile(p: usize, knots: Vec<f64>, controls: &[(f64, f64, f64)]) -> NurbsCurve {
        NurbsCurve::new(p, knots, controls.iter().map(|&(x, y, w)|
            ControlPoint::new(Vec3::new(x, y, 0.), w)).collect(), false).unwrap()
    }

    fn source(end_x: f64) -> NurbsCurve {
        profile(3, [vec![0.; 4], vec![1.; 4]].concat(),
            &[(-12., 1., 1.), (-8., 2., 1.), (end_x-1., 0., 1.), (end_x, 0., 1.)])
    }

    fn solve(a: &NurbsCurve, b: &NurbsCurve, average: bool)
        -> Result<(Curve3D, Option<Curve3D>), BrepV2Error>
    {
        match_curve(&Curve3D::NurbsCurve { curve: a.clone() },
            &Curve3D::NurbsCurve { curve: b.clone() }, 2, average)
    }

    fn unpack(c: Curve3D) -> NurbsCurve {
        let Curve3D::NurbsCurve { curve } = c else { panic!("expected exact NURBS"); };
        curve
    }

    fn assert_a(a: &NurbsCurve, fitted: &NurbsCurve, joint_x: f64, end: bool, k_y: f64) {
        let u = if end { fitted.domain().1 } else { fitted.domain().0 };
        let p = fitted.evaluate(u);
        let d = fitted.derivative(u);
        let v = d * (if end { -1. } else { 1. });
        let accel = fitted.second_derivative(u);
        let k = (accel - d * (accel.dot(d) / d.dot(d))) * (1. / d.dot(d));
        assert!(p.distance(Vec3::new(joint_x, 0., 0.)) < 1e-14, "{p:?}");
        assert!(v.x < 0. && v.y.abs() < 1e-14, "{v:?}");
        assert!(k.distance(Vec3::new(0., k_y, 0.)) < 1e-12, "{k:?}");
        let far = if end { 0 } else { a.num_control_points()-1 };
        assert_eq!(a.control_points[far], fitted.control_points[far]);
        assert_eq!(a.knots, fitted.knots);
    }

    #[test]
    fn stationary_match_g2_preserves_finite_weighted_and_split_target_loci_at_both_ends() {
        let quartic = [vec![0.; 5], vec![1.; 5]].concat();
        let plain = profile(4, quartic.clone(),
            &[(0.,0.,1.),(0.,0.,1.),(0.5,0.,1.),(1.5,0.,1.),(3.,9.,1.)]);
        let rational = profile(4, quartic,
            &[(0.,0.,1.),(0.,0.,1.25),(14.,0.,1.5),(36.,0.,1.75),(63.,7938.,2.)]);
        let split = profile(4, vec![0.,0.,0.,0.,0.,0.25,0.75,1.,1.,1.,1.,1.],
            &[(0.,0.,1.),(0.,0.,1.),(3./32.,0.,1.),(19./32.,0.,1.),
              (51./32.,27./16.,1.),(21./8.,27./4.,1.),(3.,9.,1.)]);
        for expected in [plain, rational, split] {
            for reverse_a in [false, true] {
                let a = if reverse_a { source(0.).reverse() } else { source(0.) };
                for b in [expected.clone(), expected.reverse()] {
                    for average in [false, true] {
                        let (updated, target) = solve(&a, &b, average).unwrap();
                        assert_a(&a, &unpack(updated), 0., !reverse_a, 2.);
                        assert_eq!(target.map(unpack), average.then(|| b.clone()));
                    }
                }
            }
        }
    }

    #[test]
    fn stationary_match_g2_averages_moving_join_without_overwriting_far_poles() {
        let a = source(-0.5);
        let b = profile(4, [vec![0.; 5], vec![1.; 5]].concat(),
            &[(0.,0.,1.),(0.,0.,1.),(0.5,0.,1.),(1.5,0.,1.),(3.,9.,1.)]);
        let (a1,b1) = solve(&a, &b, true).unwrap();
        assert_a(&a, &unpack(a1), -0.25, true, 2.);
        let b1 = unpack(b1.unwrap());
        assert_eq!(&b1.control_points[3..], &b.control_points[3..]);
        assert_eq!(b1.knots, b.knots);
        let d = b1.derivative(0.);
        let a = b1.second_derivative(0.);
        let k = (a - d * (a.dot(d) / d.dot(d))) * (1. / d.dot(d));
        assert!(k.distance(Vec3::new(0., 2., 0.)) < 1e-12);
    }

    #[test]
    fn stationary_match_g2_distinguishes_zero_curvature_from_divergent_cusp() {
        let flat = profile(5, [vec![0.; 6], vec![1.; 6]].concat(),
            &[(0.,0.,1.),(0.,0.,1.),(1.,0.,1.),(3.,0.,1.),(6.,0.,1.),(10.,100.,1.)]);
        // The tiny but genuine t^3 transverse coefficient still diverges.
        let cusp = profile(3, [vec![0.; 4], vec![1.; 4]].concat(),
            &[(0.,0.,1.),(0.,0.,1.),(1.,0.,1.),(3.,1e-100,1.)]);
        let a = source(0.);
        for average in [false, true] {
            let (updated, _) = solve(&a, &flat, average).unwrap();
            assert_a(&a, &unpack(updated), 0., true, 0.);
            for b in [cusp.clone(), cusp.reverse()] {
                assert!(solve(&a, &b, average).unwrap_err().to_string()
                    .contains("no finite geometric curvature"));
            }
        }
    }
}
