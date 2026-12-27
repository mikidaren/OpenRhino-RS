//! Curves through control points and through interpolation points are
//! different constructions. Both prepare a canonical standalone command;
//! only KernelSessionV2 can commit it.
use serde::Deserialize;
use tomo_geom::Vec3;
use tomo_nurbs::basis::{basis_funs, find_span};
use tomo_nurbs::brep::v2::command::{EntityIdV2, KernelCommandV2};
use tomo_nurbs::{curve::{InterpolationKnotStyle, InterpolationTangent}, ControlPoint, NurbsCurve};

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Mode {
    Controls,
    Interpolate,
}

pub(crate) fn prepare(
    id: EntityIdV2, points: Vec<Vec3>, mode: Mode, degree: Option<usize>, closed: bool,
    knot_style: Option<InterpolationKnotStyle>, tangents: [Option<InterpolationTangent>; 2],
) -> Result<KernelCommandV2, String> {
    // Two distinct controls can form a periodic degree-one curve.
    if !(2..=64).contains(&points.len())
        || points.iter().any(|p| ![p.x,p.y,p.z].iter().all(|v| v.is_finite()))
        || points.windows(2).any(|w| !w[0].distance(w[1]).is_finite() || w[0].distance(w[1]) <= 1e-9)
        || points.first().zip(points.last()).is_some_and(|(a,b)| a.distance(*b) <= 1e-9)
    {
        return Err("Supply distinct finite consecutive points (64 maximum); use Close for the seam.".into());
    }
    let with_tangents = tangents.iter().any(Option::is_some);
    if with_tangents && (closed || matches!(mode, Mode::Controls)) {
        return Err("Endpoint tangents apply only to open interpolated curves.".into());
    }
    if knot_style.is_some() && (closed || matches!(mode, Mode::Controls)) {
        return Err("Explicit knots apply only to open interpolated curves.".into());
    }
    let (degree, mut knots, mut controls) = match mode {
        Mode::Controls => {
            let n = points.len();
            let degree = degree.unwrap_or(3.min(n-1));
            if degree == 0 || degree > 11 || degree >= n {
                return Err("The control count must exceed the requested degree (1–11).".into());
            }
            let mut controls: Vec<_> = points.iter().map(|p| [p.x,p.y,p.z,1.]).collect();
            let knots = if closed {
                controls.extend_from_within(..degree);
                uniform_periodic_knots(degree, controls.len())
            } else {
                let end = n - degree;
                (0..n+degree+1).map(|i| i.saturating_sub(degree).min(end) as f64).collect()
            };
            (degree,knots,controls)
        }
        Mode::Interpolate => {
            if degree.is_some_and(|p| p != 3) || (closed && points.len() < 4) {
                return Err("Interpolation uses cubic fitting; a closed curve needs at least four points.".into());
            }
            if with_tangents || knot_style.is_some() {
                let style = knot_style.unwrap_or(InterpolationKnotStyle::Chord);
                let (curve, params) = if with_tangents {
                    NurbsCurve::interpolate_cubic_with_tangents(&points, style, tangents[0], tangents[1])
                } else {
                    NurbsCurve::interpolate_open_cubic_with_style(&points, style)
                }.map_err(|e| e.to_string())?;
                for (&point, u) in points.iter().zip(params) {
                    certify_through_point(through_point_residual(&curve, u, point))?;
                }
                return Ok(KernelCommandV2::NurbsCurve {
                    id, degree: curve.degree, knots: curve.knots, closed,
                    controls: curve.control_points.into_iter()
                        .map(|p| [p.pos.x, p.pos.y, p.pos.z, p.weight]).collect(),
                });
            }
            let curve = NurbsCurve::interpolate_cubic(&points, closed).map_err(|e| e.to_string())?;
            let controls: Vec<_> = curve.control_points.iter()
                .map(|p| [p.pos.x,p.pos.y,p.pos.z,p.weight]).collect();
            let degree = curve.degree;
            let knots = if closed {
                uniform_periodic_knots(degree, controls.len())
            } else {
                curve.knots.clone()
            };
            let fitted = NurbsCurve::new(degree, knots.clone(), curve.control_points, closed).map_err(|e| e.to_string())?;
            let spans: Vec<_> = points.windows(2).map(|pair| pair[0].distance(pair[1])).collect();
            let length: f64 = spans.iter().sum();
            if !length.is_finite() || length <= 0. {
                return Err("Unrepresentable interpolation distance.".into());
            }
            let mut along = 0.;
            for (i, p) in points.iter().enumerate() {
                let u = if closed {i as f64} else if i+1 == points.len() {1.} else {along/length};
                certify_through_point(fitted.evaluate(u).distance(*p))?;
                if let Some(span) = spans.get(i) { along += span; }
            }
            (degree,knots,controls)
        }
    };
    if closed {
        let clamped = clamp_periodic_seam(degree, &controls)?;
        knots = clamped.knots;
        controls = clamped.control_points.into_iter()
            .map(|p| [p.pos.x,p.pos.y,p.pos.z,p.weight]).collect();
    }
    Ok(KernelCommandV2::NurbsCurve { id, degree, knots, controls, closed })
}

fn through_point_residual(curve: &NurbsCurve, u: f64, point: Vec3) -> f64 {
    let span = find_span(curve.control_points.len()-1, curve.degree, u, &curve.knots);
    let basis = basis_funs(span, u, curve.degree, &curve.knots);
    let mut numerator = Vec3::zero();
    let mut weight = 0.;
    // Measure the actual stored net relative to Q before applying weights.
    // Subtracting Q after world evaluation can lose an entire world ULP.
    for (b, pole) in basis.into_iter().zip(&curve.control_points[span-curve.degree..=span]) {
        let w = b * pole.weight;
        numerator = numerator + (pole.pos - point) * w;
        weight += w;
    }
    (numerator * (1./weight)).length()
}

fn certify_through_point(error: f64) -> Result<(), String> {
    if !error.is_finite() || error > 1e-9 {
        return Err("The fitted curve could not be certified through every authored point.".into());
    }
    Ok(())
}

/// Extend one span each way so Boehm insertion can clamp the original seam
/// without changing the period, authored locus, or degree.
fn clamp_periodic_seam(degree: usize, controls: &[[f64; 4]]) -> Result<NurbsCurve, String> {
    let period = controls.len() - degree;
    let extended = (0..controls.len()+2).map(|i| {
        let [x,y,z,w] = controls[(i+period-1)%period];
        ControlPoint::new(Vec3::new(x,y,z), w)
    }).collect::<Vec<_>>();
    let knots = (0..extended.len()+degree+1)
        .map(|i| i as f64 - degree as f64 - 1.).collect();
    NurbsCurve::new(degree, knots, extended, false)
        .and_then(|curve| curve.subcurve(0., period as f64))
        .map_err(|e| e.to_string())
}

fn uniform_periodic_knots(degree: usize, control_count: usize) -> Vec<f64> {
    (0..control_count+degree+1).map(|i| i as f64 - degree as f64).collect()
}

// Stateless display-only sample of the very same canonical point-curve
// preparation that the live session uses at commit. No session or entity
// lookup/creation, no preview lease or history change.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct PreviewInput {
    points: Vec<Vec3>,
    mode: Mode,
    degree: Option<usize>,
    closed: bool,
    knot_style: Option<InterpolationKnotStyle>,
    start_tangent: Option<InterpolationTangent>,
    end_tangent: Option<InterpolationTangent>,
}

pub(crate) fn preview(raw: &str) -> String {
    use serde_json::json;
    fn sample(raw: &str) -> Result<Vec<Vec3>, String> {
        if raw.len() > 16 * 1024 {
            return Err("Point curve preview is too large.".into());
        }
        let input: PreviewInput = serde_json::from_str(raw).map_err(|e| e.to_string())?;
        let KernelCommandV2::NurbsCurve { degree, knots, controls, closed, .. } =
            prepare(EntityIdV2("point-curve-preview".into()), input.points, input.mode, input.degree, input.closed,
                input.knot_style, [input.start_tangent, input.end_tangent])?
        else { return Err("Unexpected point-curve preparation.".into()); };
        let curve = NurbsCurve::new(degree, knots, controls.into_iter().map(|[x,y,z,w]|
            ControlPoint::new(Vec3::new(x,y,z),w)).collect(), closed)
            .map_err(|e| e.to_string())?;
        let points = curve.to_polyline_curve(65).points;
        if points.iter().any(|p| ![p.x,p.y,p.z].iter().all(|v|v.is_finite())) {
            return Err("Nonfinite curve preview.".into());
        }
        Ok(points)
    }
    match sample(raw) {
        Ok(points) => json!({"ok":true,"points":points}).to_string(),
        Err(message) => json!({"ok":false,"message":message}).to_string(),
    }
}
