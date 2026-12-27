//! Fixed binary64 arithmetic for authored angle witnesses. Host libm and
//! Wasm can round atan2/sin_cos differently, even for the same model point.
use std::f64::consts::{FRAC_PI_2, PI, TAU};

// Trailing bits of π/2 and 2π after their nearest binary64 constants.
const HALF_PI_TAIL: f64 = 6.123233995736766e-17;
const TAU_TAIL: f64 = 4. * HALF_PI_TAIL;

pub(super) fn bearing(x: f64, y: f64) -> f64 {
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
    if y < 0. { -a } else { a }
}

/// Add whole turns without discarding the low part of a large turn product.
pub(super) fn add_turns(angle: f64, turns: f64) -> f64 {
    let base = turns * TAU;
    let error = turns.mul_add(TAU, -base);
    base + (angle + turns.mul_add(TAU_TAIL, error))
}

/// Select the unique lift within the authored arc interval rather than
/// changing its angular origin or clipping the station to an endpoint.
pub(super) fn interior_phase(bearing: f64, lo: f64, hi: f64) -> Option<f64> {
    let middle = lo + (hi - lo) * 0.5;
    let nearest = ((middle - bearing) / TAU).round();
    // At large unwrapped angles, rounding the turn estimate at a half-turn
    // boundary can choose an adjacent revolution. Test the adjacent lifts.
    [nearest, nearest - 1., nearest + 1.]
        .into_iter()
        .map(|turns| add_turns(bearing, turns))
        .find(|&phase| lo < phase && phase < hi)
}

pub(super) fn sin_cos(angle: f64) -> (f64, f64) {
    // Reduce whole turns first so the quadrant stays a small integer even
    // when the finite authored arc interval uses a large unwrapped parameter.
    let turns = (angle / TAU).round();
    let principal = (-turns).mul_add(TAU_TAIL, (-turns).mul_add(TAU, angle));
    let q = (principal / FRAC_PI_2).round() as i32;
    let qf = f64::from(q);
    let x = (-qf).mul_add(HALF_PI_TAIL, (-qf).mul_add(FRAC_PI_2, principal));
    // Same quadrant/Taylor scheme as native Divide, with compensated
    // reduction for arbitrary finite authored arc parameters.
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

pub(super) fn radial_distance(x: f64, y: f64) -> f64 {
    let scale = x.abs().max(y.abs());
    if scale == 0. {
        return 0.;
    }
    let (u, v) = (x / scale, y / scale);
    scale * (u * u + v * v).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bearing_and_validation_trig_follow_the_circle_without_a_libm_witness() {
        for i in -1440..=1440 {
            let angle = f64::from(i) * PI / 720.;
            let (s, c) = angle.sin_cos();
            let actual = bearing(c, s);
            let (got_s, got_c) = sin_cos(actual);
            assert!((got_s - s).abs() < 3e-15, "{i}: sin");
            assert!((got_c - c).abs() < 3e-15, "{i}: cos");
        }
        // Arc parameters may carry large whole-turn offsets. Do not reduce
        // them with an uncompensated remainder of the binary64 value of τ.
        for angle in [-1e15, -1e9, 1e9, 1e15] {
            let (s, c) = sin_cos(angle);
            let (want_s, want_c) = angle.sin_cos();
            assert!((s - want_s).abs() < 3e-15);
            assert!((c - want_c).abs() < 3e-15);
            let turns = (angle / TAU).round();
            assert_eq!(add_turns(bearing(c, s), turns), angle);
        }
    }
}
