//! Compact direct-light studio response.
//!
//! Approximations: Lambert diffuse with a Schlick energy split, a GGX normal
//! distribution using Smith-Schlick geometry, constant 0.04 dielectric F0
//! mixed toward the base color for metals, a fixed low-frequency dielectric
//! fill, and a broad base-tinted metal softbox. The key specular lobe is
//! softly saturated so smooth plastic does not clip to white. Inputs are
//! sanitized; no allocation, trig, or exp per pixel.

const PI: f64 = std::f64::consts::PI;
const F0_DIELECTRIC: f64 = 0.04;
const MIN_ROUGHNESS: f64 = 0.045;
const EPS: f64 = 1.0e-4;

#[inline]
fn unit(x: f64) -> f64 {
    if x.is_finite() { x.clamp(0.0, 1.0) } else { 0.0 }
}

#[inline]
fn mix(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

#[inline]
fn pow5(x: f64) -> f64 {
    let x2 = x * x;
    x2 * x2 * x
}

pub(crate) fn response(
    base: [f64; 3],
    diffuse: [f64; 3],
    roughness: f64,
    metalness: f64,
    dots: [f64; 4],
) -> ([f64; 3], [f64; 3]) {
    let base = [unit(base[0]), unit(base[1]), unit(base[2])];
    let light = [unit(diffuse[0]), unit(diffuse[1]), unit(diffuse[2])];
    let rough = unit(roughness).clamp(MIN_ROUGHNESS, 1.0);
    let metal = unit(metalness);
    let n_dot_l = unit(dots[0]);
    let n_dot_v = unit(dots[1]).max(EPS);
    let n_dot_h = unit(dots[2]);
    let v_dot_h = unit(dots[3]);

    // GGX NDF plus a cheap Smith-Schlick visibility term. Clamp the
    // denominator before squaring so the face-on lobe does not collapse.
    let alpha = rough * rough;
    let alpha2 = alpha * alpha;
    let nh2 = n_dot_h * n_dot_h;
    let denom = (nh2 * (alpha2 - 1.0) + 1.0).max(1.0e-6);
    let distribution = alpha2 / (PI * denom * denom);
    let k = 0.125 * (rough + 1.0) * (rough + 1.0);
    let gl = n_dot_l / (n_dot_l * (1.0 - k) + k + EPS);
    let gv = n_dot_v / (n_dot_v * (1.0 - k) + k + EPS);
    let visibility = gl * gv * 0.25 / n_dot_v;

    // A faint, broad fill keeps dielectric sky readable; metals use softbox.
    let fill = (0.022 + 0.018 * (1.0 - rough)) * (0.45 + 0.55 * n_dot_v);
    let mut multiplier = [0.0; 3];
    let mut specular = [0.0; 3];
    for i in 0..3 {
        let f0 = mix(F0_DIELECTRIC, base[i], metal);
        // Weak view Fresnel for the prelit diffuse; keeps sky fill nonzero.
        let fresnel_d = f0 + (1.0 - f0) * pow5(1.0 - n_dot_v);
        let diffuse_energy = (1.0 - metal) * (1.0 - 0.5 * fresnel_d);
        multiplier[i] = light[i] * diffuse_energy;

        let fresnel = f0 + (1.0 - f0) * pow5(1.0 - v_dot_h);
        let key = fresnel * distribution * visibility * light[i];
        let cap = mix(0.56, 0.82, metal);
        let soft_key = key / (1.0 + key / cap);
        // Keep the old faint fill for dielectrics; metals get a broad,
        // base-tinted softbox in output space instead of the dim lift.
        let ambient_d = fill * 0.10 * light[i];
        let softbox = (0.51 + 0.13 * (1.0 - rough)) * (0.68 + 0.32 * n_dot_v);
        let ambient_m = base[i] * softbox * (light[i] / 0.70);
        let ambient = mix(ambient_d, ambient_m, metal);
        specular[i] = (soft_key + ambient).min(0.85);
    }
    (multiplier, specular)
}
