//! Shared native roof curves. Old Web and Rust pin IDs retain their distinct
//! geometric meaning. Catenary is a measured spline approximation; the two
//! conics use genuine quadratic (rational for hyperbola) supports.
use crate::PinValue;
use std::collections::HashSet;
use tomo_geom::Vec3;
use tomo_nurbs::{brep::v2::Curve3D, ControlPoint, NurbsCurve};

type R<T> = Result<T, String>;
const SAMPLE_ERROR_M: f64 = 0.001;
const MAX_SAMPLES: usize = 256;

pub(super) fn roof_mode(
    kind: &str,
    present: &HashSet<String>,
    explicit: Option<&str>,
) -> R<String> {
    let (web, native, default, old) = match kind {
        "curve.catenary" => (
            &["from", "to", "sag", "samples"][..],
            &["origin", "end", "length", "count"][..],
            "legacy_sag",
            "length",
        ),
        "curve.parabola" => (
            &["axis", "up", "span", "height", "samples"][..],
            &["origin", "length", "count"][..],
            "span",
            "focus",
        ),
        "curve.hyperbola" => (
            &["axis", "up", "a", "b", "extent", "samples"][..],
            &["radius", "height", "length", "count"][..],
            "legacy_axes",
            "xy",
        ),
        _ => return Err("unknown roof curve".into()),
    };
    if let Some(m) = explicit {
        let legal = match kind {
            "curve.catenary" => matches!(m, "sag" | "legacy_sag" | "length"),
            "curve.parabola" => matches!(m, "span" | "focus"),
            _ => matches!(m, "axes" | "legacy_axes" | "xy"),
        };
        return legal
            .then(|| m.to_owned())
            .ok_or_else(|| "Choose a roof curve mode".into());
    }
    let w = web.iter().any(|k| present.contains(*k));
    let n = native.iter().any(|k| present.contains(*k));
    if w && n {
        return Err("Both old parameter sets are present; choose a curve mode".into());
    }
    Ok(if w { default } else { old }.into())
}
fn finite(p: Vec3) -> bool {
    p.x.is_finite() && p.y.is_finite() && p.z.is_finite()
}
fn unit(p: Vec3) -> R<Vec3> {
    let l = p.length();
    if !finite(p) || !l.is_finite() || l == 0. {
        return Err("Expected a nonzero finite direction".into());
    }
    Ok(p * (1. / l))
}
fn frame(u: Vec3, v: Vec3) -> R<(Vec3, Vec3)> {
    let u = unit(u)?;
    let v = unit(v - u * v.dot(u))?;
    Ok((u, v))
}
fn quad(p: [Vec3; 3], w: [f64; 3]) -> R<Curve3D> {
    if !p.into_iter().all(finite) || !w.into_iter().all(|x| x.is_finite() && x > 0.) {
        return Err("Curve coordinates or weights are not representable".into());
    }
    NurbsCurve::new(
        2,
        vec![0., 0., 0., 1., 1., 1.],
        p.into_iter()
            .zip(w)
            .map(|(p, w)| ControlPoint::new(p, w))
            .collect(),
        false,
    )
    .map(|curve| Curve3D::NurbsCurve { curve })
    .map_err(|e| e.to_string())
}
fn line(start: Vec3, end: Vec3) -> R<Curve3D> {
    if start == end || !finite(start) || !finite(end) {
        Err("Curve endpoints must be distinct and finite".into())
    } else {
        Ok(Curve3D::Line { start, end })
    }
}
fn sinhc(x: f64) -> f64 {
    if x.abs() < 1e-4 {
        1. + x * x / 6. + x.powi(4) / 120.
    } else {
        x.sinh() / x
    }
}
fn root_u(target: f64, length: bool) -> R<f64> {
    let eval = |u: f64| {
        if length {
            sinhc(u)
        } else {
            2. * (0.5 * u).sinh().powi(2) / u
        }
    };
    if !target.is_finite() {
        return Err("Curve length or sag exceeds finite coordinates".into());
    }
    let mut lo = 0.;
    let mut hi = 1.;
    while eval(hi) < target {
        hi *= 2.;
        if hi > 1024. {
            return Err("Curve cannot be represented as finite coordinates".into());
        }
    }
    for _ in 0..120 {
        let m = (lo + hi) * 0.5;
        if eval(m) < target {
            lo = m;
        } else {
            hi = m;
        }
    }
    Ok((lo + hi) * 0.5)
}
fn catenary(start: Vec3, end: Vec3, value: f64, mode: &str, initial: usize) -> R<Curve3D> {
    let chord = end - start;
    let d = chord.length();
    let axis = unit(chord)?;
    let half = d * 0.5;
    let length = mode == "length";
    let val = if mode == "legacy_sag" {
        value.abs().max(0.001)
    } else {
        value
    };
    // A diagonal chord can acquire a last-bit rounding residual. Only
    // lengths genuinely shorter than the chord are invalid.
    let chord_roundoff = 8. * f64::EPSILON * d;
    if !val.is_finite() || val < 0. || length && val < d - chord_roundoff {
        return Err("Use nonnegative sag or arc length at least the chord length".into());
    }
    if (!length && val == 0.) || (length && val <= d) {
        return line(start, end);
    }
    let u = root_u(if length { val / d } else { val / half }, length)?;
    let mut drop = -Vec3::unit_z() - axis * axis.dot(-Vec3::unit_z());
    let legacy = mode == "legacy_sag";
    let threshold = if legacy { 1e-6 } else { 1e-9 };
    if drop.length() < threshold {
        let y = if legacy {
            Vec3::unit_y()
        } else {
            -Vec3::unit_y()
        };
        drop = y - axis * y.dot(axis);
    }
    let drop = unit(drop)?;
    // Difference of cosh values without catastrophic cancellation at low sag.
    let lift = |t: f64| 2. * (half / u) * (u * t).sinh() * (u * (1. - t)).sinh();
    let mut count = initial.clamp(5, MAX_SAMPLES);
    loop {
        let points = (0..count)
            .map(|i| {
                let t = i as f64 / (count - 1) as f64;
                start + chord * t + drop * lift(t)
            })
            .collect::<Vec<_>>();
        if !points.iter().copied().all(finite) {
            return Err("Catenary coordinates exceed finite range".into());
        }
        if let Ok(curve) = NurbsCurve::interpolate_cubic(&points, false) {
            let (a, b) = curve.domain();
            let mut error = 0f64;
            let mut station = 0.;
            let mut monotone = true;
            // Measured, not a proof of the continuous error bound. Test the
            // native support in world coordinates rather than its display mesh.
            for j in 0..=2048 {
                let p = curve.evaluate(a + (b - a) * j as f64 / 2048.);
                let t = (p - start).dot(axis) / d;
                let delta = p - (start + chord * t + drop * lift(t.clamp(0., 1.)));
                error = error.max(delta.length());
                monotone &= finite(p) && t + 1e-10 >= station;
                station = t;
            }
            if monotone
                && error <= SAMPLE_ERROR_M
                && curve.start_point().distance(start) <= 1e-9
                && curve.end_point().distance(end) <= 1e-9
            {
                return Ok(Curve3D::NurbsCurve { curve });
            }
        }
        if count == MAX_SAMPLES {
            return Err(
                "Catenary spline did not meet the sampled 1 mm target; adjust span or sag".into(),
            );
        }
        count = (2 * count - 1).min(MAX_SAMPLES);
    }
}

pub(super) fn build(
    kind: &str,
    present: &HashSet<String>,
    mut read: impl FnMut(&str) -> R<PinValue>,
) -> R<Curve3D> {
    let explicit = if present.contains("mode") {
        Some(
            read("mode")?
                .as_str()
                .ok_or("Expected a curve mode")?
                .to_owned(),
        )
    } else {
        None
    };
    let mode = roof_mode(kind, present, explicit.as_deref())?;
    let mut read = |pin: &str| read(pin);
    macro_rules! point {
        ($p:expr) => {{
            let v = read($p)?
                .as_vec3()
                .ok_or_else(|| format!("Expected a point or direction on {}", $p))?;
            if !finite(v) {
                return Err(format!("Nonfinite point on {}", $p));
            }
            v
        }};
    }
    macro_rules! num {
        ($p:expr) => {{
            let v = read($p)?
                .as_f64()
                .ok_or_else(|| format!("Expected a number on {}", $p))?;
            if !v.is_finite() {
                return Err(format!("Nonfinite number on {}", $p));
            }
            v
        }};
    }
    Ok(match kind {
        "curve.catenary" => {
            let (start, end, val, count) = if mode == "length" {
                (
                    point!("origin"),
                    point!("end"),
                    num!("length"),
                    num!("count").clamp(2., 256.) as usize,
                )
            } else {
                (
                    point!("from"),
                    point!("to"),
                    num!("sag"),
                    num!("samples").clamp(4., 255.) as usize + 1,
                )
            };
            catenary(start, end, val, &mode, count)?
        }
        "curve.parabola" => {
            if mode == "focus" {
                let vertex = point!("origin");
                let focus = if present.contains("center") {
                    point!("center")
                } else {
                    Vec3::new(0., 0., 2.)
                };
                let axis = focus - vertex;
                let f = axis.length();
                let a = unit(axis)?;
                let extent = num!("length");
                if extent <= 0. {
                    return Err("Half span must be positive".into());
                }
                // Match the existing native vertex/focus deterministic basis.
                let mut base = Vec3::unit_x();
                for candidate in [Vec3::unit_y(), Vec3::unit_z()] {
                    if candidate.dot(a).abs() < base.dot(a).abs() {
                        base = candidate;
                    }
                }
                let u = unit(base - a * base.dot(a))?;
                let h = extent * extent / (4. * f);
                quad(
                    [
                        vertex - u * extent + a * h,
                        vertex - a * h,
                        vertex + u * extent + a * h,
                    ],
                    [1.; 3],
                )?
            } else {
                let c = point!("center");
                let (u, v) = frame(point!("axis"), point!("up"))?;
                let half = num!("span") * 0.5;
                let h = num!("height");
                if half == 0. {
                    return Err("Span must be nonzero".into());
                }
                if h == 0. {
                    line(c - u * half, c + u * half)?
                } else {
                    quad([c - u * half, c + v * (2. * h), c + u * half], [1.; 3])?
                }
            }
        }
        "curve.hyperbola" => {
            let c = point!("center");
            let (u, v, a, b, t) = if mode == "xy" {
                (
                    Vec3::unit_x(),
                    Vec3::unit_y(),
                    num!("radius"),
                    num!("height"),
                    num!("length"),
                )
            } else {
                let (u, v) = frame(point!("axis"), point!("up"))?;
                let a = num!("a");
                let b = num!("b");
                let t = num!("extent");
                if mode == "legacy_axes" {
                    (u, v, a.abs().max(0.01), b.abs().max(0.01), t)
                } else {
                    (u, v, a, b, t)
                }
            };
            if a <= 0. || b <= 0. || t <= 0. {
                return Err("Semi-axes and extent must be positive".into());
            }
            let r = (t * 0.5).tanh();
            let w0 = 1. - r * r;
            let w1 = 1. + r * r;
            let endpoint = c + u * (a * w1 / w0);
            let delta = v * (2. * b * r / w0);
            let mid = c + u * (a * w0 / w1);
            quad([endpoint - delta, mid, endpoint + delta], [w0, w1, w0])?
        }
        _ => return Err("Unknown roof curve".into()),
    })
}
