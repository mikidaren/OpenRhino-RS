//! Fixed binary64 arithmetic for authored SubD ring coordinates. Host libm and
//! Wasm can round atan2/sin_cos differently, even for the same model point.
use std::f64::consts::{FRAC_PI_2, PI, TAU};

// Trailing bits of π/2 and 2π after their nearest binary64 constants.
const HALF_PI_TAIL: f64 = 6.123233995736766e-17;
const TAU_TAIL: f64 = 4. * HALF_PI_TAIL;

pub(crate) fn bearing(x: f64, y: f64) -> f64 {
    let (ax, ay) = (x.abs(), y.abs());
    let high = ax.max(ay);
    if high == 0. {
        return 0.;
    }
    let ratio = ax.min(ay) / high;
    // tan(atan(ratio)/2) <= sqrt(2)-1; the alternating series below
    // therefore has a tail below 1e-19 radians before roundoff.
    let t = ratio / (1. + (1. + ratio * ratio).sqrt());
    let step = -t * t;
    let (mut term, mut sum) = (t, t);
    for n in 1..=23 {
        term *= step;
        sum += term / (2 * n + 1) as f64;
    }
    let a = 2. * sum;
    let a = if ay > ax { FRAC_PI_2 - a } else { a };
    let a = if x < 0. { PI - a } else { a };
    if y < 0. {
        -a
    } else {
        a
    }
}

pub(crate) fn sin_cos(angle: f64) -> (f64, f64) {
    // Reduce whole turns first so the quadrant stays a small integer even
    // when the finite authored arc interval uses a large unwrapped parameter.
    let turns = (angle / TAU).round();
    let principal = (-turns).mul_add(TAU_TAIL, (-turns).mul_add(TAU, angle));
    let q = (principal / FRAC_PI_2).round() as i32;
    let qf = f64::from(q);
    let x = (-qf).mul_add(HALF_PI_TAIL, (-qf).mul_add(FRAC_PI_2, principal));
    // Same quadrant/Taylor scheme as native Divide, with compensated
    // reduction for finite authored ring angles.
    let step = -x * x;
    let (mut sin, mut cos, mut st, mut ct) = (x, 1., x, 1.);
    for k in 1..=12 {
        let n = 2. * k as f64;
        st *= step / (n * (n + 1.));
        ct *= step / ((n - 1.) * n);
        sin += st;
        cos += ct;
    }
    match q.rem_euclid(4) {
        0 => (sin, cos),
        1 => (cos, -sin),
        2 => (-sin, -cos),
        _ => (-cos, sin),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_subd_angles_cover_every_ring_quadrant() {
        for n in 4..=64 {
            for i in 0..n {
                let angle = TAU * i as f64 / n as f64;
                let (s, c) = sin_cos(angle);
                let (want_s, want_c) = angle.sin_cos();
                assert!((s - want_s).abs() < 3e-15);
                assert!((c - want_c).abs() < 3e-15);
                let (s2, c2) = sin_cos(bearing(c, s));
                assert!((s2 - want_s).abs() < 3e-15);
                assert!((c2 - want_c).abs() < 3e-15);
            }
        }
    }
}
