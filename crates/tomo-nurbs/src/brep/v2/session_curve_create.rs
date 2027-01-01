//! Exact standalone curve construction for the V2 session. Coordinates and
//! controls are authored data; no polyline approximation or curve fitting.
use super::{BrepV2Error, Curve3D, ParameterRange, RigidPlacement};
use crate::{ControlPoint, NurbsCurve};
use std::f64::consts::TAU;
use tomo_geom::Vec3;

const MODEL_TOL: f64 = 1e-9;
pub(super) const MAX_CONTROLS: usize = 65_536;
const MAX_DEGREE: usize = 32;
type R<T> = Result<T, BrepV2Error>;

fn invalid(field: &'static str, reason: impl Into<String>) -> BrepV2Error {
    BrepV2Error::InvalidParameter {
        field,
        reason: reason.into(),
    }
}

fn unsupported(operation: &'static str, reason: &'static str) -> BrepV2Error {
    BrepV2Error::UnsupportedDegeneracy {
        operation,
        reason: reason.into(),
    }
}

fn finite(p: Vec3) -> bool {
    p.x.is_finite() && p.y.is_finite() && p.z.is_finite()
}

fn length(v: Vec3) -> f64 {
    v.x.hypot(v.y).hypot(v.z)
}

fn span(a: Vec3, b: Vec3, field: &'static str) -> R<f64> {
    let d = length(b - a);
    if finite(a) && finite(b) && d.is_finite() {
        Ok(d)
    } else {
        Err(invalid(field, "non-finite points or unrepresentable span"))
    }
}

pub(super) fn create_polyline(mut points: Vec<Vec3>, closed: bool) -> R<Curve3D> {
    // The only omitted input is an *exactly* repeated closing endpoint of
    // an explicitly closed curve. No near-point deduplication or snapping.
    if closed && points.len() > 1 && points.first() == points.last() {
        points.pop();
    }
    if points.len() < if closed { 3 } else { 2 }
        || points.len() + usize::from(closed) > MAX_CONTROLS
    {
        return Err(invalid("points", "unsupported polyline point count"));
    }
    let first = points[0];
    if !closed && points.last() == Some(&first) {
        return Err(invalid("closed", "open polyline endpoints coincide"));
    }
    if closed {
        // Reject a geometrically collapsed loop, not all self crossings:
        // a standalone curve may intentionally cross itself.
        let axis = points[1] - first;
        let axis_length = span(first, points[1], "points")?;
        let dirs = axis * (1. / axis_length);
        if axis_length <= MODEL_TOL
            || !points[2..].iter().copied().any(|p| {
                let q = p - first;
                let cross = q.cross(dirs);
                finite(cross) && length(cross) > MODEL_TOL
            })
        {
            return Err(unsupported(
                "polyline",
                "closed polyline has no distinct transverse corner",
            ));
        }
        points.push(first);
    }
    for pair in points.windows(2) {
        if span(pair[0], pair[1], "points")? <= MODEL_TOL {
            return Err(invalid(
                "points",
                "collapsed or sub-tolerance polyline segment",
            ));
        }
    }

    // Integer parameter knots are exactly representable (bounded above).
    // At every distinct corner knot the corresponding authored vertex is
    // interpolated by its adjacent degree-one spans, no normalization.
    let end = points.len() - 1;
    let mut knots = Vec::with_capacity(points.len() + 2);
    knots.push(0.);
    knots.extend((0..=end).map(|i| i as f64));
    knots.push(end as f64);
    create_nurbs(
        1,
        knots,
        points.into_iter().map(|p| [p.x, p.y, p.z, 1.]).collect(),
        closed,
    )
}

fn exact_sum(a: f64, b: f64) -> Option<f64> {
    let s = a + b;
    let (big, small) = if a.abs() >= b.abs() { (a, b) } else { (b, a) };
    (s.is_finite() && s - big == small).then_some(s)
}

fn exact_product(a: f64, b: f64) -> Option<f64> {
    let x = a * b;
    if a == 0. || b == 0. || b == 1. {
        return Some(x);
    }
    // For a finite normal product at this scale, the FMA residual is
    // representable even in the worst case of two 53-bit significands.
    (x.is_finite()
        && x.abs() >= f64::MIN_POSITIVE * 18_014_398_509_481_984.
        && a.mul_add(b, -x) == 0.)
        .then_some(x)
}

pub(super) fn create_rectangle(p: RigidPlacement, width: f64, height: f64) -> R<Curve3D> {
    if !width.is_finite() || !height.is_finite() || width <= MODEL_TOL || height <= MODEL_TOL {
        return Err(invalid(
            "dimensions",
            "rectangle width and height must exceed model tolerance",
        ));
    }
    let f = p.frame();
    RigidPlacement::try_from(f)?;
    let component = |o, a, u, b, v| {
        let ax = exact_product(a, u)?;
        let by = exact_product(b, v)?;
        // Use a second association when it cancels opposite offsets first.
        exact_sum(ax, by)
            .and_then(|s| exact_sum(o, s))
            .or_else(|| exact_sum(o, ax).and_then(|s| exact_sum(s, by)))
            .or_else(|| exact_sum(o, by).and_then(|s| exact_sum(s, ax)))
    };
    let corner = |u, v| {
        Some(Vec3::new(
            component(f.origin.x, f.x_axis.x, u, f.y_axis.x, v)?,
            component(f.origin.y, f.x_axis.y, u, f.y_axis.y, v)?,
            component(f.origin.z, f.x_axis.z, u, f.y_axis.z, v)?,
        ))
    };
    let points = [[0., 0.], [width, 0.], [width, height], [0., height]]
        .into_iter()
        .map(|[x, y]| {
            corner(x, y).ok_or_else(|| {
                unsupported(
                    "rectangle",
                    "world corners cannot preserve the exact authored frame and dimensions",
                )
            })
        })
        .collect::<R<Vec<_>>>()?;
    create_polyline(points, true)
}

/// Validates both constructed conics and checkpoint snapshots. These curves
/// retain their chart rather than rounding an absolute list of sample points.
pub(super) fn validate_analytic(curve: &Curve3D) -> R<()> {
    let (frame, radius, angles) = match curve {
        Curve3D::Circle { frame, radius } => (*frame, *radius, None),
        Curve3D::Arc {
            frame,
            radius,
            angles,
        } => (*frame, *radius, Some(*angles)),
        _ => return Err(invalid("curve", "expected an analytic circle or arc")),
    };
    RigidPlacement::try_from(frame)?;
    if !radius.is_finite() || radius <= MODEL_TOL {
        return Err(invalid(
            "radius",
            "expected finite radius above model tolerance",
        ));
    }
    // Distinguish a large but exact chart from a radius swallowed entirely
    // by the world coordinates in one direction. This does not regenerate
    // or persist approximate points.
    for d in [frame.x_axis, frame.y_axis] {
        for signed in [-radius, radius] {
            let reach = span(frame.origin, frame.origin + d * signed, "chart")?;
            if reach < radius * 0.5 || reach * 0.5 > radius {
                return Err(unsupported(
                    "analytic curve",
                    "chart radius is not distinguishable at the world origin",
                ));
            }
        }
    }
    if let Some(angles) = angles {
        let sweep = angles.max - angles.min;
        if !angles.min.is_finite()
            || !angles.max.is_finite()
            || !sweep.is_finite()
            || sweep <= 0.
            || sweep >= TAU
        {
            return Err(invalid(
                "angles",
                "arc expects an increasing unwrapped interval shorter than one turn",
            ));
        }
        // For chord 2r sin(s/2), min(s,2π-s) bounds arc endpoint
        // separation below by (2/π)r min(s,2π-s).
        if sweep.min(TAU - sweep) <= 2. * (MODEL_TOL / radius) {
            return Err(unsupported(
                "arc",
                "endpoints are not distinguishable at model tolerance",
            ));
        }
    }
    Ok(())
}

pub(super) fn create_circle(placement: RigidPlacement, radius: f64) -> R<Curve3D> {
    let c = Curve3D::Circle {
        frame: placement.frame(),
        radius,
    };
    validate_analytic(&c)?;
    Ok(c)
}

pub(super) fn create_arc(
    placement: RigidPlacement,
    radius: f64,
    angles: ParameterRange,
) -> R<Curve3D> {
    let c = Curve3D::Arc {
        frame: placement.frame(),
        radius,
        angles,
    };
    validate_analytic(&c)?;
    Ok(c)
}

pub(super) fn create_nurbs(
    degree: usize,
    knots: Vec<f64>,
    controls: Vec<[f64; 4]>,
    closed: bool,
) -> R<Curve3D> {
    if !(1..=MAX_DEGREE).contains(&degree)
        || controls.len() > MAX_CONTROLS
        || controls.len() <= degree
        || knots.len() != controls.len() + degree + 1
    {
        return Err(invalid(
            "nurbs",
            "unsupported control count, degree or knot count",
        ));
    }
    let curve = NurbsCurve::new(
        degree,
        knots,
        controls
            .into_iter()
            .map(|[x, y, z, w]| ControlPoint::new(Vec3::new(x, y, z), w))
            .collect(),
        closed,
    )?;
    let (u, v) = curve.domain();
    if !(v - u).is_finite()
        || v <= u
        || !(curve.knots[curve.knots.len() - 1] - curve.knots[0]).is_finite()
    {
        return Err(invalid("knots", "unrepresentable curve domain"));
    }
    if curve
        .knots
        .windows(degree + 1)
        .any(|w| w[0] == w[degree] && u < w[0] && w[0] < v)
    {
        return Err(unsupported(
            "nurbs",
            "single standalone curve cannot have an internal full-multiplicity parameter break",
        ));
    }
    let origin = curve.control_points[0].pos;
    let mut distinct = false;
    for p in &curve.control_points {
        distinct |= span(origin, p.pos, "controls")? > MODEL_TOL;
        for x in [p.pos.x, p.pos.y, p.pos.z] {
            let w = x * p.weight;
            if !w.is_finite() || (w == 0. && x != 0.) {
                return Err(invalid(
                    "controls",
                    "unrepresentable homogeneous coordinate",
                ));
            }
        }
    }
    if !distinct {
        return Err(invalid(
            "controls",
            "collapsed or sub-tolerance control polygon",
        ));
    }
    // Admit an exactly shared clamped endpoint or a genuinely periodic
    // weighted basis. The native periodic constructor uses a uniform knot
    // lattice that can be non-dyadic; do not rewrite those authored knots.
    if closed {
        let points = &curve.control_points;
        let knots = &curve.knots;
        let n = points.len();
        let clamped =
            knots[..=degree].iter().all(|k| *k == u) && knots[n..].iter().all(|k| *k == v);
        if clamped {
            if points[n - 1].pos != origin {
                return Err(invalid(
                    "closed",
                    "clamped curve endpoints must agree exactly",
                ));
            }
        } else {
            let shift = n - degree;
            let period = v - u;
            let translated = || knots.iter().zip(&knots[shift..]);
            let exact_lattice = exact_sum(u, period) == Some(v)
                && translated().all(|(a, b)| exact_sum(*a, period) == Some(*b));
            // Bound roundoff relative to a lap, not the absolute parameter
            // origin. Require genuinely repeated poles and a closed geometric
            // seam; a visually near-closed open spline is not periodic.
            let roundoff = 4. * f64::EPSILON * period;
            let periodic_lattice = exact_lattice
                || (translated().all(|(a, b)| ((*b - *a) - period).abs() <= roundoff)
                    && span(curve.evaluate(u), curve.evaluate(v), "closed")? <= MODEL_TOL);
            if shift <= degree || points[..degree] != points[shift..] || !periodic_lattice {
                return Err(unsupported(
                    "nurbs",
                    "closed curve needs a shared endpoint or matching periodic knots and weights",
                ));
            }
        }
    }
    Ok(Curve3D::NurbsCurve { curve })
}

#[cfg(test)]
#[path = "session_curve_create_tests.rs"]
mod tests;
