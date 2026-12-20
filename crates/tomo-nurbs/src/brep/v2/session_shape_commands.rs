//! Transport adapter for certified, open profile-driven surfaces. The
//! constructor, its face ownership and model tolerances stay in the kernel.
use super::*;
use crate::NurbsCurve;

fn spline_input(
    curve: Curve3D,
    operation: &'static str,
) -> std::result::Result<NurbsCurve, BrepV2Error> {
    match curve {
        // A unit-parameter degree-one B-spline is exactly the same model
        // line, not a fitted, reordered or discretized input curve.
        Curve3D::Line { start, end } => Ok(NurbsCurve::line(start, end)),
        Curve3D::NurbsCurve { curve } => Ok(curve),
        _ => Err(BrepV2Error::UnsupportedGeometry {
            operation,
            reason: "requires an exact open line or a certified NURBS curve".into(),
        }),
    }
}

// These residual checks certify exact binary64 evaluation of the
// authored start/radius conditions. No tolerance welding of input curves.
fn exact_sum(a: f64, b: f64) -> Option<f64> {
    let result = a + b;
    let (large, small) = if a.abs() >= b.abs() { (a, b) } else { (b, a) };
    (result.is_finite() && small - (result - large) == 0.).then_some(result)
}
fn exact_product(a: f64, b: f64) -> Option<f64> {
    let result = a * b;
    if a == 0. || b.abs() == 1. || b == 0. || a.abs() == 1. {
        return result.is_finite().then_some(result);
    }
    // A product residual must not disappear by subnormal underflow.
    (result.is_finite()
        && result.abs() >= f64::MIN_POSITIVE * 18_014_398_509_481_984.
        && a.mul_add(b, -result) == 0.)
        .then_some(result)
}
fn xyz(p: Vec3) -> [f64; 3] {
    [p.x, p.y, p.z]
}
fn circle_point(origin: Vec3, direction: Vec3, radius: f64) -> Option<Vec3> {
    let [x, y, z] = xyz(origin);
    let [u, v, w] = xyz(direction);
    Some(Vec3::new(
        exact_sum(x, exact_product(u, radius)?)?,
        exact_sum(y, exact_product(v, radius)?)?,
        exact_sum(z, exact_product(w, radius)?)?,
    ))
}
fn coordinate_axis(p: Vec3) -> Option<usize> {
    xyz(p).iter().enumerate().find_map(|(i, x)| {
        (x.abs() == 1. && xyz(p).iter().enumerate().all(|(j, y)| j == i || *y == 0.)).then_some(i)
    })
}
struct CircularAnchor {
    frame: tomo_geom::Plane,
    radius: f64,
    span: Option<f64>,
    point: Vec3,
}
fn circular_anchor(
    rail: &Curve3D,
    profile: &NurbsCurve,
) -> std::result::Result<Option<CircularAnchor>, BrepV2Error> {
    use std::f64::consts::FRAC_PI_2;
    let (&frame, radius, range) = match rail {
        Curve3D::Arc {
            frame,
            radius,
            angles,
        } => (frame, *radius, Some(*angles)),
        Curve3D::Circle { frame, radius } => (frame, *radius, None),
        _ => return Ok(None),
    };
    RigidPlacement::try_from(frame)?;
    let refuse = |reason: &str| BrepV2Error::UnsupportedGeometry {
        operation: "sweep1",
        reason: reason.into(),
    };
    if !radius.is_finite() || radius <= GEOMETRY_TOLERANCE {
        return Err(refuse("circular rail must have finite positive radius"));
    }
    profile.validate()?;
    let [first, last] = [
        profile.control_points[0].pos,
        profile.control_points[profile.control_points.len() - 1].pos,
    ];
    let endpoints = [(first, profile.start_point()), (last, profile.end_point())];
    let cardinal = [frame.x_axis, frame.y_axis, -frame.x_axis, -frame.y_axis];
    let point = if let Some(a) = range {
        let k = (-4_i32..=4)
            .find(|k| a.min == f64::from(*k) * FRAC_PI_2)
            .ok_or_else(|| refuse("arc start is outside the exact cardinal-anchor profile"))?;
        let expected = circle_point(frame.origin, cardinal[k.rem_euclid(4) as usize], radius)
            .ok_or_else(|| refuse("arc start point is not exactly representable"))?;
        endpoints
            .into_iter()
            .find_map(|(authored, used)| (authored == expected && used == expected).then_some(used))
    } else {
        let normal = [frame.x_axis, frame.y_axis, frame.normal]
            .into_iter()
            .all(|v| coordinate_axis(v).is_some())
            .then(|| coordinate_axis(frame.normal))
            .flatten();
        let exactly_on_ring = |p| -> Option<()> {
            let normal = normal?;
            let [x, y, z] = xyz(p);
            let [a, b, c] = xyz(frame.origin);
            let d = [exact_sum(x, -a)?, exact_sum(y, -b)?, exact_sum(z, -c)?];
            if d[normal] != 0. {
                return None;
            }
            let rr = exact_sum(
                exact_sum(exact_product(d[0], d[0])?, exact_product(d[1], d[1])?)?,
                exact_product(d[2], d[2])?,
            )?;
            (rr == exact_product(radius, radius)?).then_some(())
        };
        endpoints.into_iter().find_map(|(authored, used)| {
            (authored == used
                && (cardinal
                    .iter()
                    .any(|d| circle_point(frame.origin, *d, radius) == Some(used))
                    || exactly_on_ring(used).is_some()))
            .then_some(used)
        })
    }
    .ok_or_else(|| {
        refuse("an authored section endpoint must meet the circular rail start or seam exactly")
    })?;
    Ok(Some(CircularAnchor {
        frame,
        radius,
        span: range.map(|a| a.max - a.min),
        point,
    }))
}
fn check_circular_rail(
    body: &BrepBodyV2,
    rail: CircularAnchor,
) -> std::result::Result<(), BrepV2Error> {
    let matches_frame = |frame: tomo_geom::Plane, radius: f64| {
        frame.origin == rail.frame.origin
            && frame.normal == rail.frame.normal
            && radius == rail.radius
    };
    if body.edges.iter().any(|e| {
        let geometry = match &e.curve {
            Curve3D::Arc {
                frame,
                radius,
                angles,
            } => {
                matches_frame(*frame, *radius) && angles.min == 0. && rail.span == Some(angles.max)
            }
            Curve3D::Circle { frame, radius } => {
                matches_frame(*frame, *radius)
                    && (rail.span.is_none() || rail.span == Some(std::f64::consts::TAU))
            }
            _ => false,
        };
        geometry
            && body
                .vertices
                .iter()
                .any(|v| v.id == e.start && v.position == rail.point)
    }) {
        Ok(())
    } else {
        Err(BrepV2Error::UnsupportedGeometry {
            operation: "sweep1",
            reason: "constructed rim does not retain the authored circular rail".into(),
        })
    }
}

impl KernelSessionV2 {
    pub(super) fn prepare_shape_command(
        &self,
        command: KernelCommandV2,
    ) -> Result<Option<EntityEdit>> {
        use super::super::sweep_extrude::{create_revolve, create_sweep1, create_sweep2};
        use KernelCommandV2::*;
        let (mut body, placement) = match command {
            Revolve {
                id,
                placement,
                profile,
                local_axis_origin,
                local_axis_direction,
                radians,
            } => (
                create_revolve(
                    id,
                    &spline_input(profile, "revolve")?,
                    local_axis_origin,
                    local_axis_direction,
                    radians,
                    GEOMETRY_TOLERANCE,
                )?,
                placement,
            ),
            Sweep1 {
                id,
                placement,
                rail,
                profile,
            } => {
                let profile = spline_input(profile, "sweep1")?;
                let circular = circular_anchor(&rail, &profile)?;
                let out = match &rail {
                    // Keep a real arc/circle variant; it is transported by
                    // exact angular rotation rather than as a NURBS rail fit.
                    Curve3D::NurbsCurve { curve } => {
                        create_sweep1(id, curve, &profile, GEOMETRY_TOLERANCE)
                    }
                    _ => create_sweep1(id, &rail, &profile, GEOMETRY_TOLERANCE),
                }?;
                if let Some(circular) = circular {
                    check_circular_rail(&out, circular)?;
                }
                (out, placement)
            }
            Sweep2 {
                id,
                placement,
                rail1,
                rail2,
                section,
            } => (
                create_sweep2(
                    id,
                    &spline_input(rail1, "sweep2")?,
                    &spline_input(rail2, "sweep2")?,
                    &spline_input(section, "sweep2")?,
                    GEOMETRY_TOLERANCE,
                )?,
                placement,
            ),
            SectionSweep {
                id,
                placement,
                profile,
                height,
                tan_half_angle,
            } => (
                super::super::section_sweep::create_section_sweep(
                    id,
                    placement,
                    &profile,
                    height,
                    tan_half_angle,
                    GEOMETRY_TOLERANCE,
                )?,
                placement,
            ),
            _ => return Err(KernelSessionErrorV2::NotPreviewable),
        };
        // The constructor works only in the authored local chart. Applying
        // the caller's world frame here once keeps picks and trims local.
        body.placement = placement;
        self.body_insert(body)
    }
}
