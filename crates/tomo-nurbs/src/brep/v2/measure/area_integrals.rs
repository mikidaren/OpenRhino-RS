//! Certified rational and polynomial area integrals.
use super::*;

fn binomial(n: usize, k: usize) -> u64 {
    let k = k.min(n - k);
    let mut x = 1;
    for i in 1..=k {
        x = x * (n + 1 - i) as u64 / i as u64;
    }
    x
}
pub(super) fn bezier_product_weight(p: usize, i: usize, q: usize, j: usize) -> Iv {
    // Under degree limit all three integer coefficients convert exactly.
    let v = (binomial(p, i) * binomial(q, j)) as f64 / binomial(p + q, i + j) as f64;
    Iv {
        lo: v.next_down(),
        hi: v.next_up(),
    }
}
/// Polynomial Jacobian vector C = S_u × S_v represented as a tensor
/// Bernstein net on normalized UV. For any cell, Jensen gives the lower
/// bound |average(C)|, and the convex basis gives upper average(|C_i|).
/// Subdivision tightens both without tessellating the surface.
pub(super) fn jacobian_hull(h: &Hull) -> Result<Hull, BrepV2Error> {
    let (p, q) = (h.nu - 1, h.nv - 1);
    if !(1..=10).contains(&p) || !(1..=10).contains(&q) {
        return Err(unsupported(
            "spline_area",
            "polynomial Jacobian degree exceeds budget",
        ));
    }
    let cp = |i: usize, j: usize| h.controls[i * (q + 1) + j];
    let mut data = vec![[Iv::exact(0.); 4]; 4 * p * q];
    for i in 0..p {
        for j in 0..=q {
            let u = std::array::from_fn(|k| cp(i + 1, j)[k].minus(cp(i, j)[k]).scale(p as f64));
            for l in 0..=p {
                for h in 0..q {
                    let v =
                        std::array::from_fn(|k| cp(l, h + 1)[k].minus(cp(l, h)[k]).scale(q as f64));
                    let cross = interval_cross(u, v);
                    let w = bezier_product_weight(p - 1, i, p, l).times(bezier_product_weight(
                        q,
                        j,
                        q - 1,
                        h,
                    ));
                    let c = &mut data[(i + l) * (2 * q) + j + h];
                    for k in 0..3 {
                        c[k] = c[k].plus(cross[k].times(w));
                    }
                }
            }
        }
    }
    Ok(Hull {
        nu: 2 * p,
        nv: 2 * q,
        controls: data,
    })
}
pub(super) fn jacobian_area(h: &Hull) -> Iv {
    let mut mean = [Iv::exact(0.); 3];
    let mut upper = Iv::exact(0.);
    for p in &h.controls {
        let n = [p[0], p[1], p[2]];
        let norm = interval_norm(n);
        upper = upper.plus(norm);
        for i in 0..3 {
            mean[i] = mean[i].plus(n[i])
        }
    }
    let count = h.controls.len() as f64;
    let inv = Iv {
        lo: (1. / count).next_down(),
        hi: (1. / count).next_up(),
    };
    Iv {
        lo: interval_norm(mean.map(|i| i.times(inv))).lo,
        hi: upper.times(inv).hi,
    }
}
pub(super) fn planar_area_interval(b: &BrepBodyV2, f: &Face, fr: Plane) -> Result<Iv, BrepV2Error> {
    let rings = uv_rings(b, f)?;
    let p = rings
        .first()
        .and_then(|r| r.first())
        .ok_or_else(|| unsupported("spline_area", "empty polygon"))?;
    let delta = |a: [f64; 2]| {
        [
            Iv::exact(a[0]).minus(Iv::exact(p[0])),
            Iv::exact(a[1]).minus(Iv::exact(p[1])),
        ]
    };
    let mut sum = Iv::exact(0.);
    for r in &rings {
        for (&a, &z) in r.iter().zip(r.iter().cycle().skip(1)) {
            let a = delta(a);
            let z = delta(z);
            sum = sum.plus(a[0].times(z[1]).minus(a[1].times(z[0])));
        }
    }
    let k = if f.orientation == Orientation::Reversed {
        -0.5
    } else {
        0.5
    };
    Ok(sum.scale(k).times(interval_norm(interval_cross(
        interval_vec(fr.x_axis),
        interval_vec(fr.y_axis),
    ))))
}
pub(super) fn bounded_roof_area(
    width: f64,
    depth: f64,
    eave: f64,
    center: f64,
    weight: f64,
    budget: f64,
) -> Result<Iv, BrepV2Error> {
    const OP: &str = "spline_area";
    let exact = Iv::exact;
    let one = exact(1.);
    let slope = exact(center).minus(exact(eave)).scale(weight);
    let footprint = exact(width).times(exact(depth));
    // Sterbenz: weight minus one is exact on the certified interval.
    let delta = weight - 1.;
    if !budget.is_finite() || budget < footprint.hi * (128. * f64::EPSILON) {
        return Err(unsupported(
            OP,
            "requested rational area precision cannot be represented",
        ));
    }
    // The norm is symmetric about both midlines. On the reflected quarter
    // x=2|u-1/2|, y=2|v-1/2|, area's factor 4 cancels the Jacobian 1/4.
    // With a=x²,b=y², f=(1-a)(1-b)/4, D=1+delta*f and
    // Q=1+delta*(1+a+b-3ab)/4, the exact cross-vector (up to signs)
    // is (depth*s*|f_u|, width*s*|f_v|, width*depth*Q)/D³.
    // Ranges below use interval arithmetic on each whole dyadic cell, not
    // sample quadrature. Q's bilinear extrema over a,b occur at corners.
    let q = |a: f64, b: f64| {
        one.plus(exact(a))
            .plus(exact(b))
            .minus(exact(a).times(exact(b)).scale(3.))
            .scale(0.25 * delta)
            .plus(one)
    };
    for pow in 4..=10 {
        let n = 1_u32 << pow;
        let inv = 1. / f64::from(n);
        let block = inv * inv; // exact dyadic cell area
        let cells = (0..n)
            .map(|i| {
                let x = Iv {
                    lo: f64::from(i) * inv,
                    hi: f64::from(i + 1) * inv,
                };
                let a = x.times(x);
                (x, a, one.minus(a))
            })
            .collect::<Vec<_>>();
        let mut result = exact(0.);
        for &(x, a, ax) in &cells {
            let mut row = exact(0.);
            for &(y, b, by) in &cells {
                let f = ax.times(by).scale(0.25);
                let den = one.plus(f.scale(delta));
                let den = Iv {
                    lo: den.lo.max(0.875),
                    hi: den.hi.min(1.125),
                };
                let den3 = den.times(den).times(den);
                let corners = [q(a.lo, b.lo), q(a.lo, b.hi), q(a.hi, b.lo), q(a.hi, b.hi)];
                let norm_factor = Iv {
                    lo: corners
                        .iter()
                        .map(|c| c.lo)
                        .fold(f64::INFINITY, f64::min)
                        .max(0.75),
                    hi: corners
                        .iter()
                        .map(|c| c.hi)
                        .fold(f64::NEG_INFINITY, f64::max)
                        .min(1.25),
                };
                let len = interval_norm([
                    slope.times(x.times(by)).scale(depth),
                    slope.times(y.times(ax)).scale(width),
                    footprint.times(norm_factor),
                ]);
                let bound = len.deweight(den3).map_err(|_| {
                    unsupported(OP, "rational area Jacobian interval not representable")
                })?;
                row = row.plus(bound.scale(block));
            }
            result = result.plus(row);
        }
        if result.lo.is_finite()
            && result.hi.is_finite()
            && (result.hi - result.lo).next_up() <= budget
        {
            return Ok(result);
        }
    }
    Err(unsupported(
        OP,
        "rational roof area enclosure exceeded subdivision budget",
    ))
}

fn rational_panel_bound(h: &Hull, w: Iv, weight_v: bool) -> Result<Iv, BrepV2Error> {
    const OP: &str = "spline_area";
    let divide = |a: Iv, b: Iv| {
        a.deweight(b)
            .map_err(|_| unsupported(OP, "cannot enclose the canopy area denominator"))
    };
    let m = jacobian_area(h);
    let baseline = divide(m, w.times(w).times(w))?;
    let c = Iv::exact(w.lo + 0.5 * (w.hi - w.lo));
    let d = divide(w, c)?.minus(Iv::exact(1.));
    let r = d.lo.abs().max(d.hi.abs());
    if r > 0.25 {
        return Ok(baseline);
    }
    // Approximate the denominator as a *polynomial with a proven error*,
    // not with point samples. Around the exact f64 center c,
    // W^-3 = (4-3W/c)/c^3 + error, |error|<=6r^2/(c^3(1-r)^5).
    // The polynomial stays positive for r<=1/4, so its product with N
    // is eligible for the same Bernstein mean-norm enclosures.
    let c3 = c.times(c).times(c);
    let one_minus_r = Iv::exact(1.).minus(Iv::exact(r));
    let d2 = one_minus_r.times(one_minus_r);
    let err = divide(
        Iv::exact(r).times(Iv::exact(r)).scale(6.),
        c3.times(d2).times(d2).times(one_minus_r),
    )?
    .hi;
    let degree = if weight_v { h.nv - 1 } else { h.nu - 1 };
    let mut p = vec![Iv::exact(0.); degree + 1];
    for (j, a) in p.iter_mut().enumerate() {
        *a = divide(
            Iv::exact(4.)
                .minus(divide(h.controls[if weight_v { j } else { j * h.nv }][3], c)?.scale(3.)),
            c3,
        )?;
    }
    let nu = h.nu + if weight_v { 0 } else { degree };
    let nv = h.nv + if weight_v { degree } else { 0 };
    let mut controls = vec![[Iv::exact(0.); 4]; nu * nv];
    for u in 0..h.nu {
        for v in 0..h.nv {
            let index = if weight_v { v } else { u };
            for (j, &pj) in p.iter().enumerate() {
                let factor = pj.times(bezier_product_weight(degree, index, degree, j));
                let dest = if weight_v {
                    u * nv + v + j
                } else {
                    (u + j) * nv + v
                };
                let n = &h.controls[u * h.nv + v];
                for k in 0..3 {
                    controls[dest][k] = controls[dest][k].plus(n[k].times(factor));
                }
            }
        }
    }
    let value = jacobian_area(&Hull { nu, nv, controls });
    let margin = Iv::exact(m.hi).scale(err).hi;
    Ok(Iv {
        lo: baseline.lo.max((value.lo - margin).next_down()),
        hi: baseline.hi.min((value.hi + margin).next_up()),
    })
}

pub(super) fn bounded_rational_canopy_area(s: &crate::NurbsSurface, budget: f64) -> Result<Iv, BrepV2Error> {
    const OP: &str = "spline_area";
    let exact = Iv::exact;
    let raw = std::array::from_fn::<_, 3, _>(|i| s.control_points[i].weight);
    let normalizer = raw.into_iter().fold(0.0, f64::max);
    let mut w = [exact(0.); 3];
    for (i, value) in raw.into_iter().enumerate() {
        if s.control_points[i + 3].weight != value {
            return Err(unsupported(
                OP,
                "weighted canopy rails do not share weights",
            ));
        }
        w[i] = exact(value)
            .deweight(exact(normalizer))
            .map_err(|_| unsupported(OP, "cannot normalize canopy weights"))?;
    }
    let p: [[Iv; 3]; 6] = std::array::from_fn(|i| interval_vec(s.control_points[i].pos));
    bounded_ruled_quadratic_net_area(p, w, budget)
}

/// Same rational area encloser, taking outward interval views of the exact
/// Euclidean controls and common normalized weights rather than claiming a
/// rounded point/weight pair is the authored tuple.
pub(super) fn bounded_ruled_quadratic_net_area(
    p: [[Iv; 3]; 6],
    w: [Iv; 3],
    budget: f64,
) -> Result<Iv, BrepV2Error> {
    let exact = Iv::exact;
    let difference =
        |a: usize, b: usize| std::array::from_fn::<_, 3, _>(|j| p[b][j].minus(p[a][j]));
    let ruling = std::array::from_fn::<_, 3, _>(|i| difference(i, i + 3).map(|x| x.times(w[i])));
    let derivative = |i| {
        [
            difference(i, i + 1).map(|x| x.times(w[0]).times(w[1]).scale(2.)),
            difference(i, i + 2).map(|x| x.times(w[0]).times(w[2])),
            difference(i + 1, i + 2).map(|x| x.times(w[1]).times(w[2]).scale(2.)),
        ]
    };
    // With normalized station t, C=(A+uR)/W, where A and R are
    // weighted quadratic point/offset polynomials and W is the common
    // denominator. C_u × C_t = N/W^3 with N = R × ((1-u)H0+uH1),
    // H_i=(A_i'W-A_i W') a quadratic with the three pairwise differences
    // above. Elevate W to degree four to split it together with N, without
    // swapping any authored U/V direction or using a sampled metric.
    let mut controls = vec![[exact(0.); 4]; 10];
    for side in 0..2 {
        let h = derivative(side * 3);
        for i in 0..3 {
            for j in 0..3 {
                let factor = bezier_product_weight(2, i, 2, j);
                let c = &mut controls[side * 5 + i + j];
                let cross = interval_cross(ruling[i], h[j]);
                for k in 0..3 {
                    c[k] = c[k].plus(cross[k].times(factor));
                }
                c[3] = c[3].plus(w[i].times(factor));
            }
        }
    }
    integrate_rational_hull(
        Hull {
            nu: 2,
            nv: 5,
            controls,
        },
        true,
        budget,
    )
}

/// Area of a complete degree-(1,3) ruled Bézier chart, not a fit or mesh.
pub(super) fn bounded_rational_cubic_ruled_area(
    s: &crate::NurbsSurface,
    budget: f64,
) -> Result<Iv, BrepV2Error> {
    const OP: &str = "spline_area";
    let exact = Iv::exact;
    let raw = std::array::from_fn::<_, 4, _>(|i| s.control_points[i].weight);
    let normalizer = raw.into_iter().fold(0.0, f64::max);
    let mut w = [exact(0.); 4];
    for (i, value) in raw.into_iter().enumerate() {
        if value != s.control_points[4 + i].weight {
            return Err(unsupported(OP, "weighted cubic rails do not share weights"));
        }
        w[i] = exact(value)
            .deweight(exact(normalizer))
            .map_err(|_| unsupported(OP, "cannot normalize cubic rail weights"))?;
    }
    let p = std::array::from_fn::<_, 8, _>(|i| interval_vec(s.control_points[i].pos));
    let diff = |i: usize, j: usize| {
        std::array::from_fn::<_, 3, _>(|k| p[j][k].minus(p[i][k]))
    };
    let ruling = std::array::from_fn::<_, 4, _>(|i| diff(i, 4 + i).map(|x| x.times(w[i])));
    // S=(A+uR)/W, H=A'W-AW' on each rail. For i<j, the Wronskian
    // B_i B'_j-B'_i B_j has only the degree-four Bernstein term
    // (j-i) C(3,i) C(3,j) / C(4,i+j-1) at i+j-1.
    // The cross numerator R × ((1-u)H0+uH1) is degree (1,7).
    // Elevate W to degree seven to split it together with the numerator.
    let mut controls = vec![[exact(0.); 4]; 16];
    for side in 0..2 {
        let mut h = [[exact(0.); 3]; 5];
        for i in 0..4 {
            for j in i + 1..4 {
                let k = i + j - 1;
                let ratio = ((j - i) as u64 * binomial(3, i) * binomial(3, j)) as f64
                    / binomial(4, k) as f64;
                let factor = w[i].times(w[j]).times(Iv {
                    lo: ratio.next_down(),
                    hi: ratio.next_up(),
                });
                let d = diff(side * 4 + i, side * 4 + j);
                for xyz in 0..3 {
                    h[k][xyz] = h[k][xyz].plus(d[xyz].times(factor));
                }
            }
        }
        for i in 0..4 {
            for (j, derivative) in h.iter().enumerate() {
                let factor = bezier_product_weight(3, i, 4, j);
                let c = &mut controls[side * 8 + i + j];
                let cross = interval_cross(ruling[i], *derivative);
                for k in 0..3 {
                    c[k] = c[k].plus(cross[k].times(factor));
                }
                c[3] = c[3].plus(w[i].times(factor));
            }
        }
    }
    integrate_rational_hull(Hull { nu: 2, nv: 8, controls }, true, budget)
}

pub(super) fn ruled_strip_panel_area(s: &crate::NurbsSurface, budget: f64) -> Result<Iv, BrepV2Error> {
    // Integrate the same complete rectangle after exchanging chart axes;
    // the Jacobian norm and exact positive weights are unchanged.
    let p = [0, 2, 4, 1, 3, 5].map(|i| s.control_points[i]);
    let evaluation_order =
        crate::NurbsSurface::new(1, 2, s.knots_v.clone(), s.knots_u.clone(), 2, 3, p.to_vec())?;
    bounded_rational_canopy_area(&evaluation_order, budget)
}

pub(super) fn integrate_rational_hull(initial: Hull, weight_v: bool, budget: f64) -> Result<Iv, BrepV2Error> {
    const OP: &str = "spline_area";
    let floor = jacobian_area(&initial).lo;
    if !budget.is_finite() || budget < floor * (128. * f64::EPSILON) {
        return Err(unsupported(
            OP,
            "requested rational patch area precision cannot be represented",
        ));
    }
    let mut stack = vec![(initial, 0, 1.)];
    let mut area = Iv::exact(0.);
    let mut count = 0;
    while let Some((h, depth, factor)) = stack.pop() {
        count += 1;
        if count > 262_144 || depth >= 60 {
            return Err(unsupported(
                OP,
                "rational patch area exceeded subdivision budget",
            ));
        }
        let den = Iv {
            lo: h
                .controls
                .iter()
                .map(|c| c[3].lo)
                .fold(f64::INFINITY, f64::min),
            hi: h
                .controls
                .iter()
                .map(|c| c[3].hi)
                .fold(f64::NEG_INFINITY, f64::max),
        };
        let v = rational_panel_bound(&h, den, weight_v)?;
        if v.lo.is_finite() && v.hi.is_finite() && (v.hi - v.lo).next_up() <= budget {
            area = area.plus(v.scale(factor));
        } else {
            // A revolution reduces to one parameter. Tensor patches keep
            // the existing split sequence, favoring a V-varying weight axis.
            let (a, b) = h.split(
                h.nv == 1
                    || if weight_v {
                        depth % 3 == 2
                    } else {
                        depth % 2 == 0
                    },
            );
            stack.push((b, depth + 1, factor * 0.5));
            stack.push((a, depth + 1, factor * 0.5));
        }
    }
    Ok(area)
}

pub(super) fn rational_loft_area(s: &crate::NurbsSurface, budget: f64) -> Result<Iv, BrepV2Error> {
    const OP: &str = "spline_area";
    let exact = Iv::exact;
    let raw = [
        s.control_points[0].weight,
        s.control_points[3].weight,
        s.control_points[6].weight,
    ];
    let max = raw.into_iter().fold(0.0, f64::max);
    let mut w = [exact(0.); 3];
    for i in 0..3 {
        w[i] = exact(raw[i])
            .deweight(exact(max))
            .map_err(|_| unsupported(OP, "cannot normalize loft weights"))?;
    }
    let p = std::array::from_fn::<_, 9, _>(|i| interval_vec(s.control_points[i].pos));
    let d = |a: usize, b: usize| std::array::from_fn::<_, 3, _>(|j| p[b][j].minus(p[a][j]));
    let hu = |i, j| match i {
        0 => d(j, 3 + j).map(|x| x.times(w[0]).times(w[1]).scale(2.)),
        1 => d(j, 6 + j).map(|x| x.times(w[0]).times(w[2])),
        _ => d(3 + j, 6 + j).map(|x| x.times(w[1]).times(w[2]).scale(2.)),
    };
    let av = |i, j| d(3 * i + j, 3 * i + j + 1).map(|x| x.times(w[i]).scale(2.));
    // W(U) is independent of V. Q=(A_u W-A W_u)×A_v is bidegree
    // (4,3); the U-derivative numerator is only quadratic because the
    // cubic terms cancel. The analytic cross-product is Q/W³.
    let mut controls = vec![[exact(0.); 4]; 20];
    for i in 0..3 {
        for k in 0..3 {
            let u = bezier_product_weight(2, i, 2, k);
            for j in 0..3 {
                let h = hu(i, j);
                for l in 0..2 {
                    let a = av(k, l);
                    let uv = u.times(bezier_product_weight(2, j, 1, l));
                    let c = &mut controls[(i + k) * 4 + j + l];
                    let n = interval_cross(h, a);
                    for x in 0..3 {
                        c[x] = c[x].plus(n[x].times(uv));
                    }
                }
            }
        }
    }
    // Elevate W from degree two to four by multiplying by the Bernstein
    // constant one, and copy it across V so the same split tracks W and Q.
    let mut w4 = [exact(0.); 5];
    for i in 0..3 {
        for j in 0..3 {
            w4[i + j] = w4[i + j].plus(w[i].times(bezier_product_weight(2, i, 2, j)));
        }
    }
    for (i, w) in w4.into_iter().enumerate() {
        for j in 0..4 {
            controls[i * 4 + j][3] = w;
        }
    }
    integrate_rational_hull(
        Hull {
            nu: 5,
            nv: 4,
            controls,
        },
        false,
        budget,
    )
}

