//! Scalar support of the actual selected B-Rep, never its conservative spatial
//! envelope. Keep intermediate coordinates dyadic and solve for the final
//! rigid placement directly; a non-f64 intermediate midpoint is not a failure.
use super::*;
use crate::brep::v2::boolean::classify::CertifiedSolid;
use crate::brep::v2::measure::{natural,Natural};
type Anchor = BatchAlignAnchorV2;

fn dot_row(f:Plane,k:usize,v:Vec3)->Result<D>{
    Ok(d(xyz(f.x_axis)[k])?.mul(d(v.x)?)?
      .add(d(xyz(f.y_axis)[k])?.mul(d(v.y)?)?)?
      .add(d(xyz(f.normal)[k])?.mul(d(v.z)?)?)?)
}
fn pair(lo:D,hi:D,a:Anchor)->Result<D>{ Ok(match a{
    Anchor::Min=>lo,Anchor::Max=>hi,Anchor::Center=>lo.add(hi)?.mul(d(0.5)?)?,
}) }
fn signed_radius(center:D,r:D,a:Anchor)->Result<D>{Ok(match a{
    Anchor::Min=>center.sub(r)?,Anchor::Max=>center.add(r)?,Anchor::Center=>center,
})}
/// Native body-local support projected by the three placement direction
/// columns. The placement origin is deliberately excluded until final solve.
fn local_anchor(body:&BrepBodyV2,k:usize,anchor:Anchor)->Result<D>{
    let placement=body.placement.frame();
    let scalar=|v|dot_row(placement,k,v);
    if let Some(wall)=body.faces.iter().find(|f|matches!(f.surface,Surface3D::Cylinder{..})){
        // Not just "has a cylinder": prove a single complete right circular
        // wall, closed disk caps, shared rings, true axis and trim ownership.
        CertifiedSolid::from_body(body,GEOMETRY_TOLERANCE)?;
        let Surface3D::Cylinder{frame,radius}=wall.surface else {unreachable!()};
        let p=scalar(frame.origin)?;let n=scalar(frame.normal)?;
        let a=d(wall.domain.v.min)?.mul(n)?;let b=d(wall.domain.v.max)?.mul(n)?;
        let (lo,hi)=if n.significand<0{(b,a)}else{(a,b)};
        let center=p.add(pair(lo,hi,anchor)?)?;
        if anchor==Anchor::Center{return Ok(center);}
        let x=scalar(frame.x_axis)?;let y=scalar(frame.y_axis)?;
        let radius=d(radius)?.mul(x.mul(x)?.add(y.mul(y)?)?.sqrt_exact()?)?;
        return signed_radius(center,radius,anchor);
    }
    if let Ok((_,frame,kind))=natural(body,OP){
        validate::validate(body,GEOMETRY_TOLERANCE)?;
        let center=scalar(frame.origin)?;
        if anchor==Anchor::Center{return Ok(center);}
        let x=scalar(frame.x_axis)?;let y=scalar(frame.y_axis)?;let z=scalar(frame.normal)?;
        let xy=x.mul(x)?.add(y.mul(y)?)?;let length=xy.add(z.mul(z)?)?.sqrt_exact()?;
        let radius=match kind{Natural::Sphere(r)=>length.mul(d(r)?)?,Natural::Torus(major,minor)=>
           length.mul(d(minor)?)?.add(xy.sqrt_exact()?.mul(d(major)?)?)?};
        return signed_radius(center,radius,anchor);
    }
    exact_planar_master(body)?;
    let mut vertices=body.vertices.iter();
    let first=scalar(vertices.next().ok_or_else(||unsupported("empty bounded planar region"))?.position)?;
    let (mut lo,mut hi)=(first,first);
    for v in vertices{let s=scalar(v.position)?;
      if s.sub(lo)?.significand<0{lo=s;} if s.sub(hi)?.significand>0{hi=s;}
    }
    pair(lo,hi,anchor)
}
// A native picked reference and rotated support can be exactly dyadic while
// their difference needs one more mantissa bit than binary64. Admit the
// stored coordinate only when the exact support residual is within the
// existing 1 nm geometry tolerance. Catastrophic absorption remains refused.
fn residual_within_tolerance(residual:D)->Result<bool>{
    let limit=d(GEOMETRY_TOLERANCE)?;
    Ok(residual.sub(limit)?.significand<=0 && residual.add(limit)?.significand>=0)
}
fn align_exact(body:&BrepBodyV2,axis:KernelTransformAxisV2,anchor:Anchor,target:f64)->Result<BrepBodyV2>{
    if !target.is_finite(){return Err(invalid("nonfinite alignment target").into());}
    let k=axis_index(axis);let frame=body.placement.frame();
    let local=local_anchor(body,k,anchor)?;let goal=d(target)?;
    let mut origin=xyz(frame.origin);
    let exact=goal.sub(local)?;
    origin[k]=match exact.to_f64(){
        Ok(v)=>v,
        Err(_)=>{
            let v=(exact.significand as f64)*2f64.powi(exact.exponent());
            if !v.is_finite()||!residual_within_tolerance(d(v)?.sub(exact)?)?{return Err(precision().into());}
            v
        }
    };
    // Topology, parameterization, source IDs, and every other placement
    // component remain byte-for-byte unchanged. The only serialized value
    // that needs to fit f64 is this new placement coordinate.
    let result=install_frame(body.clone(),Plane{origin:vec(origin),..frame})?;
    let after=result.placement.frame();
    if frame.x_axis!=after.x_axis||frame.y_axis!=after.y_axis||frame.normal!=after.normal||
       xyz(after.origin)!=origin||!residual_within_tolerance(d(origin[k])?.add(local)?.sub(goal)?)?{
        return Err(precision().into());
    }
    Ok(result)
}
pub(super) fn align(body:&BrepBodyV2,axis:KernelTransformAxisV2,anchor:Anchor,target:f64)->Result<BrepBodyV2>{
    // Preserve exact poses where representable. The existing directional
    // support proof handles finite interval extrema at the same model tolerance
    // when the dyadic profile cannot encode the actual final placement.
    align_exact(body,axis,anchor,target).or_else(|_|{
        let k=axis_index(axis);let mut n=[0.;3];let mut q=[0.;3];n[k]=1.;q[k]=target;
        align_direction::Direction::new(vec(n),vec(q))?.body_at_tolerance(body,anchor,GEOMETRY_TOLERANCE,true)
    })
}
#[cfg(test)]
#[path="session_batch_align_tests.rs"]
mod tests;
