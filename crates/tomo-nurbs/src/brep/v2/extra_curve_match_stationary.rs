//! Exact one-sided geometric jet of a clamped stationary B-spline end span.
use crate::NurbsCurve;
use tomo_geom::Vec3;

#[path = "stationary_dyadic.rs"]
mod exact;
use exact::D;

#[derive(Debug,PartialEq)]
pub(super) enum Stationary {
    Constant,
    Divergent { leading:usize, transverse:usize },
    Finite { tangent:Vec3, curvature:Vec3 },
    Unrepresentable,
}

type H = [D;4];
type P = [D;3];

fn cross(a:&P,b:&P)->P{
    std::array::from_fn(|k|{
        let (i,j)=((k+1)%3,(k+2)%3);
        a[i].mul(&b[j]).sub(&a[j].mul(&b[i]))
    })
}
fn dot(a:&P,b:&P)->D{
    (0..3).fold(D::zero(),|sum,i|sum.add(&a[i].mul(&b[i])))
}
fn vector(p:&P,den:&D)->Option<Vec3>{
    Some(Vec3::new(p[0].ratio(den)?,p[1].ratio(den)?,p[2].ratio(den)?))
}

/// Evaluate the one chosen span as a polynomial in inward t. The
/// de Boor recurrence uses an exact common positive denominator at each
/// depth, omitted projectively after the round. Thus non-dyadic knot
/// ratios never require a rounded division. Only the original p+1
/// supports participate; no knot insertion or fitting is necessary.
fn span_polynomial(c:&NurbsCurve,end:bool)->Option<Vec<H>>{
    let p=c.degree;
    let n=c.control_points.len().checked_sub(1)?;
    let absolute_span=if end{n}else{p};
    let support=absolute_span.checked_sub(p)?;
    let knots=c.knots.get(support..=absolute_span+p+1)?.iter().copied().map(D::from_f64).collect::<Option<Vec<_>>>()?;
    let span=p;
    let u=if end{&knots[span+1]}else{&knots[span]};
    let delta=if end{knots[span].sub(u)}else{knots[span+1].sub(u)};
    let origin=c.control_points[if end{n}else{0}].pos;
    let origin=[D::from_f64(origin.x)?,D::from_f64(origin.y)?,D::from_f64(origin.z)?];
    let mut h=c.control_points.get(support..=absolute_span)?.iter().map(|cp|{
        let w=D::from_f64(cp.weight)?;
        let xyz=[D::from_f64(cp.pos.x)?,D::from_f64(cp.pos.y)?,D::from_f64(cp.pos.z)?];
        let mut row: [D;3]=std::array::from_fn(|i|xyz[i].sub(&origin[i]).mul(&w));
        Some(vec![[
            std::mem::take(&mut row[0]),std::mem::take(&mut row[1]),std::mem::take(&mut row[2]),w
        ]])
    }).collect::<Option<Vec<Vec<H>>>>()?;

    for r in 1..=p {
        let mut distinct=vec![];
        let mut slots=Vec::with_capacity(p+1-r);
        for j in r..=p{
            let i=span-p+j;
            let denominator=knots[span+1+j-r].sub(&knots[i]);
            if !denominator.positive(){return None;}
            let slot=distinct.iter().position(|x|x==&denominator).unwrap_or_else(||{
                distinct.push(denominator);distinct.len()-1
            });
            slots.push(slot);
        }
        let complements=(0..distinct.len()).map(|i|distinct.iter().enumerate()
            .filter(|&(j,_)|j!=i).fold(D::one(),|q,(_,v)|q.mul(v))).collect::<Vec<_>>();
        let left_weighted=(0..distinct.len()).map(|i|distinct[i].mul(&complements[i])).collect::<Vec<_>>();
        for j in (r..=p).rev(){
            let i=span-p+j;
            let a0=u.sub(&knots[i]);
            let slot=slots[j-r];
            let d=&left_weighted[slot];
            let q=&complements[slot];
            let a0=a0.mul(q);
            let b1=delta.mul(q);
            let a=&h[j-1];
            let b=&h[j];
            let diff=a.iter().zip(b).map(|(a,b)|
                std::array::from_fn::<D,4,_>(|k|b[k].sub(&a[k]))).collect::<Vec<_>>();
            h[j]=(0..=r).map(|m|std::array::from_fn(|k|{
                let low=if m<r{a[m][k].mul(d).add(&diff[m][k].mul(&a0))}else{D::zero()};
                let high=if m>0{diff[m-1][k].mul(&b1)}else{D::zero()};
                low.add(&high)
            })).collect();
        }
    }
    h.pop()
}

fn classify(h: Vec<H>)->Option<Stationary>{
    let w=&h[0][3];
    let p=h.iter().map(|row|std::array::from_fn::<D,3,_>(|k|row[k].clone())).collect::<Vec<_>>();
    if !w.positive()||p[0].iter().any(|v|!v.is_zero()){return None;}
    let Some(m)=p.iter().position(|row|row.iter().any(|v|!v.is_zero()))else{return Some(Stationary::Constant)};
    let a=&p[m];
    let transverse=p.iter().enumerate().skip(m+1).find_map(|(j,row)|{
        let c=cross(a,row);
        c.iter().any(|v|!v.is_zero()).then_some((j,c))
    });
    if let Some((j,_))=&transverse {
        if *j<m*2{return Some(Stationary::Divergent{leading:m,transverse:*j});}
    }
    let t=vector(a,&D::scale_for(a)?)?;
    let tangent=t*(1./t.x.hypot(t.y).hypot(t.z));
    let curvature=if let Some((j,c))=transverse{
        if j==m*2{
            // Projection is exact before division: ((A×P_j)×A)/(|A|^4),
            // multiplied by 2W0. Parallel large terms never subtract in f64.
            let n=cross(&c,a);
            let a2=dot(a,a);
            let den=a2.mul(&a2);
            let two_w=w.add(w);
            let k=n.map(|x|x.mul(&two_w));
            vector(&k,&den)?
        }else{Vec3::zero()}
    }else{Vec3::zero()};
    Some(Stationary::Finite{tangent,curvature})
}

/// Only call for validated, clamped open curves without a regular
/// first handle. The fallback status does not diagnose a cusp.
pub(super) fn stationary_jet(curve:&NurbsCurve,at_end:bool)->Stationary{
    span_polynomial(curve,at_end).and_then(classify).unwrap_or(Stationary::Unrepresentable)
}

#[cfg(test)]
#[path = "extra_curve_match_stationary_tests.rs"]
mod tests;
