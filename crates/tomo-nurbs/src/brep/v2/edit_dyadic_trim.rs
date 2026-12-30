//! Exact affine line domains for a dyadic clip whose Cartesian corner
//! needs more than 53 bits. The topological position/UV records are the
//! floating evaluation, while the 3D master and trim carry the actual point.
use super::*;
use crate::brep::v2::projection::Dyadic as D;

pub(super) type Point = [D; 3];

pub(super) fn point(p: Vec3) -> R<Point> {
    Ok([D::from_f64(p.x)?, D::from_f64(p.y)?, D::from_f64(p.z)?])
}

pub(super) fn cartesian(p: Point) -> R<Vec3> {
    Ok(Vec3::new(p[0].to_f64()?, p[1].to_f64()?, p[2].to_f64()?))
}

fn power_of_two(e: i32) -> R<D> {
    let bits = match e {
        -1074..=-1023 => 1_u64 << (e + 1074),
        -1022..=1023 => ((e + 1023) as u64) << 52,
        _ => return Err(unstable(SPLIT, "affine line exponent exceeds its carrier")),
    };
    D::from_f64(f64::from_bits(bits))
}

pub(super) fn rounded_position(p: Point) -> R<Vec3> {
    let round = |x: D| -> R<f64> {
        // Conversion of the integer significand is round-to-nearest/even.
        // The exact power-of-two rescaling does not round again. The clipper
        // requires its Cartesian cache to be in the bounded normal range.
        D::from_f64(x.significand as f64)?
            .mul(power_of_two(x.exponent())?)?
            .to_f64()
    };
    let q = Vec3::new(round(p[0])?, round(p[1])?, round(p[2])?);
    if !bounded_dyadic(q) {
        return Err(unstable(SPLIT, "dyadic vertex lies outside the local range"));
    }
    Ok(q)
}

pub(super) fn on_plane(p: Point, cut: Plane) -> R<bool> {
    let o = point(cut.origin)?;
    let n = point(cut.normal)?;
    let residual = (0..3).try_fold(D::ZERO, |q, k| {
        q.add(p[k].sub(o[k])?.mul(n[k])?)
    })?;
    Ok(residual.significand == 0)
}

fn lift(p: Point, dir: Point, t: D) -> R<Point> {
    let at = |i: usize| p[i].add(dir[i].mul(t)?);
    Ok([at(0)?, at(1)?, at(2)?])
}

fn delta(a: Point, z: Point) -> R<Point> {
    Ok([z[0].sub(a[0])?, z[1].sub(a[1])?, z[2].sub(a[2])?])
}

pub(super) fn line_at(start: Vec3, end: Vec3, u: f64) -> R<Point> {
    let [p, q] = [point(start)?, point(end)?];
    lift(p, delta(p, q)?, D::from_f64(u)?)
}

fn highest_bit(x: D) -> i32 {
    x.exponent() + (127 - x.significand.unsigned_abs().leading_zeros() as i32)
}

/// Store an exact directed segment, not the line between rounded endpoint
/// caches. Choosing two binary64 witnesses on the same infinite line and
/// a binary64 parameter for each true endpoint is sufficient; their
/// products and sums need not be individually representable in binary64.
pub(super) fn line(a: Point, z: Point) -> R<(Vec3, Vec3, ParameterRange)> {
    let (p, q, reverse) = if cartesian(a).is_ok() {
        (a, z, false)
    } else if cartesian(z).is_ok() {
        (z, a, true)
    } else {
        return Err(unstable(SPLIT, "dyadic trim has no Cartesian line anchor"));
    };
    let d = delta(p, q)?;
    let pivot = *d.iter()
        .filter(|x| x.significand != 0)
        .max_by_key(|&&x| highest_bit(x))
        .ok_or_else(|| unstable(SPLIT, "dyadic trim has coincident endpoints"))?;
    let length = if pivot.significand > 0 {
        pivot
    } else {
        D::ZERO.sub(pivot)?
    };
    let dir = [
        d[0].div_exact(length)?,
        d[1].div_exact(length)?,
        d[2].div_exact(length)?,
    ];
    let center = highest_bit(length);
    let try_basis = |u: D, v: D| -> R<_> {
        let (u, v) = if reverse { (v, u) } else { (u, v) };
        let [start, end] = [cartesian(lift(p, dir, u)?)?, cartesian(lift(p, dir, v)?)?];
        let span = v.sub(u)?;
        let at = |x: D| x.sub(u)?.div_exact(span)?.to_f64();
        let [min, max] = if reverse {
            [at(length)?, at(D::ZERO)?]
        } else {
            [at(D::ZERO)?, at(length)?]
        };
        // Proof over the persisted fields, not the unrounded intermediate
        // line. This catches orientation mistakes as well as lost bits.
        for (u, target) in [(min, a), (max, z)] {
            if delta(target, line_at(start, end, u)?)?.iter().any(|d| d.significand != 0) {
                return Err(unstable(SPLIT, "dyadic line trim changes its exact endpoint"));
            }
        }
        Ok((start, end, ParameterRange { min, max }))
    };
    // Prefer a witness span near the geometric length; then consider
    // neighboring binary64 binades. Each probe is an exact identity test,
    // not a search for a line close enough to the requested intersection.
    for offset in 0..=53 {
        for e in [center - offset, center + offset] {
            let (Ok(s), Ok(half), Ok(twice)) =
                (power_of_two(e), power_of_two(e - 1), power_of_two(e + 1))
            else { continue; };
            for (u, v) in [
                (D::ZERO, s),
                (s, twice),
                (s, s.add(half)?),
                (half, s),
                (D::ZERO.sub(s)?, D::ZERO),
            ] {
                if let Ok(line) = try_basis(u, v) {
                    return Ok(line);
                }
            }
        }
    }
    Err(unstable(SPLIT, "no exact affine line carrier for the dyadic trim"))
}
