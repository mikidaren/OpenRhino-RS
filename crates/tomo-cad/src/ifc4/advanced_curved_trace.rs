//! Exact directed natural trim reconstruction for bounded polynomial IFC4
//! geometry. For complete quadratic curves, UV domain is the authored
//! control hull, not a fitted or sampled curve.
use super::*;
pub(super) fn exact_midpoint(a: Vec3, b: Vec3) -> R<Vec3> {
    let sum = |a: f64, b: f64| -> R<f64> {
        let s = a + b;
        let q = s - a;
        let e = (a - (s - q)) + (b - q);
        if s.is_finite() && e == 0. {
            Ok(s)
        } else {
            Err(unsupported())
        }
    };
    let d = Vec3::new(sum(a.x, b.x)?, sum(a.y, b.y)?, sum(a.z, b.z)?);
    let p = d * 0.5;
    if p * 2. != d {
        return Err(unsupported());
    }
    Ok(p)
}
pub(super) fn uv_extents(pc: &PCurve2D) -> R<Vec<[f64; 2]>> {
    match pc {
        PCurve2D::Line { start, end, .. } => Ok(vec![*start, *end]),
        PCurve2D::NurbsCurve {
            control_points,
            degree: 2,
            knots,
            domain,
        } if *domain == UNIT
            && knots == &[0., 0., 0., 1., 1., 1.]
            && control_points.len() == 3
            && control_points.iter().all(|p| p.weight == 1.) =>
        {
            Ok(control_points.iter().map(|p| p.position).collect())
        }
        _ => Err(unsupported()),
    }
}
