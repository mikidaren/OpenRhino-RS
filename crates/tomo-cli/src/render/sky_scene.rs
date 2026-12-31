//! Deterministic CPU sky radiance sampled on world-space directions.
//! The finite atmospheric density layer and presets reuse the desktop
//! weather model. This presentation module never inserts model geometry.
use crate::scene::CliResult;
use serde::{Deserialize, Serialize};
use tomo_geom::Vec3;

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub(crate) enum CloudShape {
    Cumulus,
    Stratus,
    Cirrus,
}

/// Static weather scene; time advancement is authored, not wall-clock based.
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct SkySettings {
    pub shape: CloudShape,
    /// Percent of the procedural layer occupied by clouds, as in desktop.
    pub coverage: f64,
    pub density: f64,
    pub altitude_m: f64,
    pub thickness_m: f64,
    pub scale_m: f64,
    pub softness: f64,
    pub brightness: f64,
    pub seed: u32,
    pub offset_east_m: f64,
    pub offset_north_m: f64,
}
impl Default for SkySettings {
    fn default() -> Self {
        Self {
            shape: CloudShape::Cumulus,
            coverage: 0.,
            density: 0.7,
            altitude_m: 1500.,
            thickness_m: 650.,
            scale_m: 1200.,
            softness: 0.35,
            brightness: 1.,
            seed: 17,
            offset_east_m: 0.,
            offset_north_m: 0.,
        }
    }
}
impl SkySettings {
    pub fn validate(self) -> CliResult<Self> {
        if !(0. ..=100.).contains(&self.coverage)
            || !(0. ..=1.).contains(&self.density)
            || !(0. ..=1.).contains(&self.softness)
            || !self.altitude_m.is_finite()
            || self.altitude_m <= 0.
            || !self.thickness_m.is_finite()
            || self.thickness_m <= 0.
            || !self.scale_m.is_finite()
            || self.scale_m <= 0.
            || !self.brightness.is_finite()
            || self.brightness < 0.
            || !self.offset_east_m.is_finite()
            || !self.offset_north_m.is_finite()
            || !(self.altitude_m + self.thickness_m).is_finite()
        {
            return Err("render scene: sky requires coverage 0..100, density/softness 0..1, positive finite cloud dimensions and nonnegative finite brightness".into());
        }
        Ok(self)
    }
}
fn clamp(x: f64) -> f64 {
    x.clamp(0., 1.)
}
fn smooth(x: f64) -> f64 {
    let t = clamp(x);
    t * t * (3. - 2. * t)
}
fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}
// Same integer lattice hash as desktop weather. Wrapping defines repeatable cells.
fn hash(x: i32, y: i32, z: i32, seed: u32) -> f64 {
    let mut h = (x as u32).wrapping_mul(73856093)
        ^ (y as u32).wrapping_mul(19349663)
        ^ (z as u32).wrapping_mul(83492791)
        ^ seed.wrapping_mul(1640531527);
    h = (h ^ (h >> 16)).wrapping_mul(0x045d9f3b);
    h = (h ^ (h >> 16)).wrapping_mul(0x045d9f3b);
    f64::from(h ^ (h >> 16)) / f64::from(u32::MAX)
}
fn cell(x: f64) -> (i32, f64) {
    let floor = x.floor();
    (
        floor.rem_euclid(4294967296.) as u32 as i32,
        smooth(x - floor),
    )
}
fn noise(x: f64, y: f64, z: f64, seed: u32) -> f64 {
    let (a, u) = cell(x);
    let (b, v) = cell(y);
    let (c, w) = cell(z);
    let xy = |k| {
        lerp(
            lerp(hash(a, b, k, seed), hash(a.wrapping_add(1), b, k, seed), u),
            lerp(
                hash(a, b.wrapping_add(1), k, seed),
                hash(a.wrapping_add(1), b.wrapping_add(1), k, seed),
                u,
            ),
            v,
        )
    };
    lerp(xy(c), xy(c.wrapping_add(1)), w)
}
fn cloud_shape(mut x: f64, mut y: f64, z: f64, s: SkySettings) -> f64 {
    if s.shape == CloudShape::Cirrus {
        x *= 0.28;
        y *= 1.8;
    }
    let vertical = z * match s.shape {
        CloudShape::Stratus => 0.65,
        CloudShape::Cirrus => 1.8,
        CloudShape::Cumulus => 1.25,
    };
    let broad = noise(x, y, vertical, s.seed);
    let detail = noise(
        2.1 * x + 8.,
        2.1 * y - 9.,
        2.1 * vertical + 3.,
        s.seed.wrapping_add(31),
    );
    let grain = noise(4.7 * x, 4.7 * y, 4.7 * vertical, s.seed.wrapping_add(67));
    let field = broad * 0.65 + detail * 0.26 + grain * 0.09;
    let edge = 0.04 + s.softness * 0.25;
    let threshold = 1. - s.coverage / 100.;
    let profile = if s.shape == CloudShape::Stratus {
        smooth(z * 8.) * smooth((1. - z) * 8.)
    } else {
        (std::f64::consts::PI * z).sin().max(0.).powf(0.65)
    };
    smooth((field - threshold + edge) / (2. * edge)) * profile
}
/// A finite sampled cloud layer approximates optical depth, not path tracing.
#[derive(Clone, Copy, Debug)]
pub(super) struct SkySample {
    pub rgb: [f64; 3],
    pub transmission: f64,
}
fn sample_base(s: SkySettings, ray: Vec3, observer: Vec3, sun: Option<Vec3>) -> SkySample {
    let ray = ray.normalize();
    let z = ray.z;
    let horizon = clamp(z).powf(0.35);
    let ground = clamp(-z * 5.);
    let daylight = sun.map_or(1., |d| smooth((d.z + 0.15) / 0.20));
    let clear = [
        lerp(0.64, 0.15, horizon),
        lerp(0.78, 0.36, horizon),
        lerp(0.91, 0.76, horizon),
    ];
    let night = [0.005, 0.009, 0.020];
    let mut rgb = std::array::from_fn(|i| {
        lerp(
            lerp(night[i], clear[i], daylight),
            [0.25, 0.27, 0.28][i] * daylight,
            ground,
        )
    });
    // Approximate broad forward scattering, separate from angular solar disc.
    if let Some(d) = sun.filter(|d| d.z > 0. && z > 0.) {
        let mu = ray.dot(d).clamp(-1., 1.);
        let glow = 0.09 * ((mu - 1.) / 0.055).exp() + 0.16 * ((mu - 1.) / 0.006).exp();
        for (i, channel) in rgb.iter_mut().enumerate() {
            *channel += [1., 0.92, 0.78][i] * glow;
        }
    }
    let mut transmitted = 1.;
    let mut light = 0.;
    // Actual observer world altitude and horizontal position. Finite horizon
    // fade avoids singular cloud layer projection at grazing rays.
    if s.coverage > 0. && s.density > 0. && z > 0.012 && observer.z < s.altitude_m + s.thickness_m {
        let base = s.altitude_m.max(observer.z);
        let extent = s.altitude_m + s.thickness_m - base;
        const STEPS: usize = 12; // desktop high-quality weather layer
        for k in 0..STEPS {
            if transmitted < 0.015 {
                break;
            }
            let h = base + (k as f64 + 0.5) / STEPS as f64 * extent;
            let f = (h - s.altitude_m) / s.thickness_m;
            let dist = (h - observer.z) / z;
            let x = (observer.x + ray.x * dist - s.offset_east_m) / s.scale_m;
            let y = (observer.y + ray.y * dist - s.offset_north_m) / s.scale_m;
            let amount = cloud_shape(x, y, f, s);
            let extinction = 1.
                - (-5. * s.density * amount * (1. / z).min(5.) / STEPS as f64
                    * (extent / s.thickness_m))
                    .exp();
            let luminance = (0.48 + 0.48 * f + 0.16 * (1. - amount)) * s.brightness * daylight;
            light += transmitted * extinction * luminance;
            transmitted *= 1. - extinction;
        }
        let fade = smooth((z - 0.012) / 0.045);
        for (i, channel) in rgb.iter_mut().enumerate() {
            *channel = lerp(
                *channel,
                *channel * transmitted + light * [1., 1.025, 1.055][i],
                fade,
            );
        }
        transmitted = lerp(1., transmitted, fade);
    }
    SkySample {
        rgb,
        transmission: transmitted,
    }
}
/// Evaluate the sub-degree solar disc on the final ray (512px spherical
/// sampling alone cannot resolve its approximately 0.53-degree diameter).
fn add_disc(rgb: &mut [f64; 3], ray: Vec3, sun: Option<Vec3>, transmission: f64) {
    if let Some(d) = sun.filter(|d| d.z > 0. && ray.z > 0.) {
        let mu = ray.normalize().dot(d).clamp(-1., 1.);
        let outer = 0.30_f64.to_radians().cos();
        let inner = 0.24_f64.to_radians().cos();
        let disc = smooth((mu - outer) / (inner - outer));
        for (i, c) in rgb.iter_mut().enumerate() {
            *c += [1., 0.92, 0.78][i] * 3. * disc * transmission;
        }
    }
}
pub(super) fn sample(s: SkySettings, ray: Vec3, observer: Vec3, sun: Option<Vec3>) -> SkySample {
    let mut p = sample_base(s, ray, observer, sun);
    add_disc(&mut p.rgb, ray, sun, p.transmission);
    p
}
/// Sample directional radiance once; scene rays look up this field rather than
/// painting a fixed flat photo or adding model geometry.
pub(super) struct SkyRadiance {
    width: usize,
    height: usize,
    pixels: Vec<[f64; 4]>,
    sun: Option<Vec3>,
}
impl SkyRadiance {
    pub fn new(s: SkySettings, observer: Vec3, sun: Option<Vec3>) -> Self {
        const W: usize = 512;
        const H: usize = W / 2;
        let mut pixels = Vec::with_capacity(W * H);
        for j in 0..H {
            let elev = (0.5 - (j as f64 + 0.5) / H as f64) * std::f64::consts::PI;
            let (z, xy) = elev.sin_cos();
            for i in 0..W {
                let phi = ((i as f64 + 0.5) / W as f64 - 0.5) * std::f64::consts::TAU;
                let v = sample_base(
                    s,
                    Vec3::new(xy * phi.cos(), xy * phi.sin(), z),
                    observer,
                    sun,
                );
                pixels.push([v.rgb[0], v.rgb[1], v.rgb[2], v.transmission]);
            }
        }
        Self {
            width: W,
            height: H,
            pixels,
            sun,
        }
    }
    pub fn direction(&self, ray: Vec3) -> [f64; 3] {
        let ray = ray.normalize();
        let x = (ray.y.atan2(ray.x) / std::f64::consts::TAU + 0.5) * self.width as f64 - 0.5;
        let y = ((0.5 - ray.z.clamp(-1., 1.).asin() / std::f64::consts::PI) * self.height as f64
            - 0.5)
            .clamp(0., self.height as f64 - 1.);
        let xi = x.floor() as i64;
        let yi = y.floor() as usize;
        let a = xi.rem_euclid(self.width as i64) as usize;
        let b = (a + 1) % self.width;
        let c = (yi + 1).min(self.height - 1);
        let v: [f64; 4] = std::array::from_fn(|k| {
            lerp(
                lerp(
                    self.pixels[yi * self.width + a][k],
                    self.pixels[yi * self.width + b][k],
                    x - x.floor(),
                ),
                lerp(
                    self.pixels[c * self.width + a][k],
                    self.pixels[c * self.width + b][k],
                    x - x.floor(),
                ),
                y - y.floor(),
            )
        });
        let mut rgb = [v[0], v[1], v[2]];
        add_disc(&mut rgb, ray, self.sun, v[3]);
        rgb
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn clear_sky_is_directional_and_real_solar_horizon_controls_daylight() {
        let s = SkySettings::default();
        let eye = Vec3::zero();
        let zenith = sample(s, Vec3::unit_z(), eye, None);
        let horizon = sample(s, Vec3::new(1., 0., 0.01), eye, None);
        assert!(zenith.rgb[0] < horizon.rgb[0]);
        let sun = Vec3::new(0., 1., 1.).normalize();
        let towards = sample(s, sun, eye, Some(sun));
        let away = sample(s, Vec3::new(0., -1., 1.), eye, Some(sun));
        assert!(towards.rgb[0] > away.rgb[0]);
        let night = sample(s, Vec3::unit_z(), eye, Some(-Vec3::unit_z()));
        assert!(night.rgb.iter().all(|&c| c < 0.03));
    }
    #[test]
    fn weather_field_is_deterministic_with_real_coverage_and_world_offset() {
        let clear = SkySettings::default();
        let cloudy = SkySettings {
            shape: CloudShape::Stratus,
            coverage: 100.,
            density: 0.9,
            ..clear
        };
        let eye = Vec3::new(4., 5., 10.);
        let ray = Vec3::new(0.5, 0.1, 0.8).normalize();
        let a = sample(cloudy, ray, eye, None);
        let b = sample(cloudy, ray, eye, None);
        assert_eq!(a.rgb, b.rgb);
        assert_eq!(a.transmission, b.transmission);
        assert!(a.transmission < 0.9);
        assert_eq!(sample(clear, ray, eye, None).transmission, 1.);
        assert_eq!(
            sample(
                SkySettings {
                    density: 0.,
                    ..cloudy
                },
                ray,
                eye,
                None
            )
            .rgb,
            sample(clear, ray, eye, None).rgb
        );
        let scattered = SkySettings {
            coverage: 45.,
            shape: CloudShape::Cumulus,
            ..cloudy
        };
        let shifted = SkySettings {
            offset_east_m: 400.,
            ..scattered
        };
        assert!((0..12).any(|i| {
            let d = ray.rotate_z_deg(i as f64 * 30.);
            sample(scattered, d, eye, None).rgb != sample(shifted, d, eye, None).rgb
        }));
        assert!(SkySettings {
            coverage: 101.,
            ..clear
        }
        .validate()
        .is_err());
    }
    #[test]
    fn actual_directional_map_preserves_world_horizon_without_seam() {
        let map = SkyRadiance::new(SkySettings::default(), Vec3::zero(), None);
        let a = map.direction(Vec3::new(-1., 0.000001, 0.3));
        let b = map.direction(Vec3::new(-1., -0.000001, 0.3));
        assert!(a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-6));
        let direct = sample(
            SkySettings::default(),
            Vec3::new(0.5, 0.2, 0.8),
            Vec3::zero(),
            None,
        )
        .rgb;
        let lookup = map.direction(Vec3::new(0.5, 0.2, 0.8));
        assert!(direct.iter().zip(lookup).all(|(x, y)| (x - y).abs() < 0.01));
        let sun = Vec3::new(0.234, 0.763, 0.603).normalize();
        let solar = SkyRadiance::new(SkySettings::default(), Vec3::zero(), Some(sun));
        let centre = solar.direction(sun);
        let just_outside = solar.direction(sun.rotate_z_deg(1.));
        assert!(centre[0] > just_outside[0] + 2.);
    }
}
