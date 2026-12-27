//! Deterministic bounded binary64 angular evaluation for authored circular
//! rail parameters and their standard-archive derived bounds. The exact
//! master frame and radius are never rounded or fitted. Native libc and
//! wasm compiler-builtins can differ by an ULP even for the same arguments;
//! these explicit reduced series use the same IEEE operations on both.
//!
//! Only the new certified rail and curved archive routes opt in. Existing
//! general trigonometric geometry and strict millimetre certificates do not
//! change their math path.
use std::f64::consts::{FRAC_PI_2, FRAC_PI_4, PI};

// Split constants: the high part of pi/2 is truncated to 33 significant
// bits, so k*PIO2_HIGH is exact for integer |k| <= 2^20. The low part
// represents the remaining mathematical angle, not the rounding error of dx.
const PIO2_HIGH: f64 = 1.57079632673412561417;
const PIO2_LOW: f64 = 6.07710050650619224932e-11;
const HALF_PI_TAIL: f64 = 6.12323399573676603587e-17;
const QUARTER_PI_TAIL: f64 = HALF_PI_TAIL / 2.;
const PI_TAIL: f64 = 2. * HALF_PI_TAIL;
const TAN_PI_8: f64 = 0.4142135623730950488;

// In |z| <= tan(pi/8), the omitted 49th-degree term has magnitude less
// than 4e-21. Split the leading term to avoid unnecessary cancellation.
fn atan_small(z: f64) -> f64 {
    let zz = z * z;
    let mut tail = -1. / 47.;
    for n in (1..23).rev() {
        let c = if n % 2 == 0 { 1. } else { -1. } / f64::from(2 * n + 1);
        tail = c + zz * tail;
    }
    z + z * zz * tail
}

fn atan_unit(x: f64) -> f64 {
    if x > TAN_PI_8 {
        FRAC_PI_4 + (QUARTER_PI_TAIL + atan_small((x - 1.) / (x + 1.)))
    } else {
        atan_small(x)
    }
}

/// Principal signed angle of a finite direction, with exact axis constants
/// and IEEE sign at zero. Division always takes the smaller/larger
/// magnitude; no overflow when computing slope.
pub(crate) fn atan2(y: f64, x: f64) -> f64 {
    if x.is_nan() || y.is_nan() {
        return f64::NAN;
    }
    if y == 0. {
        return if x.is_sign_negative() {
            PI.copysign(y)
        } else {
            y
        };
    }
    if x == 0. || y.is_infinite() && !x.is_infinite() {
        return FRAC_PI_2.copysign(y);
    }
    let a = x.abs();
    let b = y.abs();
    let theta = if a == b {
        FRAC_PI_4
    } else if b > a {
        FRAC_PI_2 + (HALF_PI_TAIL - atan_unit(a / b))
    } else {
        atan_unit(b / a)
    };
    let theta = if x.is_sign_negative() {
        PI + (PI_TAIL - theta)
    } else {
        theta
    };
    theta.copysign(y)
}

/// Circular section evaluator. The newly authored rail/trim parameters
/// have small spans/phases; this bounded reduction is valid up to 2^20
/// radians and leaves any pre-existing very large arbitrary imported angle
/// on its historical platform path (not silently clamped or reparameterized).
/// Reduction gives |r| <= pi/4; sine and cosine series through degree
/// 21/20 have truncation error below 3e-23 on this interval.
pub(crate) fn sin_cos(angle: f64) -> (f64, f64) {
    if !angle.is_finite() || angle.abs() > 1_048_576. {
        return angle.sin_cos();
    }
    if angle == 0. {
        return (angle, 1.);
    }
    let k = (angle / FRAC_PI_2).round();
    let r = (angle - k * PIO2_HIGH) - k * PIO2_LOW;
    let z = r * r;
    let mut s = 1. / 51_090_942_171_709_440_000.; // 1/21!
    let mut c = 1. / 2_432_902_008_176_640_000.; // 1/20!
                                                 // Horner coefficients from the exact reciprocal factorials rounded
                                                 // once to binary64, evaluated with no host libm or fused shortcut.
    for (a, b) in [
        (-1. / 121_645_100_408_832_000., -1. / 6_402_373_705_728_000.),
        (1. / 355_687_428_096_000., 1. / 20_922_789_888_000.),
        (-1. / 1_307_674_368_000., -1. / 87_178_291_200.),
        (1. / 6_227_020_800., 1. / 479_001_600.),
        (-1. / 39_916_800., -1. / 3_628_800.),
        (1. / 362_880., 1. / 40_320.),
        (-1. / 5_040., -1. / 720.),
        (1. / 120., 1. / 24.),
        (-1. / 6., -1. / 2.),
    ] {
        s = a + z * s;
        c = b + z * c;
    }
    let sine = r + r * z * s;
    let cosine = 1. + z * c;
    match (k as i32).rem_euclid(4) {
        0 => (sine, cosine),
        1 => (cosine, -sine),
        2 => (-sine, -cosine),
        _ => (-cosine, sine),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn angle_branches_and_unit_circle_are_accurate() {
        assert_eq!(atan2(1., 0.).to_bits(), FRAC_PI_2.to_bits());
        assert_eq!(atan2(0., -1.).to_bits(), PI.to_bits());
        assert_eq!(atan2(-0., 1.).to_bits(), (-0.0_f64).to_bits());
        for i in -4000..=4000 {
            let a = f64::from(i) * PI / 1000.;
            let (s, c) = sin_cos(a);
            let (reference_s, reference_c) = a.sin_cos();
            assert!(
                (s - reference_s).abs() < 8e-16 && (c - reference_c).abs() < 8e-16,
                "{a}: {s},{c}"
            );
            let got = atan2(s, c);
            assert!(
                (got - reference_s.atan2(reference_c)).abs() < 1e-15,
                "{a}: {got}"
            );
            assert!((s * s + c * c - 1.).abs() < 8e-16);
        }
    }
}
