//! Explicit side picks, independent of metric offset distance.
use super::{session_pick_types::PickCapV2, KernelOffsetCornerV2, Result};
use crate::brep::v2::{
    curve_2d::{
        offset_extensions::{offset_both_sides_2d, offset_chain_2d},
        Curve2D, CurveSense2D,
    },
    BrepV2Error,
};
use std::f64::consts::TAU;
fn invalid(reason: &str) -> BrepV2Error {
    BrepV2Error::InvalidParameter {
        field: "offset pick",
        reason: reason.into(),
    }
}
fn unsupported(reason: &str) -> BrepV2Error {
    BrepV2Error::UnsupportedGeometry {
        operation: "offset_by_side",
        reason: reason.into(),
    }
}
use crate::brep::v2::projection::Dyadic as D;
use std::f64::consts::{FRAC_PI_2 as Q, PI};

fn diff(a: [f64; 2], b: [f64; 2]) -> Result<[D; 2]> {
    Ok([
        D::from_f64(a[0])?.sub(D::from_f64(b[0])?)?,
        D::from_f64(a[1])?.sub(D::from_f64(b[1])?)?,
    ])
}
fn dot(a: [D; 2], b: [D; 2]) -> Result<D> {
    Ok(a[0].mul(b[0])?.add(a[1].mul(b[1])?)?)
}
fn cross(a: [D; 2], b: [D; 2]) -> Result<D> {
    Ok(a[0].mul(b[1])?.sub(a[1].mul(b[0])?)?)
}
fn sign(c: Curve2D, p: [f64; 2]) -> Result<i128> {
    let (center, radius, sense, interval) = match c {
        Curve2D::Circle {
            center,
            radius,
            sense,
        } => (center, radius, sense, None),
        Curve2D::Arc {
            center,
            radius,
            sense,
            min,
            max,
        } => (center, radius, sense, Some((min, max))),
        _ => return Err(unsupported("expected circular support").into()),
    };
    let q = diff(p, center)?;
    let rr = dot(q, q)?;
    if rr.significand == 0 {
        return Err(unsupported("circular side pick is at center").into());
    }
    if let Some((lo, hi)) = interval {
        // Strict radial-foot inclusion in cardinal sectors, no atan2 rounding.
        let phases = [0., Q, PI, 3. * Q, TAU];
        let l = phases
            .iter()
            .position(|&v| v == lo)
            .ok_or_else(|| unsupported("arc side pick needs cardinal phases"))?;
        let h = phases
            .iter()
            .position(|&v| v == hi)
            .ok_or_else(|| unsupported("arc side pick needs cardinal phases"))?;
        let (x, y) = (q[0].significand.signum(), q[1].significand.signum());
        let (a, b) = match (x, y) {
            (1, 1) => (0, 1),
            (-1, 1) => (1, 2),
            (-1, -1) => (2, 3),
            (1, -1) => (3, 4),
            (0, 1) => (1, 1),
            (-1, 0) => (2, 2),
            (0, -1) => (3, 3),
            (1, 0) => (0, 0),
            _ => return Err(unsupported("invalid side direction").into()),
        };
        if a == b {
            if !(l < a && a < h) {
                return Err(
                    unsupported("arc side pick reaches endpoint or outside interval").into(),
                );
            }
        } else if !(l <= a && b <= h) {
            return Err(unsupported("arc side pick outside interval").into());
        }
    }
    let r = D::from_f64(radius)?;
    let s = r.mul(r)?.sub(rr)?.significand.signum();
    if s == 0 {
        return Err(unsupported("side pick lies on source").into());
    }
    Ok(if sense == CurveSense2D::Forward {
        s
    } else {
        -s
    })
}
fn line_side(curves: &[Curve2D], p: [f64; 2]) -> Result<i128> {
    let mut best: Option<(D, D, i128, bool)> = None;
    let mut tied = false;
    for c in curves {
        let Curve2D::Line { start, end } = *c else {
            return Err(unsupported("mixed offset support side selection").into());
        };
        let u = diff(end, start)?;
        let q = diff(p, start)?;
        let den = dot(u, u)?;
        let t = dot(q, u)?;
        if den.significand <= 0 {
            return Err(invalid("collapsed source line").into());
        }
        let side = cross(u, q)?;
        let (n, d, interior) = if t.significand <= 0 {
            (dot(q, q)?, D::from_f64(1.)?, false)
        } else if t.sub(den)?.significand >= 0 {
            let z = diff(p, end)?;
            (dot(z, z)?, D::from_f64(1.)?, false)
        } else {
            (side.mul(side)?, den, true)
        };
        let candidate = (n, d, side.significand.signum(), interior);
        match best {
            None => best = Some(candidate),
            Some((bn, bd, _, _)) => match n.mul(bd)?.sub(bn.mul(d)?)?.significand.signum() {
                -1 => {
                    best = Some(candidate);
                    tied = false
                }
                0 => tied = true,
                _ => {}
            },
        }
    }
    let (_, _, s, interior) = best.ok_or_else(|| invalid("empty offset chain"))?;
    if tied || !interior || s == 0 {
        return Err(unsupported("side pick is tied, at a corner, or on source").into());
    }
    Ok(s)
}
fn endpoint(c: Curve2D) -> Result<[[f64; 2]; 2]> {
    match c {
        Curve2D::Line { start, end } => Ok([start, end]),
        _ => Err(unsupported("cap requires line rails").into()),
    }
}
fn semicircle(
    center: [f64; 2],
    start: [f64; 2],
    end: [f64; 2],
    radius: f64,
) -> Result<Vec<Curve2D>> {
    let dir = diff(start, center)?;
    let r = D::from_f64(radius)?;
    let dirs = [[radius, 0.], [0., radius], [-radius, 0.], [0., -radius]];
    let mut index = None;
    for (i, v) in dirs.iter().enumerate() {
        if dir[0].sub(D::from_f64(v[0])?)?.significand == 0
            && dir[1].sub(D::from_f64(v[1])?)?.significand == 0
        {
            index = Some(i);
        }
    }
    let i = index.ok_or_else(|| unsupported("round cap requires cardinal exact line rail"))?;
    let e = diff(end, center)?;
    if e[0].add(dir[0])?.significand != 0
        || e[1].add(dir[1])?.significand != 0
        || r.significand <= 0
    {
        return Err(unsupported("cap ends are not antipodal").into());
    }
    let a = [0., Q, PI, 3. * Q, TAU];
    Ok((0..2)
        .map(|k| {
            let j = (i + 3 - k) % 4;
            Curve2D::Arc {
                center,
                radius,
                min: a[j],
                max: a[j + 1],
                sense: CurveSense2D::Reversed,
            }
        })
        .collect())
}
pub(super) fn offset_by_side(
    curves: &[Curve2D],
    closed: bool,
    pick: [f64; 2],
    distance: f64,
    corner: KernelOffsetCornerV2,
    both_sides: bool,
    cap: PickCapV2,
) -> Result<Vec<Curve2D>> {
    if !distance.is_finite() || distance <= 0. || pick.iter().any(|x| !x.is_finite()) {
        return Err(invalid("positive finite distance and finite pick required").into());
    }
    if curves.is_empty() || curves.len() > 128 {
        return Err(invalid("bounded nonempty chain required").into());
    }
    let s = if curves.len() == 1 && !matches!(curves[0], Curve2D::Line { .. }) {
        sign(curves[0], pick)?
    } else {
        line_side(curves, pick)?
    };
    if !both_sides {
        if !matches!(cap, PickCapV2::None) {
            return Err(invalid("cap requires both sides").into());
        }
        return Ok(offset_chain_2d(
            curves,
            closed,
            distance * s as f64,
            corner.into(),
        )?);
    }
    let [mut left, right] = offset_both_sides_2d(curves, closed, distance, corner.into())?;
    if matches!(cap, PickCapV2::None) {
        left.extend(right);
        return Ok(left);
    }
    if closed {
        return Err(invalid("closed offsets cannot be capped").into());
    }
    // Single finite line has certified disjoint parallel rails and endpoint caps.
    // General chain caps need a global boundary-intersection certificate.
    let [source] = curves else {
        return Err(unsupported("multi-rail cap separation is not certified").into());
    };
    let [a, b] = endpoint(*source)?;
    let [ls, le] = endpoint(left[0])?;
    let [rs, re] = endpoint(right[0])?;
    if matches!(cap, PickCapV2::Flat) {
        left.push(Curve2D::Line { start: le, end: re });
        left.push(right[0].reversed());
        left.push(Curve2D::Line { start: rs, end: ls });
    } else {
        left.extend(semicircle(b, le, re, distance)?);
        left.push(right[0].reversed());
        left.extend(semicircle(a, rs, ls, distance)?);
    }
    crate::brep::v2::curve_2d::join_curves_2d(&left, true)?;
    Ok(left)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn side_and_caps() {
        let c = [Curve2D::Line {
            start: [0., 0.],
            end: [8., 0.],
        }];
        let k = KernelOffsetCornerV2::Sharp;
        assert_eq!(
            offset_by_side(&c, false, [4., -2.], 1., k.clone(), false, PickCapV2::None).unwrap(),
            vec![Curve2D::Line {
                start: [0., -1.],
                end: [8., -1.]
            }]
        );
        assert_eq!(
            offset_by_side(&c, false, [4., 2.], 1., k.clone(), true, PickCapV2::Flat)
                .unwrap()
                .len(),
            4
        );
        let r = offset_by_side(&c, false, [4., 2.], 1., k.clone(), true, PickCapV2::Round).unwrap();
        assert_eq!(r.len(), 6);
        assert_eq!(
            r.iter()
                .filter(|x| matches!(x,Curve2D::Arc{radius,..} if *radius==1.))
                .count(),
            4
        );
        assert!(offset_by_side(&c, false, [8., 2.], 1., k, false, PickCapV2::None).is_err());
    }
}
