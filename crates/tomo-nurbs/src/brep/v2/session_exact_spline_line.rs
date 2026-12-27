//! Certify parameter events on a weighted spline against a finite straight
//! cutter. The control net is for proof only; the caller cuts the original
//! spline at the returned parameters.
use crate::{brep::v2::{measure::Iv, projection::Dyadic, session::session_batch_types::MAX_BATCH_WORK}, NurbsCurve};
use tomo_geom::Vec3;
use std::{cell::OnceCell,sync::Arc};

#[path = "session_exact_spline_contact.rs"]
mod contact;
use contact::Proof;

type H = [Iv; 4]; // two transverse residuals, longitudinal displacement, weight

#[derive(Debug, PartialEq, Eq)]
pub(super) enum SplineLineError {
    Invalid,
    Overlap,
    Unresolved,
}

use SplineLineError::{Invalid, Overlap, Unresolved};

fn exact(a: Iv) -> bool { a.lo == a.hi }
fn zero(a: Iv) -> bool { exact(a) && a.lo == 0. }

fn add(a: Iv, b: Iv) -> Iv {
    if zero(a) { return b; }
    if zero(b) { return a; }
    if exact(a) && exact(b) {
        let sum = a.lo + b.lo;
        let right = sum - a.lo;
        if sum.is_finite() && (a.lo - (sum - right)) + (b.lo - right) == 0. {
            return Iv::exact(sum);
        }
    }
    a.plus(b)
}
fn sub(a: Iv, b: Iv) -> Iv { add(a,Iv { lo:-b.hi, hi:-b.lo }) }

fn mul(a: Iv, b: Iv) -> Iv {
    if zero(a) || zero(b) { return Iv::exact(0.); }
    if exact(a) && exact(b) {
        let product = a.lo * b.lo;
        // An error-free product certificate needs room for all 106 bits;
        // ordinary interval bounds still work below that exponent.
        if product.abs() >= f64::MIN_POSITIVE * (1_u128 << 53) as f64
            && product.is_finite() && a.lo.mul_add(b.lo,-product) == 0.
        {
            return Iv::exact(product);
        }
    }
    let ends = [a.lo*b.lo,a.lo*b.hi,a.hi*b.lo,a.hi*b.hi];
    if ends.iter().any(|v| v.is_nan()) { return Iv { lo:f64::NEG_INFINITY,hi:f64::INFINITY }; }
    Iv {
        lo:ends.into_iter().fold(f64::INFINITY,f64::min).next_down(),
        hi:ends.into_iter().fold(f64::NEG_INFINITY,f64::max).next_up(),
    }
}

fn div(a: Iv, b: Iv) -> Result<Iv,SplineLineError> {
    if !(b.lo > 0. && b.hi.is_finite()) { return Err(Unresolved); }
    if zero(a) { return Ok(a); }
    if exact(a) && exact(b) {
        let q=Iv::exact(a.lo/b.lo);
        if b.lo.is_normal() && b.lo.to_bits() & ((1_u64<<52)-1)==0 && q.lo.is_normal() {
            return Ok(q); // Scaling a binary64 by a power of two is exact here.
        }
        let recovered=mul(q,b);
        if exact(recovered) && recovered.lo==a.lo { return Ok(q); }
    }
    a.deweight(b).map_err(|_| Unresolved)
}
fn bound(row: &[H], k: usize) -> Iv {
    row.iter().fold(Iv {lo:f64::INFINITY,hi:f64::NEG_INFINITY}, |a,p| Iv {
        lo:a.lo.min(p[k].lo), hi:a.hi.max(p[k].hi),
    })
}
fn outside(a: Iv, lo: f64, hi: f64) -> bool { a.lo > hi || a.hi < lo }
fn amplitude(a: Iv) -> f64 { a.lo.abs().max(a.hi.abs()) }
fn near(residual: [Iv;2], tolerance: f64) -> bool {
    let square = |v| { let a=(amplitude(v)/tolerance).next_up(); (a*a).next_up() };
    (square(residual[0])+square(residual[1])).next_up() <= 1.
}

fn fractions(u: f64, a: f64, b: f64) -> Result<[Iv;2],SplineLineError> {
    let range=|x,y|sub(Iv::exact(x),Iv::exact(y));
    if u==a {return Ok([Iv::exact(0.),Iv::exact(1.)]);}
    if u==b {return Ok([Iv::exact(1.),Iv::exact(0.)]);}
    let width=range(b,a);
    Ok([div(range(u,a),width)?,div(range(b,u),width)?])
}
fn blend(a: H,b: H,[t,s]: [Iv;2]) -> H {
    if zero(t) { return a; }
    if zero(s) { return b; }
    std::array::from_fn(|k|add(mul(a[k],s),mul(b[k],t)))
}

/// De Boor blossom on [a repeated p-j, b repeated j] for each Bernstein
/// coefficient; local residuals are formed before knot arithmetic.
fn span(c: &NurbsCurve, i: usize, controls: &[H]) -> Result<Vec<H>,SplineLineError> {
    let p=c.degree;
    (0..=p).map(|j|{
        let mut row=controls[i-p..=i].to_vec();
        for r in 1..=p {
            let t=c.knots[i+usize::from(r>p-j)];
            for k in (r..=p).rev() {
                let at=i-p+k;
                row[k]=blend(row[k-1],row[k],fractions(t,c.knots[at],c.knots[at+p-r+1])?);
            }
        }
        Ok(row[p])
    }).collect()
}

fn split(mut row: Vec<H>, fraction: [Iv;2]) -> (Vec<H>,Vec<H>) {
    let mut left=vec![row[0]];
    let mut right=vec![row[row.len()-1]];
    for n in (1..row.len()).rev() {
        for i in 0..n { row[i]=blend(row[i],row[i+1],fraction); }
        left.push(row[0]);right.push(row[n-1]);
    }
    right.reverse();
    (left,right)
}

/// Upper bound on sign variations for any coefficients in the interval net.
fn variations(row: &[H], k: usize) -> i32 {
    let mut ends=[-1,-1];
    for p in row {
        let v=p[k];
        let old=ends;
        for (sign,possible) in [v.lo<0.,v.hi>0.].into_iter().enumerate(){
            let skip=if v.lo<=0.&&v.hi>=0. {old[sign]}else{-1};
            ends[sign]=if possible {skip.max(old[sign]).max(old[1-sign]+1)} else {skip};
        }
    }
    ends[0].max(ends[1]).max(0)
}

fn certificate(h: H, length: Iv, tolerance: f64) -> Result<bool,SplineLineError> {
    let x=[div(h[0],h[3])?,div(h[1],h[3])?];
    let station=div(h[2],h[3])?;
    if outside(station,0.,length.hi) || x.iter().any(|&v| outside(v,-tolerance,tolerance)) {
        return Ok(false);
    }
    if station.lo>=0. && station.hi<=length.lo && near(x,tolerance) { Ok(true) }
    else { Err(Unresolved) }
}

// Exact quadratic Bernstein rows, with the knot denominator and line
// direction cleared. All four rows share the same positive knot scale.
fn quadratic_rows(c: &NurbsCurve, i: usize, a: [f64;3], b: [f64;3], axis: usize)
    -> Option<([[Dyadic;3];4],Dyadic)>
{
    let d=|x|Dyadic::from_f64(x).ok();
    let diff=|x,y|d(x)?.sub(d(y)?).ok();
    let delta=[diff(b[0],a[0])?,diff(b[1],a[1])?,diff(b[2],a[2])?];
    let direction=delta[axis];
    let length=if direction.significand<0 {d(0.)?.sub(direction).ok()?}else{direction};
    let [u,v]=[c.knots[i],c.knots[i+1]];
    let width=diff(v,u)?;
    let left_gap=diff(u,c.knots[i-1])?;
    let right_gap=diff(c.knots[i+2],v)?;
    let left=left_gap.add(width).ok()?;
    let right=right_gap.add(width).ok()?;
    // Clear the shared denominator (v-U[i-1])*(U[i+2]-u).
    let basis=|[p,q,r]:[Dyadic;3]| {
        Some([
            p.mul(width).ok()?.add(q.mul(left_gap).ok()?).ok()?.mul(right).ok()?,
            q.mul(left).ok()?.mul(right).ok()?,
            q.mul(right_gap).ok()?.add(r.mul(width).ok()?).ok()?.mul(left).ok()?,
        ])
    };
    let pole=|n:usize,k:usize| {
        let p=c.control_points[i-2+n];
        let q=[p.pos.x,p.pos.y,p.pos.z];
        let longitudinal=diff(q[axis],a[axis])?;
        let coordinate=match k {
            3=>d(1.)?,
            2 if direction.significand<0=>d(0.)?.sub(longitudinal).ok()?,
            2=>longitudinal,
            j=> {
                let j=(axis+1+j)%3;
                diff(q[j],a[j])?.mul(direction).ok()?.sub(longitudinal.mul(delta[j]).ok()?).ok()?
            }
        };
        coordinate.mul(d(p.weight)?).ok()
    };
    let row=|k|basis([pole(0,k)?,pole(1,k)?,pole(2,k)?]);
    Some(([row(0)?,row(1)?,row(2)?,row(3)?],length))
}

fn gcd(mut a: u128, mut b: u128) -> u128 {
    while b!=0 { (a,b)=(b,a%b); }
    a
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct RootKey {
    span: usize,
    ratio: [u128;2],
    exponent: i32,
}

fn root_key(span: usize, [p,q]: [Dyadic;2]) -> RootKey {
    let (p0,q0) = (p.significand.unsigned_abs(),q.significand.unsigned_abs());
    let gcd = gcd(p0,q0);
    RootKey { span, ratio: [p0/gcd,q0/gcd], exponent: p.exponent()-q.exponent() }
}

pub(super) struct LineContact {
    pub(super) u: f64,
    pub(super) exact: Option<RootKey>,
    range: [f64;2],
    proof: Option<Arc<Proof>>,
}

impl LineContact {
    /// Authored parameter enclosure; `u` only materializes the cut.
    pub(super) fn ownership_range(&self) -> [f64;2] { self.range }

    pub(super) fn same_root(&self,other:&Self)->bool {
        if self.exact.is_some() && self.exact==other.exact { return true; }
        let range=[self.range[0].max(other.range[0]),self.range[1].min(other.range[1])];
        range[0]<=range[1] && self.proof.as_ref().zip(other.proof.as_ref())
            .is_some_and(|(a,b)|a.same_root(b,range))
    }

    pub(super) fn disjoint_root(&self,other:&Self)->bool {
        if let (Some(a),Some(b))=(self.exact,other.exact) { return a!=b; }
        self.proof.as_ref().zip(other.proof.as_ref())
            .is_some_and(|(a,b)|a.disjoint_roots(self.range,b,other.range))
    }
}

fn positive_ratio([p,q]: [Dyadic;2]) -> Option<[Dyadic;2]> {
    let absolute = |x: Dyadic| if x.significand<0 { Dyadic::ZERO.sub(x).ok() } else { Some(x) };
    let g = gcd(p.significand.unsigned_abs(),q.significand.unsigned_abs());
    let divisor = Dyadic::from_f64(g as f64).ok().filter(|x|x.significand.unsigned_abs()==g && x.exponent()==0);
    let reduced = |x| {
        let x = absolute(x)?;
        Some(divisor.and_then(|d|x.div_exact(d).ok()).unwrap_or(x))
    };
    Some([reduced(p)?,reduced(q)?])
}

// Solve p+2q*z+r*z² for z=t/(1-t) without dividing. With a
// rational root both transverse coordinates and the knife's closed
// longitudinal interval can be tested at the exact same source parameter.
fn quadratic_contacts(c: &NurbsCurve, i: usize, a: [f64;3], b: [f64;3], axis: usize)
    -> Option<Vec<[Dyadic;2]>>
{
    let ([s,t,x,w],length) = quadratic_rows(c,i,a,b,axis)?;
    let &[p,q,r] = [&s,&t].into_iter().find(|row| row.iter().any(|x|x.significand!=0))?;
    let mut roots = Vec::new();
    if r.significand==0 {
        roots.push([Dyadic::from_f64(1.).ok()?,Dyadic::ZERO]); // t=1
        if q.significand!=0 {
            roots.push([Dyadic::ZERO.sub(p).ok()?,q.add(q).ok()?]);
        }
    } else {
        let discriminant = q.mul(q).ok()?.sub(p.mul(r).ok()?).ok()?;
        if discriminant.significand<0 { return Some(roots); }
        let radical = discriminant.sqrt_exact().ok()?;
        let minus_q = Dyadic::ZERO.sub(q).ok()?;
        roots.push([minus_q.add(radical).ok()?,r]);
        if radical.significand!=0 { roots.push([minus_q.sub(radical).ok()?,r]); }
    }
    let mut hits = Vec::new();
    for [p,q] in roots {
        if p.significand!=0 && q.significand!=0 && p.significand.signum()!=q.significand.signum() {
            continue; // outside the finite source span
        }
        let [p,q] = positive_ratio([p,q])?;
        let eval = |[l,m,r]:[Dyadic;3]| {
            let mid=m.mul(p).ok()?.mul(q).ok()?;
            l.mul(q).ok()?.mul(q).ok()?.add(mid).ok()?.add(mid).ok()?.add(r.mul(p).ok()?.mul(p).ok()?).ok()
        };
        let station = eval(x)?;
        let remaining = eval(w)?.mul(length).ok()?.sub(station).ok()?;
        if station.significand<0 || remaining.significand<0 { continue; }
        // Nonzero second residual is left to the existing engineering
        // tolerance path rather than changing its near-contact policy.
        if eval(s)?.significand!=0 || eval(t)?.significand!=0 { return None; }
        hits.push([p,q]);
    }
    Some(hits)
}

fn represent_root([p,q]:[Dyadic;2], a:f64,b:f64,row:Vec<H>,tolerance:f64)
    -> Result<(f64,[f64;2]),SplineLineError>
{
    let difference=|x,y|Dyadic::from_f64(x).ok()?.sub(Dyadic::from_f64(y).ok()?).ok();
    let mut lo=a;
    let mut hi=b;
    // Compare to the exact rational root in the *authored* knot domain.
    // An initial [0,1] float estimate can lose every bit across knot zero.
    loop {
        let m=lo.midpoint(hi);
        if !(lo<m && m<hi) {break;}
        let ordering=difference(m,a).and_then(|x|x.mul(q).ok())
            .and_then(|x|x.sub(difference(b,m)?.mul(p).ok()?).ok())
            .ok_or(Unresolved)?.significand;
        if ordering==0 {lo=m;hi=m;break;}
        if ordering<0 {lo=m;}else{hi=m;}
    }
    let cut=if lo>a {lo}else{hi};
    if !(a<cut && cut<b) {return Err(Unresolved);}
    let (_,right)=split(row,fractions(lo,a,b)?);
    let (local,_)=split(right,fractions(hi,lo,b)?);
    let w=bound(&local,3);
    let longitudinal=div(bound(&local,2),w)?;
    let residual=[div(bound(&local,0),w)?,div(bound(&local,1),w)?];
    // The actual root is on the supporting line; each direction ratio
    // has magnitude <=1. A quarter tolerance longitudinal excursion and
    // half tolerance transverse offset keep the rounded cut within tol.
    if longitudinal.hi-longitudinal.lo<=tolerance*0.25 && near(residual,tolerance*0.5) {
        Ok((cut,[lo,hi]))
    }else{Err(Unresolved)}
}

/// Returns distinct authored parameter visits, not unique world positions.
/// An isolated tangency is a station, not two crossings; coincident finite
/// intervals and unresolvable multiplicities are not guessed.
pub(super) fn spline_line_events(
    c: &NurbsCurve, start: Vec3, end: Vec3, tolerance: f64,
) -> Result<Vec<LineContact>,SplineLineError> {
    c.validate().map_err(|_| Invalid)?;
    if !(tolerance.is_finite() && tolerance>0.) { return Err(Invalid); }
    let xyz=|p:Vec3|[p.x,p.y,p.z];
    let a=xyz(start);let b=xyz(end);
    if a.into_iter().chain(b).any(|x|!x.is_finite()) { return Err(Invalid); }
    let delta:[Iv;3]=std::array::from_fn(|k|sub(Iv::exact(b[k]),Iv::exact(a[k])));
    let axis=(0..3).max_by(|&i,&j| amplitude(delta[i]).total_cmp(&amplitude(delta[j]))).unwrap();
    let reverse=delta[axis].hi<0.;
    let longitudinal=|v:Iv|if reverse {sub(Iv::exact(0.),v)}else{v};
    let length=longitudinal(delta[axis]);
    if length.hi<=0. {return Err(Invalid);}
    let axes=[(axis+1)%3,(axis+2)%3];
    // Longitudinal distance already follows the cutter direction.
    let ratios=[div(delta[axes[0]],length)?,div(delta[axes[1]],length)?];
    let largest=c.control_points.iter().map(|p|p.weight).fold(0.,f64::max);
    let gauge=Iv::exact(f64::from_bits(largest.to_bits() & (0x7ff_u64<<52)).max(f64::MIN_POSITIVE));
    let controls=c.control_points.iter().map(|p|{
        let x=xyz(p.pos);
        let rel:[Iv;3]=std::array::from_fn(|k|sub(Iv::exact(x[k]),Iv::exact(a[k])));
        let l=longitudinal(rel[axis]);
        let w=div(Iv::exact(p.weight),gauge)?;
        Ok([mul(sub(rel[axes[0]],mul(l,ratios[0])),w),mul(sub(rel[axes[1]],mul(l,ratios[1])),w),mul(l,w),w])
    }).collect::<Result<Vec<_>,SplineLineError>>()?;
    let mut hits=Vec::new();
    let mut work=0usize;
    for i in c.degree..c.control_points.len() {
        let (a,b)=(c.knots[i],c.knots[i+1]);
        if a==b {continue;}
        let row=span(c,i,&controls)?;
        let size=|k|amplitude(bound(&row,k));
        let primary=usize::from(size(1)>size(0));
        if c.degree==2 {
            if let Some(roots)=quadratic_contacts(c,i,xyz(start),xyz(end),axis) {
                work+=row.len()*row.len();
                if work>MAX_BATCH_WORK {return Err(Unresolved);}
                for ratio in roots {
                    let (u,range,exact) = if ratio[0].significand==0 {
                        (a,[a,a],None)
                    } else if ratio[1].significand==0 {
                        (b,[b,b],None)
                    } else {
                        let (u,range)=represent_root(ratio,a,b,row.clone(),tolerance)?;
                        (u,range,Some(root_key(i,ratio)))
                    };
                    hits.push(LineContact { u,exact,range,proof:None });
                }
                continue;
            }
        }
        let domain = [a,b];
        let initial = row.clone();
        let evidence = OnceCell::new();
        let proof = || evidence.get_or_init(||Proof::new(c,i,xyz(start),xyz(end),axis,primary).map(Arc::new)).as_ref();
        let mut pending=vec![(a,b,row)];
        while let Some((a,b,row))=pending.pop() {
            work+=row.len().saturating_mul(row.len());
            if work>MAX_BATCH_WORK {return Err(Unresolved);}
            let w=bound(&row,3);
            let residual=[div(bound(&row,0),w)?,div(bound(&row,1),w)?];
            let longitudinal=div(bound(&row,2),w)?;
            if outside(longitudinal,0.,length.hi) || residual.iter().any(|&v|outside(v,-tolerance,tolerance)) {continue;}
            if row.iter().all(|p|zero(p[0])&&zero(p[1])) {
                // One interior point of a coincident span proves an interval
                // of overlap even if the pole hull protrudes past the knife.
                for h in [row[0],*row.last().unwrap()] {
                    let end=div(h[2],h[3])?;
                    if end.lo>0.&&end.hi<length.lo { return Err(Overlap); }
                }
                if longitudinal.lo>=0.&&longitudinal.hi<=length.lo { return Err(Overlap); }
            } else {
                for (t,h) in [(a,row[0]),(b,*row.last().unwrap())] {
                    if zero(h[primary]) {
                        let range=[t,t];
                        let hit=match certificate(h,length,tolerance) {
                            Ok(hit)=>hit,
                            Err(Unresolved) if proof().is_some_and(|p|p.endpoint_in(range))=>true,
                            Err(e)=>return Err(e),
                        };
                        if hit {
                            hits.push(LineContact { u:t,exact:None,range,proof:proof().cloned() });
                        }
                    }
                }
                let count=variations(&row,primary);
                if count<=0 {continue;}
                let [lo,hi]=[row[0][primary],row.last().unwrap()[primary]];
                let width=longitudinal.hi-longitudinal.lo;
                let range=[a,b];
                let crossing=count==1 && ((lo.hi<0.&&hi.lo>0.)||(lo.lo>0.&&hi.hi<0.));
                let distinct=if !crossing && c.degree>2 {proof().and_then(|p|p.distinct_primary(range))}else{None};
                if distinct==Some(false) {continue;}
                let shared=distinct==Some(true) && proof().is_some_and(|p|p.line_root_in(range));
                if (crossing||shared) && near(residual,tolerance) && width<=tolerance {
                    let inside=longitudinal.lo>=0. && longitudinal.hi<=length.lo;
                    // At an exact finite endpoint the isolating interval
                    // straddles the boundary. The common factor proves the
                    // true hit; the existing spatial error budget certifies
                    // its representable cut instead of clipping the interval.
                    let endpoint=!inside && width<=tolerance*0.25 && near(residual,tolerance*0.5)
                        && proof().is_some_and(|p|p.endpoint_in(range));
                    if inside || endpoint {
                        let canonical=proof().and_then(|p|p.rational_root(range)).and_then(|ratio|
                            represent_root(ratio,domain[0],domain[1],initial.clone(),tolerance).ok()
                                .map(|(u,_)|(u,root_key(i,ratio))));
                        let (u,exact)=canonical.map_or((a.midpoint(b),None),|(u,r)|(u,Some(r)));
                        hits.push(LineContact {u,exact,range,proof:proof().cloned()});
                        continue;
                    }
                }
            }
            let m=a.midpoint(b);
            if !(a<m&&m<b) {return Err(Unresolved);}
            let (l,r)=split(row,fractions(m,a,b)?);
            pending.push((m,b,r));pending.push((a,m,l));
        }
    }
    Ok(hits)
}

#[cfg(test)]
fn spline_line_contacts(c: &NurbsCurve, start: Vec3, end: Vec3, tolerance: f64)
    -> Result<Vec<f64>,SplineLineError>
{
    let mut stations = spline_line_events(c,start,end,tolerance)?.into_iter().map(|hit|hit.u).collect::<Vec<_>>();
    stations.sort_by(f64::total_cmp);
    stations.dedup();
    Ok(stations)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ControlPoint;

    const TOL: f64 = 1e-9;
    fn xyz(x:f64,y:f64,z:f64)->Vec3 { Vec3::new(x,y,z) }
    fn curve(degree:usize, knots:&[f64], poles:&[(Vec3,f64)]) -> NurbsCurve {
        NurbsCurve::new(degree,knots.to_vec(),poles.iter().map(|&(p,w)|ControlPoint::new(p,w)).collect(),false).unwrap()
    }
    fn quad(p:[Vec3;3]) -> NurbsCurve {
        curve(2,&[0.,0.,0.,1.,1.,1.],&[(p[0],1.),(p[1],2.),(p[2],1.)])
    }

    #[test]
    fn isolates_both_true_weighted_crossings_of_a_finite_spatial_cutter() {
        let p=|x,y|xyz(16.+x,-8.+y,4.+x+y);
        let c=quad([p(0.,1.),p(2.,-1.),p(4.,1.)]);
        let a=p(0.,0.);let b=p(4.,0.);
        let got=spline_line_contacts(&c,a,b,TOL).unwrap();
        let t=[0.5-3_f64.sqrt()/6.,0.5+3_f64.sqrt()/6.];
        assert_eq!(got.len(),2);
        for (u,expected) in got.into_iter().zip(t) {
            let at=c.evaluate(u);
            assert!((u-expected).abs()<1e-10);
            assert!((at-a).cross((b-a).normalize()).length()<TOL);
        }
        let reverse=spline_line_contacts(&c,b,a,TOL).unwrap();
        assert_eq!(reverse.len(),2);
        assert!(reverse.into_iter().zip(t).all(|(u,v)|(u-v).abs()<1e-10));
        let short=spline_line_contacts(&c,p(0.,0.),p(2.,0.),TOL).unwrap();
        assert_eq!(short.len(),1);
        assert!((short[0]-t[0]).abs()<1e-10);
        assert!(spline_line_contacts(&c,p(-4.,0.),p(-1.,0.),TOL).unwrap().is_empty());
        let lift=xyz(0.,0.,0.25);
        assert!(spline_line_contacts(&c,a+lift,b+lift,TOL).unwrap().is_empty());
    }

    #[test]
    fn even_touch_is_one_event_but_two_visits_to_one_world_point_stay_distinct() {
        let p=|x,y|xyz(x,y,0.);
        let knife=[p(0.,0.),p(4.,0.)];
        let tangent=quad([p(0.,1.),p(2.,-0.5),p(4.,1.)]);
        assert_eq!(spline_line_contacts(&tangent,knife[0],knife[1],TOL).unwrap(),vec![0.5]);
        assert_eq!(tangent.evaluate(0.5),p(2.,0.));
        let revisit=quad([p(0.,1.),p(4.,-1.),p(0.,1.)]);
        let u=spline_line_contacts(&revisit,knife[0],knife[1],TOL).unwrap();
        assert_eq!(u.len(),2);
        assert!((u[0]+u[1]-1.).abs()<1e-10);
        assert!(revisit.evaluate(u[0]).distance(revisit.evaluate(u[1]))<TOL);
    }

    #[test]
    fn certifies_all_three_crossings_of_one_weighted_cubic_span() {
        let p=|x,y|xyz(x,y,1.);
        // Multiplying each y by its weight gives [-9, 13, -13, 9]:
        // the cubic 96 (t-1/4)(t-1/2)(t-3/4) in Bernstein form.
        let c=curve(3,&[2.,2.,2.,2.,6.,6.,6.,6.],&[
            (p(0.,-9.),1.),(p(1.,6.5),2.),(p(2.,-3.25),4.),(p(3.,9.),1.),
        ]);
        let roots=spline_line_contacts(&c,p(0.,0.),p(3.,0.),TOL).unwrap();
        assert_eq!(roots,vec![3.,4.,5.]);
        assert!(roots.into_iter().all(|u|c.evaluate(u).y.abs()<TOL));
    }

    #[test]
    fn true_touch_survives_a_non_power_of_two_weight_ratio() {
        let p=|x,y|xyz(x,y,0.);
        let c=curve(2,&[0.,0.,0.,1.,1.,1.],&[(p(0.,3.),1.),(p(2.,-1.),3.),(p(4.,3.),1.)]);
        assert_eq!(spline_line_contacts(&c,p(0.,0.),p(4.,0.),TOL).unwrap(),vec![0.5]);
    }

    #[test]
    fn proves_nonbinary_quadratic_tangency_on_the_finite_spatial_segment() {
        let p=|x,y|xyz(16.+3.*x,-8.+x+y,4.+x-y);
        let c=curve(2,&[0.,0.,0.,1.,1.,1.],&[(p(0.,3.),1.),(p(1.,-2.),3.),(p(5.,12.),1.)]);
        // Numerator 3*(1-3*t)^2. Along the cutter the exact point
        // at t=1/3 is p(1,0), including when it is the knife endpoint.
        for (a,b) in [(p(0.,0.),p(2.,0.)),(p(2.,0.),p(0.,0.)),(p(0.,0.),p(1.,0.))] {
            let u=spline_line_contacts(&c,a,b,TOL).unwrap();
            assert_eq!(u,vec![1./3.],"{a:?} to {b:?}");
            assert!(c.evaluate(u[0]).distance(p(1.,0.))<1e-12);
        }
        assert!(spline_line_contacts(&c,p(2.,0.),p(5.,0.),TOL).unwrap().is_empty());
        let dz=xyz(0.,0.,0.125);
        assert!(spline_line_contacts(&c,p(0.,0.)+dz,p(2.,0.)+dz,TOL).unwrap().is_empty());
        let non_touch=curve(2,&[0.,0.,0.,1.,1.,1.],&[
            (p(0.,3.),1.),(p(1.,-2.),3.),(p(5.,12.125),1.)
        ]);
        assert!(spline_line_contacts(&non_touch,p(0.,0.),p(2.,0.),TOL).unwrap().is_empty());
        // The first span is not itself a Bézier control net: its
        // right coefficient is the homogeneous blend of poles 1 and 2.
        let two_spans=curve(2,&[0.,0.,0.,2.,4.,4.,4.],&[
            (p(0.,3.),1.),(p(1.,-2.),3.),(p(9.,30.),1.),(p(10.,20.),1.),
        ]);
        let [u]:[f64;1]=spline_line_contacts(&two_spans,p(0.,0.),p(2.,0.),TOL)
            .unwrap().try_into().unwrap();
        assert_eq!(u,2./3.);
        assert!(two_spans.evaluate(u).distance(p(1.,0.))<1e-12);
        let mut unrepresentable=c;
        let k=2_f64.powi(53);
        unrepresentable.knots=vec![k,k,k,k+2.,k+2.,k+2.];
        assert_eq!(spline_line_contacts(&unrepresentable,p(0.,0.),p(2.,0.),TOL),Err(Unresolved));
    }

    #[test]
    fn finite_cubic_touch_keeps_one_true_nonbinary_station() {
        let p=|x,y|xyz(x,y,0.);
        let source=|y:[f64;4]|curve(3,&[2.,2.,2.,2.,6.,6.,6.,6.],&[
            (p(0.,y[0]),1.),(p(1.5,y[1]),2.),(p(5.,y[2]),3.),(p(9.,y[3]),4.),
        ]);
        // Xh/W = 9t and Yh = 9(1-3t)^2(1+t). The stored knot
        // station is 2+4/3 and world contact is exactly (3,0).
        let y=[9.,-3.,-4.,18.];
        let c=source(y);
        for (a,b) in [(p(1.,0.),p(6.,0.)),(p(1.,0.),p(3.,0.)),(p(3.,0.),p(6.,0.)),
            (p(6.,0.),p(3.,0.)),(p(3.,0.),p(1.,0.))] {
            let u=spline_line_contacts(&c,a,b,TOL).unwrap();
            assert_eq!(u.len(),1,"{a:?} -> {b:?}: {u:?}");
            assert!((u[0]-10./3.).abs()<1e-14);
            assert!(c.evaluate(u[0]).distance(p(3.,0.))<TOL);
        }
        assert!(spline_line_contacts(&c,p(3.+2_f64.powi(-27),0.),p(6.,0.),TOL).unwrap().is_empty());
        let above=source(y.map(|v|v+2_f64.powi(-28)));
        assert!(spline_line_contacts(&above,p(1.,0.),p(6.,0.),TOL).unwrap().is_empty());
        let below=source(y.map(|v|v-2_f64.powi(-28)));
        let crossing=spline_line_contacts(&below,p(1.,0.),p(6.,0.),TOL).unwrap();
        assert_eq!(crossing.len(),2);
        assert!(crossing[0]<10./3. && crossing[1]>10./3.);
        let both=source([-18.,13.5,-12.,9.]); // 9(1-3t)^2(3t-2)
        let stations=spline_line_contacts(&both,p(1.,0.),p(7.,0.),TOL).unwrap();
        assert_eq!(stations.len(),2);
        assert!(stations.into_iter().zip([10./3.,14./3.]).all(|(u,v)|(u-v).abs()<TOL));
    }

    #[test]
    fn isolates_two_irrational_double_roots_without_guessing_a_sample() {
        // 12(z²-3z+1)² has Bernstein residuals [12,-18,22,-18,12].
        let p=|x,y|xyz(x,y,0.);
        let c=curve(4,&[0.,0.,0.,0.,0.,1.,1.,1.,1.,1.],&[
            (p(0.,12.),1.),(p(1.,-18.),1.),(p(2.,22.),1.),(p(3.,-18.),1.),(p(4.,12.),1.),
        ]);
        for (a,b) in [(p(0.,0.),p(4.,0.)),(p(4.,0.),p(0.,0.))] {
            let u=spline_line_contacts(&c,a,b,TOL).unwrap();
            assert_eq!(u.len(),2);
            assert!(u.into_iter().zip([(5.-5_f64.sqrt())/10.,(5.+5_f64.sqrt())/10.])
                .all(|(u,v)|(u-v).abs()<TOL));
        }
    }

    #[test]
    fn physical_locality_works_across_knots_and_a_survey_translation() {
        let x=2_f64.powi(53);
        let p=|offset,y|xyz(x+offset,y,2.);
        let c=curve(2,&[0.,0.,0.,2.,2.,3.,3.,3.],&[
            (p(0.,1.),1.),(p(2.,0.),2.),(p(4.,0.),1.),(p(6.,-1.),2.),(p(8.,-1.),1.),
        ]);
        assert_eq!(spline_line_contacts(&c,p(0.,0.),p(8.,0.),TOL).unwrap(),vec![2.]);
        assert_eq!(c.evaluate(2.),p(4.,0.));
        let overlap=quad([p(0.,0.),p(2.,0.),p(4.,0.)]);
        assert_eq!(spline_line_contacts(&overlap,p(0.,0.),p(8.,0.),TOL),Err(Overlap));
    }
}
