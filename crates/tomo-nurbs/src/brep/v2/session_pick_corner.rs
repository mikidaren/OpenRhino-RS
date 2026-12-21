//! Exact picked-side line-line corners in world coordinates. No chart
//! normalization, tolerance snapping, sampled arc, or implicit extension.
use super::{checked_import_curve, session_pick_types::PickCornerKindV2, Result};
use crate::brep::v2::{projection::Dyadic as D, BrepV2Error, Curve3D, ParameterRange};
use crate::{ControlPoint, NurbsCurve};
use tomo_geom::{Plane, Vec3};

type P = [D; 3];
const OP: &str = "picked line corner";
fn bad(reason: &str) -> BrepV2Error {
    BrepV2Error::UnsupportedDegeneracy {
        operation: OP,
        reason: reason.into(),
    }
}
fn d(x: f64) -> Result<D> {
    Ok(D::from_f64(x)?)
}
fn point(v: Vec3) -> Result<P> {
    Ok([d(v.x)?, d(v.y)?, d(v.z)?])
}
fn vec(p: P) -> Result<Vec3> {
    Ok(Vec3::new(p[0].to_f64()?, p[1].to_f64()?, p[2].to_f64()?))
}
fn sub(a: P, b: P) -> Result<P> {
    Ok([a[0].sub(b[0])?, a[1].sub(b[1])?, a[2].sub(b[2])?])
}
fn add(a: P, b: P) -> Result<P> {
    Ok([a[0].add(b[0])?, a[1].add(b[1])?, a[2].add(b[2])?])
}
fn dot(a: P, b: P) -> Result<D> {
    Ok(a[0].mul(b[0])?.add(a[1].mul(b[1])?)?.add(a[2].mul(b[2])?)?)
}
fn cross(a: P, b: P) -> Result<P> {
    Ok([
        a[1].mul(b[2])?.sub(a[2].mul(b[1])?)?,
        a[2].mul(b[0])?.sub(a[0].mul(b[2])?)?,
        a[0].mul(b[1])?.sub(a[1].mul(b[0])?)?,
    ])
}
fn zero(v: P) -> bool {
    v.iter().all(|v| v.significand == 0)
}
fn scaled(a: P, num: D, den: D) -> Result<P> {
    Ok([
        a[0].mul(num)?.div_exact(den)?,
        a[1].mul(num)?.div_exact(den)?,
        a[2].mul(num)?.div_exact(den)?,
    ])
}
fn length(v: P) -> Result<D> {
    let n = dot(v, v)?;
    if n.significand <= 0 {
        return Err(bad("collapsed support").into());
    }
    Ok(n.sqrt_exact()?)
}
fn positive(x: f64) -> Result<D> {
    if !x.is_finite() || x <= 0. {
        return Err(bad("positive finite radius or setback required").into());
    }
    d(x)
}
fn on_segment(p: P, a: P, b: P) -> Result<bool> {
    let u = sub(b, a)?;
    let v = sub(p, a)?;
    Ok(!zero(u)
        && zero(cross(u, v)?)
        && dot(u, v)?.significand >= 0
        && dot(u, sub(b, p)?)?.significand >= 0)
}
fn line(c: &Curve3D) -> Result<(P, P)> {
    let Curve3D::Line { start, end } = c else {
        return Err(bad("requires native straight line sources").into());
    };
    checked_import_curve(c)?;
    Ok((point(*start)?, point(*end)?))
}
fn intersection(a: P, b: P, c: P, e: P) -> Result<P> {
    let u = sub(b, a)?;
    let v = sub(e, c)?;
    let n = cross(u, v)?;
    let k = n
        .iter()
        .position(|x| x.significand != 0)
        .ok_or_else(|| bad("parallel or coincident supports"))?;
    let num = cross(sub(c, a)?, v)?[k];
    let p = add(a, scaled(u, num, n[k])?)?;
    if !zero(cross(sub(p, c)?, v)?) || !zero(cross(sub(p, a)?, u)?) {
        return Err(bad("skew supports do not intersect").into());
    }
    // The intersection is authoritative only if exactly representable.
    vec(p)?;
    Ok(p)
}
fn retained(a: P, b: P, p: P, pick: P) -> Result<(P, bool)> {
    if !on_segment(pick, a, b)? {
        return Err(bad("pick is not on its finite source line").into());
    }
    let ray = sub(pick, p)?;
    if zero(ray) {
        return Err(bad("pick at support intersection is ambiguous").into());
    }
    let x = dot(sub(a, p)?, ray)?;
    let y = dot(sub(b, p)?, ray)?;
    let first = x.sub(y)?.significand > 0;
    if (if first { x } else { y }).significand <= 0 {
        return Err(bad("no retained endpoint on picked side").into());
    }
    Ok((if first { a } else { b }, first))
}
fn check_tangent(p: P, far: P, t: P, a: P, b: P, extend: bool) -> Result<()> {
    let ray = sub(far, p)?;
    if dot(sub(t, p)?, ray)?.significand <= 0
        || dot(sub(far, t)?, ray)?.significand <= 0
        || !zero(cross(ray, sub(t, p)?)?)
    {
        return Err(bad("setback consumes or reverses retained side").into());
    }
    if !extend && !on_segment(t, a, b)? {
        return Err(bad("tangent endpoint requires explicit extension").into());
    }
    // With extension, far still equals an original endpoint; the only added
    // interval is along the same support toward the intersection.
    vec(t)?;
    Ok(())
}
fn native_line(a: P, b: P) -> Result<Curve3D> {
    let c = Curve3D::Line {
        start: vec(a)?,
        end: vec(b)?,
    };
    checked_import_curve(&c)?;
    Ok(c)
}
fn nurbs(poles: &[(P, f64)], degree: usize, knots: Vec<f64>) -> Result<Curve3D> {
    let cp = poles
        .iter()
        .map(|(p, w)| Ok(ControlPoint::new(vec(*p)?, *w)))
        .collect::<Result<Vec<_>>>()?;
    let c = Curve3D::NurbsCurve {
        curve: NurbsCurve::new(degree, knots, cp, false).map_err(BrepV2Error::from)?,
    };
    checked_import_curve(&c)?;
    Ok(c)
}
fn midpoint(a: P, b: P) -> Result<P> {
    let two = d(2.)?;
    scaled(add(a, b)?, d(1.)?, two)
}
/// Certify the full rational conic coefficient identity in power basis.
fn verify_circle(t0: P, p: P, t1: P, c: P, r2: D, w0: D, w2: D) -> Result<()> {
    let two = d(2.)?;
    let weights = [w0, w0, w2];
    let power = |h: [D; 3]| -> Result<[D; 3]> {
        Ok([
            h[0],
            h[1].sub(h[0])?.mul(two)?,
            h[0].sub(h[1].mul(two)?)?.add(h[2])?,
        ])
    };
    let w = power(weights)?;
    let q = [sub(t0, c)?, sub(p, c)?, sub(t1, c)?];
    let mut h = [[D::ZERO; 3]; 3];
    for j in 0..3 {
        h[j] = power([q[0][j].mul(w0)?, q[1][j].mul(w0)?, q[2][j].mul(w2)?])?;
    }
    for k in 0..=4 {
        let mut sum = D::ZERO;
        for i in 0..3 {
            if k < i || k - i >= 3 {
                continue;
            }
            let j = k - i;
            for component in &h {
                sum = sum.add(component[i].mul(component[j])?)?;
            }
            sum = sum.sub(r2.mul(w[i].mul(w[j])?)?)?;
        }
        if sum.significand != 0 {
            return Err(bad("rational circle coefficient certificate failed").into());
        }
    }
    Ok(())
}
fn cardinal(v: Vec3) -> bool {
    let a = [v.x, v.y, v.z];
    a.iter().filter(|x| x.abs() == 1.).count() == 1 && a.iter().all(|x| *x == 0. || x.abs() == 1.)
}
fn connector(t0: P, p: P, t1: P, c: P, r: D, w0: D, w2: D) -> Result<Curve3D> {
    // Preserve the primary analytic arc type for exact cardinal quarter turns.
    if dot(sub(t0, c)?, sub(t1, c)?)?.significand == 0 {
        let x = scaled(sub(t0, c)?, d(1.)?, r).and_then(vec);
        let y = scaled(sub(t1, c)?, d(1.)?, r).and_then(vec);
        if let (Ok(x), Ok(y)) = (x, y) {
            if cardinal(x) && cardinal(y) {
                let arc = Curve3D::Arc {
                    frame: Plane {
                        origin: vec(c)?,
                        x_axis: x,
                        y_axis: y,
                        normal: x.cross(y),
                    },
                    radius: r.to_f64()?,
                    angles: ParameterRange {
                        min: 0.,
                        max: std::f64::consts::FRAC_PI_2,
                    },
                };
                checked_import_curve(&arc)?;
                return Ok(arc);
            }
        }
    }
    nurbs(
        &[(t0, w0.to_f64()?), (p, w0.to_f64()?), (t1, w2.to_f64()?)],
        2,
        vec![0., 0., 0., 1., 1., 1.],
    )
}

pub(super) fn pick_corner(
    a: &Curve3D,
    b: &Curve3D,
    pick_a: Vec3,
    pick_b: Vec3,
    kind: &PickCornerKindV2,
    extend: bool,
    join: bool,
) -> Result<(Curve3D, Curve3D, Curve3D)> {
    let (a0, a1) = line(a)?;
    let (b0, b1) = line(b)?;
    let p = intersection(a0, a1, b0, b1)?;
    let (far_a, first_a) = retained(a0, a1, p, point(pick_a)?)?;
    let (far_b, first_b) = retained(b0, b1, p, point(pick_b)?)?;
    let aa = sub(far_a, p)?;
    let bb = sub(far_b, p)?;
    let la = length(aa)?;
    let lb = length(bb)?;
    let (ta, tb, third) = match kind {
        PickCornerKindV2::Chamfer {
            distance_a,
            distance_b,
        } => {
            let t0 = add(p, scaled(aa, positive(*distance_a)?, la)?)?;
            let t1 = add(p, scaled(bb, positive(*distance_b)?, lb)?)?;
            let out = if join {
                nurbs(
                    &[(far_a, 1.), (t0, 1.), (t1, 1.), (far_b, 1.)],
                    1,
                    vec![0., 0., 1., 2., 3., 3.],
                )?
            } else {
                native_line(t0, t1)?
            };
            (t0, t1, out)
        }
        PickCornerKindV2::Fillet { radius } => {
            let r = positive(*radius)?;
            let r2 = r.mul(r)?;
            let n = cross(aa, bb)?;
            let k = length(n)?;
            let num = r.mul(la.mul(lb)?.add(dot(aa, bb)?)?)?;
            if num.significand <= 0 {
                return Err(bad("invalid picked ray angle").into());
            }
            let t0 = add(p, scaled(aa, num, k.mul(la)?)?)?;
            let t1 = add(p, scaled(bb, num, k.mul(lb)?)?)?;
            let c = add(t0, scaled(cross(n, aa)?, r, k.mul(la)?)?)?;
            let u = sub(t0, c)?;
            let v = sub(t1, c)?;
            if dot(u, u)?.sub(r2)?.significand != 0
                || dot(v, v)?.sub(r2)?.significand != 0
                || dot(u, aa)?.significand != 0
                || dot(v, bb)?.significand != 0
            {
                return Err(bad("circle radius or tangent identity failed").into());
            }
            let w0 = r2.add(dot(u, v)?)?;
            let w2 = r2.mul(d(2.)?)?;
            if w0.significand <= 0 {
                return Err(bad("nonpositive circular weights").into());
            }
            // Euclidean controls and the actual serialized weights are checked for
            // exact binary64 representation before publication.
            verify_circle(t0, p, t1, c, r2, w0, w2)?;
            let out = if join {
                let w = w0.to_f64()?;
                let z = w2.to_f64()?;
                nurbs(
                    &[
                        (far_a, w),
                        (midpoint(far_a, t0)?, w),
                        (t0, w),
                        (p, w),
                        (t1, z),
                        (midpoint(t1, far_b)?, z),
                        (far_b, z),
                    ],
                    2,
                    vec![0., 0., 0., 1., 1., 2., 2., 3., 3., 3.],
                )?
            } else {
                connector(t0, p, t1, c, r, w0, w2)?
            };
            (t0, t1, out)
        }
    };
    check_tangent(p, far_a, ta, a0, a1, extend)?;
    check_tangent(p, far_b, tb, b0, b1, extend)?;
    let ra = if first_a {
        native_line(far_a, ta)?
    } else {
        native_line(ta, far_a)?
    };
    let rb = if first_b {
        native_line(far_b, tb)?
    } else {
        native_line(tb, far_b)?
    };
    Ok((ra, rb, third))
}

#[cfg(test)]
#[path = "session_pick_corner_tests.rs"]
mod tests;
