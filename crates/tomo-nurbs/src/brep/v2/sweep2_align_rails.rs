//! Common clamped rail bases without a fit or changed station parameter.
//! Boehm refinement and single-span Bézier elevation are performed in
//! homogeneous coordinates, materializing only exact native control records.
use crate::{brep::v2::projection::Dyadic as D, ControlPoint, NurbsCurve};
use tomo_geom::Vec3;

fn blend(
    left: ControlPoint,
    right: ControlPoint,
    l: D,
    r: D,
    denominator: D,
) -> Option<ControlPoint> {
    let l = l.mul(D::from_f64(left.weight).ok()?).ok()?;
    let r = r.mul(D::from_f64(right.weight).ok()?).ok()?;
    let w = l.add(r).ok()?;
    // Cancel the common affine denominator before dehomogenizing. A 1/3
    // combination is allowed whenever its actual output records are dyadic.
    let x = |a, b| {
        l.mul(D::from_f64(a).ok()?)
            .ok()?
            .add(r.mul(D::from_f64(b).ok()?).ok()?)
            .ok()?
            .div_exact(w)
            .ok()?
            .to_f64()
            .ok()
    };
    Some(ControlPoint::new(
        Vec3::new(
            x(left.pos.x, right.pos.x)?,
            x(left.pos.y, right.pos.y)?,
            x(left.pos.z, right.pos.z)?,
        ),
        w.div_exact(denominator).ok()?.to_f64().ok()?,
    ))
}

fn elevate(mut c: NurbsCurve, target: usize) -> Option<NurbsCurve> {
    if c.degree == target {
        return Some(c);
    }
    if c.control_points.len() != c.degree + 1 {
        return None;
    }
    let (lo, hi) = c.domain();
    while c.degree < target {
        let q = c.degree + 1;
        let denominator = D::from_f64(q as f64).ok()?;
        let mut points = vec![c.control_points[0]];
        for i in 1..q {
            points.push(blend(
                c.control_points[i - 1],
                c.control_points[i],
                D::from_f64(i as f64).ok()?,
                D::from_f64((q - i) as f64).ok()?,
                denominator,
            )?);
        }
        points.push(*c.control_points.last()?);
        let knots = [vec![lo; q + 1], vec![hi; q + 1]].concat();
        c = NurbsCurve::new(q, knots, points, false).ok()?;
    }
    Some(c)
}

fn insert(c: &mut NurbsCurve, knot: f64, multiplicity: usize) -> Option<()> {
    let p = c.degree;
    let k = c.knots.iter().rposition(|&u| u <= knot)?;
    let lower = k.checked_sub(p)?;
    let upper = k.checked_sub(multiplicity)?;
    let value = D::from_f64(knot).ok()?;
    let points = &c.control_points;
    let mut refined = points[..=lower].to_vec();
    for i in lower + 1..=upper {
        let a = D::from_f64(c.knots[i]).ok()?;
        let b = D::from_f64(c.knots[i + p]).ok()?;
        refined.push(blend(
            points[i - 1],
            points[i],
            b.sub(value).ok()?,
            value.sub(a).ok()?,
            b.sub(a).ok()?,
        )?);
    }
    refined.extend_from_slice(&points[upper..]);
    let mut knots = c.knots.clone();
    knots.insert(k + 1, knot);
    *c = NurbsCurve::new(p, knots, refined, false).ok()?;
    Some(())
}

/// Inputs have passed the native open, clamped rail checks. An exact common
/// basis must still have equal resulting rail weights to define the intended
/// affine ruling between equal-parameter stations.
pub(super) fn align(a: &NurbsCurve, b: &NurbsCurve) -> Option<(NurbsCurve, NurbsCurve)> {
    let (lo, hi) = a.domain();
    if (lo, hi) != b.domain() {
        return None;
    }
    let degree = a.degree.max(b.degree);
    let mut a = elevate(a.clone(), degree)?;
    let mut b = elevate(b.clone(), degree)?;
    let mut union = a
        .knots
        .iter()
        .chain(&b.knots)
        .copied()
        .filter(|&k| lo < k && k < hi)
        .collect::<Vec<_>>();
    union.sort_by(f64::total_cmp);
    union.dedup();
    for knot in union {
        let m = a.knots.iter().filter(|&&k| k == knot).count();
        let n = b.knots.iter().filter(|&&k| k == knot).count();
        for mult in m..n {
            insert(&mut a, knot, mult)?;
        }
        for mult in n..m {
            insert(&mut b, knot, mult)?;
        }
    }
    Some((a, b))
}
