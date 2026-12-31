//! Outward interval arithmetic and local Bernstein extraction for native splines.
//! All callers retain the authoritative knot vector and homogeneous basis.
use super::{measure::Iv, projection::Dyadic};
use crate::NurbsCurve;

#[derive(Debug)]
pub(super) struct Precision;

/// The power-of-two weight gauge used by exact spline cutters.
pub(super) fn weight_gauge(largest: f64) -> f64 {
    f64::from_bits(largest.to_bits() & (0x7ff_u64<<52)).max(f64::MIN_POSITIVE)
}

fn exact(a: Iv) -> bool { a.lo == a.hi }
pub(super) fn zero(a: Iv) -> bool { exact(a) && a.lo == 0. }

pub(super) fn add(a: Iv, b: Iv) -> Iv {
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
pub(super) fn sub(a: Iv, b: Iv) -> Iv { add(a,Iv { lo:-b.hi, hi:-b.lo }) }

pub(super) fn mul(a: Iv, b: Iv) -> Iv {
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

pub(super) fn div(a: Iv, b: Iv) -> Result<Iv,Precision> {
    if !(b.lo > 0. && b.hi.is_finite()) { return Err(Precision); }
    if zero(a) { return Ok(a); }
    if exact(a) && exact(b) {
        let q=Iv::exact(a.lo/b.lo);
        if b.lo.is_normal() && b.lo.to_bits() & ((1_u64<<52)-1)==0 && q.lo.is_normal() {
            return Ok(q); // Scaling a binary64 by a power of two is exact here.
        }
        let recovered=mul(q,b);
        if exact(recovered) && recovered.lo==a.lo { return Ok(q); }
    }
    a.deweight(b).map_err(|_| Precision)
}
pub(super) fn fractions(u: f64, a: f64, b: f64) -> Result<[Iv;2],Precision> {
    let range=|x,y|sub(Iv::exact(x),Iv::exact(y));
    if u==a {return Ok([Iv::exact(0.),Iv::exact(1.)]);}
    if u==b {return Ok([Iv::exact(1.),Iv::exact(0.)]);}
    let width=range(b,a);
    Ok([div(range(u,a),width)?,div(range(b,u),width)?])
}
fn blend<const N: usize>(a: [Iv;N],b: [Iv;N],[t,s]: [Iv;2]) -> [Iv;N] {
    if zero(t) { return a; }
    if zero(s) { return b; }
    std::array::from_fn(|k|add(mul(a[k],s),mul(b[k],t)))
}

/// De Boor blossom on [a repeated p-j, b repeated j] for each Bernstein
/// coefficient; local residuals are formed before knot arithmetic.
pub(super) fn span<const N: usize>(c: &NurbsCurve, i: usize, active: &[[Iv;N]]) -> Result<Vec<[Iv;N]>,Precision> {
    let p=c.degree;
    (0..=p).map(|j|{
        let mut row=active.to_vec();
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

pub(super) fn split<const N: usize>(mut row: Vec<[Iv;N]>, fraction: [Iv;2]) -> (Vec<[Iv;N]>,Vec<[Iv;N]>) {
    let mut left=vec![row[0]];
    let mut right=vec![row[row.len()-1]];
    for n in (1..row.len()).rev() {
        for i in 0..n { row[i]=blend(row[i],row[i+1],fraction); }
        left.push(row[0]);right.push(row[n-1]);
    }
    right.reverse();
    (left,right)
}

type KnotStencil = Vec<(i128, i32)>;
type ExtractionMatrix = Vec<Vec<Iv>>;

/// One matrix for the currently repeated translated knot stencil. A first
/// or different stencil, or one without an exact key, uses the old blossom.
#[derive(Default)]
pub(super) struct StencilReuse {
    key: Option<KnotStencil>,
    matrix: Option<Result<ExtractionMatrix, Precision>>,
}

fn stencil_key(c: &NurbsCurve, i: usize) -> Option<KnotStencil> {
    let p = c.degree;
    let origin = Dyadic::from_f64(c.knots[i]).ok()?;
    // These are all and only the knot indices read by the blossom at i.
    c.knots[i-p+1..=i+p].iter().map(|&k| {
        let d = Dyadic::from_f64(k).ok()?.sub(origin).ok()?;
        Some((d.significand, d.exponent()))
    }).collect()
}

/// Reverse the affine blossom recurrence, starting with the selected
/// Bernstein output. Every incoming coefficient is sent to its two
/// parents. Its adjoint is a nonnegative, unit-sum row of the exact
/// extraction matrix, even at repeated knots of a nonempty span.
fn extraction_matrix(c: &NurbsCurve, i: usize) -> Result<ExtractionMatrix, Precision> {
    let p = c.degree;
    (0..=p).map(|j| {
        let mut weights = vec![Iv::exact(0.); p+1];
        let mut parent = weights.clone();
        weights[p] = Iv::exact(1.);
        for r in (1..=p).rev() {
            parent.fill(Iv::exact(0.));
            let t = c.knots[i+usize::from(r>p-j)];
            for k in r..=p {
                let at = i-p+k;
                let [a,b] = fractions(t, c.knots[at], c.knots[at+p-r+1])?;
                parent[k-1] = add(parent[k-1], mul(weights[k], b));
                parent[k] = add(parent[k], mul(weights[k], a));
            }
            std::mem::swap(&mut weights, &mut parent);
        }
        for w in &mut weights {
            w.lo = w.lo.max(0.);
            w.hi = w.hi.min(1.);
            if w.lo > w.hi { return Err(Precision); }
        }
        Ok(weights)
    }).collect()
}

impl StencilReuse {
    pub(super) fn repeated_span<const N: usize>(
        &mut self, c: &NurbsCurve, i: usize, active: &[[Iv;N]],
    ) -> Option<Vec<[Iv;N]>> {
        // The direct blossom is already cheaper at low degree. This only
        // selects arithmetic; all degrees still use the same proof path.
        if c.degree < 4 { return None; }
        let key = stencil_key(c, i)?;
        if self.key.as_ref() != Some(&key) {
            self.key = Some(key);
            self.matrix = None;
            return None;
        }
        let matrix = self.matrix.get_or_insert_with(|| extraction_matrix(c, i)).as_ref().ok()?;
        let hull: [Iv;N] = std::array::from_fn(|k| active.iter().fold(
            Iv { lo:f64::INFINITY, hi:f64::NEG_INFINITY },
            |h,p| Iv { lo:h.lo.min(p[k].lo), hi:h.hi.max(p[k].hi) },
        ));
        Some(matrix.iter().map(|coefficients| std::array::from_fn(|k| {
            if exact(hull[k]) { return hull[k]; } // includes constant weight
            let v = coefficients.iter().zip(active).fold(Iv::exact(0.), |sum, (&w,p)| {
                add(sum, mul(w, p[k]))
            });
            // The extraction is affine on homogeneous components, so it
            // also lies in the convex hull of the input component boxes.
            Iv { lo:v.lo.max(hull[k].lo), hi:v.hi.min(hull[k].hi) }
        })).collect())
    }
}


#[cfg(test)]
mod stencil_tests {
    use super::*;
    use crate::ControlPoint;
    use tomo_geom::Vec3;

    #[test]
    fn reuse_certifies_translated_weighted_rows_but_not_nearby_stencils() {
        let make = |knots| NurbsCurve::new(4, knots, (0..9).map(|j| {
            ControlPoint::new(Vec3::new(f64::from(j), 0., 0.), 1.)
        }).collect(), false).unwrap();
        let base = make((0..14).map(f64::from).collect());
        let origin = 2_f64.powi(35);
        let translated = make((0..14).map(|j| origin + f64::from(j)).collect());
        let mut perturbed = translated.clone();
        perturbed.knots[5] = perturbed.knots[5].next_up();
        let h = [[0.,1.], [1.,0.5], [-2.,2.], [4.5,1.5], [1.,1.]].map(|h| h.map(Iv::exact));
        let expected = [
            [-13./48.,5./4.], [-11./24.,35./24.], [-5./12.,5./3.],
            [5./12.,41./24.], [59./48.,5./3.],
        ];
        let mut cache = StencilReuse::default();
        assert!(cache.repeated_span(&base, 4, &h).is_none());
        let reused = cache.repeated_span(&translated, 4, &h).unwrap();
        let direct = span(&translated, 4, &h).unwrap();
        for (cached, (ref_values, exact_values)) in reused.iter().zip(direct.iter().zip(expected)) {
            for k in 0..2 {
                let (a,b,x) = (cached[k],ref_values[k],exact_values[k]);
                assert!(a.lo <= x && x <= a.hi);
                assert!(b.lo <= x && x <= b.hi);
            }
            assert!(cached[1].lo > 0.);
        }
        assert!(cache.repeated_span(&perturbed, 4, &h).is_none());
    }
}
