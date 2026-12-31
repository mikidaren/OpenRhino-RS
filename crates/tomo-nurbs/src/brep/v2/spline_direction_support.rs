//! Certified scalar supports of native standalone NURBS. Each leaf covers
//! an actual knot subinterval; only evaluated endpoints furnish witnesses.
use super::{
    measure::Iv,
    projection::Dyadic,
    session::session_batch_types::BatchAlignAnchorV2 as Anchor,
    spline_bernstein::{add, div, mul, span, split, sub, weight_gauge, Precision, StencilReuse},
};
use crate::NurbsCurve;
use std::{cmp::Ordering, collections::BinaryHeap};
use tomo_geom::Vec3;

type H = [Iv; 2]; // projected homogeneous numerator, positive weight
type Result<T> = std::result::Result<T, Precision>;

pub(super) struct SpanPass { enabled: bool, used: bool }
impl SpanPass {
    pub(super) fn new(enabled: bool) -> Self { Self { enabled, used: false } }
    pub(super) fn used(&self) -> bool { self.used }
}

fn finite(v: Iv) -> Result<Iv> {
    if v.lo.is_finite() && v.hi.is_finite() && v.lo <= v.hi {
        Ok(v)
    } else {
        Err(Precision)
    }
}
fn neg(v: Iv) -> Iv { Iv { lo: -v.hi, hi: -v.lo } }
fn xyz(v: Vec3) -> [f64; 3] { [v.x, v.y, v.z] }

/// Keep the exact dyadic dot even when normalizing by the largest
/// direction component requires an outward-rounded quotient.
fn exact_projection(p: [f64; 3], reference: [f64; 3], raw: [f64; 3], scale: f64) -> Option<Iv> {
    let d = |x| Dyadic::from_f64(x).ok();
    let sum = (0..3).try_fold(Dyadic::ZERO, |acc, i| {
        if raw[i] == 0. { return Some(acc); }
        let delta = d(p[i])?.sub(d(reference[i])?).ok()?;
        acc.add(delta.mul(d(raw[i])?).ok()?).ok()
    })?;
    sum.div_exact(d(scale)?).and_then(Dyadic::to_f64).ok().map(Iv::exact)
        .or_else(|| div(Iv::exact(sum.to_f64().ok()?), Iv::exact(scale)).ok())
}

/// Call after native validation. Non-clamped and periodic curves use exactly
/// the same active spans; knot padding outside the active domain never enters
/// the heap. `goal` allocates part of the caller's existing physical tolerance.
pub(super) fn anchor(
    curve: &NurbsCurve, raw: [f64; 3], reference: Vec3, anchor: Anchor, goal: f64, pass: &mut SpanPass,
) -> Result<Iv> {
    let reference = xyz(reference);
    let scale = raw.into_iter().map(f64::abs).fold(0., f64::max);
    let normalized = |x| div(Iv::exact(x), Iv::exact(scale));
    let w = [normalized(raw[0])?, normalized(raw[1])?, normalized(raw[2])?];
    let project = |p: [f64; 3], q: [f64; 3]| {
        finite(exact_projection(p, q, raw, scale).unwrap_or_else(|| {
            (0..3).fold(Iv::exact(0.), |v, i| {
                add(v, mul(w[i], sub(Iv::exact(p[i]), Iv::exact(q[i]))))
            })
        }))
    };
    let projections = |q| curve.control_points.iter()
        .map(|point| project(xyz(point.pos), q)).collect::<Result<Vec<_>>>();
    let projected = projections(reference);
    let mut side = |reverse: bool| {
        let mut solve = |p: &[Iv]| -> Result<Iv> {
            let bound = minimum(curve, p, reverse, goal, pass)?;
            Ok(if reverse { neg(bound) } else { bound })
        };
        if let Ok(projected) = &projected {
            if let Ok(bound) = solve(projected) { return Ok(bound); }
        }
        // A large, representable translation can have no sub-ULP support
        // enclosure in world-relative binary64. Solve with a nearby native
        // control origin; the offset is constant over every span. Round
        // outward when returning it to the caller, which still validates
        // the actual stored displacement and final support at its existing
        // physical tolerance. No local proof width is relaxed.
        let index = projected.as_ref().ok().and_then(|p| {
            let lower = |v: Iv| if reverse { -v.hi } else { v.lo };
            (0..p.len()).min_by(|&a, &b| lower(p[a]).total_cmp(&lower(p[b])))
        }).unwrap_or(0);
        let origin = xyz(curve.control_points[index].pos);
        let local = solve(&projections(origin)?)?;
        finite(add(local, project(origin, reference)?))
    };
    match anchor {
        Anchor::Min => side(false),
        Anchor::Max => side(true),
        Anchor::Center => {
            let lo = side(false)?;
            let hi = side(true)?;
            finite(add(mul(lo, Iv::exact(0.5)), mul(hi, Iv::exact(0.5))))
        }
    }
}

enum Portion {
    Seed(usize),
    Row { poles: Vec<H>, from: f64, to: f64 },
}
struct Candidate {
    lower: f64,
    portion: Portion,
}
impl PartialEq for Candidate {
    fn eq(&self, rhs: &Self) -> bool { self.cmp(rhs) == Ordering::Equal }
}
impl Eq for Candidate {}
impl PartialOrd for Candidate {
    fn partial_cmp(&self, rhs: &Self) -> Option<Ordering> { Some(self.cmp(rhs)) }
}
impl Ord for Candidate {
    fn cmp(&self, rhs: &Self) -> Ordering { rhs.lower.total_cmp(&self.lower) }
}

fn same_row(a: &[H], b: &[H]) -> bool {
    a.iter().flatten().zip(b.iter().flatten())
        .all(|(a, b)| a.lo.to_bits() == b.lo.to_bits() && a.hi.to_bits() == b.hi.to_bits())
}
fn deweight(p: H) -> Result<Iv> { finite(div(p[0], p[1])?) }

/// If each homogeneous control box admits every scalar in the same
/// interval, its uncertainty survives every further convex split. This is
/// a precision-floor certificate, not a count cutoff: the box permits two
/// constant splines at least `goal` apart. Keep the parent lower bound and
/// let a better witness from a different leaf dominate it if possible.
fn irreducible_boxes(poles: &[H], certified_lower: f64, goal: f64) -> Option<f64> {
    let (mut common_lo, mut common_hi) = (certified_lower, f64::INFINITY);
    for &[n,w] in poles {
        let (mut lo_hi, mut hi_lo) = (f64::INFINITY, f64::NEG_INFINITY);
        for nu in [n.lo,n.hi] {
            for wt in [w.lo,w.hi] {
                let Ok(q) = deweight([Iv::exact(nu),Iv::exact(wt)]) else { return None; };
                lo_hi = lo_hi.min(q.hi);
                hi_lo = hi_lo.max(q.lo);
            }
        }
        common_lo = common_lo.max(lo_hi);
        common_hi = common_hi.min(hi_lo);
        if (common_hi-common_lo).next_down() <= goal { return None; }
    }
    Some(common_lo)
}

/// Use a local common gauge. If a highly anisotropic weight interval cannot
/// be scaled while retaining a positive lower bound, try original weights.
fn make_row(
    curve: &NurbsCurve, p: &[Iv], i: usize, reverse: bool,
    cache: &mut StencilReuse, pass: &mut SpanPass,
) -> Result<Vec<H>> {
    let weights = &curve.control_points[i-curve.degree..=i];
    let mut make = |gauge| {
        let active = p.iter().zip(weights).map(|(&v, point)| {
            let wt = div(Iv::exact(point.weight), Iv::exact(gauge))?;
            if wt.lo <= 0. { return Err(Precision); }
            Ok([finite(mul(if reverse { neg(v) } else { v }, wt))?, wt])
        }).collect::<Result<Vec<_>>>()?;
        if pass.enabled {
            if let Some(row) = cache.repeated_span(curve, i, &active) {
                if row.iter().all(|&h| finite(h[0]).is_ok() && finite(h[1]).is_ok() && deweight(h).is_ok()) {
                    pass.used = true;
                    return Ok(row);
                }
            }
        }
        let row = span(curve, i, &active)?;
        for &q in &row { deweight(q)?; }
        Ok(row)
    };
    let largest = weights.iter().map(|p| p.weight).fold(0., f64::max);
    make(weight_gauge(largest)).or_else(|_| make(1.))
}

struct Proof {
    goal: f64,
    witness: f64,
    unresolved: f64,
    pending: BinaryHeap<Candidate>,
    deferred: Vec<(f64, Candidate)>,
    deferred_lower: f64,
}
impl Proof {
    fn new(goal: f64) -> Self {
        Self {
            goal, witness: f64::INFINITY, unresolved: f64::INFINITY,
            pending: BinaryHeap::new(), deferred: Vec::new(), deferred_lower: f64::INFINITY,
        }
    }
    fn add_witness(&mut self, upper: f64) {
        if upper >= self.witness { return; }
        self.witness = upper;
        if self.deferred.is_empty() { return; }
        self.deferred_lower = f64::INFINITY;
        let mut held = Vec::new();
        for (floor, candidate) in self.deferred.drain(..) {
            if (upper-floor).next_down() <= self.goal {
                self.pending.push(candidate);
            } else {
                self.deferred_lower = self.deferred_lower.min(candidate.lower);
                held.push((floor, candidate));
            }
        }
        self.deferred = held;
    }
    fn bounds(&self, lower: f64) -> Result<Iv> {
        certified(lower.min(self.unresolved).min(self.deferred_lower), self.witness, self.goal)
    }
    fn consider(&mut self, parent_lower: f64, poles: Vec<H>, from: f64, to: f64, stalled: bool) {
        // The positive rational Bernstein basis is a convex combination of
        // deweighted scalars. Its endpoints attain the first and last scalar.
        let inspect = || {
            let mut lo = f64::INFINITY;
            let mut endpoint_hi = f64::INFINITY;
            let (mut all_lo, mut all_hi) = (f64::NEG_INFINITY, f64::INFINITY);
            for (i, &p) in poles.iter().enumerate() {
                let scalar = deweight(p)?;
                lo = lo.min(scalar.lo);
                all_lo = all_lo.max(scalar.lo);
                all_hi = all_hi.min(scalar.hi);
                if i == 0 || i+1 == poles.len() { endpoint_hi = endpoint_hi.min(scalar.hi); }
            }
            Ok((lo, endpoint_hi, (all_hi-all_lo).next_up() > self.goal))
        };
        let (lower, endpoint_hi, boxes_overlap) = match inspect() {
            Ok((lo, hi, overlaps)) => (lo.max(parent_lower), hi, overlaps),
            Err(Precision) => {
                self.unresolved = self.unresolved.min(parent_lower);
                return;
            }
        };
        self.add_witness(endpoint_hi);
        if lower >= self.witness { return; } // dominated by an attained value
        if stalled {
            self.unresolved = self.unresolved.min(lower);
            return;
        }
        let floor = if boxes_overlap { irreducible_boxes(&poles, lower, self.goal) } else { None };
        let candidate = Candidate { lower, portion: Portion::Row { poles, from, to } };
        if let Some(floor) = floor.filter(|&lo| (self.witness-lo).next_down() > self.goal) {
            self.deferred_lower = self.deferred_lower.min(lower);
            self.deferred.push((floor, candidate));
        } else {
            self.pending.push(candidate);
        }
    }
}
fn certified(lower: f64, upper: f64, goal: f64) -> Result<Iv> {
    // Every discarded node proved lower >= an earlier witness. If no
    // unresolved interval remains, an attained witness can be exact.
    let result = finite(Iv { lo: lower.min(upper), hi: upper })?;
    if (result.hi - result.lo).next_up() <= goal { Ok(result) } else { Err(Precision) }
}
fn minimum(
    curve: &NurbsCurve, projected: &[Iv], reverse: bool, goal: f64, pass: &mut SpanPass,
) -> Result<Iv> {
    let first = projected[0]; // caller checked the native basis
    if first.lo == first.hi && projected.iter().all(|p| p.lo == first.lo && p.hi == first.hi) {
        return Ok(if reverse { neg(first) } else { first });
    }

    // Seed with safe coarse bounds before constructing full Bernstein nets.
    let mut proof = Proof::new(goal);
    for i in curve.degree..curve.control_points.len() {
        if curve.knots[i] == curve.knots[i+1] { continue; }
        let lower = projected[i-curve.degree..=i].iter()
            .map(|p| if reverse { -p.hi } else { p.lo }).fold(f64::INFINITY, f64::min);
        proof.pending.push(Candidate { lower, portion: Portion::Seed(i) });
    }
    let mut cache = StencilReuse::default();
    while let Some(Candidate { lower, portion }) = proof.pending.pop() {
        if let Ok(result) = proof.bounds(lower) { return Ok(result); }
        if lower >= proof.witness { break; } // all remaining work is dominated
        match portion {
            Portion::Seed(i) => {
                match make_row(curve, &projected[i-curve.degree..=i], i, reverse, &mut cache, pass) {
                    Ok(poles) => proof.consider(lower, poles, 0., 1., false),
                    Err(Precision) => proof.unresolved = proof.unresolved.min(lower),
                }
            }
            Portion::Row { poles, from, to } => {
                // These are local dyadic labels, never altered native knots.
                // When float endpoints become adjacent no finer split is
                // available in this arithmetic. Keep the unresolved proof,
                // not a guessed witness; another span may still dominate it.
                let mid = from.midpoint(to);
                if mid == from || mid == to {
                    proof.unresolved = proof.unresolved.min(lower);
                    continue;
                }
                let half = Iv::exact(0.5);
                let (left, right) = split(poles.clone(), [half, half]);
                let left_stalled = same_row(&left, &poles);
                let right_stalled = same_row(&right, &poles);
                proof.consider(lower, left, from, mid, left_stalled);
                proof.consider(lower, right, mid, to, right_stalled);
            }
        }
    }
    proof.bounds(f64::INFINITY)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ControlPoint;

    fn spline(degree: usize, knots: Vec<f64>, rows: &[[f64; 4]], closed: bool) -> NurbsCurve {
        NurbsCurve::new(degree, knots, rows.iter().map(|p| {
            ControlPoint::new(Vec3::new(p[0], p[1], p[2]), p[3])
        }).collect(), closed).unwrap()
    }
    fn check(curve: NurbsCurve, min_yz: f64, max_yz: f64) {
        for (mode, expected) in [
            (Anchor::Min, min_yz-2.), (Anchor::Max, max_yz-2.),
            (Anchor::Center, (min_yz+max_yz)*0.5-2.),
        ] {
            let iv = anchor(&curve, [0., 1., 1.], Vec3::new(0., 2., 0.), mode, 1.25e-8, &mut SpanPass::new(true)).unwrap();
            assert!(iv.lo <= expected && expected <= iv.hi, "[{}, {}] excludes {expected}", iv.lo, iv.hi);
            assert!(iv.hi - iv.lo <= 1.25e-8);
        }
    }
    #[test]
    fn native_polynomial_and_rational_interior_extrema() {
        let knots = vec![0.,0.,0.,0.,1.,1.,1.,1.];
        check(spline(3, knots.clone(), &[
            [0.,0.,0.,1.], [1.,2.,0.,1.], [2.,2.,0.,1.], [3.,0.,0.,1.],
        ], false), 0., 1.5);
        // y=2.5 A/(1-A), A=1.5*t*(1-t). The pole maximum is 2.5.
        check(spline(3, knots, &[
            [0.,0.,0.,1.], [1.,2.5,0.,0.5], [2.,2.5,0.,0.5], [3.,0.,0.,1.],
        ], false), 0., 1.5);
    }
    #[test]
    fn native_periodic_lap_and_non_unit_trim() {
        // Uniform quadratic projected spans: 1+2t-2t², (1-t)², 0, t².
        check(spline(2, (0..=8).map(f64::from).collect(), &[
            [0.,0.,0.,1.], [1.,2.,0.,1.], [2.,0.,0.,1.], [1.,-1.,1.,1.],
            [0.,0.,0.,1.], [1.,2.,0.,1.],
        ], true), 0., 1.5);
        // Exact left control polygon of the first cubic cropped at t=1/4.
        check(spline(3, vec![0.,0.,0.,0.,0.25,0.25,0.25,0.25], &[
            [0.,0.,0.,1.], [0.25,0.5,0.,1.], [0.5,0.875,0.,1.], [0.75,1.125,0.,1.],
        ], false), 0., 1.125);
    }
    #[test]
    fn native_high_degree_and_repeated_interior_knot() {
        let rows: Vec<_> = (0..=32).map(|i| {
            let i = f64::from(i);
            [i/4., i*(32.-i)*0.5, 0., 1.]
        }).collect();
        let knots = [0.; 33].into_iter().chain([1.; 33]).collect();
        check(spline(32, knots, &rows, false), 0., 124.);
        check(spline(2, vec![0.,0.,0.,0.5,0.5,1.,1.,1.], &[
            [0.,0.,0.,1.], [1.,2.,0.,1.], [2.,0.,0.,1.], [3.,3.,0.,1.], [4.,0.,0.,1.],
        ], false), 0., 1.5);
    }
    #[test]
    fn unresolved_interval_floor_can_be_reopened_by_a_better_witness() {
        let row = vec![[Iv { lo: 1., hi: 2. }, Iv::exact(1.)]; 3];
        let mut proof = Proof::new(0.125);
        proof.consider(1., row, 0., 1., false);
        assert!(proof.pending.is_empty());
        assert!(proof.bounds(f64::INFINITY).is_err());
        proof.add_witness(1.0625);
        assert_eq!(proof.pending.len(), 1);
        let iv = proof.bounds(proof.pending.peek().unwrap().lower).unwrap();
        assert_eq!((iv.lo, iv.hi), (1., 1.0625));
    }
    #[test]
    fn exact_in_plane_spline_support_remains_zero() {
        let c = spline(3, vec![0.,0.,0.,0.,1.,1.,1.,1.], &[
            [0.,0.,0.,1.], [1.,2.,-2.,0.5], [2.,3.,-3.,0.5], [3.,0.,0.,1.],
        ], false);
        for mode in [Anchor::Min, Anchor::Max, Anchor::Center] {
            let iv = anchor(&c, [0.,1.,1.], Vec3::zero(), mode, 1.25e-8, &mut SpanPass::new(true)).unwrap();
            assert_eq!((iv.lo, iv.hi), (0., 0.));
        }
    }

    #[test]
    fn periodic_degree_four_reuses_identical_stencils_and_attains_exact_support() {
        let rows: Vec<_> = (0..10).map(|j| {
            let i = j % 6;
            [f64::from(i), f64::from(i % 2), 0., 1.]
        }).collect();
        let spline = spline(4, (0..15).map(f64::from).collect(), &rows, true);
        assert_eq!(spline.domain(), (4., 10.));
        // For alternating poles the local Bernstein scalar row is
        // [1/2, 5/12, 1/3, 5/12, 1/2] or its complement. Symmetry and
        // monotonicity on either side of .5 give extrema 19/48, 29/48.
        for (mode, expected) in [(Anchor::Min, 19./48.), (Anchor::Max, 29./48.)] {
            let mut cached = SpanPass::new(true);
            let a = anchor(&spline, [0.,1.,1.], Vec3::zero(), mode, 1.25e-8, &mut cached).unwrap();
            assert!(cached.used());
            let mut direct = SpanPass::new(false);
            let b = anchor(&spline, [0.,1.,1.], Vec3::zero(), mode, 1.25e-8, &mut direct).unwrap();
            assert!(!direct.used());
            for iv in [a,b] {
                assert!(iv.lo <= expected && expected <= iv.hi);
                assert!(iv.hi - iv.lo <= 1.25e-8);
            }
        }
    }
}
