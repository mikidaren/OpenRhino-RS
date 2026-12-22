//! Resolve the number of exact intervals in Rust, not by guessing from a UI pick count.
use super::*;

pub(in crate::brep::v2::session) fn split_curves(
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
