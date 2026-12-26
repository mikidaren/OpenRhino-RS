//! Parameter isolation against finite line and circular-arc trims. Subdivision is evidence;
//! the saved curve is never a tessellation or an interpolation of samples.
use super::{unavailable, NurbsCurve, ProfileSegment, Uv, R};
use crate::brep::v2::{
    measure::Iv, session::session_batch_types::MAX_BATCH_WORK, transform::rotation_coefficients,
};
use std::f64::consts::{FRAC_PI_2, PI, TAU};

pub(super) type H = [Iv; 3];

fn sub(a: Iv, b: Iv) -> Iv {
    a.plus(b.scale(-1.))
}

fn mul(a: Iv, b: Iv) -> Iv {
    let p = [a.lo * b.lo, a.lo * b.hi, a.hi * b.lo, a.hi * b.hi];
    if p.iter().any(|x| x.is_nan()) {
        return Iv { lo: f64::NEG_INFINITY, hi: f64::INFINITY };
    }
    Iv {
        lo: p.iter().copied().fold(f64::INFINITY, f64::min).next_down(),
        hi: p.iter().copied().fold(f64::NEG_INFINITY, f64::max).next_up(),
    }
}

fn abs_max(a: Iv) -> f64 {
    a.lo.abs().max(a.hi.abs())
}

fn abs_min(a: Iv) -> f64 {
    if a.lo > 0. { a.lo } else if a.hi < 0. { -a.hi } else { 0. }
}

fn midpoint(a: f64, b: f64) -> f64 {
    a.midpoint(b)
}

fn knot_difference(a: f64, b: f64) -> Iv {
    // The stored knots are exact f64s. Bound the one actual subtraction,
    // rather than rounding their large absolute origins before subtracting.
    let d = a-b;
    Iv { lo: d.next_down(), hi: d.next_up() }
}

// Evaluate the de Boor blossom at [a repeated p-j, b repeated j].
// These are the exact Bernstein coefficients on this nonzero knot span.
// The interval net encloses all arithmetic and is used only for proof.
fn bezier_span(degree: usize, knots: &[f64], i: usize, controls: &[H]) -> R<Vec<H>> {
    let (a, b) = (knots[i], knots[i + 1]);
    let source = &controls[i - degree..=i];
    let mut result = Vec::with_capacity(degree + 1);
    for j in 0..=degree {
        let mut work = source.to_vec();
        for r in 1..=degree {
            let t = if r <= degree - j { a } else { b };
            for k in (r..=degree).rev() {
                let index = i - degree + k;
                let lo = knots[index];
                let hi = knots[index + degree - r + 1];
                let alpha = if t == lo { Iv::exact(0.) } else if t == hi { Iv::exact(1.) } else {
                    let d = knot_difference(hi, lo);
                    knot_difference(t, lo).deweight(d)?
                };
                if alpha.lo == 0. && alpha.hi == 0. { work[k] = work[k - 1]; }
                else if alpha.lo != 1. || alpha.hi != 1. {
                    let beta = sub(Iv::exact(1.), alpha);
                    work[k] = std::array::from_fn(|m|
                        mul(work[k - 1][m], beta).plus(mul(work[k][m], alpha)));
                }
            }
        }
        result.push(work[degree]);
    }
    Ok(result)
}

pub(super) fn subdivide(row: &[H], a: f64, m: f64, b: f64) -> R<(Vec<H>, Vec<H>)> {
    // m is a representable parameter, not necessarily the exact midpoint
    // of [a,b]. Use its own normalized fraction for the Bernstein split.
    let width = knot_difference(b, a);
    let alpha = knot_difference(m, a).deweight(width)?;
    let beta = knot_difference(b, m).deweight(width)?;
    let mut work = row.to_vec();
    let mut left = vec![work[0]];
    let mut right = vec![work[work.len() - 1]];
    for n in (1..work.len()).rev() {
        for i in 0..n {
            work[i] = std::array::from_fn(|k| mul(work[i][k], beta).plus(mul(work[i + 1][k], alpha)));
        }
        left.push(work[0]);
        right.push(work[n - 1]);
    }
    right.reverse();
    Ok((left, right))
}

struct LineTrim {
    a: Uv,
    b: Uv,
    d: [Iv; 2],
    squared: Iv,
    length_lower: f64,
}

#[derive(Clone, Copy, PartialEq)]
enum Region { Inside, Outside, Contact }

enum EdgeRelation { Clear, Coincident, Candidate }
enum Trim { Line(LineTrim), Arc(ArcTrim) }

impl LineTrim {
    fn new(a: Uv, b: Uv) -> Self {
        let d = std::array::from_fn(|k| sub(Iv::exact(b[k]), Iv::exact(a[k])));
        let squared = mul(d[0], d[0]).plus(mul(d[1], d[1]));
        let length_lower = abs_min(d[0]).max(abs_min(d[1]));
        Self { a, b, d, squared, length_lower }
    }

    fn classify(&self, controls: &[H], tolerance: f64) -> EdgeRelation {
        let mut signs = [true; 4];
        let mut coincident = true;
        for h in controls {
            let x = sub(h[0], h[2].scale(self.a[0]));
            let y = sub(h[1], h[2].scale(self.a[1]));
            let side = sub(mul(y, self.d[0]), mul(x, self.d[1]));
            let on_axis = mul(x, self.d[0]).plus(mul(y, self.d[1]));
            let past_end = sub(on_axis, mul(h[2], self.squared));
            signs[0] &= side.lo > 0.;
            signs[1] &= side.hi < 0.;
            signs[2] &= on_axis.hi < 0.;
            signs[3] &= past_end.lo > 0.;
            // A whole span may be coincident to arithmetic precision. It
            // must still be on the finite trim and geometrically within tolerance.
            let allowed = ((tolerance * h[2].lo).next_down() * self.length_lower).next_down();
            coincident &= side.lo <= 0. && side.hi >= 0. && abs_max(side) <= allowed
                && on_axis.lo >= 0. && past_end.hi <= 0.;
        }
        if signs.into_iter().any(|s| s) { EdgeRelation::Clear }
        else if coincident { EdgeRelation::Coincident }
        else { EdgeRelation::Candidate }
    }

    fn contact_band(&self, uv: [Iv; 2], tolerance: f64) -> bool {
        let width = (uv[0].hi - uv[0].lo).next_up();
        let height = (uv[1].hi - uv[1].lo).next_up();
        // A spatial bound, not a normalized parameter-width cutoff.
        if (width + height).next_up() > tolerance { return false; }
        let mid: Uv = std::array::from_fn(|k| midpoint(uv[k].lo, uv[k].hi));
        let d: Uv = std::array::from_fn(|k| self.b[k] - self.a[k]);
        let t = (((mid[0]-self.a[0])*d[0] + (mid[1]-self.a[1])*d[1]) /
            (d[0]*d[0] + d[1]*d[1])).clamp(0.,1.);
        if !t.is_finite() { return false; }
        // A certified point on the finite trim, at a representable t.
        let point: [Iv; 2] = std::array::from_fn(|k| Iv::exact(self.a[k]).plus(self.d[k].scale(t)));
        (abs_max(sub(uv[0], point[0])) + abs_max(sub(uv[1], point[1]))).next_up() <= tolerance
    }
}

struct CircleProduct(Vec<Vec<(usize, usize, Iv)>>);

impl CircleProduct {
    fn new(degree: usize) -> R<Self> {
        let binomial = |n| -> R<Vec<Iv>> {
            let mut result = vec![Iv::exact(1.)];
            for i in 1..=n {
                result.push(result[i-1].scale((n+1-i) as f64).deweight(Iv::exact(i as f64))?);
            }
            Ok(result)
        };
        let numerator = binomial(degree)?;
        let denominator = binomial(2 * degree)?;
        let mut coefficients = Vec::with_capacity(denominator.len());
        for (k, &den) in denominator.iter().enumerate() {
            let mut terms = Vec::new();
            for i in k.saturating_sub(degree)..=k/2 {
                let j = k-i;
                // B_i^p B_j^p = B_(i+j)^(2p) times this exact binomial ratio.
                let factor = mul(numerator[i], numerator[j]).deweight(den)?;
                terms.push((i, j, if i==j { factor } else { factor.scale(2.) }));
            }
            coefficients.push(terms);
        }
        Ok(Self(coefficients))
    }

    fn relation(&self, radial: &[H], radius2: Iv, allowance: f64) -> (bool, bool) {
        let (mut positive, mut negative, mut coincident) = (true, true, true);
        for terms in &self.0 {
            let value = Self::coefficient(terms, radial, radius2);
            positive &= value.lo > 0.;
            negative &= value.hi < 0.;
            coincident &= value.lo <= 0. && value.hi >= 0. && abs_max(value) <= allowance;
            if !(positive || negative || coincident) { return (false, false); }
        }
        (positive || negative, coincident)
    }

    fn coefficient(terms: &[(usize,usize,Iv)], radial: &[H], radius2: Iv) -> Iv {
        terms.iter().fold(Iv::exact(0.), |sum, &(i, j, factor)| {
            let (a, b) = (radial[i], radial[j]);
            // (X-cx*W)^2 + (Y-cy*W)^2 - r*r*W*W. Its sign is
            // also the sign after dehomogenizing, since W is positive.
            let term = sub(mul(a[0], b[0]).plus(mul(a[1], b[1])), mul(radius2, mul(a[2], b[2])));
            sum.plus(mul(factor, term))
        })
    }
}

// Certify the actual saved affine conic, including Boehm and world lifting
// roundoff. These are its pole enclosures back in the selected radial chart.
pub(super) fn certify_cylindrical_radius(
    curve: &NurbsCurve, radial: &[[Iv;2]], radius: f64, tolerance: f64,
) -> R<()> {
    let p=curve.degree;
    let product=CircleProduct::new(p)?;
    let low=sub(Iv::exact(radius),Iv::exact(tolerance));
    let low=Iv {lo:low.lo.max(0.),hi:low.hi.max(0.)};
    let high=Iv::exact(radius).plus(Iv::exact(tolerance));
    let band=[mul(low,low),mul(high,high)];
    let controls: Vec<H> = radial.iter().zip(&curve.control_points).map(|(r,p)|
        [r[0].scale(p.weight),r[1].scale(p.weight),Iv::exact(p.weight)]).collect();
    let mut work=0;
    for i in p..controls.len() {
        let (a,b)=(curve.knots[i],curve.knots[i+1]);
        if a==b { continue; }
        let mut pending=vec![(a,b,bezier_span(p,&curve.knots,i,&controls)?)];
        while let Some((a,b,net))=pending.pop() {
            if product.0.iter().all(|terms| {
                CircleProduct::coefficient(terms,&net,band[0]).lo>=0.
                    && CircleProduct::coefficient(terms,&net,band[1]).hi<=0.
            }) {
                continue;
            }
            // Refine only when the current hull can still attest the result.
            let ends=[&product.0[0],product.0.last().unwrap()];
            if ends.into_iter().any(|t| {
                CircleProduct::coefficient(t,&net,band[0]).hi<0.
                    || CircleProduct::coefficient(t,&net,band[1]).lo>0.
            }) {
                return Err(unavailable("the saved cylindrical piece exceeds radial model precision"));
            }
            let m=midpoint(a,b);
            work+=1;
            if work>MAX_BATCH_WORK || !(a<m && m<b) {
                return Err(unavailable("the saved cylindrical radius could not be certified"));
            }
            let (left,right)=subdivide(&net,a,m,b)?;
            pending.push((m,b,right));
            pending.push((a,m,left));
        }
    }
    Ok(())
}

pub(super) fn arc_ray(angle: Iv) -> [Iv; 2] {
    // Reduce against an enclosure of mathematical 2*pi. A wide residue
    // cannot make a separating claim. The existing interval trig routine
    // certifies its representative to 2^-42 on the reduced central angle.
    let turn = Iv { lo: TAU, hi: TAU.next_up() };
    let q = (midpoint(angle.lo, angle.hi) / TAU).round();
    let residue = sub(angle, turn.scale(q));
    let center = midpoint(residue.lo, residue.hi).clamp(-PI, PI);
    let error = (abs_max(sub(residue, Iv::exact(center))) + 1. / 4_398_046_511_104.).next_up();
    if !error.is_finite() || error >= 2. {
        return [Iv { lo: -1., hi: 1. }; 2];
    }
    let Ok((sin, cos, _)) = rotation_coefficients(center) else {
        return [Iv { lo: -1., hi: 1. }; 2];
    };
    [cos, sin].map(|v| Iv {
        lo: (v-error).next_down().max(-1.),
        hi: (v+error).next_up().min(1.),
    })
}

struct ArcTrim {
    center: Uv,
    radius: f64,
    radius2: Iv,
    start: f64,
    sweep: f64,
    rays: Vec<[Iv; 2]>,
}

impl ArcTrim {
    fn new(center: Uv, radius: f64, start: f64, sweep: f64) -> Self {
        // Each sector is convex in angle. This also handles arcs crossing
        // zero, clockwise uses and full circular trims without phase tests.
        let count = ((sweep.abs() / FRAC_PI_2).ceil() as usize).max(1);
        let rays = (0..=count).map(|i|
            arc_ray(Iv::exact(start).plus(Iv::exact(sweep).scale(i as f64 / count as f64)))).collect();
        let radius2 = mul(Iv::exact(radius), Iv::exact(radius));
        Self { center, radius, radius2, start, sweep, rays }
    }

    fn classify(&self, controls: &[H], tolerance: f64, product: &CircleProduct) -> EdgeRelation {
        let radial: Vec<H> = controls.iter().map(|h|
            [sub(h[0], h[2].scale(self.center[0])), sub(h[1], h[2].scale(self.center[1])), h[2]]
        ).collect();
        let sign = self.sweep.signum();
        let mut outside_arc = true;
        let mut within_sector = false;
        for sector in self.rays.windows(2) {
            let mut outside = [true; 3];
            let mut inside = true;
            let bisector = [0,1].map(|k| sector[0][k].plus(sector[1][k]));
            for h in &radial {
                let a = sub(mul(sector[0][0], h[1]), mul(sector[0][1], h[0])).scale(sign);
                let b = sub(mul(h[0], sector[1][1]), mul(h[1], sector[1][0])).scale(sign);
                let forward = mul(bisector[0], h[0]).plus(mul(bisector[1], h[1]));
                outside[0] &= a.hi < 0.;
                outside[1] &= b.hi < 0.;
                outside[2] &= forward.hi < 0.;
                inside &= a.lo >= 0. && b.lo >= 0.;
            }
            outside_arc &= outside.into_iter().any(|e| e);
            within_sector |= inside;
        }
        if outside_arc { return EdgeRelation::Clear; }

        if let Ok(uv) = hull(&radial) {
            let squared = |f: fn(Iv) -> f64| {
                let [a,b] = uv.map(|iv| Iv::exact(f(iv)));
                mul(a,a).plus(mul(b,b))
            };
            if squared(abs_min).lo > self.radius2.hi || squared(abs_max).hi < self.radius2.lo {
                return EdgeRelation::Clear;
            }
        }
        let w = controls.iter().map(|h| h[2].lo).fold(f64::INFINITY, f64::min);
        // |rho-r| = |rho^2-r^2|/(rho+r), with rho+r >= r.
        let allowance = (((w*w).next_down() * self.radius).next_down() * tolerance).next_down();
        let (clear, coincident) = product.relation(&radial, self.radius2, allowance);
        if clear { EdgeRelation::Clear }
        else if coincident && within_sector { EdgeRelation::Coincident }
        else { EdgeRelation::Candidate }
    }

    fn contact_band(&self, uv: [Iv; 2], tolerance: f64) -> bool {
        if diameter(uv) > tolerance { return false; }
        let mid: Uv = std::array::from_fn(|k| midpoint(uv[k].lo, uv[k].hi) - self.center[k]);
        let relative = ((mid[1].atan2(mid[0]) - self.start)*self.sweep.signum()).rem_euclid(TAU);
        let t = (relative / self.sweep.abs()).clamp(0.,1.);
        // atan2 only suggests a witness; t in [0,1] proves it is on
        // this finite arc. An enclosed evaluation checks the actual error.
        [t, 0., 1.].into_iter().filter(|t| t.is_finite()).any(|t| {
            let ray = arc_ray(Iv::exact(self.start).plus(Iv::exact(self.sweep).scale(t)));
            let point: [Iv; 2] = std::array::from_fn(|k|
                Iv::exact(self.center[k]).plus(ray[k].scale(self.radius)));
            (abs_max(sub(uv[0], point[0])) + abs_max(sub(uv[1], point[1]))).next_up() <= tolerance
        })
    }

    fn ray_phase(&self, radial: [Iv; 2]) -> Option<bool> {
        let mut unclear = false;
        for sector in self.rays.windows(2) {
            let sign = self.sweep.signum();
            let a = wedge(sector[0], radial).scale(sign);
            let b = wedge(radial, sector[1]).scale(sign);
            if a.hi < 0. || b.hi < 0. { continue; }
            if a.lo > 0. && b.lo > 0. { return Some(true); }
            unclear = true;
        }
        // A ray through a trim endpoint or a sector seam can be retried.
        if unclear { None } else { Some(false) }
    }
}

impl Trim {
    fn classify(&self, net: &[H], tolerance: f64, product: Option<&CircleProduct>) -> EdgeRelation {
        match self {
            Self::Line(e) => e.classify(net, tolerance),
            Self::Arc(e) => e.classify(net, tolerance, product.unwrap()),
        }
    }

    fn contact_band(&self, uv: [Iv; 2], tolerance: f64) -> bool {
        match self {
            Self::Line(e) => e.contact_band(uv, tolerance),
            Self::Arc(e) => e.contact_band(uv, tolerance),
        }
    }
}

pub(super) fn hull(controls: &[H]) -> R<[Iv; 2]> {
    let mut h = [Iv { lo: f64::INFINITY, hi: f64::NEG_INFINITY }; 2];
    for p in controls {
        for k in 0..2 {
            let q = p[k].deweight(p[2])?;
            h[k].lo = h[k].lo.min(q.lo);
            h[k].hi = h[k].hi.max(q.hi);
        }
    }
    Ok(h)
}

fn wedge(a: [Iv; 2], b: [Iv; 2]) -> Iv {
    sub(mul(a[0], b[1]), mul(a[1], b[0]))
}

fn dot(a: [Iv; 2], b: [Iv; 2]) -> Iv {
    mul(a[0], b[0]).plus(mul(a[1], b[1]))
}

fn crosses_ray(trim: &Trim, point: [Iv; 2], ray: [Iv; 2], norm2: Iv) -> Option<usize> {
    let relative = |p: Uv| std::array::from_fn(|k| sub(Iv::exact(p[k]), point[k]));
    match trim {
        Trim::Line(edge) => {
            let (a, b) = (relative(edge.a), relative(edge.b));
            let (ya, yb) = (wedge(ray, a), wedge(ray, b));
            let (u, v) = if ya.lo > 0. && yb.hi < 0. { (ya, yb.scale(-1.)) }
                else if yb.lo > 0. && ya.hi < 0. { (ya.scale(-1.), yb) }
                else if (ya.lo > 0. && yb.lo > 0.) || (ya.hi < 0. && yb.hi < 0.) { return Some(0); }
                else { return None; };
            // At the crossing, the positive denominator is u+v. Its sign
            // is unnecessary for deciding which half of the ray is hit.
            let x = mul(dot(ray, a), v).plus(mul(dot(ray, b), u));
            if x.lo > 0. { Some(1) } else if x.hi < 0. { Some(0) } else { None }
        }
        Trim::Arc(edge) => {
            let center = relative(edge.center);
            let offset = wedge(ray, center);
            let discriminant = sub(mul(norm2, edge.radius2), mul(offset, offset));
            if discriminant.hi < 0. { return Some(0); }
            if discriminant.lo <= 0. || !discriminant.hi.is_finite() { return None; }
            let b = dot(ray, center);
            let root = Iv {
                lo: discriminant.lo.sqrt().next_down(),
                hi: discriminant.hi.sqrt().next_up(),
            };
            let mut hits = 0;
            for numerator in [sub(b, root), b.plus(root)] {
                if numerator.hi < 0. { continue; }
                let t = numerator.deweight(norm2).ok()?;
                let radial = std::array::from_fn(|k| sub(mul(ray[k], t), center[k]));
                // The quadratic already certifies the circular support.
                // Only the finite angular phase remains, never a floating
                // radius equality on a reconstructed world point.
                if edge.ray_phase(radial)? {
                    if numerator.lo <= 0. { return None; }
                    hits += 1;
                }
            }
            Some(hits)
        }
    }
}

fn ray_direction(i: usize) -> [Iv; 2] {
    let d = match i {
        0 => [1.,0.],
        1 => [0.,1.],
        _ => {
            let j = (i-2)/4+1;
            let n = 1_usize << j.ilog2();
            let s = (2*(j-n)+1) as f64 / (2*n) as f64;
            match (i-2)%4 {
                0 => [1.,s],
                1 => [1.,-s],
                2 => [s,1.],
                _ => [-s,1.],
            }
        }
    };
    d.map(Iv::exact)
}

fn material(rings: &[Vec<Trim>], witness: H) -> R<Region> {
    let p = [witness[0].deweight(witness[2])?, witness[1].deweight(witness[2])?];
    // Each trim endpoint or artificial sector seam rules out at most one
    // exact ray, and a circle at most two tangent rays. Try that many
    // distinct directions plus the axes; never guess on interval ambiguity.
    let events = rings.iter().flatten().map(|e| match e {
        Trim::Line(_) => 2,
        Trim::Arc(arc) => arc.rays.len() + 2,
    }).sum::<usize>();
    'rays: for i in 0..events + 2 {
        let ray = ray_direction(i);
        let norm2 = dot(ray, ray);
        let mut accepted = true;
        for (i, ring) in rings.iter().enumerate() {
            let mut parity = 0;
            for trim in ring {
                let Some(count) = crosses_ray(trim, p, ray, norm2) else { continue 'rays; };
                parity ^= count & 1;
            }
            if if i == 0 { parity == 0 } else { parity != 0 } {
                accepted = false;
                break;
            }
        }
        return Ok(if accepted { Region::Inside } else { Region::Outside });
    }
    Err(unavailable("could not certify the projected spline's trim winding"))
}

fn diameter(uv: [Iv; 2]) -> f64 {
    ((uv[0].hi - uv[0].lo).next_up() + (uv[1].hi - uv[1].lo).next_up()).next_up()
}

pub(super) fn ranges(
    curve: &NurbsCurve, poles: &[Uv], rings: &[Vec<ProfileSegment>], tol: f64,
) -> R<Vec<[f64; 2]>> {
    let rings = rings.iter().map(|ring| ring.iter().map(|trim| match *trim {
        ProfileSegment::Line { start, end } => Trim::Line(LineTrim::new(start, end)),
        ProfileSegment::Arc { center, radius, start_angle, sweep_angle } =>
            Trim::Arc(ArcTrim::new(center, radius, start_angle, sweep_angle)),
    }).collect::<Vec<_>>()).collect::<Vec<_>>();
    let edges = rings.iter().flatten().collect::<Vec<_>>();
    let p = curve.degree;
    let product = edges.iter().any(|e| matches!(e, Trim::Arc(_)))
        .then(|| CircleProduct::new(p)).transpose()?;
    let n = curve.control_points.len();
    let (start, end) = curve.domain();
    if !curve.knots[..=p].iter().all(|&u| u == start) || !curve.knots[n..].iter().all(|&u| u == end)
        || curve.knots[p+1..n].windows(p + 1).any(|w| w[0] == w[p])
    {
        return Err(unavailable("projection requires clamped continuous rational spans"));
    }
    let scale = curve.control_points.iter().map(|p| p.weight).fold(0_f64, f64::max);
    // Common homogeneous scaling only conditions the proof. It does not
    // change the weights that are persisted in an output curve.
    let initial = poles.iter().zip(&curve.control_points).map(|(&[u,v], c)| {
        let w = Iv::exact(c.weight).deweight(Iv::exact(scale))?;
        Ok([w.scale(u), w.scale(v), w])
    }).collect::<R<Vec<H>>>()?;
    let mut cells = Vec::new();
    let mut refinement = 0;
    for i in p..n {
        let (a, b) = (curve.knots[i], curve.knots[i + 1]);
        if a == b { continue; }
        let mut pending = vec![(a, b, bezier_span(p, &curve.knots, i, &initial)?, edges.clone())];
        while let Some((a, b, net, edges)) = pending.pop() {
            let mut candidates = Vec::new();
            let mut coincident = false;
            for e in edges {
                match e.classify(&net, tol, product.as_ref()) {
                    EdgeRelation::Clear => {}
                    EdgeRelation::Coincident => coincident = true,
                    EdgeRelation::Candidate => candidates.push(e),
                }
            }
            let region = if coincident { Some((Region::Inside, None)) }
                else if candidates.is_empty() { Some((material(&rings, net[0])?, None)) }
                else {
                    let uv = hull(&net)?;
                    // Leave room for neighboring cells in one contact
                    // enclosure; the resulting union is checked below.
                    candidates.iter().any(|e| e.contact_band(uv, tol * 0.25))
                        .then_some((Region::Contact, Some(uv)))
                };
            if let Some((region, bounds)) = region {
                cells.push((a, b, region, bounds));
                continue;
            }
            let m = midpoint(a, b);
            if m <= a || m >= b {
                // No more stored parameters lie between a and b. The smaller
                // per-cell target only reserves room for neighbors: a final
                // cell may use the real tolerance, with the union checked below.
                let uv = hull(&net)?;
                if candidates.iter().any(|e| e.contact_band(uv, tol)) {
                    cells.push((a, b, Region::Contact, Some(uv)));
                    continue;
                }
                return Err(unavailable("a trim event could not be isolated at model tolerance"));
            }
            refinement += candidates.len();
            if refinement > MAX_BATCH_WORK {
                return Err(unavailable("a trim event could not be isolated at model tolerance"));
            }
            let (left, right) = subdivide(&net, a, m, b)?;
            // A finite edge proved clear of the parent is clear of both
            // children. Refine only still-relevant trim predicates.
            pending.push((m, b, right, candidates.clone()));
            pending.push((a, m, left, candidates));
        }
    }
    let mut occupied: Vec<[f64; 2]> = Vec::new();
    let mut i = 0;
    while i < cells.len() {
        let (a, mut b, region, bounds) = cells[i];
        let left = if i == 0 { None } else { Some(cells[i - 1].2) };
        i += 1;
        let keep = match region {
            Region::Inside => true,
            Region::Outside => false,
            Region::Contact => {
                let mut uv = bounds.unwrap();
                while i < cells.len() && cells[i].2 == Region::Contact {
                    b = cells[i].1;
                    let other = cells[i].3.unwrap();
                    uv = std::array::from_fn(|k| Iv {
                        lo: uv[k].lo.min(other[k].lo),
                        hi: uv[k].hi.max(other[k].hi),
                    });
                    i += 1;
                }
                let right = cells.get(i).map(|c| c.2);
                // Keep a touch between material cells; at a crossing, keep
                // the certified material-side endpoint, not an estimated root.
                let keep = left != Some(Region::Outside) && right != Some(Region::Outside)
                    && (left == Some(Region::Inside) || right == Some(Region::Inside));
                if !keep && diameter(uv) > tol {
                    return Err(unavailable("a trim contact exceeds the geometric root enclosure"));
                }
                keep
            }
        };
        if keep {
            if let Some(last) = occupied.last_mut().filter(|r| r[1] == a) { last[1] = b; }
            else { occupied.push([a, b]); }
        }
    }
    if occupied.is_empty() {
        return Err(unavailable("the projected spline misses the picked face trim"));
    }
    Ok(occupied)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finite_arc_excludes_circle_roots_outside_its_angular_use() {
        let p = |x, y| [Iv::exact(x), Iv::exact(y), Iv::exact(1.)];
        let below = [p(-2., -0.5), p(2., -0.5)];
        let left = [p(-0.5, -2.), p(-0.5, 2.)];
        let product = CircleProduct::new(1).unwrap();
        // Both curves intersect the supporting circle twice; only the arc
        // inequalities can prove they do not touch these particular trims.
        assert_eq!(product.relation(&below, Iv::exact(1.), 1e-9), (false, false));
        assert_eq!(product.relation(&left, Iv::exact(1.), 1e-9), (false, false));
        for (start, sweep) in [(0., PI), (PI, -PI)] {
            let arc = ArcTrim::new([0.,0.], 1., start, sweep);
            assert!(matches!(arc.classify(&below, 1e-9, &product), EdgeRelation::Clear));
        }
        let wraps_zero = ArcTrim::new([0.,0.], 1., 7.*PI/4., FRAC_PI_2);
        assert!(matches!(wraps_zero.classify(&left, 1e-9, &product), EdgeRelation::Clear));
    }
}
