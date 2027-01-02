//! Explicit straight-edge correspondence in a parallel ruled loft.
//! No native section is fitted, resized or silently subdivided.
use super::*;
use super::super::projection::Dyadic;

#[derive(Debug, Clone, Copy)]
pub struct LoftEdgeSplit {
    /// Zero-based edge from authored vertex i to i+1 (cyclic).
    pub edge: usize,
    pub numerator: u32,
    pub denominator: u32,
}

pub(super) fn subdivide(ring:&[Vec3],splits:&[LoftEdgeSplit])->Result<Vec<Vec3>>{
    let mut out=Vec::with_capacity(ring.len()+splits.len());
    let mut cursor=0;
    let bad=||invalid("Edge subdivisions must be in authored edge order and strictly inside their edges.");
    for (edge,&a) in ring.iter().enumerate(){
        out.push(a);
        let b=ring[(edge+1)%ring.len()];
        let mut previous=(0_u32,1_u32);
        while let Some(s)=splits.get(cursor).filter(|s|s.edge==edge){
            if s.denominator==0||s.numerator>=s.denominator||
                u64::from(s.numerator)*u64::from(previous.1)<=u64::from(previous.0)*u64::from(s.denominator)
            {return Err(bad());}
            let n=Dyadic::from_f64(f64::from(s.numerator))?;
            let d=Dyadic::from_f64(f64::from(s.denominator))?;
            let at=|x:f64,y:f64|->Result<f64>{
                let (x,y)=(Dyadic::from_f64(x)?,Dyadic::from_f64(y)?);
                x.mul(d)?.add(y.sub(x)?.mul(n)?)?.div_exact(d)?.to_f64()
                    .map_err(|_|invalid("The explicit split is not exactly representable on this authored line. Choose an exactly representable split point."))
            };
            out.push(Vec3::new(at(a.x,b.x)?,at(a.y,b.y)?,a.z));
            previous=(s.numerator,s.denominator);
            cursor+=1;
        }
    }
    if cursor!=splits.len(){return Err(bad());}
    Ok(out)
}

type D2=[Dyadic;2];
fn difference(a:Vec3,b:Vec3)->Result<D2>{
    Ok([Dyadic::from_f64(a.x)?.sub(Dyadic::from_f64(b.x)?)?,
        Dyadic::from_f64(a.y)?.sub(Dyadic::from_f64(b.y)?)?])
}
fn cross(a:D2,b:D2)->Result<Dyadic>{a[0].mul(b[1])?.sub(a[1].mul(b[0])?)}
fn nonempty_direction(a:D2,b:D2)->Result<bool>{
    Ok(a[0].mul(b[0])?.add(a[1].mul(b[1])?)?.significand>=0)
}

/// Each moving edge supports every other vertex for the whole band:
/// its edge-to-vertex quadratic has three exact nonnegative Bernstein
/// controls. A shared strictly inside witness ensures every edge supports
/// a nondegenerate polygon at every station (including the collinear
/// authored refinements), and edges cannot collapse by the direction test.
/// Every slice follows its convex hull in the positive direction. Its
/// winding about the moving vertex average cannot change, and the
/// first slice has unique vertices, so the hull is traversed only once.
pub(super) fn certify(rings:&[&[Vec3]],tol:f64)->Result<()>{
    let bad=||invalid("The explicit sections are not a non-folding convex ruled band.");
    if rings.len()<2||rings[0].len()<3||!tol.is_finite()||tol<=0.{return Err(bad());}
    let n=rings[0].len();
    for r in rings{
        if r.len()!=n||r.iter().any(|p|![p.x,p.y,p.z].into_iter().all(f64::is_finite)||p.z!=r[0].z)||
            r.iter().enumerate().any(|(i,p)|r[i+1..].contains(p)){return Err(bad());}
    }
    for s in rings.windows(2){
        let (a,b)=(s[0],s[1]);
        if b[0].z-a[0].z<=tol{return Err(bad());}
        for i in 0..n{
            let j=(i+1)%n;
            let (e0,e1)=(difference(a[j],a[i])?,difference(b[j],b[i])?);
            if !nonempty_direction(e0,e1)?{return Err(bad());}
            let mut witness=false;
            for k in 0..n{
                if k==i||k==j{continue;}
                let (d0,d1)=(difference(a[k],a[i])?,difference(b[k],b[i])?);
                let first=cross(e0,d0)?.significand;
                let middle=cross(e0,d1)?.add(cross(e1,d0)?)?.significand;
                let last=cross(e1,d1)?.significand;
                if first<0||middle<0||last<0{return Err(bad());}
                witness|=first>0&&last>0;
            }
            if !witness{return Err(bad());}
        }
    }
    Ok(())
}
