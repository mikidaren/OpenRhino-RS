//! A line-line chamfer on a signed-cardinal planar chart. Oblique supports
//! are admitted only when the exact Cartesian intersection and both distance
//! setbacks fit the native binary64 endpoint representation.
use super::*;
use crate::brep::v2::projection::Dyadic as D;
const OP: &str = "chamfer_curve_2d";
type P = [D; 2];
fn point(p: Point2) -> R<P> {
    Ok([D::from_f64(p[0])?, D::from_f64(p[1])?])
}
fn minus(a: P, b: P) -> R<P> {
    Ok([a[0].sub(b[0])?, a[1].sub(b[1])?])
}
fn dot(a: P, b: P) -> R<D> {
    a[0].mul(b[0])?.add(a[1].mul(b[1])?)
}
fn cross(a: P, b: P) -> R<D> {
    a[0].mul(b[1])?.sub(a[1].mul(b[0])?)
}
fn to_point(p: P) -> R<Point2> {
    Ok([p[0].to_f64()?, p[1].to_f64()?])
}
fn follows(a: P, b: P) -> R<bool> {
    Ok(cross(a,b)?.significand == 0 && dot(a,b)?.significand > 0)
}
fn same_point(a:P,b:P)->R<bool>{
    let [x,y]=minus(a,b)?;
    Ok(x.significand==0&&y.significand==0)
}
fn certified_setback(c:P, d:P, distance:f64, incoming:bool)->R<P>{
    if !distance.is_finite() || distance <= 0. {
        return Err(invalid("setback","expected finite strictly positive setbacks"));
    }
    let norm=dot(d,d)?.sqrt_exact()?;
    if norm.significand <= 0 {return Err(deg(OP,"zero directed support"));}
    let t=D::from_f64(if incoming{-distance}else{distance})?;
    // Multiply before exact division, preserving representable Cartesian
    // displacements even when the normalized direction cannot fit binary64.
    let p=[
        c[0].add(d[0].mul(t)?.div_exact(norm)?)?,
        c[1].add(d[1].mul(t)?.div_exact(norm)?)?
    ];
    let delta=minus(p,c)?;
    if cross(delta,d)?.significand!=0 ||
        dot(delta,delta)?.sub(t.mul(t)?)?.significand!=0 {
        return Err(no(OP,"setback failed exact incident-line distance certificate"));
    }
    Ok(p)
}
pub(super) fn chamfer(a:Curve2D,b:Curve2D,d0:f64,d1:f64,extend:bool,shared:bool)->R<CornerEdit2D>{
    validate(a,OP)?;
    validate(b,OP)?;
    let (Curve2D::Line{start:x,end:p},Curve2D::Line{start:q,end:y})=(a,b) else{return Err(no(OP,"requires two directed lines"))};
    if shared && p!=q{return Err(no(OP,"requires a shared directed corner"));}
    let (x0,p0,q0,y0)=(point(x)?,point(p)?,point(q)?,point(y)?);
    let u=minus(p0,x0)?;
    let v=minus(y0,q0)?;
    let den=cross(u,v)?;
    if den.significand==0{return Err(deg(OP,"parallel or collinear supports"))}
    let numerator=cross(minus(q0,x0)?,v)?;
    let c=[x0[0].add(u[0].mul(numerator)?.div_exact(den)?)?,
        x0[1].add(u[1].mul(numerator)?.div_exact(den)?)?];
    to_point(c)?;
    if !follows(minus(c,x0)?,u)?||!follows(minus(y0,c)?,v)?{
        return Err(deg(OP,"intersection reverses or collapses a directed line"));
    }
    if !extend && ((!same_point(c,p0)? && !follows(minus(p0,c)?,u)?)||
        (!same_point(c,q0)? && !follows(minus(c,q0)?,v)?)){
        return Err(no(OP,"intersection requires explicit extension"));
    }
    let a=certified_setback(c,u,d0,true)?;
    let b=certified_setback(c,v,d1,false)?;
    if !follows(minus(a,x0)?,u)?||!follows(minus(y0,b)?,v)?{
        return Err(deg(OP,"setback consumes or reverses an incident line"));
    }
    let (a,b)=(to_point(a)?,to_point(b)?);
    if a==b{return Err(deg(OP,"setbacks collapse the connector"))}
    Ok(CornerEdit2D{incoming:Curve2D::Line{start:x,end:a},
        connector:Curve2D::Line{start:a,end:b},outgoing:Curve2D::Line{start:b,end:y}})
}
