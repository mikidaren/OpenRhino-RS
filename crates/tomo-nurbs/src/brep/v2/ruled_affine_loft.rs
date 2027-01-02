//! Native nonparallel ruled-ring certificate. A shared convex reference
//! polygon parametrizes the complete band by affine station frames. Its
//! global inverse bound also certifies the actual piecewise-affine station
//! interpolation, allowing small non-affine residuals without projecting
//! any authored corners. The interior fans are a proof/integration chart,
//! never native topology or display geometry.
use super::*;
use super::super::measure::Iv;
type Q = [f64;2];
type I3 = [Iv;3];

fn err(s:&str)->BrepV2Error{invalid(s)}
fn iv(v:Vec3)->I3{[v.x,v.y,v.z].map(Iv::exact)}
fn add(a:I3,b:I3)->I3{std::array::from_fn(|i|a[i].plus(b[i]))}
fn sub(a:I3,b:I3)->I3{std::array::from_fn(|i|a[i].minus(b[i]))}
fn scale(a:I3,b:f64)->I3{a.map(|v|v.scale(b))}
fn cross(a:I3,b:I3)->I3{
    [a[1].times(b[2]).minus(a[2].times(b[1])),
     a[2].times(b[0]).minus(a[0].times(b[2])),
     a[0].times(b[1]).minus(a[1].times(b[0]))]
}
fn dot(a:I3,b:I3)->Iv{(0..3).fold(Iv::exact(0.),|v,i|v.plus(a[i].times(b[i])))}
fn norm_hi(a:I3)->f64{
    a.iter().fold(Iv::exact(0.),|s,p|s.plus(Iv::exact(p.lo.abs().max(p.hi.abs())))).hi
}
fn n2(a:Q,b:Q,c:Q)->Iv{
    let sub=|a:f64,b:f64|Iv::exact(a).minus(Iv::exact(b));
    sub(b[0],a[0]).times(sub(c[1],a[1])).minus(sub(b[1],a[1]).times(sub(c[0],a[0])))
}
#[derive(Clone,Copy)]
struct Frame{origin:Vec3,u:Vec3,v:Vec3}
impl Frame{
    fn from_ring(r:&[Vec3],k:usize)->Self{Self{origin:r[0],u:r[1]-r[0],v:r[k]-r[0]}}
    fn point_i(self,q:Q)->I3{add(iv(self.origin),add(scale(iv(self.u),q[0]),scale(iv(self.v),q[1])))}
    fn delta_i(self,b:Self,q:Q)->I3{
        add(sub(iv(b.origin),iv(self.origin)),add(scale(sub(iv(b.u),iv(self.u)),q[0]),scale(sub(iv(b.v),iv(self.v)),q[1])))
    }
}
/// Positive lower bound of a quadratic represented in Bernstein form.
/// Subdivision removes a negative *control* without rejecting a positive
/// polynomial; actual zero/negative/unresolved endpoints cannot certify.
fn positive_min(p:[Iv;3],depth:u32)->Result<f64>{
    if p.iter().any(|v|!v.lo.is_finite()||!v.hi.is_finite())||p[0].lo<=0.||p[2].lo<=0.{
        return Err(err("Corresponding nonparallel sections have a folded or collapsed band."));
    }
    let m=p.iter().map(|v|v.lo).fold(f64::INFINITY,f64::min);
    if m>0.{return Ok(m);}
    if depth>=24{return Err(err("Nonparallel loft band separation cannot be certified at model precision."));}
    let half=|a:Iv,b:Iv|a.scale(0.5).plus(b.scale(0.5));
    let a=half(p[0],p[1]);let b=half(p[1],p[2]);let c=half(a,b);
    Ok(positive_min([p[0],a,c],depth+1)?.min(positive_min([c,b,p[2]],depth+1)?))
}

pub(super) fn certify(rings:&[&[Vec3]],tol:f64)->Result<()>{
    if rings.len()<2||rings[0].len()<3||!tol.is_finite()||tol<=0.||
        rings.iter().any(|r|r.len()!=rings[0].len()||r.iter().any(|p|![p.x,p.y,p.z].into_iter().all(f64::is_finite)))
    {return Err(err("Nonparallel loft needs matched finite section corners."));}
    // Every station, not merely both caps, must be an authored planar ring.
    // Existing native chart checks real model-space reconstruction.
    for r in rings{super::super::sweep_extrude::closed_polyline_profile(r,tol)?;}
    let base=rings[0];
    let u=base[1]-base[0];
    let k=(2..base.len()).find(|&k|u.cross(base[k]-base[0]).length()>tol*u.length())
        .ok_or_else(||err("Loft reference polygon is collinear."))?;
    let f=Frame::from_ring(base,k);
    let (uu,uv,vv)=(f.u.dot(f.u),f.u.dot(f.v),f.v.dot(f.v));
    let determinant=f.u.cross(f.v).dot(f.u.cross(f.v));
    let mut qs=base.iter().map(|&p|{
        let d=p-f.origin;[(d.dot(f.u)*vv-d.dot(f.v)*uv)/determinant,(d.dot(f.v)*uu-d.dot(f.u)*uv)/determinant]
    }).collect::<Vec<_>>();
    qs[0]=[0.,0.];qs[1]=[1.,0.];qs[k]=[0.,1.];
    if qs.iter().flatten().any(|q|!q.is_finite()){
        return Err(err("Loft reference chart cannot represent the corners."));
    }
    // Strict convexity of reference polygon makes its fan an embedded filled
    // polygon and permits a global Lipschitz perturbation bound.
    for i in 0..qs.len(){
        let j=(i+1)%qs.len();
        for k in 0..qs.len(){
            if k==i||k==j{continue;}
            if n2(qs[i],qs[j],qs[k]).lo<=0.{
                return Err(err("Nonparallel loft needs a convex, consistently ordered reference polygon."));
            }
        }
    }
    let frames=rings.iter().map(|r|Frame::from_ring(r,k)).collect::<Vec<_>>();
    let mut residual:f64=0.;
    for (f,r) in frames.iter().zip(rings){
        for (&q,&p) in qs.iter().zip(*r){
            residual=residual.max(norm_hi(sub(iv(p),f.point_i(q))));
        }
    }
    // Every interpolated station normal is quadratic in its own band.
    // Every derivative along ANY band must lie strictly in its positive
    // halfspace. This stronger all-band certificate gives a global bound:
    // for fixed q and t<s, N(s)·(F(q,t)-F(q',s)) <= -(s-t)*j_min.
    let mut j_min=f64::INFINITY;
    let mut d_max:f64=0.;
    for actual in frames.windows(2){
        for &q in &qs{d_max=d_max.max(norm_hi(actual[0].delta_i(actual[1],q)));}
        for normal in frames.windows(2){
            let (a,b)=(normal[0],normal[1]);
            let ns=[cross(iv(a.u),iv(a.v)),scale(add(cross(iv(a.u),iv(b.v)),cross(iv(b.u),iv(a.v))),0.5),cross(iv(b.u),iv(b.v))];
            for &q in &qs{
                let d=actual[0].delta_i(actual[1],q);
                j_min=j_min.min(positive_min(ns.map(|n|dot(n,d)),0)?);
            }
        }
    }
    let umax=frames.iter().map(|f|norm_hi(iv(f.u))).fold(0.,f64::max);
    let vmax=frames.iter().map(|f|norm_hi(iv(f.v))).fold(0.,f64::max);
    // Derive inverse-Lipschitz bound for ideal affine map F in (q,t).
    // |t-s|<=a*|F-F'|; |q-q'|_1<=2*b*|F-F'|.
    let nmax=(umax*vmax).next_up();
    let sigma=((j_min/d_max).next_down()/(umax+vmax).next_up()).next_down();
    let a=(nmax/j_min).next_up();
    let b=((1.+(d_max*a).next_up()).next_up()/sigma).next_up();
    let inverse=((2.*b).next_up()+a).next_up();
    // Actual stored corners are never replaced by the ideal chart. Their
    // residual is affine in t and piecewise affine over a fan triangle.
    // A Lipschitz bound smaller than the ideal inverse bound proves the
    // original authored interpolation, not a nearby projected substitute.
    let mut inv_q:f64=0.;
    for i in 1..qs.len()-1{
        let (p,q)=(qs[i],qs[i+1]);
        let det=n2([0.,0.],p,q).lo;
        let magnitude=[p[0],p[1],q[0],q[1]].iter().fold(Iv::exact(0.),|s,v|s.plus(Iv::exact(v.abs()))).hi;
        inv_q=inv_q.max((magnitude/det).next_up());
    }
    let correction=((2.*residual).next_up()*inv_q.max(1.)).next_up();
    if !sigma.is_finite()||sigma<=0.||!inverse.is_finite()||!correction.is_finite()||
        (correction*inverse).next_up()>=1.
    {
        return Err(err("Nonparallel section correspondence cannot certify an injective ruled band; match convex affine section corners."));
    }
    Ok(())
}

/// Volume and centroid of the actual stored geometric bands. A fan of
/// reference triangles gives exact integrals of the quadratic-in-station
/// Jacobian and cubic first moment using degree-2 triangle quadrature and
/// Simpson in station t. These triangles are an interior integration chart,
/// not tessellation and never become B-Rep faces.
pub(super) fn moments(rings:&[Vec<Vec3>])->Result<(f64,Vec3)>{
    let mut volume=0.;let mut moment=Vec3::zero();
    for pair in rings.windows(2){
        for i in 1..pair[0].len()-1{
            let indices=[0,i,i+1];
            let a=indices.map(|j|pair[0][j]);
            let b=indices.map(|j|pair[1][j]);
            let d=std::array::from_fn::<_,3,_>(|j|b[j]-a[j]);
            for (t,tw) in [(0.,1./6.),(0.5,2./3.),(1.,1./6.)]{
                let p=std::array::from_fn::<_,3,_>(|j|a[j]+d[j]*t);
                let normal=(p[1]-p[0]).cross(p[2]-p[0]);
                for (u,v) in [(1./6.,1./6.),(2./3.,1./6.),(1./6.,2./3.)]{
                    let jac=normal.dot(d[0]+(d[1]-d[0])*u+(d[2]-d[0])*v);
                    let x=p[0]+(p[1]-p[0])*u+(p[2]-p[0])*v;
                    let dv=jac*tw/6.;
                    volume+=dv;moment=moment+x*dv;
                }
            }
        }
    }
    let centroid=moment*(1./volume);
    if !volume.is_finite()||volume<=0.||![centroid.x,centroid.y,centroid.z].into_iter().all(f64::is_finite()){
        return Err(err("Nonparallel ruled loft moments are not representable."));
    }
    Ok((volume,centroid))
}
