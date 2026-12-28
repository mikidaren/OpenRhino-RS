//! Refine the two exterior knots without sampling or changing the active
//! spline domain. Rendering and open-span extraction may use a clamped
//! working copy of a periodic curve without editing its authored basis.

use super::BrepV2Error;
use crate::{ControlPoint, NurbsCurve};
pub(super) fn clamp_curve_ends(c: &NurbsCurve) -> Result<NurbsCurve, BrepV2Error> {
    let mut result = c.clone();
    clamp_start(&mut result);
    let reverse = |c: &mut NurbsCurve| {
        c.control_points.reverse();
        c.knots.reverse();
        for k in &mut c.knots {
            *k = -*k;
        }
    };
    reverse(&mut result);
    clamp_start(&mut result);
    reverse(&mut result);
    result.validate()?;
    Ok(result)
}

fn clamp_start(c: &mut NurbsCurve) {
    let p = c.degree;
    let u = c.knots[p];
    let mut k = c.knots.partition_point(|&v| v <= u) - 1;
    let multiplicity = k + 1 - c.knots.partition_point(|&v| v < u);
    for count in multiplicity..p {
        let first = k - p + 1;
        let seam = k - count;
        let inserted = (first..=seam)
            .map(|i| {
                let alpha = (u - c.knots[i]) / (c.knots[i + p] - c.knots[i]);
                let (a, b) = (c.control_points[i - 1], c.control_points[i]);
                let w0 = (1.0 - alpha) * a.weight;
                let w1 = alpha * b.weight;
                let weight = w0 + w1;
                let (anchor, other, ratio) = if w0 >= w1 {
                    (a.pos, b.pos, w1 / weight)
                } else {
                    (b.pos, a.pos, w0 / weight)
                };
                ControlPoint::new(anchor + (other - anchor) * ratio, weight)
            })
            .collect::<Vec<_>>();
        c.control_points.splice(first..seam, inserted);
        c.knots.insert(k + 1, u);
        k += 1;
    }
    let outside = k - p;
    c.knots[outside] = u;
    c.knots.drain(..outside);
    c.control_points.drain(..outside);
}
