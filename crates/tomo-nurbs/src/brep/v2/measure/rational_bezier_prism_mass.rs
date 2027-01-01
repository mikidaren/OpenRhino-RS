//! Homogeneous moment and extremum bounds for the weighted prism branch.
use super::*;

pub(super) fn weighted(proof: &BezierPrismProof) -> bool {
    proof
        .spans
        .iter()
        .any(|s| s.lower.control_points.iter().any(|p| p.weight != 1.))
}
fn hpoint(p: V, w: f64) -> Hbox {
    let weight = Iv::exact(w);
    [
        p[0].times(weight),
        p[1].times(weight),
        p[2].times(weight),
        weight,
    ]
}
fn xyz(row: &[Hbox]) -> R<Vec<V>> {
    row.iter()
        .map(|p| {
            Ok([
                p[0].deweight(p[3])?,
                p[1].deweight(p[3])?,
                p[2].deweight(p[3])?,
            ])
        })
        .collect()
}
fn curve_hull(row: &[Iv]) -> Iv {
    Iv {
        lo: row.iter().map(|x| x.lo).fold(f64::INFINITY, f64::min),
        hi: row.iter().map(|x| x.hi).fold(f64::NEG_INFINITY, f64::max),
    }
}
fn deriv(row: &[Iv]) -> Vec<Iv> {
    row.windows(2)
        .map(|w| w[1].minus(w[0]).scale((row.len() - 1) as f64))
        .collect()
}
fn coeff_sub(a: Vec<Iv>, b: Vec<Iv>) -> Vec<Iv> {
    a.into_iter().zip(b).map(|(a, b)| a.minus(b)).collect()
}
fn abs_bound(i: Iv) -> f64 {
    i.lo.abs().max(i.hi.abs())
}

/// Integral N/W^k on the complete normalized span. The caller slices each
/// span until the denominator interval makes |1-W/m| <= 1/4. Products remain
/// Bernstein polynomials; the positive binomial tail supplies an independent
/// error bound, so no quadrature sample or polyline area is treated as exact.
fn ratio_integral(n: &[Iv], w: &[Iv], power: usize, m: f64) -> R<Iv> {
    let m = Iv::exact(m);
    let q = w
        .iter()
        .map(|&v| Ok(Iv::exact(1.).minus(v.deweight(m)?)))
        .collect::<R<Vec<_>>>()?;
    let r = abs_bound(curve_hull(&q));
    if !r.is_finite() || r > 0.25 {
        return Err(err("weighted moment denominator is not bounded"));
    }
    const TERMS: usize = 28;
    let coef = |k: usize| -> f64 {
        if power == 2 {
            (k + 1) as f64
        } else {
            ((k + 1) * (k + 2) / 2) as f64
        }
    };
    let mut p = n.to_vec();
    let mut sum = integral(&p);
    for k in 1..=TERMS {
        p = product(&p, &q);
        sum = sum.plus(integral(&p).scale(coef(k)));
    }
    // For k≥TERMS+1, successive term ratios are at most
    // r*(k+power)/(k+1) < 1/2. Repeated interval multiplication avoids
    // an inward-rounded floating-point exponent.
    let tail = (0..=TERMS)
        .fold(Iv::exact(1.), |acc, _| acc.times(Iv::exact(r)))
        .scale(2. * coef(TERMS + 1))
        .scale(abs_bound(curve_hull(n)))
        .hi;
    let factor = (0..power).fold(Iv::exact(1.), |acc, _| acc.times(m));
    sum.plus(Iv {
        lo: -tail,
        hi: tail,
    })
    .deweight(factor)
}

fn oriented_moments(proof: &BezierPrismProof) -> R<(Iv, Iv, V, Vec<Vec<Hbox>>)> {
    let d = interval_vec(proof.delta);
    let origin = interval_vec(proof.frame.origin);
    let mut area = [Iv::exact(0.); 3];
    let mut first = [Iv::exact(0.); 3];
    let mut sides = Vec::new();
    let mut work = 0;
    for span in &proof.spans {
        let mut row = span
            .lower
            .control_points
            .iter()
            .map(|p| hpoint(minus(interval_vec(p.pos), origin), p.weight))
            .collect::<Vec<_>>();
        if !span.forward {
            row.reverse();
        }
        // Norm of projected contour derivative equals the side's area.
        sides.push(
            row.iter()
                .map(|h| {
                    let c = interval_cross([h[0], h[1], h[2]], d);
                    [c[0], c[1], c[2], h[3]]
                })
                .collect(),
        );
        let mut stack = vec![(row, 0)];
        while let Some((row, depth)) = stack.pop() {
            work += row.len();
            if work > LIMIT || depth > 56 {
                return Err(err("weighted moment enclosure exceeded precision budget"));
            }
            let w = row.iter().map(|p| p[3]).collect::<Vec<_>>();
            let wr = curve_hull(&w);
            if !finite_iv(wr) || wr.lo <= 0. {
                return Err(err("weighted moment denominator is not positive"));
            }
            let m = midpoint(wr)?;
            let r = abs_bound(Iv::exact(1.).minus(wr.deweight(Iv::exact(m))?));
            if r > 0.25 {
                let (a, b) = casteljau_half(row);
                stack.push((a, depth + 1));
                stack.push((b, depth + 1));
                continue;
            }
            let h: [Vec<Iv>; 3] = std::array::from_fn(|k| row.iter().map(|p| p[k]).collect());
            let hp = h.each_ref().map(|p| deriv(p));
            let cross: [Vec<Iv>; 3] = std::array::from_fn(|k| {
                let (i, j) = ((k + 1) % 3, (k + 2) % 3);
                coeff_sub(product(&h[i], &hp[j]), product(&h[j], &hp[i]))
            });
            let jac = (0..cross[0].len())
                .map(|i| dot(std::array::from_fn(|k| cross[k][i]), d))
                .collect::<Vec<_>>();
            // Each de Casteljau child is reparameterized to [0,1]; its
            // derivative already carries its parameter scale.
            let third = Iv {
                lo: (1_f64 / 3.).next_down(),
                hi: (1_f64 / 3.).next_up(),
            };
            for k in 0..3 {
                area[k] = area[k].plus(ratio_integral(&cross[k], &w, 2, m)?.scale(0.5));
                first[k] =
                    first[k].plus(ratio_integral(&product(&h[k], &jac), &w, 3, m)?.times(third));
            }
        }
    }
    Ok((interval_norm(area), dot(area, d), first, sides))
}

fn side_area(row: &[Hbox], precision: f64, work: &mut usize) -> R<Iv> {
    let mut area = Iv::exact(0.);
    let mut stack = vec![(row.to_vec(), precision, 0)];
    while let Some((p, budget, depth)) = stack.pop() {
        *work += p.len();
        if *work > LIMIT || depth > 56 {
            return Err(err("weighted side enclosure exceeded precision budget"));
        }
        // A positive rational Bezier is variation diminishing. Its chord
        // length is a lower bound and its dehomogenized control polygon
        // length is an upper bound, including after homogeneous slicing.
        let bound = length_bounds(&xyz(&p)?);
        if !finite_iv(bound) {
            return Err(err("nonfinite weighted side enclosure"));
        }
        if width(bound) <= budget {
            area = area.plus(bound);
        } else {
            let (a, b) = casteljau_half(p);
            stack.push((a, budget * 0.5, depth + 1));
            stack.push((b, budget * 0.5, depth + 1));
        }
    }
    Ok(area)
}
fn area_between(cap: Iv, sides: &[Vec<Hbox>], error: f64) -> R<AreaBounds> {
    if !error.is_finite() || error <= 0. {
        return Err(err("area precision must be finite and positive"));
    }
    let mut area = cap.scale(2.);
    let mut work = 0;
    let share = 0.75 * error / sides.len() as f64;
    for row in sides {
        area = area.plus(side_area(row, share, &mut work)?);
    }
    if !finite_iv(area) || area.lo <= 0. || width(area) > error {
        return Err(err("weighted area precision cannot be represented"));
    }
    Ok(AreaBounds {
        lower: area.lo,
        upper: area.hi,
    })
}
pub(super) fn area_bounds(proof: &BezierPrismProof, error: f64) -> R<AreaBounds> {
    let (cap, _, _, sides) = oriented_moments(proof)?;
    area_between(cap, &sides, error)
}

pub(super) fn curve_bounds(row: Vec<Hbox>, error: f64, work: &mut usize) -> R<ExtremumBounds> {
    let mut total = empty_bounds();
    let mut stack = vec![(row, 0)];
    while let Some((row, depth)) = stack.pop() {
        *work += row.len();
        if *work > LIMIT || depth > 56 {
            return Err(err("weighted extremum enclosure exceeded precision budget"));
        }
        let points = xyz(&row)?;
        let mut b = empty_bounds();
        for k in 0..3 {
            b.min_lo[k] = points.iter().map(|p| p[k].lo).fold(f64::INFINITY, f64::min);
            b.max_hi[k] = points
                .iter()
                .map(|p| p[k].hi)
                .fold(f64::NEG_INFINITY, f64::max);
            b.min_hi[k] = points[0][k].hi.min(points[points.len() - 1][k].hi);
            b.max_lo[k] = points[0][k].lo.max(points[points.len() - 1][k].lo);
        }
        if (0..3).all(|k| {
            (b.min_hi[k] - b.min_lo[k]).next_up() <= error
                && (b.max_hi[k] - b.max_lo[k]).next_up() <= error
        }) {
            merge(&mut total, b);
        } else {
            let (a, b) = casteljau_half(row);
            stack.push((a, depth + 1));
            stack.push((b, depth + 1));
        }
    }
    Ok(total)
}
pub(super) fn world_row(curve: &crate::NurbsCurve, placement: Plane) -> Vec<Hbox> {
    curve
        .control_points
        .iter()
        .map(|p| hpoint(world_iv(placement, p.pos), p.weight))
        .collect()
}
pub(super) fn properties(body: &BrepBodyV2, proof: &BezierPrismProof, t: f64) -> R<MassProperties> {
    let (cap, volume, first, sides) = oriented_moments(proof)?;
    let v = midpoint(volume)?;
    if volume.lo <= 0. || width(volume) > t * cap.hi.max(1.) {
        return Err(err("weighted volume precision exceeds native tolerance"));
    }
    let mut center = [0.; 3];
    for k in 0..3 {
        let ci = first[k].deweight(volume)?;
        center[k] = midpoint(ci)?;
        if width(ci) > t.max(128. * f64::EPSILON * center[k].abs()) {
            return Err(err("weighted centroid precision exceeds native tolerance"));
        }
    }
    let upper = sides.iter().try_fold(cap.hi * 2., |sum, r| {
        Ok::<_, BrepV2Error>(sum + length_bounds(&xyz(r)?).hi)
    })?;
    let area = area_between(cap, &sides, upper.max(1.) * 1e-8)?;
    let p = body.placement.world_vector(
        proof.frame.origin + Vec3::new(center[0], center[1], center[2]) + proof.delta * 0.5,
    )?;
    let b = super::bounds(
        body,
        proof,
        Plane {
            origin: Vec3::zero(),
            ..body.placement.frame()
        },
        t.max(1e-9),
    )?;
    checked(
        area.lower + (area.upper - area.lower) * 0.5,
        v,
        p,
        Vec3::new(b.min_lo[0], b.min_lo[1], b.min_lo[2]),
        Vec3::new(b.max_hi[0], b.max_hi[1], b.max_hi[2]),
    )
}
