//! Exact polynomial witnesses for a common native spline station.
//! Work in z=t/(1-t); clearing denominators leaves integer coefficients.
//! A bounded-arithmetic failure carries no geometric conclusion.
use super::*;

type Poly = Vec<i128>;

fn primitive(mut p: Poly) -> Option<Poly> {
    while p.last() == Some(&0) { p.pop(); }
    let Some(&leading) = p.last() else { return Some(p); };
    let g = p.iter().fold(0, |g,v| gcd(g,v.unsigned_abs()));
    let g = i128::try_from(g).ok()?;
    for c in &mut p {
        *c /= g;
        if leading<0 { *c=c.checked_neg()?; }
    }
    Some(p)
}

fn from_dyadic(row: Vec<Dyadic>) -> Option<Poly> {
    let e = row.iter().filter(|c|c.significand!=0).map(|c|c.exponent()).min().unwrap_or(0);
    primitive(row.into_iter().map(|c| {
        if c.significand==0 { return Some(0); }
        let factor = 1_i128.checked_shl((c.exponent()-e) as u32).filter(|x|*x>0)?;
        c.significand.checked_mul(factor)
    }).collect::<Option<_>>()?)
}

fn common(mut p: Poly, mut q: Poly) -> Option<Poly> {
    while !q.is_empty() {
        while !p.is_empty() && p.len()>=q.len() {
            let (degree, lead, divisor) = (p.len()-q.len(),*p.last()?,*q.last()?);
            for (i,c) in p.iter_mut().enumerate() {
                let product = c.checked_mul(divisor)?;
                *c = match i.checked_sub(degree).and_then(|i|q.get(i)) {
                    Some(a)=>product.checked_sub(a.checked_mul(lead)?)?,
                    None=>product,
                };
            }
            p=primitive(p)?;
        }
        (p,q)=(q,p);
    }
    Some(p)
}

fn derivative(p: &Poly) -> Option<Poly> {
    p.iter().enumerate().skip(1).map(|(i, c)| c.checked_mul(i as i128)).collect()
}

fn quotient(mut p: Poly, q: &Poly) -> Option<Poly> {
    let mut out=vec![0;p.len().checked_sub(q.len())?+1];
    let leading=*q.last()?;
    while p.len()>=q.len() {
        let k=p.len()-q.len();
        let c=*p.last()?;
        if c.checked_rem(leading)?!=0 { return None; }
        let next=c.checked_div(leading)?;
        out[k]=next;
        for (i,&d) in q.iter().enumerate() {
            p[k+i]=p[k+i].checked_sub(d.checked_mul(next)?)?;
        }
        while p.last()==Some(&0) { p.pop(); }
    }
    p.is_empty().then_some(out)
}

// Divide only exact repeated factors. A small but nonzero discriminant
// never turns two stations (or a near miss) into a double root.
fn square_free(p: &Poly) -> Option<(Poly,Poly)> {
    if p.len()<3 { return Some((p.clone(),vec![1])); }
    let repeats=common(p.clone(),primitive(derivative(p)?)?)?;
    let simple=if repeats.len()<2 { p.clone() } else { quotient(p.clone(),&repeats)? };
    Some((simple,repeats))
}

fn interval_coeff(x:i128)->Iv {
    let r=x as f64;
    if (x.unsigned_abs() >> 53)==0 || Dyadic::from_f64(r).ok().zip(int(x)).is_some_and(|(a,b)|
        a.significand==b.significand && a.exponent()==b.exponent())
    { Iv::exact(r) } else { Iv { lo:r.next_down(),hi:r.next_up() } }
}

fn eval_interval(p:&Poly,[t,s]:[Iv;2])->Iv {
    let mut value=interval_coeff(p[0]);
    let mut power=t;
    for &a in &p[1..] {
        value=super::add(super::mul(value,s),super::mul(interval_coeff(a),power));
        power=super::mul(power,t);
    }
    value
}

fn sign(v:Iv)->Option<i8> {
    if zero(v) { Some(0) }
    else if v.hi<0. { Some(-1) }
    else if v.lo>0. { Some(1) }
    else { None }
}

fn mul(a: Dyadic,b: Dyadic) -> Option<Dyadic> { a.mul(b).ok() }
fn add(a: Dyadic,b: Dyadic) -> Option<Dyadic> { a.add(b).ok() }
fn sub(a: Dyadic,b: Dyadic) -> Option<Dyadic> { a.sub(b).ok() }
fn dyadic(v: f64) -> Option<Dyadic> { Dyadic::from_f64(v).ok() }

fn int(a: i128) -> Option<Dyadic> {
    let hi=a>>53;
    if hi==0 || (-1_i128<<53)<=a && a<0 { return dyadic(a as f64); }
    add(mul(int(hi)?,dyadic((1_u64<<53) as f64)?)?,dyadic((a- (hi<<53)) as f64)?)
}

#[derive(Clone,Copy)]
struct ExactRow { value: [Dyadic;4], denominator: Dyadic }

fn blossom(a: ExactRow,b: ExactRow, x: Dyadic,y: Dyadic,d: Dyadic) -> Option<ExactRow> {
    if x.significand==0 { return Some(a); }
    if y.significand==0 { return Some(b); }
    let one=dyadic(1.)?;
    let (x,y,d)=match (x.div_exact(d),y.div_exact(d)) {
        (Ok(x),Ok(y))=>(x,y,one),
        _=>(x,y,d),
    };
    let (a_weight,b_weight,denominator)=if a.denominator.significand==b.denominator.significand
        && a.denominator.exponent()==b.denominator.exponent()
    {
        (y,x,mul(a.denominator,d)?)
    } else {
        (mul(y,b.denominator)?,mul(x,a.denominator)?,mul(mul(a.denominator,b.denominator)?,d)?)
    };
    let mut value=[Dyadic::ZERO;4];
    for j in 0..4 { value[j]=add(mul(a.value[j],a_weight)?,mul(b.value[j],b_weight)?)?; }
    Some(ExactRow { value,denominator })
}

fn exact_polynomials(c: &NurbsCurve, i: usize, a: [f64;3], b: [f64;3], axis: usize)
    -> Option<[Poly;4]>
{
    let p=c.degree;
    let delta=[sub(dyadic(b[0])?,dyadic(a[0])?)?,sub(dyadic(b[1])?,dyadic(a[1])?)?,
        sub(dyadic(b[2])?,dyadic(a[2])?)?];
    let poles=c.control_points[i-p..=i].iter().map(|pole| {
        let q=[pole.pos.x,pole.pos.y,pole.pos.z];
        let rel=|k|sub(dyadic(q[k])?,dyadic(a[k])?);
        let v=rel(axis)?;
        let transverse=|k|sub(mul(rel(k)?,delta[axis])?,mul(v,delta[k])?);
        let weight=dyadic(pole.weight)?;
        Some(ExactRow { value:[mul(transverse((axis+1)%3)?,weight)?,
            mul(transverse((axis+2)%3)?,weight)?,mul(v,weight)?,
            mul(sub(v,delta[axis])?,weight)?], denominator:dyadic(1.)? })
    }).collect::<Option<Vec<_>>>()?;
    let mut rows=Vec::with_capacity(p+1);
    for j in 0..=p {
        let mut row=poles.clone();
        for r in 1..=p {
            let t=dyadic(c.knots[i+usize::from(r>p-j)])?;
            for k in (r..=p).rev() {
                let left=dyadic(c.knots[i-p+k])?;
                let right=dyadic(c.knots[i+k-r+1])?;
                row[k]=blossom(row[k-1],row[k],sub(t,left)?,sub(right,t)?,sub(right,left)?)?;
            }
        }
        rows.push(row[p]);
    }
    // Clear denominators using one common (not per-coefficient) scale.
    let mut prefix=vec![dyadic(1.)?];
    for row in &rows { prefix.push(mul(*prefix.last()?,row.denominator)?); }
    let mut suffix=dyadic(1.)?;
    let mut binomial=1_i128;
    let mut coeffs=[vec![Dyadic::ZERO;p+1],vec![Dyadic::ZERO;p+1],vec![Dyadic::ZERO;p+1],vec![Dyadic::ZERO;p+1]];
    for j in (0..=p).rev() {
        let scale=mul(int(binomial)?,mul(prefix[j],suffix)?)?;
        for (q,v) in coeffs.iter_mut().zip(rows[j].value) { q[j]=mul(scale,v)?; }
        suffix=mul(suffix,rows[j].denominator)?;
        if j>0 { binomial=binomial.checked_mul(j as i128)?/(p+1-j) as i128; }
    }
    let [x,y,lo,hi]=coeffs;
    Some([from_dyadic(x)?,from_dyadic(y)?,from_dyadic(lo)?,from_dyadic(hi)?])
}

#[derive(Debug)]
pub(super) struct Proof {
    span: usize,
    domain: [f64;2],
    line: Poly,
    ends: [Poly;2],
    simple_primary: Option<(Poly,Poly)>,
    repeated_line: Poly,
}

impl Proof {
    pub(super) fn new(c: &NurbsCurve,i:usize,a:[f64;3],b:[f64;3],axis:usize,primary:usize)->Option<Self> {
        let [x,y,lo,hi]=exact_polynomials(c,i,a,b,axis)?;
        let p=[&x,&y][primary];
        let reduced=square_free(p).filter(|(_,repeats)|repeats.len()>1);
        let line=common(x,y)?;
        if line.is_empty() { return None; }
        let line=square_free(&line).map(|(simple,_)|simple).unwrap_or(line);
        let repeated_line=reduced.as_ref().and_then(|(_,repeats)|common(line.clone(),repeats.clone())).unwrap_or_default();
        let simple_primary=reduced.and_then(|(simple,_)|Some((derivative(&simple)?,simple)));
        let ends=[common(line.clone(),lo).unwrap_or_default(),common(line.clone(),hi).unwrap_or_default()];
        Some(Self { span:i, domain:[c.knots[i],c.knots[i+1]],line,ends,simple_primary,repeated_line })
    }

    fn endpoint_factor(&self, range:[f64;2])->Option<&Poly> {
        self.ends.iter().find(|factor|self.has_root(factor,range))
    }

    pub(super) fn endpoint_in(&self,range:[f64;2])->bool { self.endpoint_factor(range).is_some() }

    pub(super) fn at_end(&self, range: [f64; 2]) -> bool { self.has_root(&self.ends[1], range) }

    pub(super) fn rational_root(&self,range:[f64;2])->Option<[Dyadic;2]> {
        let p=self.endpoint_factor(range).filter(|p|p.len()==2)
            .or_else(||(self.repeated_line.len()==2&&self.has_root(&self.repeated_line,range)).then_some(&self.repeated_line))
            .unwrap_or(&self.line);
        let &[c,m]=p.as_slice() else { return None; };
        if c>=0 || !self.has_root(p,range) { return None; }
        Some([int(c.checked_neg()?)?,int(m)?])
    }

    fn sign_at(&self,p:&Poly,u:f64)->Option<i8> {
        let [a,b]=self.domain;
        // Homogeneous evaluation of p(z) for z=(u-a)/(b-u).
        // The exact fallback avoids interval ambiguity at stored knot values.
        if let Some(s)=sign(eval_interval(p,fractions(u,a,b).ok()?)) { return Some(s); }
        let t=sub(dyadic(u)?,dyadic(a)?)?;
        let s=sub(dyadic(b)?,dyadic(u)?)?;
        let mut value=int(p[0])?;
        let mut power=t;
        for &a in &p[1..] {
            value=add(mul(value,s)?,mul(int(a)?,power)?)?;
            power=mul(power,t)?;
        }
        Some(value.significand.signum() as i8)
    }

    fn has_root(&self,p:&Poly,range:[f64;2])->bool {
        if p.len()<2 { return false; }
        match (self.sign_at(p,range[0]),self.sign_at(p,range[1])) {
            (Some(0),_)|(_,Some(0)) => true,
            (Some(a),Some(b)) => a!=b,
            _ => false,
        }
    }

    // An interval derivative sign proves at most one distinct primary root.
    // This also prunes the error halo on either side of a grazing contact,
    // where ordinary Bernstein residual bounds still allow extra variations.
    pub(super) fn distinct_primary(&self,range:[f64;2])->Option<bool> {
        let (d,p)=self.simple_primary.as_ref()?;
        let [a,b]=self.domain;
        let [l,ls]=fractions(range[0],a,b).ok()?;
        let [h,hs]=fractions(range[1],a,b).ok()?;
        let derivative=eval_interval(d,[Iv{lo:l.lo,hi:h.hi},Iv{lo:hs.lo,hi:ls.hi}]);
        if sign(derivative)?==0 { return None; }
        let l=self.sign_at(p,range[0])?;
        let h=self.sign_at(p,range[1])?;
        Some(l==0||h==0||l!=h)
    }

    pub(super) fn line_root_in(&self,range:[f64;2])->bool { self.has_root(&self.line,range) }

    pub(super) fn same_root(&self,other:&Self,range:[f64;2])->bool {
        self.span==other.span && common(self.line.clone(),other.line.clone()).is_some_and(|p|self.has_root(&p,range))
    }

    pub(super) fn disjoint_roots(&self,range:[f64;2],other:&Self,there:[f64;2])->bool {
        self.has_root(&self.line,range) && other.has_root(&other.line,there)
            && (range[1]<there[0] || there[1]<range[0]
                || (self.span==other.span && common(self.line.clone(),other.line.clone()).is_some_and(|p|p.len()==1)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ControlPoint;

    #[test]
    fn quartic_endpoint_uses_the_same_actual_common_factor_proof() {
        let p=|x,y|Vec3::new(x,y,0.);
        let c=NurbsCurve::new(4,vec![0.,0.,0.,0.,0.,1.,1.,1.,1.,1.],vec![
            ControlPoint::new(p(0.,-1.),1.),ControlPoint::new(p(2.,0.),2.),
            ControlPoint::new(p(2.5,0.),2.),ControlPoint::new(p(2.,0.),2.),
            ControlPoint::new(p(10.,16.),1.),
        ],false).unwrap();
        let q=p(2.,0.);
        let t=1./3.;
        assert!(c.evaluate(t).distance(q)<1e-13);
        for (a,b) in [(q,p(9.,0.)),(p(9.,0.),q),(p(-1.,0.),q)] {
            let contacts=spline_line_events(&c,a,b,1e-9).unwrap();
            assert_eq!(contacts.len(),1);
            assert!(c.evaluate(contacts[0].u).distance(q)<1e-9);
        }
    }
}
