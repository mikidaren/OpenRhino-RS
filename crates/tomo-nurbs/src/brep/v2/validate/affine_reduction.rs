//! Exact validation subproof; extracted without geometric changes.
use super::*;

/// Convert only a mathematically affine spline parameterization into its
/// exact affine trace. Merely collinear controls (wrong parameter spacing)
/// or merely equal end points do not authorize this representation.
fn affine_fraction(knots: &[f64], n: usize, p: usize, domain: ParameterRange) -> Check<Vec<f64>> {
    crate::basis::validate_knots(n, p, knots)?;
    let lo = knots[p];
    let hi = knots[n];
    if p == 0
        || !range(domain)
        || domain.min < lo
        || domain.max > hi
        || !(hi - lo).is_finite()
        || knots[..=p].iter().any(|x| *x != lo)
        || knots[n..].iter().any(|x| *x != hi)
        || knots[p + 1..n].windows(p + 1).any(|k| k[0] == k[p])
    {
        return Err(unsupported("invalid or non-affine clamped spline domain"));
    }
    Ok((0..n)
        .map(|i| {
            knots[i + 1..=i + p]
                .iter()
                .map(|&x| (x - lo) / (hi - lo))
                .sum::<f64>()
                / p as f64
        })
        .collect())
}
pub(super) fn affine_uv(q: &PCurve2D) -> Check<Option<PCurve2D>> {
    let PCurve2D::NurbsCurve {
        degree,
        knots,
        control_points: cp,
        domain,
    } = q
    else {
        return Ok(None);
    };
    let g = affine_fraction(knots, cp.len(), *degree, *domain)?;
    let (lo, hi) = (knots[*degree], knots[cp.len()]);
    let (a, b) = (cp[0], cp[cp.len() - 1]);
    let at = |u: f64| {
        [
            a.position[0] + (b.position[0] - a.position[0]) * u,
            a.position[1] + (b.position[1] - a.position[1]) * u,
        ]
    };
    if !(1e-250..=1e250).contains(&a.weight)
        || !cp.iter().zip(g).all(|(v, f)| {
            v.weight == a.weight
                && v.position
                    .iter()
                    .all(|x| x.is_finite() && (x * v.weight).is_finite())
                && v.position == at(f)
        })
    {
        return Err(unsupported(
            "general rational UV trim requires interval and region proof",
        ));
    }
    Ok(Some(PCurve2D::Line {
        start: at((domain.min - lo) / (hi - lo)),
        end: at((domain.max - lo) / (hi - lo)),
        domain: *domain,
    }))
}
pub(super) fn affine_3d(e: &Edge) -> Check<Option<Curve3D>> {
    let Curve3D::NurbsCurve { curve: c } = &e.curve else {
        return Ok(None);
    };
    c.validate()?;
    let cp = &c.control_points;
    let (lo, hi) = c.domain();
    let g = affine_fraction(&c.knots, cp.len(), c.degree, e.domain)?;
    let (a, b) = (cp[0], cp[cp.len() - 1]);
    if c.closed
        || !(1e-250..=1e250).contains(&a.weight)
        || cp.iter().any(|p| !finite(p.pos * p.weight))
        || !cp
            .iter()
            .zip(g)
            .all(|(v, u)| v.weight == a.weight && a.pos.lerp(b.pos, u) == v.pos)
    {
        return Err(unsupported(
            "NURBS edge is not an affine parameterized line",
        ));
    }
    Ok(Some(Curve3D::Line {
        start: a.pos.lerp(b.pos, (e.domain.min - lo) / (hi - lo)),
        end: a.pos.lerp(b.pos, (e.domain.max - lo) / (hi - lo)),
    }))
}
