//! Curves through control points and through interpolation points are
//! different constructions. Both prepare a canonical standalone command;
//! only KernelSessionV2 can commit it.
use serde::Deserialize;
use tomo_geom::Vec3;
use tomo_nurbs::brep::v2::command::{EntityIdV2, KernelCommandV2};
use tomo_nurbs::NurbsCurve;

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Mode {
    Controls,
    Interpolate,
}

pub(crate) fn prepare(
    id: EntityIdV2, points: Vec<Vec3>, mode: Mode, degree: Option<usize>, closed: bool,
) -> Result<KernelCommandV2, String> {
    let minimum = if closed { 3 } else { 2 };
    if !(minimum..=64).contains(&points.len())
        || points.iter().any(|p| ![p.x,p.y,p.z].iter().all(|v| v.is_finite()))
        || points.windows(2).any(|w| !w[0].distance(w[1]).is_finite() || w[0].distance(w[1]) <= 1e-9)
        || points.first().zip(points.last()).is_some_and(|(a,b)| a.distance(*b) <= 1e-9)
    {
        return Err("Supply distinct finite consecutive points (64 maximum); use Close for the seam.".into());
    }
    let (degree, knots, controls) = match mode {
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
                let error = fitted.evaluate(u).distance(*p);
                if !error.is_finite() || error > 1e-9 {
                    return Err("The fitted curve could not be certified through every authored point.".into());
                }
                if let Some(span) = spans.get(i) { along += span; }
            }
            (degree,knots,controls)
        }
    };
    Ok(KernelCommandV2::NurbsCurve { id, degree, knots, controls, closed })
}

fn uniform_periodic_knots(degree: usize, control_count: usize) -> Vec<f64> {
    (0..control_count+degree+1).map(|i| i as f64 - degree as f64).collect()
}
