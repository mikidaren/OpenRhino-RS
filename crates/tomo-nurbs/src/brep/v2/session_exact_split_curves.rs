//! Resolve the number of exact intervals in Rust, not by guessing from a UI pick count.
use super::*;

use crate::brep::v2::deterministic_curve_angles as angles;

pub(in crate::brep::v2::session) fn split_curves(
    source: &Curve3D,
    cutters: &[&Curve3D],
    points: &[Vec3],
    chart: KernelLocalPlaneV2,
) -> Result<Vec<Curve3D>> {
    let legacy = split_charted(source, cutters, points, chart);
    match legacy {
        Err(KernelSessionErrorV2::Geometry(BrepV2Error::UnsupportedGeometry { .. }))
            if cutters.is_empty()
                && matches!(source, Curve3D::Arc { .. } | Curve3D::Circle { .. }) =>
        {
            rigid_plane(chart)?;
            split_analytic_points(source, points)
        }
        other => other,
    }
}

/// Preserve the historical certified chart results whenever they apply.
fn split_charted(
    source: &Curve3D,
    cutters: &[&Curve3D],
    points: &[Vec3],
    chart: KernelLocalPlaneV2,
) -> Result<Vec<Curve3D>> {
    let chart = Chart::new(chart)?;
    let planar = chart.planar(source)?;
    let coordinates = points
        .iter()
        .copied()
        .map(|p| chart.project(p))
        .collect::<Result<Vec<_>>>()?;
    let cutters = cutters
        .iter()
        .map(|c| chart.planar(c))
        .collect::<Result<Vec<_>>>()?;
    crate::brep::v2::curve_2d::split_extend::split_by_cutters_and_points_2d(
        &planar,
        &cutters,
        &coordinates,
    )?
    .into_iter()
    .map(|p| {
        if p.curves.len() > 1 {
            // Represent an interval crossing the arbitrary circle seam as ONE
            // unwrapped analytic arc in the original chart. Endpoints are exact
            // cardinal angle tokens from the certified cutter operation.
            let Curve3D::Circle { frame, radius } = source else {
                return Err(unsupported("wrapped non-circular interval"));
            };
            let quarter = std::f64::consts::FRAC_PI_2;
            let token = |a: f64| {
                (0..=8)
                    .find(|q| a == *q as f64 * quarter)
                    .ok_or_else(|| unsupported("unknown angular cut token"))
            };
            let start = token(p.from)?;
            let stop = token(p.to)?;
            if stop <= start || stop - start >= 4 {
                return Err(unsupported("invalid wrapped interval"));
            }
            let a = if chart.sense(frame)? == CurveSense2D::Forward {
                start
            } else {
                (4 - stop % 4) % 4
            };
            return Ok(Curve3D::Arc {
                frame: *frame,
                radius: *radius,
                angles: ParameterRange {
                    min: a as f64 * quarter,
                    max: (a + stop - start) as f64 * quarter,
                },
            });
        }
        let components = p
            .curves
            .into_iter()
            .map(ExactCurve2D::from)
            .collect::<Vec<_>>();
        match components.as_slice() {
            [one] => chart.spatial(one.clone()),
            many => chart.coalesce_arcs(many, false)?.ok_or_else(|| {
                unsupported("cannot represent split interval as one analytic curve")
            }),
        }
    })
    .collect()
}

/// A world-space point cut on a tilted conic does not require a shared
/// chart or an intersection solve. Check the authored support and keep its
/// exact center/radius/basis; only the finite angular interval changes.
fn split_analytic_points(source: &Curve3D, points: &[Vec3]) -> Result<Vec<Curve3D>> {
    let (frame, radius, lo, hi, closed) = match *source {
        Curve3D::Arc { frame, radius, angles } => (frame, radius, angles.min, angles.max, false),
        Curve3D::Circle { frame, radius } => (frame, radius, 0., TAU, true),
        _ => return Err(invalid("expected a circular support")),
    };
    let placement = RigidPlacement::try_from(frame).map_err(BrepV2Error::from)?;
    let at_angle = |phase: f64| {
        let (s, c) = angles::sin_cos(phase);
        frame.point_at(radius * c, radius * s)
    };
    let mut cuts = Vec::with_capacity(points.len() + 2);
    for &point in points {
        let local = placement.local_point(point).map_err(BrepV2Error::from)?;
        if !(local.z.abs() <= GEOMETRY_TOLERANCE
            && (angles::radial_distance(local.x, local.y) - radius).abs() <= GEOMETRY_TOLERANCE)
        {
            return Err(invalid("split point is outside the authored circular support"));
        }
        let bearing = angles::bearing(local.x, local.y);
        let phase = if closed {
            if bearing < 0. { angles::add_turns(bearing, 1.) } else { bearing }
        } else {
            angles::interior_phase(bearing, lo, hi)
                .ok_or_else(|| invalid("split point is not inside the finite arc"))?
        };
        let phase = if closed && phase == TAU { lo } else { phase };
        if !(at_angle(phase).distance(point) <= GEOMETRY_TOLERANCE) {
            return Err(unsupported("split point cannot be represented at model precision"));
        }
        cuts.push(phase);
    }
    cuts.sort_by(f64::total_cmp);
    cuts.dedup_by(|a, b| *a == *b);
    if closed {
        if cuts.len() < 2 {
            return Err(invalid("a circle split needs two distinct points"));
        }
        let wrap = angles::add_turns(cuts[0], 1.);
        if !(at_angle(wrap).distance(at_angle(cuts[0])) <= GEOMETRY_TOLERANCE) {
            return Err(unsupported("wrapped split seam cannot be represented at model precision"));
        }
        cuts.push(wrap);
    } else {
        if cuts.is_empty() {
            return Err(invalid("an arc split needs an interior point"));
        }
        cuts.insert(0, lo);
        cuts.push(hi);
    }
    cuts.windows(2)
        .map(|ends| {
            let arc = Curve3D::Arc {
                frame,
                radius,
                angles: ParameterRange { min: ends[0], max: ends[1] },
            };
            checked_import_curve(&arc)?;
            Ok(arc)
        })
        .collect()
}

// Reuse the same named chart and bounded member readers as CurveEditV2.
pub(in crate::brep::v2::session) fn chart_wire<'de, D: Deserializer<'de>>(
    d: D,
) -> std::result::Result<KernelLocalPlaneV2, D::Error> {
    strict_chart(d)
}
pub(in crate::brep::v2::session) fn bounded<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
    d: D,
) -> std::result::Result<Vec<T>, D::Error> {
    let xs = read_bounded(d)?;
    if xs.len() > 64 {
        return Err(serde::de::Error::custom("at most 64 operands"));
    }
    Ok(xs)
}
pub(in crate::brep::v2::session) fn points_wire<'de, D: Deserializer<'de>>(
    d: D,
) -> std::result::Result<Vec<Vec3>, D::Error> {
    #[derive(Deserialize)]
    #[serde(transparent)]
    struct Point(
        #[serde(deserialize_with = "crate::brep::v2::migrate::strict_stream_v2::point")] Vec3,
    );
    Ok(bounded::<_, Point>(d)?.into_iter().map(|p| p.0).collect())
}
