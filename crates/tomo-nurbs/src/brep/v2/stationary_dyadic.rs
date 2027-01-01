//! Small exact signed dyadics for the local homogeneous stationary jet.
//! No division is needed to classify the endpoint or compare curvature orders.
use std::cmp::Ordering;

#[derive(Clone, Default, PartialEq, Eq)]
pub(super) struct D {
    neg: bool,
    exp: i64,
    words: Vec<u32>,
}

impl D {
    pub(super) fn zero() -> Self { Self::default() }
    pub(super) fn one() -> Self { Self { neg:false,exp:0,words:vec![1] } }
    pub(super) fn is_zero(&self) -> bool { self.words.is_empty() }
    pub(super) fn positive(&self) -> bool { !self.neg&&!self.is_zero() }
    fn new(neg:bool,mut exp:i64,mut words:Vec<u32>)->Self{
        while words.last()==Some(&0){words.pop();}
        let Some(low)=words.iter().position(|&w|w!=0)else{return Self::zero();};
        words.drain(..low);
        exp+=32*low as i64;
        let shift=words[0].trailing_zeros();
        if shift!=0{
            for i in 0..words.len(){
                words[i]=(words[i]>>shift)|words.get(i+1).copied().unwrap_or(0)<<(32-shift);
            }
            if words.last()==Some(&0){words.pop();}
            exp+=i64::from(shift);
        }
        Self{neg,exp,words}
    }
    pub(super) fn from_f64(f:f64)->Option<Self>{
        if !f.is_finite(){return None;}
        let w=f.to_bits();
        let e=((w>>52)&0x7ff) as i64;
        let sig=(w&((1_u64<<52)-1))|if e==0 {0}else{1_u64<<52};
        Some(Self::new(w>>63!=0,if e==0{-1074}else{e-1075},vec![sig as u32,(sig>>32) as u32]))
    }
    pub(super) fn negated(&self)->Self{
        let mut d=self.clone();
        if !d.is_zero(){d.neg=!d.neg;}
        d
    }
    fn shifted(&self,exp:i64)->Vec<u32>{
        let delta=(self.exp-exp) as usize;
        let (skip,bits)=(delta/32,delta%32);
        let mut result=vec![0;skip];
        let mut carry=0_u64;
        for &w in &self.words {
            let sum=(u64::from(w)<<bits)|carry;
            result.push(sum as u32);carry=sum>>32;
        }
        if carry!=0{result.push(carry as u32);}
        result
    }
    pub(super) fn add(&self,r:&Self)->Self{
        if self.is_zero(){return r.clone();}
        if r.is_zero(){return self.clone();}
        let e=self.exp.min(r.exp);
        let mut a=self.shifted(e);
        let mut b=r.shifted(e);
        if self.neg==r.neg{
            let mut carry=0_u64;
            a.resize(a.len().max(b.len()),0);
            for (i,w) in a.iter_mut().enumerate(){
                let t=u64::from(*w)+u64::from(b.get(i).copied().unwrap_or(0))+carry;
                *w=t as u32;carry=t>>32;
            }
            if carry!=0{a.push(carry as u32);}
            return Self::new(self.neg,e,a);
        }
        let ordering=a.len().cmp(&b.len()).then_with(||a.iter().rev().cmp(b.iter().rev()));
        let neg=match ordering {
            Ordering::Equal=>return Self::zero(),
            Ordering::Greater=>self.neg,
            Ordering::Less=>{std::mem::swap(&mut a,&mut b);r.neg}
        };
        let mut borrow=false;
        for (i,w) in a.iter_mut().enumerate(){
            let (v,x)=w.overflowing_sub(b.get(i).copied().unwrap_or(0));
            let (v,y)=v.overflowing_sub(if borrow{1}else{0});
            *w=v;borrow=x||y;
        }
        Self::new(neg,e,a)
    }
    pub(super) fn sub(&self,r:&Self)->Self{self.add(&r.negated())}
    pub(super) fn mul(&self,r:&Self)->Self{
        if self.is_zero()||r.is_zero(){return Self::zero();}
        let mut out=vec![0_u32;self.words.len()+r.words.len()];
        for (i,&a) in self.words.iter().enumerate(){
            let mut carry=0_u64;
            for (j,&b) in r.words.iter().enumerate(){
                let k=i+j;
                let t=u64::from(a)*u64::from(b)+u64::from(out[k])+carry;
                out[k]=t as u32;carry=t>>32;
            }
            out[i+r.words.len()]=carry as u32;
        }
        Self::new(self.neg!=r.neg,self.exp+r.exp,out)
    }
    fn leading_exponent(&self)->Option<i64>{
        let last=self.words.last()?;
        Some(self.exp+32*(self.words.len() as i64-1)+i64::from(31-last.leading_zeros()))
    }
    fn normalized(&self)->Option<(f64,i64)>{
        let exp=self.leading_exponent()?;
        let start=self.words.len().saturating_sub(3);
        let sig=self.words[start..].iter().rev().fold(0.,|acc,&w|acc*4294967296.+f64::from(w));
        let shift=self.exp+32*start as i64-exp;
        Some(((if self.neg{-sig}else{sig})*2_f64.powi(shift as i32),exp))
    }
    /// Convert the final jet ratio, never intermediate coefficients. Keep
    /// the exponent separate so tiny/large parameter gauges cannot overflow.
    pub(super) fn ratio(&self,denominator:&Self)->Option<f64>{
        if !denominator.positive(){return None;}
        if self.is_zero(){return Some(0.);}
        let (a,e)=self.normalized()?;
        let (b,f)=denominator.normalized()?;
        let e=e-f;
        if e < -1075{return Some(if a<0.{-0.}else{0.});}
        if e>1024{return None;}
        let s=(e.clamp(-1022,1023)) as i32;
        let x=((a/b)*2_f64.powi((e-i64::from(s)) as i32))*2_f64.powi(s);
        x.is_finite().then_some(x)
    }
    pub(super) fn scale_for(row:&[Self])->Option<Self>{
        let exp=row.iter().filter_map(Self::leading_exponent).max()?;
        Some(Self{neg:false,exp,words:vec![1]})
    }
}

#[cfg(test)]
mod tests {
    use super::D;

    #[test]
    fn exact_cancellation_and_projective_gauge_survive_nonrepresentable_intermediates(){
        let tiny=D::from_f64(1e-200).unwrap();
        let huge=D::from_f64(1e200).unwrap();
        assert!(tiny.add(&huge).sub(&huge)==tiny);
        assert!(tiny.sub(&huge).add(&huge)==tiny);
        let underflowed_product=tiny.mul(&tiny);
        let three=D::from_f64(3.).unwrap();
        assert_eq!(underflowed_product.mul(&three).ratio(&underflowed_product),Some(3.));
        assert!(huge.mul(&tiny)==tiny.mul(&huge));
    }
}
