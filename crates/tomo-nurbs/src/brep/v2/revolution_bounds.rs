use super::*;

const OP: &str = "spline_bounds";

fn neg(a: Iv) -> Iv {
    Iv {
        lo: -a.hi,
        hi: -a.lo,
    }
}

fn contains_direction(quarters: u8, a: f64, b: f64) -> bool {
    match quarters {
        1 => a >= 0. && b >= 0.,
        2 => b >= 0.,
        3 => a <= 0. || b >= 0.,
        _ => true,
    }
}

fn angular(quarters: u8, angle: f64, a: f64, b: f64) -> (Iv, Iv) {
    if a == 0. && b == 0. {
        return (Iv::exact(0.), Iv::exact(0.));
    }
    let rad = interval_norm([Iv::exact(a), Iv::exact(b), Iv::exact(0.)]);
    let end = match quarters {
        1 => b,
        2 => -a,
        3 => -b,
        _ => a,
    };
    let mut lo = Iv::exact(a.min(end));
    let mut hi = Iv::exact(a.max(end));
    if contains_direction(quarters, -a, -b) {
        lo = neg(rad);
    }
    if contains_direction(quarters, a, b) {
        hi = rad;
    }
    // Exact quadrant identities are for ideal π. The two swept intervals
    // are within |stored - ideal| radians. The sinusoid is rad-Lipschitz.
    let ideal = Iv {
        lo: TAU.next_down(),
        hi: TAU.next_up(),
    }
    .scale(f64::from(quarters) / 4.);
    let diff = ideal.minus(Iv::exact(angle));
    let pad = Iv::exact(diff.lo.abs().max(diff.hi.abs())).times(rad).hi;
    let margin = Iv { lo: -pad, hi: pad };
    (lo.plus(margin), hi.plus(margin))
}

fn minimum(row: Vec<Hbox>, budget: f64) -> Result<Iv, BrepV2Error> {
    let mut stack = vec![(row, 0)];
    let mut witness = f64::INFINITY;
    let mut accepted = f64::INFINITY;
    let mut visited = 0;
    while let Some((row, depth)) = stack.pop() {
        visited += 1;
        if visited > 65_536 {
            return Err(unsupported(
                OP,
                "revolution extrema exceed certified precision budget",
            ));
        }
        let [a, b, c] = [
            row[0][0].deweight(row[0][3])?,
            row[1][0].deweight(row[1][3])?,
            row[2][0].deweight(row[2][3])?,
        ];
        // Only actual ends are witnesses; middle Bézier controls are not.
        witness = witness.min(a.hi.min(c.hi));
        let hull = a.lo.min(b.lo).min(c.lo);
        if hull >= witness || (witness - hull).next_up() <= budget {
            accepted = accepted.min(hull);
        } else {
            if depth >= 40 {
                return Err(unsupported(
                    OP,
                    "revolution extrema exceed certified precision budget",
                ));
            }
            let (l, r) = casteljau_half(row);
            stack.push((r, depth + 1));
            stack.push((l, depth + 1));
        }
    }
    Ok(Iv {
        lo: accepted,
        hi: witness,
    })
}

pub(super) fn certify(
    body: &BrepBodyV2,
    f: &Face,
    budget: f64,
) -> Result<ExtremumBounds, BrepV2Error> {
    let Surface3D::RevolvedSurface {
        profile: Curve3D::NurbsCurve { curve },
        axis_origin: o,
        axis_direction: axis,
    } = &f.surface
    else {
        return Err(unsupported(OP, "expected a bounded rational meridian"));
    };
    let angle = f.domain.v.max;
    let quarters = [FRAC_PI_2, PI, PI + FRAC_PI_2, TAU]
        .iter()
        .position(|a| *a == angle)
        .map(|i| (i + 1) as u8)
        .ok_or_else(|| unsupported(OP, "expected a canonical cardinal revolution interval"))?;
    let p = &curve.control_points;
    let [u, u1] = [f.domain.u.min, f.domain.u.max];
    if body.shells.len() != 1
        || body.shells[0].kind != ShellKind::Open
        || f.domain.v.min != 0.
        || *axis != Vec3::unit_z()
        || curve.degree != 2
        || p.len() != 3
        || curve.knots != [u, u, u, u1, u1, u1]
        || p.iter().any(|q| q.pos.x <= o.x || q.pos.y != o.y)
        || p.windows(2).any(|q| q[1].pos.z <= q[0].pos.z)
    {
        return Err(unsupported(
            OP,
            "expected an open off-axis clamped quadratic revolution sheet",
        ));
    }
    let frame = body.placement.frame();
    let [xx, yy, zz, tt] =
        [frame.x_axis, frame.y_axis, frame.normal, frame.origin].map(vec_components);
    let z0 = p[0].pos.z;
    let mut result = ExtremumBounds {
        min_lo: [0.; 3],
        min_hi: [0.; 3],
        max_lo: [0.; 3],
        max_hi: [0.; 3],
    };
    for j in 0..3 {
        let (lo, hi) = angular(quarters, angle, xx[j], yy[j]);
        let controls = |g: Iv, sign: f64| {
            p.iter()
                .map(|q| {
                    let r = Iv::exact(q.pos.x).minus(Iv::exact(o.x));
                    let z = Iv::exact(q.pos.z).minus(Iv::exact(z0));
                    let w = Iv::exact(q.weight);
                    [
                        r.times(g).plus(z.scale(zz[j])).scale(sign).times(w),
                        Iv::exact(0.),
                        Iv::exact(0.),
                        w,
                    ]
                })
                .collect()
        };
        let offset = Iv::exact(xx[j])
            .scale(o.x)
            .plus(Iv::exact(yy[j]).scale(o.y))
            .plus(Iv::exact(zz[j]).scale(z0))
            .plus(Iv::exact(tt[j]));
        let lo = minimum(controls(lo, 1.), budget * 0.5)?.plus(offset);
        let hi = neg(minimum(controls(hi, -1.), budget * 0.5)?).plus(offset);
        let width = |x: Iv| (x.hi - x.lo).next_up();
        if !width(lo).is_finite()
            || !width(hi).is_finite()
            || width(lo) > budget
            || width(hi) > budget
        {
            return Err(unsupported(
                OP,
                "world revolution extrema not representable within requested precision",
            ));
        }
        result.min_lo[j] = lo.lo;
        result.min_hi[j] = lo.hi;
        result.max_lo[j] = hi.lo;
        result.max_hi[j] = hi.hi;
    }
    Ok(result)
}

#[cfg(test)]
#[path = "revolution_bounds_tests.rs"]
mod tests;
