//! Off-cardinal Align over actual native supports, with outward bounds on the
//! accepted anchor and stored displacement. No display sampling/rebuilding.
use super::*;
use crate::brep::v2::{boolean::classify::CertifiedSolid,measure::{interval_norm,natural,Iv,Natural}};
use crate::brep::v2::spline_direction_support::{self, SpanPass};
use BatchAlignAnchorV2 as Anchor;
const TOL:f64=1e-7; // metres; absolute postcondition for the world placement
type I3=[Iv;3];
// With the session's validated positive weights, each of these degree-one
// knot spans traverses its full native segment, so all poles are attained.
fn attains_linear_poles(curve: &crate::NurbsCurve) -> bool {
    curve.degree == 1
        && curve.knots.len() == curve.control_points.len() + 2
        && curve.control_points.len() >= 2
        && curve.knots[0] == curve.knots[1]
        && curve.knots[curve.knots.len() - 2] == curve.knots[curve.knots.len() - 1]
        && curve.knots[1..curve.knots.len() - 1].windows(2).all(|s| s[0] < s[1])
}
fn check(v:Iv)->Result<Iv>{
    if v.lo.is_finite()&&v.hi.is_finite()&&v.lo<=v.hi{Ok(v)}
    else{Err(unsupported("nonfinite projected native support").into())}
}
fn choose(lo:Iv,hi:Iv,a:Anchor)->Iv{match a{Anchor::Min=>lo,Anchor::Max=>hi,Anchor::Center=>lo.scale(0.5).plus(hi.scale(0.5))}}
fn minmax<I:IntoIterator<Item=Iv>>(values:I,a:Anchor)->Result<Iv>{
    let mut it=values.into_iter();
    let first=check(it.next().ok_or_else(||unsupported("empty projected support"))?)?;
    let(mut lo,mut hi)=(first,first);for val in it{let b=check(val)?;
        lo=Iv{lo:lo.lo.min(b.lo),hi:lo.hi.min(b.hi)};
        hi=Iv{lo:hi.lo.max(b.lo),hi:hi.hi.max(b.hi)};
    }check(choose(lo,hi,a))
}
fn pm(c:Iv,r:Iv,a:Anchor)->Iv{match a{Anchor::Min=>c.minus(r),Anchor::Max=>c.plus(r),Anchor::Center=>c}}
fn dot(a:I3,b:I3)->Iv{a[0].times(b[0]).plus(a[1].times(b[1])).plus(a[2].times(b[2]))}
fn iv(v:Vec3)->I3{xyz(v).map(Iv::exact)}
fn bounded(v:Iv,t:f64)->bool{v.lo.is_finite()&&v.hi.is_finite()&&v.lo>=-t&&v.hi<=t}
pub(in super::super) struct Direction{n:Vec3,w:I3,q:Vec3,raw:[f64;3],scale:f64}
impl Direction{
 pub(in super::super) fn new(raw:Vec3,q:Vec3)->Result<Self>{
    if !finite(raw)||!finite(q){return Err(invalid("expected finite alignment direction and reference point").into());}
    let scale=xyz(raw).map(f64::abs).into_iter().fold(0.,f64::max);
    if scale==0.{return Err(invalid("alignment direction must be nonzero").into());}
    let a=xyz(raw);let s=Iv::exact(scale);
    let w=[Iv::exact(a[0]).deweight(s)?,Iv::exact(a[1]).deweight(s)?,Iv::exact(a[2]).deweight(s)?];
    Ok(Self{n:vec(a.map(|x|x/scale)),w,q,raw:a,scale})
 }
 fn arc_coefficient(&self,axis:Vec3)->Iv{
    // Divide the exact raw dot, not a dot of already rounded direction components.
    // On a large arc, artificial coefficient width gets multiplied by the radius.
    self.raw.into_iter().zip(xyz(axis))
        .try_fold(D::ZERO,|sum,(a,b)|sum.add(d(a)?.mul(d(b)?)?))
        .and_then(|value|value.div_exact(d(self.scale)?))
        .and_then(D::to_f64)
        .map(Iv::exact)
        .unwrap_or_else(|_|dot(self.w,iv(axis)))
 }
 fn relative(&self,p:Vec3)->Iv{
    let a=iv(p);let q=iv(self.q);
    dot(self.w,std::array::from_fn(|i|a[i].minus(q[i])))
 }
 fn shift(&self,anchor:Iv)->Result<f64>{
    let v=check(anchor)?;let t=-(v.lo*0.5+v.hi*0.5)/self.n.dot(self.n);
    if !t.is_finite(){return Err(unsupported("alignment exceeds model coordinate range").into());}Ok(t)
 }
 fn apply(&self,p:Vec3,t:f64,tolerance:f64)->Result<Vec3>{
    let before=xyz(p);let n=xyz(self.n);
    let new=std::array::from_fn(|i|n[i].mul_add(t,before[i]));
    for i in 0..3{let residual=Iv::exact(new[i]).minus(Iv::exact(before[i])).minus(self.w[i].scale(t));
        if !bounded(residual,tolerance*0.5){return Err(unsupported("stored alignment displacement exceeds engineering tolerance").into());}
    }Ok(vec(new))
 }
 fn finish(&self,v:Iv,tolerance:f64)->Result<()>{
    if !bounded(v,tolerance){return Err(unsupported("cannot certify final alignment anchor within engineering tolerance").into());}Ok(())
 }
 pub(in super::super) fn point(&self,p:Vec3)->Result<Vec3>{
    let new=self.apply(p,self.shift(self.relative(p))?,TOL)?;self.finish(self.relative(new),TOL)?;Ok(new)
 }
 fn curve_value(&self,c:&Curve3D,a:Anchor,pass:&mut SpanPass)->Result<Iv>{
    match c{
      Curve3D::Line{start,end}=>minmax([self.relative(*start),self.relative(*end)],a),
      Curve3D::Circle{frame,radius}=>{
        let r=interval_norm([dot(self.w,iv(frame.x_axis)),dot(self.w,iv(frame.y_axis)),Iv::exact(0.)]).scale(*radius);
        check(pm(self.relative(frame.origin),r,a))
      }
      Curve3D::Arc{frame,radius,angles}=>{
        let (x,y)=(check(self.arc_coefficient(frame.x_axis))?,check(self.arc_coefficient(frame.y_axis))?);
        let (cx,cy)=(x.lo.midpoint(x.hi),y.lo.midpoint(y.hi));
        let support=arc_support::directional_support(cx,cy,*radius,angles.min,angles.max,a)
            .ok_or_else(||unsupported("cannot certify the trimmed arc's directional extrema"))?;
        // Enclose the interval coefficient uncertainty:
        // |dx*cos(t) + dy*sin(t)| <= |dx| + |dy| throughout the arc.
        let deviation=|bound:Iv,c:f64|{let r=bound.minus(Iv::exact(c));(-r.lo).max(r.hi)};
        let uncertainty=Iv::exact(deviation(x,cx)).plus(Iv::exact(deviation(y,cy)))
            .scale(*radius).hi;
        check(self.relative(frame.origin).plus(support).plus(Iv{lo:-uncertainty,hi:uncertainty}))
      }
      Curve3D::NurbsCurve{curve} if attains_linear_poles(curve)=>{
        minmax(curve.control_points.iter().map(|p|self.relative(p.pos)),a)
      }
      Curve3D::NurbsCurve{curve}=>{
        spline_direction_support::anchor(curve,self.raw,self.q,a,TOL/8.,pass)
            .map_err(|_|unsupported("cannot certify the NURBS curve's directional extrema").into())
      }
      _=>Err(unsupported("no certified directional extrema for this native curve's domain").into())
    }
 }
 pub(in super::super) fn curve(&self,c:&Curve3D,a:Anchor)->Result<Curve3D>{
    let mut pass=SpanPass::new(true);
    let result=self.curve_with(c,a,&mut pass);
    if result.is_err() && pass.used() {
      // Different outward operation order can affect proof tightness or
      // the rounded placement. Retry the exact same uncommitted input
      // with direct blossom only, preserving its accepted cases.
      self.curve_with(c,a,&mut SpanPass::new(false))
    } else { result }
 }
 fn curve_with(&self,c:&Curve3D,a:Anchor,pass:&mut SpanPass)->Result<Curve3D>{
    let original=self.curve_value(c,a,pass)?;
    let t=self.shift(original)?;
    if t==0. && matches!(c,Curve3D::NurbsCurve{..}) {
      self.finish(original,TOL)?;return Ok(c.clone());
    }
    let mut new=c.clone();match &mut new{
      Curve3D::Line{start,end}=>{*start=self.apply(*start,t,TOL)?;*end=self.apply(*end,t,TOL)?;}
      Curve3D::Circle{frame,..}|Curve3D::Arc{frame,..}=>frame.origin=self.apply(frame.origin,t,TOL)?,
      Curve3D::NurbsCurve{curve}=>for p in &mut curve.control_points{p.pos=self.apply(p.pos,t,TOL)?;},
      _=>return Err(unsupported("unsupported directional curve translation").into())
    }
    self.finish(self.curve_value(&new,a,pass)?,TOL)?;Ok(new)
 }
 fn offset(&self,b:&BrepBodyV2,a:Anchor,engineering_planar:bool)->Result<Iv>{
    let f=b.placement.frame();let local=[dot(self.w,iv(f.x_axis)),dot(self.w,iv(f.y_axis)),dot(self.w,iv(f.normal))];
    let scalar=|p:Vec3|dot(local,iv(p));
    if let Some(wall)=b.faces.iter().find(|v|matches!(v.surface,Surface3D::Cylinder{..})){
        CertifiedSolid::from_body(b,GEOMETRY_TOLERANCE)?;
        let Surface3D::Cylinder{frame,radius}=wall.surface else{unreachable!()};
        let z=scalar(frame.normal);let axial=minmax([z.scale(wall.domain.v.min),z.scale(wall.domain.v.max)],a)?;
        let radial=interval_norm([scalar(frame.x_axis),scalar(frame.y_axis),Iv::exact(0.)]).scale(radius);
        return check(pm(scalar(frame.origin).plus(axial),radial,a))
    }
    if let Ok((_,s,kind))=natural(b,OP){
        validate::validate(b,GEOMETRY_TOLERANCE)?;
        let (x,y,z)=(scalar(s.x_axis),scalar(s.y_axis),scalar(s.normal));
        let len=interval_norm([x,y,z]);let r=match kind{Natural::Sphere(r)=>len.scale(r),
          Natural::Torus(major,minor)=>interval_norm([x,y,Iv::exact(0.)]).scale(major).plus(len.scale(minor))};
        return check(pm(scalar(s.origin),r,a))
    }
    if let Err(err)=exact_planar_master(b){
      // A validated bounded planar-line B-Rep attains affine extrema at its
      // native vertices even if a preceding oblique affine edit rounded a
      // pcurve/master coordinate. Never use a cage or a curved control hull.
      if !engineering_planar || crate::brep::v2::native_subd::candidate(b)
          || b.faces.iter().any(|face| !matches!(face.surface,Surface3D::Plane{..})||face.outer_loop.is_none())
          || b.edges.iter().any(|edge|!matches!(edge.curve,Curve3D::Line{..})) {return Err(err);}
      validate::validate(b,GEOMETRY_TOLERANCE)?;
    }
    minmax(b.vertices.iter().map(|v|scalar(v.position)),a)
 }
 pub(in super::super) fn body(&self,b:&BrepBodyV2,a:Anchor)->Result<BrepBodyV2>{self.body_at_tolerance(b,a,TOL,false)}
 pub(in super::super) fn body_at_tolerance(&self,b:&BrepBodyV2,a:Anchor,tolerance:f64,engineering_planar:bool)->Result<BrepBodyV2>{
    let f=b.placement.frame();let offset=self.offset(b,a,engineering_planar)?;
    let t=self.shift(self.relative(f.origin).plus(offset))?;
    let new=install_frame(b.clone(),Plane{origin:self.apply(f.origin,t,tolerance)?,..f})?;
    let out=new.placement.frame();if f.x_axis!=out.x_axis||f.y_axis!=out.y_axis||f.normal!=out.normal{
        return Err(unsupported("native placement basis changed during alignment").into());
    }
    self.finish(self.relative(out.origin).plus(offset),tolerance)?;Ok(new)
 }
}


// Cardinal affine edits can have exact anchors and differences even if a
// final authored coefficient needs one f64 rounding. Only the selected
// axis is affected; keep the actual supports and prove their stored residual.
fn curve_axis_anchor(curve:&Curve3D,k:usize,anchor:Anchor)->Result<D>{
    let pick=|lo:D,hi:D|->Result<D>{Ok(match anchor {
        Anchor::Min=>lo,
        Anchor::Max=>hi,
        Anchor::Center=>lo.add(hi)?.mul(d(0.5)?)?,
    })};
    match curve {
        Curve3D::Line{start,end}=>{
            let (a,b)=(xyz(*start)[k],xyz(*end)[k]);
            pick(d(a.min(b))?,d(a.max(b))?)
        }
        Curve3D::Circle{frame,radius}=>{
            let center=d(xyz(frame.origin)[k])?;
            if anchor==Anchor::Center{return Ok(center);}
            let (x,y)=(xyz(frame.x_axis)[k].abs(),xyz(frame.y_axis)[k].abs());
            let radius=match (x,y){
                (0.,0.)=>D::ZERO,
                (1.,0.)|(0.,1.)=>d(*radius)?,
                _=>return Err(unsupported("circle does not have cardinal support along this axis").into()),
            };
            pick(center.sub(radius)?,center.add(radius)?)
        }
        Curve3D::NurbsCurve { curve } if attains_linear_poles(curve) => {
            let (lo, hi) = curve.control_points.iter().map(|p| xyz(p.pos)[k]).fold(
                (f64::INFINITY, f64::NEG_INFINITY),
                |(lo, hi), x| (lo.min(x), hi.max(x)),
            );
            pick(d(lo)?, d(hi)?)
        }
        _=>Err(unsupported("no certified cardinal support for this curve").into()),
    }
}

fn checked_axis_residual(residual:D)->Result<()>{
    let limit=d(GEOMETRY_TOLERANCE)?;
    if residual.sub(limit)?.significand<=0&&residual.add(limit)?.significand>=0{return Ok(());}
    Err(unsupported("stored curve alignment exceeds engineering tolerance").into())
}

#[path="session_align_arc.rs"]
mod arc_support;

pub(in super::super) fn align_cardinal_curve_checked(
    source:&Curve3D,axis:KernelTransformAxisV2,anchor:Anchor,target:f64,
)->Result<Curve3D>{
    let k=axis_index(axis);
    if let Curve3D::Arc { frame, radius, angles } = source {
        let coordinate = arc_support::coordinate(
            xyz(frame.x_axis)[k], xyz(frame.y_axis)[k], *radius, angles.min, angles.max, anchor, target,
        ).ok_or_else(|| unsupported("cannot certify the stored arc alignment within engineering tolerance"))?;
        let mut origin = xyz(frame.origin);
        origin[k] = coordinate;
        return Ok(Curve3D::Arc {
            frame: Plane { origin: vec(origin), ..*frame }, radius: *radius, angles: *angles,
        });
    }
    let target=d(target)?;
    let from=curve_axis_anchor(source,k,anchor)?;
    let translate=|p:Vec3|->Result<Vec3>{
        let mut xyz=xyz(p);
        // Difference first: even survey-scale absolute coordinates can have
        // an exactly recoverable small translation relative to their anchor.
        let ideal=target.add(d(xyz[k])?.sub(from)?)?;
        let stored=ideal.to_f64().unwrap_or_else(|_|(ideal.significand as f64)*2f64.powi(ideal.exponent()));
        checked_axis_residual(d(stored)?.sub(ideal)?)?;
        xyz[k]=stored;
        Ok(vec(xyz))
    };
    let out=match source {
        Curve3D::Line{start,end}=>Curve3D::Line{start:translate(*start)?,end:translate(*end)?},
        Curve3D::Circle{frame,radius}=>Curve3D::Circle{
            frame:Plane{origin:translate(frame.origin)?,..*frame},radius:*radius,
        },
        Curve3D::NurbsCurve { curve } => {
            let mut moved = curve.clone();
            for p in &mut moved.control_points {
                p.pos = translate(p.pos)?;
            }
            Curve3D::NurbsCurve { curve: moved }
        }
        _=>return Err(unsupported("no certified cardinal support for this curve").into()),
    };
    checked_axis_residual(curve_axis_anchor(&out,k,anchor)?.sub(target)?)?;
    Ok(out)
}

#[cfg(test)]
#[path="session_align_direction_tests.rs"]
mod tests;


#[cfg(test)]
#[path="session_spline_align_tests.rs"]
mod spline_tests;
