//! Relocate the start of a closed curve, without fitting or sampling its shape.
use super::{
    finite3, invalid, len3, validated_nurbs, BrepV2Error, ControlPoint, Curve3D, NurbsCurve, TOL,
};
use crate::brep::v2::deterministic_curve_angles::{bearing, sin_cos};
use std::f64::consts::TAU;
use tomo_geom::Vec3;

pub(super) enum Station {
    Fraction(f64),
    Point(Vec3),
}

pub(super) fn change(input: &Curve3D, station: Station) -> Result<Curve3D, BrepV2Error> {
    match station {
        Station::Fraction(v) if !(0.0..=1.0).contains(&v) => {
            return Err(invalid("fraction", "enter a seam fraction between 0 and 1"));
        }
        Station::Point(p) if !finite3(p) => {
            return Err(invalid("point", "pick a finite point on the closed curve"));
        }
        _ => {}
    }
    match input {
        Curve3D::Circle { frame, radius } => {
            let angle = match station {
                Station::Fraction(0.0 | 1.0) => return Ok(input.clone()),
                Station::Fraction(v) => TAU * v,
                Station::Point(point) => {
                    let offset = point - frame.origin;
                    bearing(offset.dot(frame.x_axis), offset.dot(frame.y_axis))
                }
            };
            if angle == 0.0 {
                return Ok(input.clone());
            }
            let (s, c) = sin_cos(angle);
            let mut rotated = *frame;
            rotated.x_axis = frame.x_axis * c + frame.y_axis * s;
            rotated.y_axis = frame.y_axis * c - frame.x_axis * s;
            Ok(Curve3D::Circle {
                frame: rotated,
                radius: *radius,
            })
        }
        Curve3D::NurbsCurve { curve } => {
            let (a, b) = curve.domain();
            if b <= a || len3(curve.evaluate(a) - curve.evaluate(b)) > TOL {
                return Err(invalid(
                    "curve",
                    "select a closed curve to relocate its seam",
                ));
            }
            let u = match station {
                Station::Fraction(v) => (b - a).mul_add(v, a),
                Station::Point(point) => curve.closest_param(point).0,
            };
            if u <= a || u >= b {
                return Ok(input.clone());
            }
            validated_nurbs(if let Some(m) = periodic_stride(curve) {
                rotate_periodic(curve, m, u)?
            } else {
                rotate_clamped(curve, u)?
            })
        }
        _ => Err(invalid(
            "curve",
            "select a closed circle or spline to relocate its seam",
        )),
    }
}

// Periodic control points and their exterior knots repeat after one lap;
// a clamped spline with coincident endpoints does not have this structure.
fn periodic_stride(c: &NurbsCurve) -> Option<usize> {
    let p = c.degree;
    let m = c.control_points.len() - p;
    let (a, b) = c.domain();
    let period = b - a;
    let eps = 16.0 * f64::EPSILON * (a.abs() + b.abs() + period);
    (p > 0
        && c.control_points[..p] == c.control_points[m..]
        && c.knots[..2 * p + 1]
            .iter()
            .zip(&c.knots[m..])
            .all(|(&x, &y)| (y - x - period).abs() <= eps))
    .then_some(m)
}

fn rotate_periodic(c: &NurbsCurve, m: usize, u: f64) -> Result<NurbsCurve, BrepV2Error> {
    let p = c.degree;
    let (a, b) = c.domain();
    let period = b - a;
    let count = 3 * m + p;
    let knots = (0..count + p + 1)
        .map(|i| c.knots[i % m] + ((i / m) as f64 - 1.0) * period)
        .collect();
    let controls = (0..count).map(|i| c.control_points[i % m]).collect();
    let mut laps = NurbsCurve::new(p, knots, controls, false)?;
    // Insert once per lap, so the rotated periodic spline still has periodic
    // knot spacing and the same spline function, including across the seam.
    let eps = 16.0 * f64::EPSILON * (a.abs() + b.abs() + period);
    let mut seams = [u - period, u, u + period];
    for seam in &mut seams {
        if let Some(k) = laps.knots.iter().find(|&&k| (k - *seam).abs() <= eps) {
            *seam = *k;
        } else {
            laps = laps.insert_knot(*seam)?;
        }
    }
    let i = laps.knots.partition_point(|&k| k < seams[1]);
    let j = laps.knots.partition_point(|&k| k < seams[2]);
    let lo = i - p;
    let mut poles = laps.control_points[lo..j].to_vec();
    // Neighboring refinements differ only by binary64 roundoff. Reuse the
    // very same basis poles in the periodic halo, so repeated edits remain periodic.
    let stride = j - i;
    for k in stride..poles.len() {
        poles[k] = poles[k - stride];
    }
    Ok(NurbsCurve::new(
        p,
        laps.knots[lo..j + p + 1].to_vec(),
        poles,
        true,
    )?)
}

fn rotate_clamped(c: &NurbsCurve, u: f64) -> Result<NurbsCurve, BrepV2Error> {
    let p = c.degree;
    let (a, b) = c.domain();
    let c = crate::brep::v2::nurbs_endpoint_clamp::clamp_curve_ends(c)?;
    let end = c.knots.partition_point(|&v| v <= u);
    let first = c.knots.partition_point(|&v| v < u);
    let (head, tail) = if end - first > p {
        // An imported full interior knot already separates two exact pieces.
        let right = end - 1 - p;
        (
            NurbsCurve::new(
                p,
                c.knots[..first + p + 1].to_vec(),
                c.control_points[..first].to_vec(),
                false,
            )?,
            NurbsCurve::new(
                p,
                c.knots[right..].to_vec(),
                c.control_points[right..].to_vec(),
                false,
            )?,
        )
    } else {
        c.split(u)?
    };
    let mut poles = tail.control_points;
    let mut knots = tail.knots;
    let t = poles.last().unwrap();
    let h = &head.control_points[0];
    if t.pos == h.pos {
        // Share the old seam pole. Rescale homogeneous weights by a common
        // factor to preserve the rational geometry of the second lap.
        let gauge = t.weight / h.weight;
        if gauge.is_finite()
            && gauge > 0.0
            && head
                .control_points
                .iter()
                .all(|q| (q.weight * gauge).is_finite() && q.weight * gauge > 0.0)
        {
            poles.extend(
                head.control_points
                    .iter()
                    .skip(1)
                    .map(|q| ControlPoint::new(q.pos, q.weight * gauge)),
            );
            knots.pop();
        } else {
            poles.extend(head.control_points);
        }
    } else {
        // Preserve imported endpoints at their original coordinates, rather
        // than moving either endpoint to enforce bitwise coincidence.
        poles.extend(head.control_points);
    }
    knots.extend(head.knots[p + 1..].iter().map(|&k| (k - a) + b));
    Ok(NurbsCurve::new(p, knots, poles, true)?)
}
