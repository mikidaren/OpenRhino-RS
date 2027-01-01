//! Analytic volume/first moments and bounded surface area of the certified
//! star-shaped polynomial Bezier section translated by a physical vector.
//! No mesh sampling participates. The radial map X(r,u,v)=O+rP(u)+vD
//! yields polynomial Jacobian r (P × P')·D directly in body coordinates.
use super::*;
use crate::brep::v2::edit::BezierPrismProof;

#[path = "rational_bezier_prism_mass.rs"]
mod rational;

type V = [Iv; 3];
type R<T> = Result<T, BrepV2Error>;
const OP: &str = "bezier_prism_mass";
const LIMIT: usize = 2_000_000;

fn err(reason: &str) -> BrepV2Error {
    unsupported(OP, reason)
}
fn width(i: Iv) -> f64 {
    (i.hi - i.lo).next_up()
}
fn finite_iv(i: Iv) -> bool {
    i.lo.is_finite() && i.hi.is_finite() && i.lo <= i.hi
}
fn midpoint(i: Iv) -> R<f64> {
    if !finite_iv(i) {
        return Err(err("nonfinite polynomial integral enclosure"));
    }
    Ok(i.lo + (i.hi - i.lo) * 0.5)
}
fn plus(a: V, b: V) -> V {
    std::array::from_fn(|i| a[i].plus(b[i]))
}
fn minus(a: V, b: V) -> V {
    std::array::from_fn(|i| a[i].minus(b[i]))
}
fn scale(a: V, f: f64) -> V {
    a.map(|v| v.scale(f))
}
fn dot(a: V, b: V) -> Iv {
    (0..3).fold(Iv::exact(0.), |sum, i| sum.plus(a[i].times(b[i])))
}

// The native curve authoring budget admits degree 32. Third-order
// moment products may have degree 95, beyond integer binomial arithmetic.
// Outward interval recurrence retains positive finite Bernstein weights
// at those degrees, instead of overflow or an artificial low-degree gate.
fn binomials(n: usize) -> Vec<Iv> {
    let mut out = vec![Iv::exact(1.); n + 1];
    // Symmetry avoids accumulating unnecessary recurrence error near n.
    for k in 1..=n / 2 {
        let r = 1. / k as f64;
        out[k] = out[k - 1].scale((n + 1 - k) as f64).times(Iv {
            lo: r.next_down(),
            hi: r.next_up(),
        });
        out[n - k] = out[k];
    }
    out
}
fn product(a: &[Iv], b: &[Iv]) -> Vec<Iv> {
    let p = a.len() - 1;
    let q = b.len() - 1;
    let bp = binomials(p);
    let bq = binomials(q);
    let br = binomials(p + q);
    let mut out = vec![Iv::exact(0.); p + q + 1];
    for (i, &x) in a.iter().enumerate() {
        for (j, &y) in b.iter().enumerate() {
            let d = br[i + j];
            let weight = bp[i].times(bq[j]).times(Iv {
                lo: (1. / d.hi).next_down(),
                hi: (1. / d.lo).next_up(),
            });
            out[i + j] = out[i + j].plus(x.times(y).times(weight));
        }
    }
    out
}

fn integral(row: &[Iv]) -> Iv {
    let k = 1. / row.len() as f64;
    row.iter().copied().fold(Iv::exact(0.), Iv::plus).times(Iv {
        lo: k.next_down(),
        hi: k.next_up(),
    })
}
fn split(row: &[V]) -> (Vec<V>, Vec<V>) {
    let controls = row
        .iter()
        .map(|p| [p[0], p[1], p[2], Iv::exact(0.)])
        .collect();
    let (a, b) = casteljau_half(controls);
    let trim = |rows: Vec<Hbox>| {
        rows.into_iter()
            .map(|p| [p[0], p[1], p[2]])
            .collect::<Vec<_>>()
    };
    (trim(a), trim(b))
}

/// A segment of the transformed curve P×D has length equal to the
/// surface area of its full translated side. Chord is a lower bound;
/// the Bernstein control polygon length is an upper bound.
fn length_bounds(row: &[V]) -> Iv {
    let chord = interval_norm(minus(row[row.len() - 1], row[0]));
    let control = row
        .windows(2)
        .map(|q| interval_norm(minus(q[1], q[0])))
        .fold(Iv::exact(0.), Iv::plus);
    Iv {
        lo: chord.lo,
        hi: control.hi,
    }
}
// Enclose the integral of the derivative norm by Jensen and
// the Bernstein convex basis. Subdivide the derivative net itself, not
// nearly identical position controls: this avoids loss of precision when
// differentiating tiny intervals of degree-elevated curves.
fn speed_bounds(row: &[V]) -> Iv {
    let mean = row.iter().copied().fold([Iv::exact(0.); 3], plus);
    let total = row
        .iter()
        .copied()
        .map(interval_norm)
        .fold(Iv::exact(0.), Iv::plus);
    let r = 1. / row.len() as f64;
    let inv = Iv {
        lo: r.next_down(),
        hi: r.next_up(),
    };
    Iv {
        lo: interval_norm(mean.map(|x| x.times(inv))).lo,
        hi: total.times(inv).hi,
    }
}
fn side_area(row: &[V], budget: f64, work: &mut usize) -> R<Iv> {
    let degree = (row.len() - 1) as f64;
    let derivative = row
        .windows(2)
        .map(|w| scale(minus(w[1], w[0]), degree))
        .collect::<Vec<_>>();
    let mut stack = vec![(derivative, 1., 0u32)];
    let mut total = Iv::exact(0.);
    while let Some((r, share, depth)) = stack.pop() {
        *work += r.len();
        if *work > LIMIT || depth > 40 {
            return Err(err("side surface area enclosure exceeded precision budget"));
        }
        let a = speed_bounds(&r);
        if !finite_iv(a) {
            return Err(err("nonfinite side surface integral"));
        }
        // The widths are per unit of the original parameter; summing
        // weighted accepted intervals bounds total error by this budget.
        if width(a) <= budget {
            total = total.plus(a.scale(share));
        } else {
            let (a, b) = split(&r);
            stack.push((a, share * 0.5, depth + 1));
            stack.push((b, share * 0.5, depth + 1));
        }
    }
    Ok(total)
}

struct Integrals {
    volume: Iv,
    first: [Iv; 3],
    cap_area: Iv,
    sides: Vec<Vec<V>>,
}
fn integrals(proof: &BezierPrismProof) -> R<Integrals> {
    let d = interval_vec(proof.delta);
    let origin = interval_vec(proof.frame.origin);
    let mut av = [Iv::exact(0.); 3];
    let mut first = [Iv::exact(0.); 3];
    let mut sides = Vec::with_capacity(proof.spans.len());
    for span in &proof.spans {
        let mut row = span
            .lower
            .control_points
            .iter()
            .map(|p| minus(interval_vec(p.pos), origin))
            .collect::<Vec<_>>();
        if !span.forward {
            row.reverse();
        }
        if !(2..=33).contains(&row.len()) {
            return Err(err("uncertified polynomial control degree"));
        }
        let n = (row.len() - 1) as f64;
        let derivative = row
            .windows(2)
            .map(|w| scale(minus(w[1], w[0]), n))
            .collect::<Vec<_>>();
        let coords: [Vec<Iv>; 3] = std::array::from_fn(|k| row.iter().map(|p| p[k]).collect());
        let tangent: [Vec<Iv>; 3] =
            std::array::from_fn(|k| derivative.iter().map(|p| p[k]).collect());
        // P×P' is a degree 2n−1 Bernstein polynomial. Exact polynomial
        // integration uses the mean of its Bernstein coefficients.
        let cross: [Vec<Iv>; 3] = std::array::from_fn(|k| {
            let i = (k + 1) % 3;
            let j = (k + 2) % 3;
            product(&coords[i], &tangent[j])
                .into_iter()
                .zip(product(&coords[j], &tangent[i]))
                .map(|(a, b)| a.minus(b))
                .collect()
        });
        for k in 0..3 {
            av[k] = av[k].plus(integral(&cross[k]).scale(0.5));
        }
        let jac = (0..cross[0].len())
            .map(|i| dot(std::array::from_fn(|k| cross[k][i]), d))
            .collect::<Vec<_>>();
        // ∫r²dr = 1/3 gives the material first moment relative to the
        // certified bottom-plane star center. The sweep adds its D/2.
        let one_third = Iv {
            lo: (1_f64 / 3.).next_down(),
            hi: (1_f64 / 3.).next_up(),
        };
        for k in 0..3 {
            first[k] = first[k].plus(integral(&product(&coords[k], &jac)).times(one_third));
        }
        sides.push(row.into_iter().map(|p| interval_cross(p, d)).collect());
    }
    let volume = dot(av, d);
    let cap_area = interval_norm(av);
    if !finite_iv(volume)
        || volume.lo <= 0.
        || !finite_iv(cap_area)
        || cap_area.lo <= 0.
        || sides.is_empty()
    {
        return Err(err(
            "certified section has no positive representable volume",
        ));
    }
    Ok(Integrals {
        volume,
        first,
        cap_area,
        sides,
    })
}
fn enclosed_area(i: &Integrals, error: f64) -> R<AreaBounds> {
    if !error.is_finite() || error <= 0. {
        return Err(err("area precision must be finite and positive"));
    }
    let caps = i.cap_area.scale(2.);
    let share = 0.75 * error / i.sides.len() as f64;
    let mut total = caps;
    let mut work = 0;
    for side in &i.sides {
        total = total.plus(side_area(side, share, &mut work)?);
    }
    if !finite_iv(total) || total.lo <= 0. || width(total) > error {
        return Err(err("requested area precision cannot be represented"));
    }
    Ok(AreaBounds {
        lower: total.lo,
        upper: total.hi,
    })
}
pub(super) fn area_bounds(proof: &BezierPrismProof, error: f64) -> R<AreaBounds> {
    if rational::weighted(proof) { return rational::area_bounds(proof,error); }
    enclosed_area(&integrals(proof)?, error)
}

fn empty_bounds() -> ExtremumBounds {
    ExtremumBounds {
        min_lo: [f64::INFINITY; 3],
        min_hi: [f64::INFINITY; 3],
        max_lo: [f64::NEG_INFINITY; 3],
        max_hi: [f64::NEG_INFINITY; 3],
    }
}
fn merge(a: &mut ExtremumBounds, b: ExtremumBounds) {
    for k in 0..3 {
        a.min_lo[k] = a.min_lo[k].min(b.min_lo[k]);
        a.min_hi[k] = a.min_hi[k].min(b.min_hi[k]);
        a.max_lo[k] = a.max_lo[k].max(b.max_lo[k]);
        a.max_hi[k] = a.max_hi[k].max(b.max_hi[k]);
    }
}
fn curve_bounds(row: Vec<V>, error: f64, work: &mut usize) -> R<ExtremumBounds> {
    let mut total = empty_bounds();
    let mut stack = vec![(row, 0u32)];
    while let Some((row, depth)) = stack.pop() {
        *work += row.len();
        if *work > LIMIT || depth > 56 {
            return Err(err(
                "polynomial extrema enclosure exceeded precision budget",
            ));
        }
        if row.iter().flatten().any(|&i| !finite_iv(i)) {
            return Err(err("nonfinite polynomial extremum"));
        }
        let first = row[0];
        let last = row[row.len() - 1];
        let mut b = empty_bounds();
        for k in 0..3 {
            b.min_lo[k] = row.iter().map(|p| p[k].lo).fold(f64::INFINITY, f64::min);
            b.max_hi[k] = row
                .iter()
                .map(|p| p[k].hi)
                .fold(f64::NEG_INFINITY, f64::max);
            // Polynomial endpoints are actual curve witnesses.
            b.min_hi[k] = first[k].hi.min(last[k].hi);
            b.max_lo[k] = first[k].lo.max(last[k].lo);
        }
        if (0..3).all(|k| {
            (b.min_hi[k] - b.min_lo[k]).next_up() <= error
                && (b.max_hi[k] - b.max_lo[k]).next_up() <= error
        }) {
            merge(&mut total, b);
        } else {
            let (a, b) = split(&row);
            stack.push((a, depth + 1));
            stack.push((b, depth + 1));
        }
    }
    Ok(total)
}
pub(super) fn bounds(
    body: &BrepBodyV2,
    proof: &BezierPrismProof,
    placement: Plane,
    error: f64,
) -> R<ExtremumBounds> {
    if !error.is_finite() || error <= 0. {
        return Err(err("extremum precision must be finite and positive"));
    }
    let mut total = empty_bounds();
    let mut work = 0;
    for span in &proof.spans {
        let lower = span
            .lower
            .control_points
            .iter()
            .map(|p| world_iv(placement, p.pos))
            .collect::<Vec<_>>();
        // The certified upper curve is the native stored translation of
        // the lower master. Bound its actual authored controls too, rather
        // than ignoring possible binary64 translation rounding.
        let upper_edge = body
            .edges
            .iter()
            .find(|e| e.id == span.upper_edge)
            .ok_or_else(|| err("missing certified upper curve master"))?;
        let Curve3D::NurbsCurve { curve } = &upper_edge.curve else {
            return Err(err("unexpected certified upper curve type"));
        };
        let upper = curve
            .control_points
            .iter()
            .map(|p| world_iv(placement, p.pos))
            .collect::<Vec<_>>();
        if span.lower.control_points.iter().any(|p|p.weight!=1.) {
            merge(&mut total,rational::curve_bounds(rational::world_row(&span.lower,placement),error,&mut work)?);
            merge(&mut total,rational::curve_bounds(rational::world_row(curve,placement),error,&mut work)?);
        }else{
            merge(&mut total, curve_bounds(lower, error, &mut work)?);
            merge(&mut total, curve_bounds(upper, error, &mut work)?);
        }
    }
    if !(0..3).all(|k| {
        total.min_lo[k].is_finite()
            && total.max_hi[k].is_finite()
            && (total.min_hi[k] - total.min_lo[k]).next_up() <= error
            && (total.max_hi[k] - total.max_lo[k]).next_up() <= error
    }) {
        return Err(err(
            "requested polynomial extremum precision cannot be represented",
        ));
    }
    Ok(total)
}
pub(super) fn properties(body: &BrepBodyV2, proof: &BezierPrismProof, t: f64) -> R<MassProperties> {
    if rational::weighted(proof) { return rational::properties(body,proof,t); }
    let i = integrals(proof)?;
    let volume = midpoint(i.volume)?;
    if width(i.volume) > t * i.cap_area.hi.max(1.) {
        return Err(err("polynomial volume precision exceeds native tolerance"));
    }
    let mut center = [0.; 3];
    for k in 0..3 {
        let coordinate = i.first[k].deweight(i.volume)?;
        center[k] = midpoint(coordinate)?;
        if width(coordinate) > t.max(128. * f64::EPSILON * center[k].abs()) {
            return Err(err(
                "polynomial centroid precision exceeds native tolerance",
            ));
        }
    }
    // A scalar MassProperties area is the midpoint of a certified interval,
    // not a mesh area. The public spline_area_bounds route exposes arbitrary
    // attainable budgets. Default absolute width ≤1e−8 of a control bound.
    let upper = i.cap_area.hi * 2. + i.sides.iter().map(|r| length_bounds(r).hi).sum::<f64>();
    let area = enclosed_area(&i, upper.max(1.) * 1e-8)?;
    let area = area.lower + (area.upper - area.lower) * 0.5;
    let center = body.placement.world_vector(
        proof.frame.origin + Vec3::new(center[0], center[1], center[2]) + proof.delta * 0.5,
    )?;
    let box3 = bounds(
        body,
        proof,
        Plane {
            origin: Vec3::zero(),
            ..body.placement.frame()
        },
        t.max(1e-9),
    )?;
    checked(
        area,
        volume,
        center,
        Vec3::new(box3.min_lo[0], box3.min_lo[1], box3.min_lo[2]),
        Vec3::new(box3.max_hi[0], box3.max_hi[1], box3.max_hi[2]),
    )
}
