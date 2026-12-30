//! Six-plane irradiance at a point. Flux order +X,-X,+Y,-Y,+Z,-Z.
//! Isotropic sky, opaque diffuse grey surfaces, one reflection only.
use super::{rows, Still, Vec3};
use wasm_bindgen::prelude::*;

const SIGMA: f64 = 5.670374419e-8;
const WEIGHTS: [f64; 6] = [0.22, 0.22, 0.22, 0.22, 0.06, 0.06];
fn blackbody(c: f32) -> f64 {
    SIGMA * (f64::from(c) + 273.15).powi(4)
}

// Independent cosine-weighted secondary direction for each primary sample.
// Counter-based so the thread partition cannot affect a probe.
fn uniform(mut x: u32) -> f64 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846ca68b);
    ((x ^ (x >> 16)) as f64 + 0.5) / 4294967296.
}

fn secondary(n: Vec3, key: u32) -> Vec3 {
    let (u, v) = n.any_orthonormal_pair();
    let r2 = uniform(key);
    let (s, c) = (uniform(key ^ 0xa341316c) * std::f64::consts::TAU).sin_cos();
    n * (1. - r2).sqrt() as f32 + (u * c as f32 + v * s as f32) * r2.sqrt() as f32
}

struct Field<'a> {
    scene: &'a Still,
    surfaces: &'a [f32],
    sun: Vec3,
    dni: f64,
    dhi: f64,
    sky: f64,
    lower: f64,
}

impl Field<'_> {
    fn boundary(&self, d: Vec3) -> f64 {
        if d.z > 0. {
            self.sky
        } else {
            self.lower
        }
    }

    // Return pi times radiance for sky shortwave, reflected shortwave, longwave.
    fn incident(&self, p: Vec3, d: Vec3, key: u32) -> [f64; 3] {
        let Some(hit) = self.scene.cast(p, d) else {
            return [if d.z > 0. { self.dhi } else { 0. }, 0., self.boundary(d)];
        };
        let m = &self.surfaces[3 * hit.face.index..];
        let rho = f64::from(m[0]);
        let eps = f64::from(m[1]);
        let n = hit.normal;
        let q = p + d * hit.distance + n * self.scene.scene.epsilon;
        let cosine = f64::from(n.dot(self.sun).clamp(0., 1.));
        let mut beam = 0.;
        if rho * self.dni * cosine > 0. && self.scene.cast(q, self.sun).is_none() {
            beam = self.dni * cosine;
        }
        let mut lw = eps * blackbody(m[2]);
        if eps < 1. || rho * self.dhi > 0. {
            let r = secondary(n, key);
            if let Some(other) = self.scene.cast(q, r) {
                let back = &self.surfaces[3 * other.face.index..];
                lw += (1. - eps) * f64::from(back[1]) * blackbody(back[2]);
            } else {
                if r.z > 0. {
                    beam += self.dhi;
                }
                lw += (1. - eps) * self.boundary(r);
            }
        }
        [0., rho * beam, lw]
    }
}

#[wasm_bindgen]
impl Still {
    /// Environment: sun xyz, DNI, DHI, sky °C, lower boundary °C, body SW
    /// absorptivity and LW emissivity. Surface triples per source triangle:
    /// albedo, emissivity, °C. Each row: six [direct, diffuse, reflected, LW]
    /// in W/m² and standing-person MRT in °C. Model axes are fixed.
    pub fn radiant_flux(
        &self,
        probes: &[f32],
        surfaces: &[f32],
        environment: &[f32],
        samples: u32,
        limit: usize,
    ) -> Result<Vec<f64>, String> {
        let e = environment;
        if samples < 8
            || e.len() != 9
            || !e.iter().all(|x| x.is_finite())
            || e[3] < 0.
            || e[4] < 0.
            || e[5] <= -273.15
            || e[6] <= -273.15
            || !(0. ..=1.).contains(&e[7])
            || e[8] <= 0.
            || e[8] > 1.
            || surfaces.len() != 3 * self.scene.source_faces()
            || surfaces.chunks_exact(3).any(|m| {
                !(0. ..=1.).contains(&m[0])
                    || !(0. ..=1.).contains(&m[1])
                    || !m[2].is_finite()
                    || m[2] <= -273.15
            })
        {
            return Err("Invalid radiant forcing, material or sampling count".into());
        }
        let sun = Vec3::from_slice(e)
            .try_normalize()
            .ok_or("Invalid sun direction")?;
        let field = Field {
            scene: self,
            surfaces,
            sun,
            dni: if sun.z > 0. { e[3].into() } else { 0. },
            dhi: e[4].into(),
            sky: blackbody(e[5]),
            lower: blackbody(e[6]),
        };
        let golden = std::f64::consts::PI * (3. - 5_f64.sqrt());
        rows(probes, limit, |p, _| {
            let mut out = [0.; 25];
            let mut weights = [0.; 6];
            let beam = if field.dni > 0. && self.cast(p, sun).is_none() {
                field.dni
            } else {
                0.
            };
            for i in 0..samples {
                let z = (i as f64 + 0.5) / samples as f64;
                let (s, c) = (golden * i as f64).sin_cos();
                let r = (1. - z * z).sqrt();
                let v = Vec3::new((r * c) as f32, (r * s) as f32, z as f32);
                for (side, d) in [v, -v].into_iter().enumerate() {
                    let flux = field.incident(p, d, i.wrapping_mul(2) + side as u32);
                    for (axis, x) in d.to_array().into_iter().enumerate() {
                        let face = 2 * axis + usize::from(x < 0.);
                        let w = f64::from(x.abs());
                        weights[face] += w;
                        for j in 0..3 {
                            out[face * 4 + 1 + j] += w * flux[j];
                        }
                    }
                }
            }
            let mut absorbed = 0.;
            for k in 0..6 {
                let a = &mut out[4 * k..4 * k + 4];
                let cosine = sun[k / 2] * if k % 2 == 0 { 1. } else { -1. };
                a[0] = beam * f64::from(cosine.max(0.));
                for x in &mut a[1..] {
                    *x /= weights[k];
                }
                absorbed +=
                    WEIGHTS[k] * (a[3] + (a[0] + a[1] + a[2]) * f64::from(e[7]) / f64::from(e[8]));
            }
            out[24] = (absorbed / SIGMA).sqrt().sqrt() - 273.15;
            out
        })
    }
}
