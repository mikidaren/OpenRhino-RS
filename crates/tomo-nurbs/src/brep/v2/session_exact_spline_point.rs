//! Locate a world point on the native rational spline, without consulting its
//! display chords. This module certifies a parameter; it does not split or
//! rewrite the spline. Distinct visits to a point are kept distinct.
use crate::brep::v2::measure::Iv;
use crate::{ControlPoint, NurbsCurve};
use tomo_geom::Vec3;

type H = [Iv; 4];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PointLocationError {
    OffCurve,
    Ambiguous,
    Unresolved,
}

use PointLocationError::{Ambiguous, OffCurve, Unresolved};

fn plus(a: Iv, b: Iv) -> Iv {
    if zero(a) { b } else if zero(b) { a } else { a.plus(b) }
}

fn zero(a: Iv) -> bool { a.lo == 0. && a.hi == 0. }

fn difference(a: Iv, b: Iv) -> Iv {
    if b.lo == b.hi && a.lo == b.lo && a.hi == b.hi { Iv::exact(0.) }
    else { plus(a, Iv { lo: -b.hi, hi: -b.lo }) }
}

fn mul(a: Iv, b: Iv) -> Iv {
    if zero(a) || zero(b) { return Iv::exact(0.); }
    let products = [a.lo*b.lo, a.lo*b.hi, a.hi*b.lo, a.hi*b.hi];
    if products.iter().any(|x| x.is_nan()) {
        return Iv { lo: f64::NEG_INFINITY, hi: f64::INFINITY };
    }
    Iv {
        lo: products.into_iter().fold(f64::INFINITY, f64::min).next_down(),
        hi: products.into_iter().fold(f64::NEG_INFINITY, f64::max).next_up(),
    }
}

// Tighten exact binary64 operations without treating a rounded result as
// exact. The fallback only uses these witnesses; inexact intervals keep their
// ordinary outward bounds.
fn exact_sum(a: f64, b: f64, sum: f64) -> bool {
    let bv = sum-a;
    sum.is_finite() && (a-(sum-bv))+(b-bv) == 0.
}

fn exact_product(a: f64, b: f64, product: f64) -> bool {
    // At this exponent even the least significant bit of a 106-bit
    // significand fits in binary64, so a zero fused residual cannot have
    // underflowed. Smaller products keep their normal interval bounds.
    const MIN_RESIDUAL_SAFE_PRODUCT: f64 = f64::from_bits(55 << 52);
    product.is_finite() && product.abs() >= MIN_RESIDUAL_SAFE_PRODUCT
        && a.mul_add(b,-product) == 0.
}

fn exact_binary(a: Iv, b: Iv, op: impl FnOnce(f64,f64) -> f64, check: impl FnOnce(f64,f64,f64) -> bool) -> Option<Iv> {
    if a.lo != a.hi || b.lo != b.hi { return None; }
    let v = op(a.lo,b.lo);
    check(a.lo,b.lo,v).then_some(Iv::exact(v))
}

fn sum(a: Iv, b: Iv, tight: bool) -> Iv {
    if tight {
        if let Some(v) = exact_binary(a,b,|x,y| x+y,exact_sum) { return v; }
    }
    plus(a,b)
}

fn delta(x: f64, y: f64, tight: bool) -> Iv {
    if tight { sum(Iv::exact(x),Iv::exact(-y),true) }
    else { difference(Iv::exact(x),Iv::exact(y)) }
}

fn product(a: Iv, b: Iv, tight: bool) -> Iv {
    if tight {
        if let Some(v) = exact_binary(a,b,|x,y| x*y,exact_product) { return v; }
    }
    mul(a,b)
}

fn quotient(a: Iv, w: Iv, tight: bool) -> Result<Iv,PointLocationError> {
    if tight && w.lo > 0. && w.hi.is_finite() {
        if let Some(v) = exact_binary(a,w,|x,y| x/y,|x,y,z| exact_product(z,y,x)) { return Ok(v); }
    }
    a.deweight(w).map_err(|_| Unresolved)
}

fn hull(values: impl Iterator<Item = Iv>) -> Iv {
    values.fold(Iv { lo: f64::INFINITY, hi: f64::NEG_INFINITY }, |a,b| {
        Iv { lo: a.lo.min(b.lo), hi: a.hi.max(b.hi) }
    })
}

fn blend(a: H, b: H, t: Iv, s: Iv, tight: bool) -> H {
    std::array::from_fn(|i| sum(product(a[i],s,tight),product(b[i],t,tight),tight))
}

fn relative(t: f64, a: f64, b: f64, tight: bool) -> Result<[Iv; 2], PointLocationError> {
    if t == a { return Ok([Iv::exact(0.), Iv::exact(1.)]); }
    if t == b { return Ok([Iv::exact(1.), Iv::exact(0.)]); }
    let width = delta(b,a,tight);
    let divide = |x,y| quotient(delta(x,y,tight),width,tight);
    Ok([divide(t,a)?, divide(b,t)?])
}

// The de Boor blossom at [a repeated p-j, b repeated j] yields the
// jth Bernstein pole of this nonzero knot span, including unclamped spans.
fn bezier_section(c: &NurbsCurve, i: usize, nodes: [f64;2], controls: &[H], tight: bool) -> Result<Vec<H>, PointLocationError> {
    let p = c.degree;
    let mut net = Vec::with_capacity(p+1);
    for j in 0..=p {
        let mut row = controls.to_vec();
        for r in 1..=p {
            let t = nodes[usize::from(r > p-j)];
            for k in (r..=p).rev() {
                let at = i-p+k;
                let [alpha, beta] = relative(t, c.knots[at], c.knots[at+p-r+1],tight)?;
                row[k] = if zero(alpha) { row[k-1] } else if zero(beta) { row[k] }
                    else { blend(row[k-1], row[k], alpha, beta,tight) };
            }
        }
        net.push(row[p]);
    }
    Ok(net)
}

fn derivative(row: &[H]) -> Vec<H> {
    if row.len() == 1 { return vec![[Iv::exact(0.); 4]]; }
    let p = (row.len()-1) as f64;
    row.windows(2).map(|pr| std::array::from_fn(|k| difference(pr[1][k],pr[0][k]).scale(p))).collect()
}

fn split_row(mut row: Vec<H>, [a,b]: [Iv; 2], tight: bool) -> (Vec<H>, Vec<H>) {
    let mut left = vec![row[0]];
    let mut right = vec![row[row.len()-1]];
    for n in (1..row.len()).rev() {
        for i in 0..n { row[i] = blend(row[i], row[i+1], a, b,tight); }
        left.push(row[0]);
        right.push(row[n-1]);
    }
    right.reverse();
    (left, right)
}

#[derive(Clone)]
struct Cell {
    range: [f64; 2],
    tight: bool,
    // Derivatives use the original span's local parameter; subdividing the
    // derivative nets directly avoids subtracting nearly equal refined poles.
    jet: [Vec<H>; 3],
}

impl Cell {
    fn new(range: [f64; 2], h: Vec<H>, tight: bool) -> Self {
        let d = derivative(&h);
        let dd = derivative(&d);
        Self { range, jet: [h,d,dd], tight }
    }

    fn split(self, mid: f64) -> Result<(Self,Self), PointLocationError> {
        let [a,b] = self.range;
        let tight = self.tight;
        let t = relative(mid,a,b,tight)?;
        let [(h0,h1),(d0,d1),(dd0,dd1)] = self.jet.map(|row| split_row(row,t,tight));
        Ok((Self { range: [a,mid], jet: [h0,d0,dd0], tight }, Self { range: [mid,b], jet: [h1,d1,dd1], tight }))
    }

    fn endpoint(&self, end: bool) -> H {
        let row = &self.jet[0];
        row[if end { row.len()-1 } else { 0 }]
    }

    fn end_sign(&self, end: bool) -> Iv {
        self.end_stationary(end).0
    }

    fn end_stationary(&self, end: bool) -> (Iv,Iv) {
        let [h,d,dd] = self.jet.each_ref().map(|row| row[if end { row.len()-1 } else { 0 }]);
        stationary(h,d,dd)
    }

    fn stationary(&self) -> (Iv,Iv) {
        let [h,d,dd] = self.jet.each_ref().map(|row| std::array::from_fn(|k| hull(row.iter().map(|h| h[k]))));
        stationary(h,d,dd)
    }

    fn endpoint_root_travel(&self, end: bool) -> Result<f64, PointLocationError> {
        let [h,d,dd] = self.jet.each_ref().map(|row| std::array::from_fn(|k| hull(row.iter().map(|h| h[k]))));
        let (_,slope) = stationary(h,d,dd);
        let g = self.end_sign(end);
        // The mean value theorem bounds parameter distance to a root from
        // this endpoint. Carry it through a rational speed bound in metres.
        let travel = (g.lo.abs().max(g.hi.abs()) / slope.lo).next_up();
        let mut speed = 0_f64;
        for k in 0..3 {
            let v = difference(mul(d[k],h[3]),mul(h[k],d[3]));
            let v = v.deweight(h[3]).and_then(|v| v.deweight(h[3])).map_err(|_| Unresolved)?;
            speed = (speed + v.lo.abs().max(v.hi.abs())).next_up();
        }
        Ok((travel*speed).next_up())
    }

    fn world(&self) -> Result<[Iv; 3], PointLocationError> {
        // Positive rational barycentric coefficients make the hull of the
        // deweighted poles an enclosure of all actual points of the span.
        let mut result = [Iv { lo: f64::INFINITY, hi: f64::NEG_INFINITY };3];
        for &h in &self.jet[0] {
            for (a,b) in result.iter_mut().zip(deweight(h)?) {
                a.lo = a.lo.min(b.lo);
                a.hi = a.hi.max(b.hi);
            }
        }
        Ok(result)
    }
}

fn stationary(h: H, d: H, dd: H) -> (Iv,Iv) {
    // Let C-Q = H_xyz / W. Then sign(d |C-Q|² / ds) = sign(G).
    // The common denominator is strictly positive.
    let mut g = Iv::exact(0.);
    let mut dg = g;
    for k in 0..3 {
        let hodo = difference(mul(d[k],h[3]),mul(h[k],d[3]));
        let d_hodo = difference(mul(dd[k],h[3]),mul(h[k],dd[3]));
        g = plus(g, mul(h[k],hodo));
        dg = plus(dg, plus(mul(d[k],hodo),mul(h[k],d_hodo)));
    }
    (g,dg)
}

fn deweight(h: H) -> Result<[Iv; 3], PointLocationError> {
    let quotient = |a| if zero(a) { Ok(a) } else { a.deweight(h[3]).map_err(|_| Unresolved) };
    Ok([quotient(h[0])?, quotient(h[1])?, quotient(h[2])?])
}

fn relative_controls(points: &[ControlPoint], q: Vec3, tight: bool) -> Result<Vec<H>, PointLocationError> {
    let scale = points.iter().map(|p| p.weight).fold(0_f64,f64::max);
    points.iter().map(|p| {
        let w = quotient(Iv::exact(p.weight),Iv::exact(scale),tight)?;
        let d = |x,y| product(delta(x,y,tight),w,tight);
        Ok([d(p.pos.x,q.x),d(p.pos.y,q.y),d(p.pos.z,q.z),w])
    }).collect()
}

fn scaled_relative_controls(points: &[ControlPoint], q: Vec3, unit: Option<Iv>)
    -> Result<Vec<H>, PointLocationError>
{
    let scale = points.iter().map(|p| p.weight).fold(0_f64,f64::max);
    points.iter().map(|p| {
        let w = Iv::exact(p.weight).deweight(Iv::exact(scale)).map_err(|_| Unresolved)?;
        let d = |x,y| {
            let [x,y] = [Iv::exact(x), Iv::exact(y)];
            let offset = difference(x,y);
            let scale = |v: Iv, unit| if zero(v) { Ok(v) } else { v.deweight(unit).map_err(|_| Unresolved) };
            let offset = match unit {
                Some(u) if offset.lo.is_finite() && offset.hi.is_finite() => scale(offset,u)?,
                Some(u) => difference(scale(x,u)?,scale(y,u)?),
                None => offset,
            };
            Ok(mul(offset,w))
        };
        Ok([d(p.pos.x,q.x)?,d(p.pos.y,q.y)?,d(p.pos.z,q.z)?,w])
    }).collect()
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Contact { Outside, Inside, Uncertain }

fn contact(world: [Iv;3], tol: f64) -> Contact {
    // Compare against the unit ball after scaling by tol. All quantities are
    // local displacements, never a threshold on absolute world coordinates.
    let (mut low, mut high) = (0_f64,0_f64);
    for w in world {
        let near = w.lo.max(-w.hi).max(0.);
        if near > tol { return Contact::Outside; }
        let far = w.lo.abs().max(w.hi.abs());
        let a = (near/tol).next_down().max(0.);
        let b = (far/tol).next_up();
        low = (low + (a*a).next_down()).next_down().max(0.);
        high = (high + (b*b).next_up()).next_up();
    }
    if low > 1. { Contact::Outside }
    else if high <= 1. { Contact::Inside }
    else { Contact::Uncertain }
}

fn diameter(world: [Iv; 3]) -> f64 {
    // L1 upper bound suffices, without squaring tiny or huge spans.
    world.into_iter().fold(0., |sum, q| (sum + (q.hi-q.lo).next_up()).next_up())
}

struct Bowl {
    cell: Cell,
    span: usize,
}

// Adjacent convex portions can combine only within one smooth parameter
// branch. A repeated/flat stationary portion is not evidence for one root.
fn bowls(initial: Cell, span: usize, tolerance: f64, out: &mut Vec<Bowl>, unresolved: &mut bool) -> Result<(), PointLocationError> {
    let mut pending = vec![initial];
    while let Some(cell) = pending.pop() {
        let world = cell.world()?;
        if contact(world,tolerance) == Contact::Outside { continue; }
        let (g,dg) = cell.stationary();
        if g.lo > 0. || g.hi < 0. || dg.hi < 0. { continue; }
        if dg.lo > 0. {
            if cell.end_sign(false).lo <= 0. && cell.end_sign(true).hi >= 0. {
                out.push(Bowl { cell, span });
            }
            continue;
        }
        let [a,b] = cell.range;
        let mid = a.midpoint(b);
        let (_,d0) = cell.end_stationary(false);
        let (_,d1) = cell.end_stationary(true);
        let noise = plus(d0,d1);
        let endpoint_noise = [d0,d1].iter().all(|x| x.lo <= 0. && x.hi >= 0.)
            && noise.lo <= dg.lo && dg.hi <= noise.hi;
        if !(a < mid && mid < b) || endpoint_noise || (zero(g) && zero(dg)) {
            // No finer parameter or no separating curvature evidence beyond
            // the evaluated endpoint roundoff. A repeated/flat contact is not
            // evidence for one root, even when the model enclosure is small.
            *unresolved = true;
            continue;
        }
        let (left,right) = cell.split(mid)?;
        pending.push(right);
        pending.push(left);
    }
    Ok(())
}

fn end_contact(cell: &Cell, end: bool, tolerance: f64) -> Result<Contact, PointLocationError> {
    Ok(contact(deweight(cell.endpoint(end))?, tolerance))
}

fn refine(mut cell: Cell, tolerance: f64) -> Result<Option<f64>, PointLocationError> {
    // Its increasing stationarity function has a root in this bracket. A
    // native knot is emitted only in a certified world enclosure of that root.
    loop {
        let world = cell.world()?;
        let state = contact(world,tolerance);
        if state == Contact::Outside { return Ok(None); }
        let [a,b] = cell.range;
        let m = a.midpoint(b);
        let small = diameter(world) <= tolerance;
        if !(a < m && m < b) {
            return if small && state == Contact::Inside { Ok(Some(m)) } else { Err(Unresolved) };
        }
        let mut next = None;
        for t in [m, a.midpoint(m), m.midpoint(b)] {
            if !(a < t && t < b) { continue; }
            let (l,r) = cell.clone().split(t)?;
            let g = l.end_sign(true);
            if zero(g) {
                return match end_contact(&l,true,tolerance)? {
                    Contact::Inside => Ok(Some(t)),
                    Contact::Outside => Ok(None),
                    Contact::Uncertain => Err(Unresolved),
                };
            }
            if g.hi < 0. { next = Some(r); break; }
            if g.lo > 0. { next = Some(l); break; }
        }
        if let Some(n) = next { cell = n; }
        else if small && state == Contact::Inside { return Ok(Some(m)); }
        else { return Err(Unresolved); }
    }
}

// A rounded difference is not a certificate that two repeated knots are a
// period apart. The subtraction's low part must also vanish.
fn exact_difference(a: f64, b: f64, d: f64) -> bool {
    let x = a-b;
    let bv = x-a;
    x == d && (a-(x-bv)) + (-b-bv) == 0.
}

fn closed_seam(c: &NurbsCurve, tolerance: f64) -> Result<bool, PointLocationError> {
    if !c.closed { return Ok(false); }
    let p = c.degree;
    let n = c.control_points.len();
    let [a,b] = [c.knots[p],c.knots[n]];
    if c.knots[..=p].iter().all(|&t| t == a) && c.knots[n..].iter().all(|&t| t == b) {
        return if c.control_points[0].pos == c.control_points[n-1].pos { Ok(true) } else { Err(Unresolved) };
    }
    let shift = n-p;
    let period = b-a;
    if shift <= p || c.control_points[..p] != c.control_points[shift..] {
        return Err(Unresolved);
    }
    if !c.knots.iter().zip(&c.knots[shift..]).all(|(&x,&y)| exact_difference(y,x,period)) {
        // Imported and ordinary j/n knots need not differ by exactly one
        // binary64 period. Prove that the actual native endpoint sections
        // close at model precision; each emitted interval is independently
        // certified against the original, including both sides of the seam.
        let mut spans = sections(c,[a,b]);
        let first = spans.next().ok_or(Unresolved)?;
        let last = spans.last().ok_or(Unresolved)?;
        let anchor = c.control_points[first.0-p].pos;
        let start = deweight(section_at(c,first,anchor)?[0])?;
        let end = deweight(section_at(c,last,anchor)?[p])?;
        if contact(std::array::from_fn(|i| difference(end[i],start[i])),tolerance) != Contact::Inside {
            return Err(Unresolved);
        }
    }
    Ok(true)
}

fn multiplicity(c: &NurbsCurve, u: f64) -> usize {
    let a = c.knots.partition_point(|&t| t < u);
    let b = c.knots.partition_point(|&t| t <= u);
    b-a
}

fn knot_minimum(left: Option<&Cell>, right: Option<&Cell>, tol: f64) -> Result<Option<f64>, PointLocationError> {
    let (cell,end) = if let Some(r) = right { (r,false) } else if let Some(l) = left { (l,true) } else { return Ok(None) };
    if !left.is_none_or(|s| s.end_sign(true).hi <= 0.) || !right.is_none_or(|s| s.end_sign(false).lo >= 0.) {
        return Ok(None);
    }
    match end_contact(cell,end,tol)? {
        Contact::Outside => Ok(None),
        Contact::Inside => Ok(Some(cell.range[usize::from(end)])),
        Contact::Uncertain => Err(Unresolved),
    }
}

fn locate_run(run: &[Bowl], seam: Option<[f64;2]>, tol: f64) -> Result<Option<f64>, PointLocationError> {
    let first = &run[0].cell;
    let last = &run[run.len()-1].cell;
    let (a,b) = (first.end_sign(false),last.end_sign(true));
    if a.lo > 0. || b.hi < 0. { return Ok(None); }
    for (cell,end,g) in [(first,false,a),(last,true,b)] {
        if zero(g) {
            return match end_contact(cell,end,tol)? {
                Contact::Inside => Ok(Some(cell.range[usize::from(end)])),
                Contact::Outside => Ok(None),
                Contact::Uncertain => Err(Unresolved),
            };
        }
    }
    let possible = run.iter().map(|b| &b.cell)
        .filter(|c| c.end_sign(false).lo <= 0. && c.end_sign(true).hi >= 0.)
        .collect::<Vec<_>>();
    if !(a.hi < 0. && b.lo > 0.) {
        // A pruned neighbour may leave the sign at a run boundary unknown.
        // We cannot claim a root exists, but strict convexity bounds the
        // distance of any root to an endpoint whose sign straddles zero.
        'cells: for cell in &possible {
            for end in [false, true] {
                let g = cell.end_sign(end);
                if g.lo > 0. || g.hi < 0. { continue; }
                let travel = cell.endpoint_root_travel(end)?;
                let world = deweight(cell.endpoint(end))?.map(|v| Iv {
                    lo: (v.lo-travel).next_down(), hi: (v.hi+travel).next_up(),
                });
                if contact(world,tol) == Contact::Outside { continue 'cells; }
            }
            return Err(Unresolved);
        }
        return Ok(None);
    }

    // In a C1 run the physical derivative has continuous sign, even
    // across a change of span's local derivative scale. Each cell has
    // G' > 0, so the run contains exactly one minimum.
    if let [cell] = possible.as_slice() {
        return refine((*cell).clone(),tol);
    }
    // One minimum can straddle a subdivision or knot. It may be a rounded
    // world point, not an exact zero residual. Certify how far the root can
    // lie from that common endpoint instead of treating them as two visits.
    if let [l,r] = possible.as_slice() {
        let join = r.range[0];
        if l.range[1] == join || seam == Some([join,l.range[1]]) {
            let travel = l.endpoint_root_travel(true)?.max(r.endpoint_root_travel(false)?);
            let world = deweight(r.endpoint(false))?.map(|v| Iv {
                lo: (v.lo-travel).next_down(), hi: (v.hi+travel).next_up(),
            });
            match contact(world,tol) {
                Contact::Inside => return Ok(Some(join)),
                Contact::Outside => return Ok(None),
                Contact::Uncertain => {}
            }
        }
    }
    Err(Unresolved)
}

/// Return one representable station on a validated authored spline within
/// the supplied model tolerance, or refuse a non-unique/unresolved inverse.
pub(super) fn locate_spline_point(c: &NurbsCurve, q: Vec3, tolerance: f64) -> Result<f64, PointLocationError> {
    c.validate().map_err(|_| Unresolved)?;
    if !(tolerance > 0. && tolerance.is_finite() && [q.x,q.y,q.z].into_iter().all(f64::is_finite)) {
        return Err(Unresolved);
    }
    // Preserve the proven parameter bits from the regular path. Retry only
    // when its roundoff prevented a result, with the very same root tests.
    match locate(c,q,tolerance,false) {
        Err(Unresolved) => locate(c,q,tolerance,true),
        result => result,
    }
}

fn locate(c: &NurbsCurve, q: Vec3, tolerance: f64, tight: bool) -> Result<f64,PointLocationError> {
    let p = c.degree;
    let n = c.control_points.len();
    let [a,b] = [c.knots[p],c.knots[n]];
    let seam = closed_seam(c,tolerance)?.then_some([a,b]);
    let local = relative_controls(&c.control_points,q,tight)?;

    let mut all = Vec::new();
    let mut knots = Vec::new();
    let mut unresolved = false;
    let mut first: Option<Cell> = None;
    let mut prev: Option<Cell> = None;
    let mut prev_index = p;
    for i in p..n {
        let (lo,hi) = (c.knots[i],c.knots[i+1]);
        if lo == hi { continue; }
        // A full internal knot can represent two different world endpoints
        // at the same parameter. Equal endpoint poles still certify C0.
        if prev.is_some() && multiplicity(c,lo) > p
            && c.control_points[prev_index].pos != c.control_points[i-p].pos
        {
            return Err(Unresolved);
        }
        let poles = &c.control_points[i-p..=i];
        let v = poles[0].pos;
        if poles.iter().all(|p| p.pos == v) {
            let d = |x,y| difference(Iv::exact(x),Iv::exact(y));
            match contact([d(v.x,q.x),d(v.y,q.y),d(v.z,q.z)],tolerance) {
                Contact::Inside => return Err(Ambiguous), // every parameter in this span
                Contact::Uncertain => unresolved = true,
                Contact::Outside => {}
            }
        }
        let cell = Cell::new([lo,hi],bezier_section(c,i,[lo,hi],&local[i-p..=i],tight)?,tight);
        if prev.is_some() || seam.is_none() { knots.push(knot_minimum(prev.as_ref(),Some(&cell),tolerance)?); }
        if first.is_none() { first = Some(cell.clone()); }
        bowls(cell.clone(),i,tolerance,&mut all,&mut unresolved)?;
        prev = Some(cell);
        prev_index = i;
    }
    if first.is_none() { return Err(Unresolved); }
    knots.push(knot_minimum(prev.as_ref(), if seam.is_some() { first.as_ref() } else { None }, tolerance)?);

    let mut runs: Vec<Vec<Bowl>> = Vec::new();
    for v in all {
        let prev = runs.last_mut().filter(|r| {
            let prior = &r[r.len()-1];
            let u = v.cell.range[0];
            prior.cell.range[1] == u && (prior.span == v.span || multiplicity(c,u) < p)
        });
        if let Some(run) = prev { run.push(v); } else { runs.push(vec![v]); }
    }
    if seam.is_some() && multiplicity(c,a) < p && multiplicity(c,b) < p && runs.len() > 1
        && runs[0][0].cell.range[0] == a
        && runs.last().and_then(|r| r.last()).is_some_and(|v| {
            // A rounded seam can be a C0 join. Two certified minima on
            // either side of a positive-to-negative jump stay two visits.
            v.cell.range[1] == b && !(v.cell.end_sign(true).lo > 0.
                && runs[0][0].cell.end_sign(false).hi < 0.)
        })
    {
        let mut last = runs.pop().unwrap();
        last.append(&mut runs[0]);
        runs[0] = last;
    }
    for r in runs {
        match locate_run(&r,seam,tolerance) {
            Ok(parameter) => knots.push(parameter),
            Err(Unresolved) => unresolved = true,
            Err(error) => return Err(error),
        }
    }
    let mut found = knots.into_iter().flatten().map(|u| if seam.is_some() && u == b { a } else { u }).collect::<Vec<_>>();
    found.sort_by(f64::total_cmp);
    found.dedup();
    if found.len() > 1 { Err(Ambiguous) }
    else if unresolved { Err(Unresolved) }
    else { found.into_iter().next().ok_or(OffCurve) }
}

fn sections(c: &NurbsCurve, [a,b]: [f64;2]) -> impl Iterator<Item = (usize,[f64;2])> + '_ {
    (c.degree..c.control_points.len()).filter_map(move |i| {
        let (lo,hi) = (a.max(c.knots[i]),b.min(c.knots[i+1]));
        (lo < hi).then_some((i,[lo,hi]))
    })
}

fn section_at(c: &NurbsCurve, (i,nodes): (usize,[f64;2]), anchor: Vec3) -> Result<Vec<H>, PointLocationError> {
    let poles = relative_controls(&c.control_points[i-c.degree..=i],anchor,false)?;
    bezier_section(c,i,nodes,&poles,false)
}

fn binomial(degree: usize) -> Result<Vec<Iv>, PointLocationError> {
    let mut factors = vec![Iv::exact(1.)];
    for i in 1..=degree {
        factors.push(factors[i-1].scale((degree+1-i) as f64)
            .deweight(Iv::exact(i as f64)).map_err(|_| Unresolved)?);
    }
    Ok(factors)
}

fn difference_net(a: &[H], b: &[H], factors: &[Iv]) -> Vec<H> {
    let p = factors.len()-1;
    (0..=2*p).map(|k| {
        let mut h = [Iv::exact(0.);4];
        for i in k.saturating_sub(p)..=k.min(p) {
            let j = k-i;
            let coeff = mul(factors[i],factors[j]);
            // B_i B_j contributes a common binomial denominator to this
            // numerator and weight. It cancels before dehomogenizing.
            for m in 0..3 {
                let d = difference(mul(a[i][m],b[j][3]),mul(b[j][m],a[i][3]));
                h[m] = plus(h[m],mul(coeff,d));
            }
            h[3] = plus(h[3],mul(coeff,mul(a[i][3],b[j][3])));
        }
        // The omitted denominator differs across k. Root-free hull
        // certification can deweight each pole directly; subdivision needs
        // the actual Bernstein weights and supplies the denominator below.
        h
    }).collect()
}

// The interval check normally proves the stored rational net. When terms
// are large and cancel, prove equality of the restricted homogeneous nets
// exactly instead; a common positive projective scale is immaterial.
fn same_exact_sections(source: &NurbsCurve, left: (usize,[f64;2]), saved: &NurbsCurve,
    right: (usize,[f64;2]), anchor: Vec3) -> bool
{
    use crate::brep::v2::projection::Dyadic;
    fn section(c: &NurbsCurve, (i,nodes): (usize,[f64;2]), anchor: Vec3) -> Option<Vec<[Dyadic;4]>> {
        let d=|v|Dyadic::from_f64(v).ok();
        let delta=|a,b|d(a)?.sub(d(b)?).ok();
        let p=c.degree;
        let net=c.control_points[i-p..=i].iter().map(|pole| {
            let w=d(pole.weight)?;
            let h=|a,b|delta(a,b)?.mul(w).ok();
            Some([h(pole.pos.x,anchor.x)?,h(pole.pos.y,anchor.y)?,h(pole.pos.z,anchor.z)?,w])
        }).collect::<Option<Vec<_>>>()?;
        (0..=p).map(|j| {
            let mut row=net.clone();
            for r in 1..=p {
                let t=nodes[usize::from(r>p-j)];
                for k in (r..=p).rev() {
                    let at=i-p+k;
                    let (l,h)=(c.knots[at],c.knots[at+p-r+1]);
                    if t==l { row[k]=row[k-1]; }
                    else if t!=h {
                        let span=delta(h,l)?;
                        let a=delta(t,l)?.div_exact(span).ok()?;
                        let b=delta(h,t)?.div_exact(span).ok()?;
                        for axis in 0..4 {
                            row[k][axis]=row[k-1][axis].mul(b).ok()?.add(row[k][axis].mul(a).ok()?).ok()?;
                        }
                    }
                }
            }
            Some(row[p])
        }).collect()
    }
    let (Some(a),Some(b))=(section(source,left,anchor),section(saved,right,anchor)) else { return false; };
    let (wa,wb)=(a[0][3],b[0][3]);
    wa.significand>0 && wb.significand>0 && a.into_iter().zip(b).all(|(a,b)| {
        a.into_iter().zip(b).all(|(a,b)| {
            a.mul(wb).ok().zip(b.mul(wa).ok()).is_some_and(|(a,b)|
                a.significand==b.significand && a.exponent()==b.exponent())
        })
    })
}

#[cfg(test)]
#[test]
fn large_saved_bernstein_net_proves_exact_cancellation_not_a_broad_error_budget() {
    let x=393_216.;
    let p=|x,y,w|ControlPoint::new(Vec3::new(x,y,0.),w);
    let original=NurbsCurve::new(2,vec![0.,0.,0.,1.,1.,1.],
        vec![p(-x,0.,1.),p(0.,3.,2.),p(x,0.,1.)],false).unwrap();
    let mut saved=NurbsCurve::new(2,vec![0.,0.,0.,0.5,0.5,0.5],
        vec![p(-x,0.,2.),p(-x/3.,2.,3.),p(0.,2.,3.)],false).unwrap();
    let interval=[0.,0.5];
    // The world-space poles and their common weight scale are actual
    // stored values. Certify these before permitting their publication.
    assert!(certify_saved_piece(&original,interval,&saved,interval,1e-9).is_ok());
    saved.control_points[1].pos.y+=1e-6;
    assert!(certify_saved_piece(&original,interval,&saved,interval,1e-9).is_err());
}

// Squared world distance to the click: a rational Bernstein net with
// numerator Hx²+Hy²+Hz² and strictly positive denominator W². Keep the
// binomial denominator (unlike a pole-only hull) to subdivide this net.
fn distance_net(row: &[H], factors: &[Iv], weights: &[Iv]) -> Result<Vec<H>, PointLocationError> {
    let p = row.len() - 1;
    weights.iter().enumerate().map(|(k, &weight)| {
        let [mut num, mut den] = [Iv::exact(0.); 2];
        for i in k.saturating_sub(p)..=k.min(p) {
            let j = k-i;
            let factor = mul(factors[i], factors[j]);
            let dot = (0..3).fold(Iv::exact(0.), |v, h| plus(v, mul(row[i][h], row[j][h])));
            num = plus(num, mul(factor, dot));
            den = plus(den, mul(factor, mul(row[i][3], row[j][3])));
        }
        let divide = |v: Iv| v.deweight(weight).map_err(|_| Unresolved);
        Ok([divide(num)?, Iv::exact(0.), Iv::exact(0.), divide(den)?])
    }).collect()
}

/// Enclosures for the true endpoints of one source section.
pub(super) type TrimRange = [[f64; 2]; 2];

struct DistanceCell {
    inside: bool,
    range: [f64; 2],
    row: Vec<H>,
    lower: f64,
}

impl DistanceCell {
    fn new(part: usize, range: [f64; 2], row: Vec<H>, inside: bool, best: &mut (f64,usize))
        -> Result<Self, PointLocationError>
    {
        let distance = |h: H| h[0].deweight(h[3]).map_err(|_| Unresolved);
        // The outer envelope gives a lower bound. Only evaluated points
        // guaranteed to belong to the part can bound its minimum from above.
        if inside {
            let upper = distance(row[0])?.hi.min(distance(*row.last().unwrap())?.hi).max(0.);
            if upper < best.0 { *best = (upper, part); }
        }
        // Positive rational weights put the function between its pole values.
        let lower = row.iter().try_fold(f64::INFINITY, |low, &h| {
            Ok(low.min(distance(h)?.lo))
        })?.max(0.);
        Ok(Self { inside, range, row, lower })
    }
}

// BinaryHeap visits the most competitive geometric lower bound first.
impl Ord for DistanceCell {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        other.lower.total_cmp(&self.lower)
    }
}
impl PartialOrd for DistanceCell {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> { Some(self.cmp(other)) }
}
impl PartialEq for DistanceCell {
    fn eq(&self, other: &Self) -> bool { self.cmp(other).is_eq() }
}
impl Eq for DistanceCell {}

/// Select a *source interval*, not a parameter, using the world-space
/// click even when it lies on a display chord, off the native spline.
/// Group the two original ranges of a wrapped part in the same entry.
/// Equal minima in distinct parts cannot establish a winner.
pub(super) fn nearest_split_part(c: &NurbsCurve, parts: &[Vec<TrimRange>], q: Vec3)
    -> Result<usize, PointLocationError>
{
    use crate::brep::v2::session::session_batch_types::MAX_BATCH_WORK;
    use std::collections::BinaryHeap;
    // Distances can be squared in dimensionless click-relative coordinates.
    // One shared gauge preserves distance order across all source ranges.
    let extent = c.control_points.iter().map(|p| p.pos-q)
        .flat_map(|v| [v.x.abs(),v.y.abs(),v.z.abs()])
        .fold(0.,f64::max).min(f64::MAX);
    let unit = Iv::exact(f64::from_bits(extent.to_bits() & (0x7ff_u64<<52)).max(f64::MIN_POSITIVE));
    let factors = binomial(c.degree)?;
    let weights = binomial(2*c.degree)?;
    let mut best = (f64::INFINITY, 0);
    let mut frontiers = (0..parts.len()).map(|_| BinaryHeap::new()).collect::<Vec<_>>();
    let mut indivisible = vec![f64::INFINITY; parts.len()];
    for (part, ranges) in parts.iter().enumerate() {
        for &[[lo, inner_lo], [inner_hi, hi]] in ranges {
            let segments = if inner_lo <= inner_hi {
                [([lo, inner_lo], false), ([inner_lo, inner_hi], true), ([inner_hi, hi], false)]
            } else {
                // Ordered cuts can have overlapping enclosures. Nothing
                // between them is yet certified to be inside the part.
                [([lo, hi], false), ([lo, lo], false), ([hi, hi], false)]
            };
            for (range, inside) in segments {
                if range[0] >= range[1] { continue; }
                for (i, nodes) in sections(c, range) {
                    let poles = scaled_relative_controls(&c.control_points[i-c.degree..=i],q,Some(unit))?;
                    let source = bezier_section(c,i,nodes,&poles,false)?;
                    let row = distance_net(&source, &factors, &weights)?;
                    frontiers[part].push(DistanceCell::new(part, nodes, row, inside, &mut best)?);
                }
            }
        }
    }
    let mut work = 0;
    loop {
        let competitive = |part: usize, queue: &BinaryHeap<DistanceCell>, upper: f64| {
            indivisible[part] <= upper || queue.peek().is_some_and(|c| c.lower <= upper)
        };
        if best.0.is_finite() && frontiers.iter().enumerate().all(|(part,queue)| {
            part == best.1 || !competitive(part, queue, best.0)
        }) { return Ok(best.1); }
        let mut progressed = false;
        // Refine each competitor in turn. The winning part's lower bound
        // alone would starve its rivals before they can be ruled out.
        for (part, queue) in frontiers.iter_mut().enumerate() {
            if !queue.peek().is_some_and(|cell| cell.lower <= best.0) { continue; }
            let cell = queue.pop().unwrap();
            progressed = true;
            let [a,b] = cell.range;
            let mid = a.midpoint(b);
            if !(a < mid && mid < b) {
                // An indivisible cell remains a contender.
                indivisible[part] = indivisible[part].min(cell.lower);
                continue;
            }
            work += cell.row.len()*cell.row.len();
            if work > MAX_BATCH_WORK { return Err(Unresolved); }
            let (left,right) = split_row(cell.row, relative(mid,a,b,false)?,false);
            for (range, row) in [([a,mid], left), ([mid,b], right)] {
                queue.push(DistanceCell::new(part, range, row, cell.inside, &mut best)?);
            }
        }
        if !progressed { return Err(Unresolved); }
    }
}

/// Certify the actual stored poles against the original rational segments,
/// not a finite set of sampled points. A cyclic head may use a translated
/// knot domain; corresponding nonzero spans then share their unit parameter.
pub(super) fn certify_saved_piece(source: &NurbsCurve, original: [f64;2], saved: &NurbsCurve, represented: [f64;2], tolerance: f64) -> Result<(), PointLocationError> {
    if source.degree != saved.degree { return Err(Unresolved); }
    let mut old = sections(source,original);
    let mut new = sections(saved,represented);
    let factors = binomial(source.degree)?;
    let weights = binomial(2*source.degree)?;
    loop {
        let (left,right) = match (old.next(),new.next()) {
            (Some(l),Some(r)) => (l,r),
            (None,None) => return Ok(()),
            _ => return Err(Unresolved),
        };
        let anchor = source.control_points[left.0-source.degree].pos;
        let a = section_at(source,left,anchor)?;
        let b = section_at(saved,right,anchor)?;
        let mut net = difference_net(&a,&b,&factors);
        if net.iter().all(|&p| deweight(p).is_ok_and(|v| contact(v,tolerance) == Contact::Inside))
            || same_exact_sections(source,left,saved,right,anchor)
        { continue; }
        for (pole,w) in net.iter_mut().zip(&weights) {
            for v in pole { *v = v.deweight(*w).map_err(|_| Unresolved)?; }
        }
        let mut pending = vec![(0_f64,1_f64,net)];
        while let Some((a,b,net)) = pending.pop() {
            let world = net.iter().map(|&h| deweight(h)).collect::<Result<Vec<_>,_>>()?;
            if world.iter().all(|&v| contact(v,tolerance) == Contact::Inside) { continue; }
            let m = a.midpoint(b);
            if !(a < m && m < b) || [world[0],world[world.len()-1]].into_iter().any(|v| contact(v,tolerance) != Contact::Inside) {
                return Err(Unresolved);
            }
            let (l,r) = split_row(net,relative(m,a,b,false)?,false);
            pending.push((m,b,r));
            pending.push((a,m,l));
        }
    }
}

pub(super) fn certify_saved_endpoint(c: &NurbsCurve, end: bool, point: Vec3, tolerance: f64) -> Result<(), PointLocationError> {
    let (a,b) = c.domain();
    let mut spans = sections(c,[a,b]);
    let section = if end { spans.last() } else { spans.next() }.ok_or(Unresolved)?;
    let net = section_at(c,section,point)?;
    let h = net[if end { net.len()-1 } else { 0 }];
    if contact(deweight(h)?,tolerance) == Contact::Inside { Ok(()) } else { Err(Unresolved) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ControlPoint;

    const TOL: f64 = 1e-9;

    fn p(x: f64, y: f64) -> Vec3 {
        Vec3::new(13.+x, (-4.) + 0.6*y, 7.+0.8*y)
    }

    fn c(degree: usize, knots: &[f64], poles: &[(Vec3,f64)], closed: bool) -> NurbsCurve {
        NurbsCurve::new(degree,knots.to_vec(),poles.iter().map(|&(q,w)| ControlPoint::new(q,w)).collect(),closed).unwrap()
    }

    fn station(c: &NurbsCurve, point: Vec3, expected: f64, error: f64) -> f64 {
        let u = locate_spline_point(c,point,TOL).unwrap();
        assert!((u-expected).abs() <= error, "{u:?} != {expected:?}");
        assert!(c.evaluate(u).distance(point) <= TOL);
        u
    }

    #[test]
    fn tilted_weighted_quadratic_retains_the_authored_domain_and_checks_3d_distance() {
        let c = c(2,&[-2.,-2.,-2.,6.,6.,6.],&[(p(0.,0.),1.),(p(2.,4.),0.5),(p(4.,0.),1.)],false);
        station(&c,p(2.,4./3.),2.,2e-12);
        station(&c,p(10./13.,12./13.),0.,2e-12);
        station(&c,p(42./13.,12./13.),4.,2e-12);
        let perp = Vec3::new(0.,-0.8,0.6);
        station(&c,p(2.,4./3.)+perp*(0.3*TOL),2.,2e-12);
        assert_eq!(locate_spline_point(&c,p(2.,4./3.)+perp*(2.*TOL),TOL),Err(OffCurve));
        assert_eq!(locate_spline_point(&c,p(2.,3.),TOL),Err(OffCurve));
        assert_eq!(station(&c,p(0.,0.),-2.,0.),-2.);
    }

    #[test]
    fn trim_picks_on_real_display_chords_select_the_original_weighted_interval() {
        let p = |x,y| Vec3::new(16.+x,-8.+y,4.+x+y);
        let spline = c(2,&[0.,0.,0.,1.,1.,1.],&[
            (p(0.,1.),1.), (p(2.,-1.),2.), (p(4.,1.),1.),
        ],false);
        use crate::brep::v2::Curve3D;
        let knife = Curve3D::Line { start:p(0.,0.), end:p(4.,0.) };
        let materialized = super::super::split_lines(&spline,&[&knife],&[]).unwrap();
        let parts = materialized.iter().map(|curve| match curve {
            Curve3D::NurbsCurve { curve } => {
                let (a,b) = curve.domain();
                vec![[[a,a],[b,b]]]
            }
            _ => panic!("a rational section must retain its source representation"),
        }).collect::<Vec<_>>();
        assert_eq!(parts.len(),3);
        // Midpoints of real native read/display chord pairs at chord
        // tolerance 1 mm, lifted through the returned curve placement.
        let clicks = [
            Vec3::new(16.730753512935777,-7.685087967474564,5.045665545461214),
            Vec3::new(17.85354672300537,-8.32243480282309,5.53111192018228),
            Vec3::new(18.89825588996679,-7.976527294755467,6.921728595211324),
        ];
        for (i,click) in clicks.into_iter().enumerate() {
            assert_eq!(locate_spline_point(&spline, click, TOL), Err(OffCurve));
            assert_eq!(nearest_split_part(&spline, &parts, click), Ok(i));
        }
    }

    #[test]
    fn trim_does_not_guess_between_separate_equal_distance_visits() {
        let p = |x,y| Vec3::new(x,y,0.);
        let spline = c(2,&[0.,0.,0.,1.,1.,1.],&[
            (p(0.,1.),1.), (p(4.,-1.),2.), (p(0.,1.),1.),
        ],false);
        let [a,b] = [0.5-3_f64.sqrt()/6.,0.5+3_f64.sqrt()/6.];
        let click = (spline.evaluate(0.1)+spline.evaluate(0.11))*0.5;
        let parts = [vec![[[0.;2],[a;2]]],vec![[[a;2],[b;2]]],vec![[[b;2],[1.;2]]]];
        assert_eq!(nearest_split_part(&spline, &parts, click), Err(Unresolved));
        // Two source ranges can intentionally be one kept/discarded
        // wrapped interval, so equivalent visits here are not ambiguous.
        let wrapped = [vec![[[b;2],[1.;2]],[[0.;2],[a;2]]],vec![[[a;2],[b;2]]]];
        assert_eq!(nearest_split_part(&spline, &wrapped, click), Ok(0));
    }

    #[test]
    fn trim_distance_uses_local_scale_without_squaring_world_magnitude() {
        let scale = 2_f64.powi(512);
        let p = |x,y| Vec3::new((4.+x)*scale,y*scale,0.);
        let spline = c(2,&[0.,0.,0.,1.,1.,1.],&[
            (p(0.,1.),1.), (p(2.,-1.),2.), (p(4.,1.),1.),
        ],false);
        let parts = [vec![[[0.;2],[0.5;2]]],vec![[[0.5;2],[1.;2]]]];
        assert_eq!(nearest_split_part(&spline, &parts, p(3.,0.)), Ok(1));
        assert_eq!(nearest_split_part(&spline, &parts, p(2.,-1./3.)), Err(Unresolved));
    }

    #[test]
    fn one_world_point_can_have_two_true_parameters_on_a_weighted_cubic() {
        let s = |x,y| Vec3::new(x+3.,y-2.,x+2.*y+5.);
        let c = c(3,&[0.,0.,0.,0.,1.,1.,1.,1.],
            &[(s(9.,0.),1.),(s(-14.,6.),0.5),(s(-3.5,-5.),2.),(s(9.,9.),1.)],false);
        // In homogeneous local coordinates Y=t X and
        // X=48(t-1/4)(t-3/4). Neither actual visit may win by order.
        let crossing = s(0.,0.);
        for t in [0.25,0.75] { assert!(c.evaluate(t).distance(crossing) <= 1e-13); }
        assert_eq!(locate_spline_point(&c,crossing,TOL),Err(Ambiguous));
        station(&c,s(-48./19.,-24./19.),0.5,2e-12);
    }

    #[test]
    fn wide_weighted_span_keeps_exact_cancellations_at_the_picked_station() {
        // Its homogeneous net evaluates to (0,3,0,1.5) at the middle.
        // Rounding each exact term outward otherwise hides x=0 by more
        // than the model tolerance even though the station is representable.
        let point = Vec3::new(0.,2.,0.);
        for x in [196_608.,393_216.,1e8,1e12] {
            let c = c(2,&[-2.,-2.,-2.,6.,6.,6.],&[
                (Vec3::new(-x,0.,0.),1.),(Vec3::new(0.,3.,0.),2.),(Vec3::new(x,0.,0.),1.),
            ],false);
            station(&c,point,2.,0.);
            station(&c,point+Vec3::unit_z()*(0.3*TOL),2.,0.);
            assert_eq!(locate_spline_point(&c,point+Vec3::unit_z()*(2.*TOL),TOL),Err(OffCurve));
        }
    }

    #[test]
    fn rounded_or_underflowing_residuals_do_not_certify_exact_arithmetic() {
        assert!(!exact_sum(1.,f64::EPSILON/4.,1.));
        let a = 1_f64.next_up();
        assert!(!exact_product(a,a,a*a));
        let tiny = f64::MIN_POSITIVE.next_up();
        assert!(!exact_product(tiny,0.5,tiny*0.5));
        assert!(exact_product(393_216.,0.5,196_608.));
    }

    #[test]
    fn pruned_neighbour_does_not_hide_a_certifiably_off_curve_pick() {
        let c = c(3,&[-3.,-3.,-3.,-3.,0.25,7.,7.,7.,7.],&[
            (p(0.,0.),0.8),(p(1.,2.),0.5),(p(3.,1.),1.),(p(4.,-1.),0.75),(p(6.,1.),2.),
        ],false);
        let u = 3.625;
        let point = c.evaluate(u);
        let normal = Vec3::new(0.,-0.8,0.6);
        // The point 5 mm along the normal has the same closest parameter
        // but no contact with the curve. Its G at the split cell boundary
        // straddles zero in interval arithmetic.
        assert_eq!(locate_spline_point(&c,point+normal*0.005,TOL),Err(OffCurve));
        station(&c,point,u,2e-12);
        station(&c,point+normal*(0.3*TOL),u,2e-12);
    }

    #[test]
    fn a_narrow_nonuniform_span_and_its_knot_do_not_depend_on_sample_spacing() {
        let k = 1e-13;
        let c = c(2,&[0.,0.,0.,k,k,1.,1.,1.],&[
            (p(0.,0.),1.),(p(1.,1.),0.5),(p(2.,0.),1.),(p(3.,-1.),0.75),(p(4.,0.),1.)
        ],false);
        station(&c,c.evaluate(0.4*k),0.4*k,2e-24);
        assert_eq!(station(&c,p(2.,0.),k,0.),k);
    }

    #[test]
    fn an_authored_closed_seam_is_one_station_not_two() {
        let clamped = c(2,&[-2.,-2.,-2.,2.,2.,6.,6.,6.],&[
            (p(0.,0.),1.),(p(2.,4.),0.5),(p(4.,0.),1.),(p(2.,-4.),2.),(p(0.,0.),2.)
        ],true);
        assert_eq!(station(&clamped,p(0.,0.),-2.,0.),-2.);
        station(&clamped,p(2.,4./3.),0.,2e-12);
        station(&clamped,p(12./7.,-16./7.),4.,2e-12);
        let (a,b,c0,d) = ((p(0.,0.),1.),(p(4.,0.),0.5),(p(4.,4.),1.),(p(0.,4.),2.));
        let periodic = c(2,&[-0.5,-0.25,0.,0.25,0.5,0.75,1.,1.25,1.5],&[d,a,b,c0,d,a],true);
        assert_eq!(station(&periodic,periodic.evaluate(0.),0.,0.),0.);
        assert_eq!(station(&periodic,periodic.evaluate(0.25),0.25,0.),0.25);
        assert_eq!(station(&periodic,periodic.evaluate(0.75),0.75,0.),0.75);
    }

    #[test]
    fn stationary_cusp_is_not_guessed_from_an_unresolved_contact_cell() {
        // C(t) = (4(t-1/2)^2, 0, 0). The contact is a repeated
        // stationary root: the strict convex certificate need not succeed.
        let origin = Vec3::zero();
        let c = c(2,&[0.,0.,0.,1.,1.,1.],&[
            (Vec3::unit_x(),1.),(-Vec3::unit_x(),1.),(Vec3::unit_x(),1.)
        ],false);
        assert_eq!(c.evaluate(0.5),origin);
        assert_eq!(locate_spline_point(&c,origin,TOL),Err(Unresolved));
    }

    #[test]
    fn a_constant_weighted_span_is_a_continuum_not_one_valid_cut() {
        let q = p(0.,0.);
        let c = c(2,&[0.,0.,0.,0.5,0.5,1.,1.,1.],&[
            (q,1.),(q,0.5),(q,2.),(p(1.,1.),0.75),(p(2.,0.),1.)
        ],false);
        assert_eq!(locate_spline_point(&c,q,TOL),Err(Ambiguous));
        station(&c,c.evaluate(0.75),0.75,2e-12);
    }

    #[test]
    fn translated_reversed_weighted_spline_keeps_its_original_station_scale() {
        let n = c(2,&[-2.,-2.,-2.,6.,6.,6.],&[(p(0.,0.),1.),(p(2.,4.),0.5),(p(4.,0.),1.)],false);
        let shift = Vec3::new(2e6,3e6,-4e6);
        let target = p(10./13.,12./13.) + shift;
        station(&n.translate(shift),target,0.,1e-9);
        station(&n.reverse().translate(shift),target,4.,1e-9);
    }
}
