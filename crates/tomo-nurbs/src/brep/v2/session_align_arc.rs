//! Certified coordinate support of a trimmed analytic arc. Parameters and
//! coefficients are their stored binary64 values, not tessellated points.
use super::{d, Anchor, D, GEOMETRY_TOLERANCE, Iv};

// Consecutive nearest binary64 parts of pi/2. Their remaining absolute
// error is < 2^-160 (from pi/4 = 4 atan(1/5) - atan(1/239), using the two
// alternating-series bounds). Use certified integer arithmetic below.
const HALF_PI: [f64; 3] = [
    f64::from_bits(0x3ff921fb54442d18),
    f64::from_bits(0x3c91a62633145c07),
    f64::from_bits(0xb91f1976b7ed8fbc),
];
const PI_TAIL: f64 = f64::from_bits((1023 - 160) << 52);

#[derive(Clone, Copy)]
struct Fixed<const P: u32> { lo: i128, hi: i128 }

impl<const P: u32> Fixed<P> {
    const ONE: i128 = 1 << P;
    fn exact(n: i128) -> Self { Self { lo: n, hi: n } }
    fn scaled(v: D, power: i32) -> Option<Self> {
        let n = v.significand;
        if n == 0 { return Some(Self::exact(0)); }
        let shift = v.exponent() + P as i32 - power;
        if shift >= 0 {
            let scale = 1_i128.checked_shl(shift as u32).filter(|&x| x > 0)?;
            return n.checked_mul(scale).map(Self::exact);
        }
        if shift <= -128 { return Some(Self { lo: -i128::from(n < 0), hi: i128::from(n > 0) }); }
        let shift = (-shift) as u32;
        let lo = n >> shift;
        Some(Self { lo, hi: lo + i128::from((lo << shift) != n) })
    }
    fn value(v: f64, power: i32) -> Option<Self> { Self::scaled(d(v).ok()?, power) }
    fn add(self, rhs: Self) -> Self { Self { lo: self.lo + rhs.lo, hi: self.hi + rhs.hi } }
    fn neg(self) -> Self { Self { lo: -self.hi, hi: -self.lo } }
    fn sub(self, rhs: Self) -> Self { self.add(rhs.neg()) }
    fn mid(self) -> i128 { self.lo + (self.hi - self.lo) / 2 }
    fn div(self, n: i128) -> Self { Self { lo: self.lo.div_euclid(n), hi: -(-self.hi).div_euclid(n) } }

    // For normalized values each product fits two u128 limbs. Preserve
    // the discarded bits to round both directions after removing P bits.
    fn product(a: i128, b: i128) -> Self {
        let (aa, bb) = (a.unsigned_abs(), b.unsigned_abs());
        let (a0, a1, b0, b1) = (aa as u64, aa >> 64, bb as u64, bb >> 64);
        let low = u128::from(a0) * u128::from(b0);
        let mid = (low >> 64) + a1 * u128::from(b0) + b1 * u128::from(a0);
        let high = a1 * b1 + (mid >> 64);
        let low = (mid << 64) | u128::from(low as u64);
        let q = ((high << (128-P)) | (low >> P)) as i128;
        let extra = i128::from(low & ((1_u128 << P)-1) != 0);
        let out = Self { lo: q, hi: q + extra };
        if (a < 0) != (b < 0) { out.neg() } else { out }
    }
    fn mul(self, rhs: Self) -> Self {
        let bounds = [Self::product(self.lo, rhs.lo), Self::product(self.lo, rhs.hi),
            Self::product(self.hi, rhs.lo), Self::product(self.hi, rhs.hi)];
        Self { lo: bounds.into_iter().map(|p| p.lo).min().unwrap(),
            hi: bounds.into_iter().map(|p| p.hi).max().unwrap() }
    }
    fn norm(a: Self, b: Self) -> Self {
        fn square<const P: u32>(x: Fixed<P>) -> Fixed<P> {
            let bound=x.mul(x);
            Fixed { lo: bound.lo.max(0), hi: bound.hi }
        }
        fn root<const P: u32>(n: i128) -> Fixed<P> {
            // Both normalized input components are <2, hence sqrt <= 3.
            let (mut lo, mut hi) = (0, 3 * Fixed::<P>::ONE);
            while hi - lo > 1 {
                let mid = lo+(hi-lo)/2;
                if Fixed::<P>::product(mid, mid).hi <= n { lo = mid; } else { hi = mid; }
            }
            Fixed { lo, hi: if Fixed::<P>::product(lo, lo).lo == n && Fixed::<P>::product(lo, lo).hi == n { lo } else { hi } }
        }
        let sums = square(a).add(square(b));
        Self { lo: root::<P>(sums.lo).lo, hi: root::<P>(sums.hi).hi }
    }
    fn half_pi() -> Option<Self> {
        let mut v = Self::exact(0);
        for p in HALF_PI { v = v.add(Self::value(p, 0)?); }
        let tail = Self::value(PI_TAIL, 0)?.hi;
        Some(Self { lo: v.lo-tail, hi: v.hi+tail })
    }
    fn reduced(t: f64, n: f64) -> Option<Self> {
        let k = d(n).ok()?;
        let high = k.mul(d(HALF_PI[0]).ok()?).ok()?;
        let mut x = match d(t).ok()?.sub(high) {
            Ok(v) => Self::scaled(v, 0)?,
            Err(_) => Self::value(t, 0)?.sub(Self::scaled(high, 0)?),
        };
        for p in HALF_PI.into_iter().skip(1) {
            x = x.sub(Self::scaled(k.mul(d(p).ok()?).ok()?, 0)?);
        }
        let tail = Self::scaled(d(n.abs()).ok()?.mul(d(PI_TAIL).ok()?).ok()?, 0)?.hi;
        Some(Self { lo: x.lo - tail, hi: x.hi + tail })
    }
    fn angles(t: f64, half_pi: Self) -> Option<(Self, Self)> {
        // With two distinct binary64 endpoints less than a turn apart,
        // |t| <= 2^55 by their spacing; the rounded quadrant fits i64.
        let n = (t / HALF_PI[0]).round();
        let mut x = Self::reduced(t, n)?;
        let mut quadrant = n as i64;
        while x.mid() > 4 * Self::ONE / 5 { x = x.sub(half_pi); quadrant += 1; }
        while x.mid() < -4 * Self::ONE / 5 { x = x.add(half_pi); quadrant -= 1; }
        // |x| < 1; all omitted terms are bounded by 1/36! < 2^-138.
        // Evaluate the interval recurrences outwards before adding that tail.
        let z = x.mul(x);
        let (mut st, mut ct) = (x, Self::exact(Self::ONE));
        let (mut s, mut c) = (st, ct);
        for i in 1..18 {
            st = st.mul(z).div((2*i)*(2*i+1)).neg();
            ct = ct.mul(z).div((2*i-1)*(2*i)).neg();
            s = s.add(st); c = c.add(ct);
        }
        let (s,c) = (Self { lo:s.lo-1, hi:s.hi+1 }, Self { lo:c.lo-1, hi:c.hi+1 });
        Some(match quadrant.rem_euclid(4) {
            0 => (s,c), 1 => (c,s.neg()), 2 => (s.neg(),c.neg()), _ => (c.neg(),s),
        })
    }
    fn difference(a: f64, b: f64, power: i32) -> Option<Self> {
        let (a, b) = (d(a).ok()?, d(b).ok()?);
        if let Ok(v) = a.sub(b) { return Self::scaled(v,power); }
        let (a,b) = (Self::scaled(a,power)?,Self::scaled(b,power)?);
        Some(Self { lo:a.lo.checked_sub(b.hi)?, hi:a.hi.checked_sub(b.lo)? })
    }
}

fn order(n: D) -> i32 { n.exponent() + 127 - n.significand.unsigned_abs().leading_zeros() as i32 }

fn stored<const P: u32>(support: Fixed<P>, power: i32, target: f64) -> Option<f64> {
    // Compute the proposed world center before conversion where possible;
    // compare its actual stored value (and neighboring rounding bins)
    // against the full interval. No reliance on f64 candidate arithmetic
    // for the postcondition, and no world-origin-scaled tolerance.
    let pack = |n: i128| (n as f64) * 2_f64.powi(power-P as i32);
    let center = Fixed::<P>::value(target,power).and_then(|t| t.mid().checked_sub(support.mid())).map(pack)
        .unwrap_or_else(||target-pack(support.mid()));
    let tolerance = Fixed::<P>::value(GEOMETRY_TOLERANCE,power).map_or(i128::MAX,|t|t.lo);
    [center,center.next_down(),center.next_up()].into_iter().find(|&c|{
        if !c.is_finite() { return false; }
        let Some(d) = Fixed::<P>::difference(c,target,power) else { return false; };
        d.lo.checked_add(support.lo).is_some_and(|r|r>=-tolerance)
            && d.hi.checked_add(support.hi).is_some_and(|r|r<=tolerance)
    })
}

fn aligned<const P: u32>(x: f64, y: f64, r: f64, a: f64, b: f64, anchor: Anchor, target: f64) -> Option<f64> {
    use Anchor::*;
    let radius_order = order(d(r).ok()?);
    // Cardinal peaks have exactly the authored radius. A provable peak in
    // the trim takes this fast path without computing an endpoint series.
    let quarter = match (x, y) {
        (1., 0.) => Some(0), (0., 1.) => Some(1), (-1., 0.) => Some(2), (0., -1.) => Some(3),
        _ => None,
    };
    if let Some(q) = quarter.filter(|_| matches!(anchor, Min | Max)) {
        let q = (q + if matches!(anchor, Min) { 2 } else { 0 }) % 4;
        let n = 4. * ((a * 0.5 + b * 0.5) / std::f64::consts::TAU - 0.25 * f64::from(q)).round()
            + f64::from(q);
        if (n as i64).rem_euclid(4) == i64::from(q)
            && Fixed::<P>::reduced(a,n).is_some_and(|x|x.hi<=0)
            && Fixed::<P>::reduced(b,n).is_some_and(|x|x.lo>=0)
        {
            let r = Fixed::<P>::value(r,radius_order)?;
            return stored(if matches!(anchor,Min){r.neg()}else{r},radius_order,target);
        }
    }
    let (value,power)=support::<P>(x,y,r,a,b,anchor)?;
    stored(value,power,target)
}

fn support<const P: u32>(x:f64,y:f64,r:f64,a:f64,b:f64,anchor:Anchor) -> Option<(Fixed<P>,i32)> {
    use Anchor::*;
    let scale = order(d(x.abs().max(y.abs())).ok()?);
    let radius_order = order(d(r).ok()?);
    let power = radius_order+scale;
    let (x,y,r) = (Fixed::<P>::value(x,scale)?,Fixed::<P>::value(y,scale)?,Fixed::<P>::value(r,radius_order)?);
    let amplitude = Fixed::norm(x,y).mul(r);
    let half_pi = Fixed::half_pi()?;
    let pi = half_pi.add(half_pi);
    let span = Fixed::<P>::difference(b,a,0)?;

    let (low,high) = if span.lo >= pi.add(pi).hi { (amplitude.neg(),amplitude) } else {
        let ((sa,ca),(sb,cb)) = (Fixed::angles(a,half_pi)?,Fixed::angles(b,half_pi)?);
        let (ea,eb) = (x.mul(ca).add(y.mul(sa)).mul(r),x.mul(cb).add(y.mul(sb)).mul(r));
        let lo = Fixed { lo:ea.lo.min(eb.lo),hi:ea.hi.min(eb.hi) };
        let hi = Fixed { lo:ea.lo.max(eb.lo),hi:ea.hi.max(eb.hi) };
        let v = ca.mul(y).sub(sa.mul(x));
        let w = x.mul(sb).sub(y.mul(cb));
        // For a minor arc this is the intersection of the two signed
        // endpoint halfplanes. For a major arc it is their union. At an
        // uncertain boundary both the endpoint and the peak are enclosed.
        let membership = |p:Fixed<P>, q:Fixed<P>| {
            if span.hi<=pi.lo { (p.lo>=0&&q.lo>=0, p.hi<0||q.hi<0) }
            else if span.lo>pi.hi&&span.hi<pi.add(pi).lo { (p.lo>=0||q.lo>=0, p.hi<0&&q.hi<0) }
            else if span.hi < pi.add(pi).lo {
                // With an uncertain half-turn, keep conclusions shared by
                // the minor-arc intersection and major-arc union.
                (p.lo>=0&&q.lo>=0, p.hi<0&&q.hi<0)
            }
            else { (false,false) }
        };
        let low = match membership(v.neg(),w.neg()) {
            (true,_) => amplitude.neg(), (_,true) => lo,
            _=>Fixed{lo:lo.lo.min(-amplitude.hi),hi:lo.hi},
        };
        let high = match membership(v,w) {
            (true,_) => amplitude, (_,true) => hi,
            _=>Fixed{lo:hi.lo,hi:hi.hi.max(amplitude.hi)},
        };
        (low,high)
    };
    let support = match anchor { Min=>low,Max=>high,Center=>low.add(high).div(2) };

    Some((support,power))
}

/// Outward bound for a directional offset; do not first demand that a
/// rounded scalar support meet the stricter cardinal world-write tolerance.
pub(super) fn directional_support(x:f64,y:f64,r:f64,a:f64,b:f64,anchor:Anchor)->Option<Iv>{
    if x==0.&&y==0. { return Some(Iv::exact(0.)); }
    let (bound,power)=support::<76>(x,y,r,a,b,anchor)?;
    if power < -1022 {
        let absolute=Iv::exact(x.abs()).plus(Iv::exact(y.abs())).scale(r).hi;
        return Some(Iv{lo:-absolute,hi:absolute});
    }
    let normalized=|n:i128| (n as f64)*2_f64.powi(-76);
    Some(Iv{lo:normalized(bound.lo).next_down(),hi:normalized(bound.hi).next_up()}.scale(2_f64.powi(power)))
}

pub(super) fn coordinate(x:f64,y:f64,r:f64,a:f64,b:f64,anchor:Anchor,target:f64)->Option<f64>{
    if ![x,y,r,a,b,target].into_iter().all(f64::is_finite) || r<=0. || !(a<b) { return None; }
    if x==0.&&y==0. { return Some(target); }
    aligned::<76>(x,y,r,a,b,anchor,target).or_else(|| aligned::<104>(x,y,r,a,b,anchor,target))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn certifies_real_rounded_arc_support_without_inflating_the_tolerance() {
        let (x, y, r, a, b) = (-0.025507454984696414, -0.06974984903170627,
            6362635.371888499, 15.350592809724489, 17.55581942537034);
        for (anchor, expected) in [(Anchor::Min,3204.1386677817413),
            (Anchor::Max,-472536.5569874829),(Anchor::Center,-234666.20915985058)] {
            assert!((coordinate(x,y,r,a,b,anchor,0.9).unwrap()-expected).abs()<=GEOMETRY_TOLERANCE);
        }
        let wide = 2_f64.powi(55);
        let upper = coordinate(1.,1e-299,1e7,wide.next_down(),wide,Anchor::Max,0.9).unwrap();
        let lower = coordinate(0.4,0.6,1.,-wide,(-wide).next_up(),Anchor::Min,0.9).unwrap();
        assert!((upper - -9984435.436506964).abs()<=GEOMETRY_TOLERANCE);
        assert!((lower - 1.6211102550927978).abs()<=GEOMETRY_TOLERANCE);
        assert!(coordinate(1.,0.,2.,0.4,1.2,Anchor::Min,2_f64.powi(54)).is_none());
    }

    #[test]
    fn tightens_bound_when_the_rounded_center_is_close_after_cancellation() {
        let target = 8.641712702486514e17;
        assert!(aligned::<76>(0.6,0.8,1e18,0.4,1.2,Anchor::Min,target).is_none());
        let c = coordinate(0.6,0.8,1e18,0.4,1.2,Anchor::Min,target).unwrap();
        assert!((c - -59.02738682975105).abs() <= GEOMETRY_TOLERANCE);
    }
}
