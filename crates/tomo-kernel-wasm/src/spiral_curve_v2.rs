//! Engineering-tolerance approximation of a conical helix/Archimedean spiral.
//! The kernel persists an ordinary native spline, not an analytic helix claim.
use std::f64::consts::TAU;
use tomo_geom::{Plane, Vec3};
use tomo_nurbs::brep::v2::{
    command::{EntityIdV2, KernelCommandV2},
    RigidPlacement,
};

const DEGREE: usize = 5;
// Each Bézier span adds five poles. Use the existing native tessellator
// pole budget (tessellate::nurbs_wire), which is tighter than persistence.
const MAX_SPANS: usize = (16_384 - 1) / DEGREE;

// Range reduction in turns keeps exact quarter turns at the endpoints.
// On [-pi/4, pi/4] twelve Taylor terms have error below floating-point
// roundoff; evaluate the same elementary operations on Native and WASM.
fn direction(turns: f64) -> (f64, f64) {
    let phase = turns % 1.;
    let quadrant = (4. * phase).round() as i32;
    let angle = (phase - f64::from(quadrant) * 0.25) * TAU;
    let neg_square = -angle * angle;
    let (mut sin, mut cos, mut s, mut c) = (angle, 1., angle, 1.);
    for k in 1..=12 {
        let n = 2. * f64::from(k);
        s *= neg_square / (n * (n + 1.));
        c *= neg_square / ((n - 1.) * n);
        sin += s;
        cos += c;
    }
    match quadrant.rem_euclid(4) {
        0 => (cos, sin),
        1 => (-sin, cos),
        2 => (-cos, -sin),
        _ => (sin, -cos),
    }
}

pub(super) fn prepare(
    id: EntityIdV2,
    frame: Plane,
    start: f64,
    end: f64,
    height: f64,
    turns: f64,
    tolerance: f64,
) -> Result<KernelCommandV2, String> {
    let frame = RigidPlacement::try_from(frame).map_err(|e| e.to_string())?.frame();
    let radius = start.max(end);
    let sweep = TAU * turns;
    if ![start, end, height, sweep, tolerance].into_iter().all(f64::is_finite)
        || start < 0. || end < 0. || radius == 0. || sweep == 0. || tolerance <= 0.
    {
        return Err("Supply finite nonnegative radii with at least one positive, nonzero turns and a positive tolerance.".into());
    }
    let radial_change = end - start;
    let Vec3 { x, y, z } = frame.origin;
    let origin = x.abs().max(y.abs()).max(z.abs());
    // The Hermite remainder pairs with any unit direction, so its scalar
    // bound also bounds the vector norm. The sixth derivative of a span
    // has perpendicular contributions r*dθ^6 and 6*dr*dθ^5; linear height
    // contributes nothing. max |u^3(u-1)^3| / 6! = 1/46,080.
    let error = |n: usize| {
        let angular = sweep.abs() / n as f64;
        let growth = radial_change.abs() / n as f64;
        let q = angular * angular;
        let fifth = (angular / 46_080.) * q * q;
        let a = (radius * angular) * fifth;
        let b = (growth * fifth) * 6.;
        let scale = a.max(b);
        let hermite = if scale == 0. || !scale.is_finite() {
            scale
        } else {
            let (a, b) = (a / scale, b / scale);
            scale * (a * a + b * b).sqrt()
        };
        // Reserve floating-point budget for phase reduction, the first and
        // second derivative terms in the poles, and the last world translation.
        let eps = f64::EPSILON;
        let local = (64. * eps * radius + 64. * eps * height.abs()
            + (64. * eps * radius) * sweep.abs()) * (1. + angular).powi(2);
        hermite + local + 2. * eps * origin
    };
    if !(error(MAX_SPANS) <= tolerance) {
        return Err("Requested spiral tolerance exceeds native spline or coordinate precision; use a larger tolerance.".into());
    }
    let (mut low, mut high) = (1, MAX_SPANS);
    while low < high {
        let mid = low + (high - low) / 2;
        if error(mid) <= tolerance { high = mid; } else { low = mid + 1; }
    }
    let n = low;
    let step = 1. / n as f64;
    let angle_step = sweep * step;
    let radius_step = radial_change * step;
    let height_step = height * step;
    let jet = |i: usize| {
        let t = i as f64 / n as f64;
        let r = if i == n { end } else { start + radial_change * t };
        let (c, s) = direction(turns * t);
        let radial = Vec3::new(c, s, 0.);
        let tangent = Vec3::new(-s, c, 0.);
        let point = radial * r + Vec3::new(0., 0., height * t);
        let d = radial * radius_step + tangent * (r * angle_step) + Vec3::new(0., 0., height_step);
        let dd = tangent * (2. * radius_step * angle_step) - radial * ((r * angle_step) * angle_step);
        (point, d, dd)
    };
    let world = |p: Vec3| {
        let v = frame.x_axis * p.x + frame.y_axis * p.y + frame.normal * p.z;
        let p = frame.origin + v;
        [p.x, p.y, p.z, 1.]
    };
    let mut knots = Vec::with_capacity(DEGREE * n + DEGREE + 2);
    knots.extend([0.; DEGREE + 1]);
    let mut controls = Vec::with_capacity(DEGREE * n + 1);
    let mut first = jet(0);
    controls.push(world(first.0));
    for i in 1..=n {
        let (p, d, dd) = first;
        first = jet(i);
        let (q, e, ee) = first;
        controls.extend([
            world(p + d * 0.2),
            world(p + d * 0.4 + dd * 0.05),
            world(q - e * 0.4 + ee * 0.05),
            world(q - e * 0.2),
            world(q),
        ]);
        if i < n { knots.extend([i as f64 / n as f64; DEGREE]); }
    }
    knots.extend([1.; DEGREE + 1]);
    if !controls.iter().flatten().all(|v| v.is_finite()) {
        return Err("Spiral coordinates cannot be represented at this location.".into());
    }
    Ok(KernelCommandV2::NurbsCurve { id, degree: DEGREE, knots, controls, closed: false })
}
