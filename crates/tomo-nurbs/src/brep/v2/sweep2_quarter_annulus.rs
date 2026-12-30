//! Positive quarter-circle rail orbits with a common center have a globally
//! regular equal-parameter ruling; they need not be related by translation.
use crate::{brep::v2::projection::Dyadic, NurbsCurve};

struct Orbit {
    center: [f64; 3],
    axes: [(usize, bool); 2],
    radial_tip: f64,
}

fn signed_axis(a: [f64; 3], b: [f64; 3]) -> Option<(usize, bool)> {
    let mut changes = (0..3).filter(|&i| a[i] != b[i]);
    let i = changes.next()?;
    changes.next().is_none().then_some((i, a[i] > b[i]))
}

fn orbit(c: &NurbsCurve) -> Option<Orbit> {
    let [start, corner, end] = c.control_points.as_slice() else {
        return None;
    };
    if c.degree != 2 || start.weight != corner.weight || end.weight != 2. * start.weight {
        return None;
    }
    let xyz = |p: tomo_geom::Vec3| [p.x, p.y, p.z];
    let (a, m, b) = (xyz(start.pos), xyz(corner.pos), xyz(end.pos));
    let x = signed_axis(m, b)?;
    let y = signed_axis(m, a)?;
    if x.0 == y.0 {
        return None;
    }
    let radius = |i: usize, other: f64| {
        let d = Dyadic::from_f64(m[i])
            .ok()?
            .sub(Dyadic::from_f64(other).ok()?)
            .ok()?;
        Some((d.significand.unsigned_abs(), d.exponent()))
    };
    if radius(x.0, b[x.0])? != radius(y.0, a[y.0])? {
        return None;
    }
    let mut center = m;
    center[x.0] = b[x.0];
    center[y.0] = a[y.0];
    Some(Orbit {
        center,
        axes: [x, y],
        radial_tip: m[x.0],
    })
}

/// Call only after checking compatible open-clamped rails. With
/// B-spline weights (w,w,2w) the normalized parameter s has direction
/// ((1−s²),2s)/(1+s²) and strictly increasing angle. Equal rail weights
/// make the ruling radius affine between the two positive authored radii.
/// Distinct radii and increasing phase prove injectivity on the whole chart.
pub(super) fn certifies(a: &NurbsCurve, b: &NurbsCurve) -> bool {
    let (Some(a), Some(b)) = (orbit(a), orbit(b)) else {
        return false;
    };
    a.center == b.center && a.axes == b.axes && a.radial_tip != b.radial_tip
}
