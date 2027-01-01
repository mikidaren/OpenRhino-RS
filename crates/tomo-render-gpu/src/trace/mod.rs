//! Still-only CPU path integrator. The browser runs a snapshot on a worker.
//! Each strip is deterministic, including the reconstruction filter's halo.
mod bvh;
mod bevel;
mod detail;
pub(crate) mod finish;
use finish::Masks;
mod fixtures;
mod linework;
mod passes;
mod science;
#[cfg(not(target_arch = "wasm32"))]
pub mod parallel;
#[cfg(not(target_arch = "wasm32"))]
pub mod science_packet;
use super::FINISH_BYTES;
use bvh::Scene;
use glam::{Mat4, Vec2, Vec3};
use std::f32::consts::{PI, TAU};
use wasm_bindgen::prelude::*;

struct Sampler(u32);
impl Sampler {
    fn next(&mut self) -> f32 {
        self.0 = self.0.wrapping_mul(747796405).wrapping_add(2891336453);
        let word = ((self.0 >> ((self.0 >> 28) + 4)) ^ self.0).wrapping_mul(277803737);
        (((word >> 22) ^ word) >> 8) as f32 / 16777216.
    }
    fn disk(&mut self, n: Vec3) -> Vec3 {
        let (t, b) = n.any_orthonormal_pair();
        let (s, c) = ((TAU * self.next()) as f64).sin_cos();
        let (s, c) = (s as f32, c as f32);
        (s * t + c * b) * self.next().sqrt()
    }
    fn diffuse(&mut self, n: Vec3) -> Vec3 {
        let xy = self.disk(n);
        xy + n * (1. - xy.length_squared()).max(0.).sqrt()
    }
}
fn fresnel(cos: f32) -> f32 {
    0.04 + 0.96 * (1. - cos).powi(5)
}
fn refract(d: Vec3, n: Vec3, entering: bool) -> Option<Vec3> {
    let eta = if entering { 1. / 1.5 } else { 1.5 };
    let c = -n.dot(d);
    let discriminant = 1. - eta * eta * (1. - c * c);
    (discriminant >= 0.).then(|| eta * d + (eta * c - discriminant.sqrt()) * n)
}
fn sunlight(sun: Vec3) -> Vec3 {
    let day = ((sun.z - 0.06) / 0.61).clamp(0., 1.);
    Vec3::new(1.48, 0.73, 0.34).lerp(Vec3::new(1.32, 1.25, 1.16), day)
}
fn encode(x: Vec3, settings: &[f32; 8], highlights: f32) -> Vec3 {
    let x = x * Vec3::from_slice(settings);
    let excess = (x - 0.5).max(Vec3::ZERO);
    let x = x.min(Vec3::splat(0.5)) + excess / (1. + highlights * excess);
    let film = x * (2.51 * x + Vec3::splat(0.03))
        / (x * (2.43 * x + Vec3::splat(0.59)) + Vec3::splat(0.14));
    let y = film.clamp(Vec3::ZERO, Vec3::ONE);
    let luma = y.dot(Vec3::new(0.2126, 0.7152, 0.0722));
    let color = Vec3::splat(luma).lerp(y, settings[5]);
    // Round the transfer function once to f32 before 8-bit quantization on native and WASM.
    ((color - 0.18) * settings[4] + 0.18)
        .clamp(Vec3::ZERO, Vec3::ONE)
        .map(|v| (v as f64).powf(1. / 2.2) as f32)
}
struct Pixel {
    alpha: f32,
    radiance: Vec3,
    normal: Vec3,
    albedo: Vec3,
    emission: Vec3,
    depth: f32,
    sun: f32,
}
const HALO: usize = 5;
#[wasm_bindgen]
pub struct Still {
    region: [usize; 4],
    atmosphere: [f32; 8],
    highlights: f32,
    scene: Scene,
    detail: detail::Detail,
    atlas: Vec<u8>,
    asset_base: usize,
    tiles: Vec<f32>,
    emitters: Vec<f32>,
    sky: Vec<u8>,
    stride: usize,
    sky_height: usize,
    width: usize,
    height: usize,
    inverse: Mat4,
    forward: Vec3,
    sun: Vec3,
    sun_color: Vec3,
    shadows_enabled: bool,
    fixtures: Vec<fixtures::Light>,
    exposure: f32,
    visible: bool,
    transparent: bool,
    style: u8,
    metres: f32,
    aperture: f32,
    focus: f32,
}
impl Still {
    fn environment(&self, d: Vec3) -> Vec3 {
        // Keep HDRI sample coordinates stable across native and WASM math implementations.
        let longitude = (d.y as f64).atan2(d.x as f64) as f32;
        let latitude = (d.z.clamp(-1., 1.) as f64).asin() as f32;
        let u = (0.5 + longitude / TAU) * self.stride as f32 - 0.5;
        let v = ((0.5 - latitude / PI) * self.sky_height as f32 - 0.5).max(0.);
        let x = (u.floor() as isize).rem_euclid(self.stride as isize) as usize;
        let y = v as usize;
        let texel = |i: usize, j: usize| {
            let idx = 4 * (j.min(self.sky_height - 1) * self.stride + i % self.stride);
            let c = Vec3::new(
                self.sky[idx] as f32,
                self.sky[idx + 1] as f32,
                self.sky[idx + 2] as f32,
            ) / 255.;
            8. * c * c
        };
        let line = |j| texel(x, j).lerp(texel(x + 1, j), u - u.floor());
        line(y).lerp(line(y + 1), v.fract())
    }
    fn sun_visibility(&self, p: Vec3, d: Vec3) -> Vec3 {
        self.visibility(p, d, f32::INFINITY)
    }
    fn solar_incident(&self, p: Vec3, d: Vec3) -> Vec3 {
        if self.shadows_enabled {
            self.sun_color * self.sun_visibility(p, d)
        } else {
            self.sun_color
        }
    }
    fn visibility(&self, mut p: Vec3, d: Vec3, mut distance: f32) -> Vec3 {
        let mut weight = Vec3::ONE;
        for _ in 0..12 {
            let Some(hit) = self.cast(p, d) else {
                return weight;
            };
            if hit.distance >= distance {
                return weight;
            }
            if hit.face.alpha >= 0.999 {
                return Vec3::ZERO;
            }
            weight *= transmission(hit.face);
            let step = hit.distance + self.scene.epsilon;
            distance -= step;
            p += d * step;
        }
        Vec3::ZERO
    }
    fn cast(&self, p: Vec3, d: Vec3) -> Option<bvh::Hit<'_>> {
        self.scene.cast_masked(p, d, Masks {
            tiles: &self.tiles,
            finishes: &self.atlas[..self.asset_base * FINISH_BYTES],
            maps: &self.atlas[self.asset_base * FINISH_BYTES..],
        })
    }
    fn model_tint(&self, pos: Vec3) -> Vec3 {
        let p = pos * self.metres;
        match self.style {
            2 => {
                let phase = 33. * p.z + 9. * p.y + 1.7 * (2. * p.x + p.y).sin();
                Vec3::new(0.78, 0.53, 0.29) * (0.94 + 0.06 * phase.sin())
            }
            3 => {
                let grain = (42. * p.x + 17. * p.y).sin() * (31. * p.z - 28. * p.y).sin();
                Vec3::new(0.59, 0.57, 0.53) * (1. + 0.035 * grain)
            }
            _ => Vec3::splat(0.76),
        }
    }
    fn albedo(&self, hit: &bvh::Hit<'_>) -> Vec3 {
        let f = hit.face;
        if self.style != 0 && f.alpha >= 0.999 { return self.model_tint(Vec3::ZERO); }
        let base = f.base + f.color_delta[0] * hit.weights.y + f.color_delta[1] * hit.weights.z;
        if self.tiles.is_empty() {
            return base;
        }
        let tile = &self.tiles[f.index * crate::TILE_STRIDE..];
        if tile[0] == 0. {
            return base;
        }
        let u = hit.weights.dot(Vec3::new(tile[1], tile[3], tile[5]));
        let v = hit.weights.dot(Vec3::new(tile[2], tile[4], tile[6]));
        let (slot, u, v) = if tile[0] < 0. {
            (self.asset_base + (-tile[0]) as usize - 1, finish::uv_wrap(u, tile[7]), finish::uv_wrap(v, tile[8]))
        } else {
            (tile[0] as usize - 1, u, -v)
        };
        base * finish::sample(&self.atlas[slot * FINISH_BYTES..], u, v)
    }
    fn emitted(&self, triangle: usize) -> Vec3 {
        if self.style != 0 || self.emitters.is_empty() {
            Vec3::ZERO
        } else {
            Vec3::from_slice(&self.emitters[triangle * 3..])
        }
    }
    #[cfg(test)]
    fn trace(&self, p: Vec3, d: Vec3, rng: &mut Sampler) -> Vec3 {
        self.sample(p, d, rng).0
    }
    fn sample(&self, mut p: Vec3, mut d: Vec3, rng: &mut Sampler) -> (Vec3, f32) {
        // Only uninterrupted transmission can reveal a replacement backdrop.
        let mut backdrop = if self.transparent { 1. } else { 0. };
        let mut throughput = Vec3::ONE;
        let mut light = Vec3::ZERO;
        let mut diffuse_bounces = 0;
        for depth in 0..12 {
            let Some(hit) = self.cast(p, d) else {
                let sky = if depth == 0 && !self.visible {
                    Vec3::new(0.68, 0.74, 0.82)
                } else {
                    self.environment(d)
                };
                if backdrop > 0. {
                    let alpha = 1. - backdrop;
                    return (light + alpha * throughput * sky, alpha);
                }
                light += throughput * sky;
                break;
            };
            let f = hit.face;
            light += throughput * self.emitted(f.index);
            let (n, surface_rough, metal) = if self.style != 0 {
                (hit.normal, 0.84, 0.)
            } else {
                let (normal, rough, metal) = self.detail.shade(&hit, &self.tiles);
                (self.rounded(&hit, normal), rough, metal)
            };
            let pos = p + d * hit.distance;
            let base = if self.style >= 2 && f.alpha >= 0.999 {
                self.model_tint(pos)
            } else {
                self.albedo(&hit)
            };
            let cos = (-n.dot(d)).clamp(0., 1.);
            let reflect = d + 2. * cos * n;
            if f.alpha < 0.999 {
                if let Some(transmitted) =
                    refract(d, n, hit.entering).filter(|ray| {
                        // Evaluate Schlick on the air side of either interface.
                        let air_cos = if hit.entering { cos } else { -ray.dot(n) };
                        rng.next() >= fresnel(air_cos.clamp(0., 1.))
                    })
                {
                    backdrop *= (1. - f.alpha).sqrt();
                    throughput *= transmission(f);
                    d = transmitted;
                } else {
                    backdrop = 0.;
                    d = reflect;
                }
            } else {
                backdrop = 0.;
                let roughness = surface_rough;
                if self.style != 0 && depth == 0 {
                    let ao = self.contact(pos + self.scene.epsilon * n, n, rng);
                    throughput *= 1. - 0.5 * ao;
                }
                let sun = (self.sun + rng.disk(self.sun) * 0.00465).normalize();
                let nl = n.dot(sun);
                let diffuse = (1. - metal) * base;
                if nl > 0. {
                    let incident =
                        self.solar_incident(pos + self.scene.epsilon * hit.normal, sun);
                    let h = (sun - d).normalize_or_zero();
                    let nh = n.dot(h).clamp(0., 1.);
                    let a2 = roughness.max(0.08).powi(4);
                    let k = (roughness + 1.).powi(2) / 8.;
                    let spec = a2
                        / (4.
                            * (nh * nh * (a2 - 1.) + 1.).powi(2)
                            * (cos * (1. - k) + k)
                            * (nl * (1. - k) + k));
                    let tint = Vec3::splat(fresnel(cos)).lerp(base, metal);
                    light += throughput * incident * nl * (diffuse * 0.96 + tint * spec.min(16.));
                }
                let mut light_rng = Sampler(rng.0 ^ 0x85eb_ca6b);
                for fixture in &self.fixtures {
                    let jitter = if fixture.is_area() {
                        Vec2::new(light_rng.next(), light_rng.next()) - 0.5
                    } else {
                        Vec2::ZERO
                    };
                    let Some(sample) = fixture.sample(pos, jitter) else { continue };
                    let nl = n.dot(sample.direction).max(0.);
                    if nl == 0. { continue; }
                    let incident = if fixture.casts_shadow {
                        sample.irradiance * self.visibility(
                            pos + self.scene.epsilon * hit.normal, sample.direction,
                            sample.distance - self.scene.epsilon,
                        )
                    } else {
                        sample.irradiance
                    };
                    let h = (sample.direction - d).normalize_or_zero();
                    let lobe = (2. / roughness.max(0.08).powi(2) - 2.).clamp(1., 256.);
                    let tint = Vec3::splat(fresnel(cos)).lerp(base, metal);
                    let specular = (lobe + 2.) * n.dot(h).max(0.).powf(lobe) * 0.125;
                    light += throughput * incident * nl * (diffuse + tint * specular);
                }
                let probability = metal + (1. - metal) * fresnel(cos);
                if rng.next() < probability {
                    let rough = roughness * roughness;
                    d = reflect.lerp(rng.diffuse(n), rough).normalize();
                    throughput *= Vec3::ONE.lerp(base, metal);
                } else {
                    d = rng.diffuse(n);
                    throughput *= base;
                    diffuse_bounces += 1;
                }
                if diffuse_bounces >= 3 {
                    let survive = throughput.max_element().clamp(0.1, 0.9);
                    if rng.next() > survive {
                        break;
                    }
                    throughput /= survive;
                }
            }
            // Shading normals shape reflection, never the side of the next ray.
            if f.alpha >= 0.999 && d.dot(hit.normal) < 0. {
                d -= 2. * d.dot(hit.normal) * hit.normal;
            }
            p = pos + hit.normal * self.scene.epsilon * hit.normal.dot(d).signum();
        }
        (light, 1.)
    }
    // Reconstruction follows the transmitted surface. Exported guides and fog
    // depth still use the first intersection, including the outer glass skin.
    fn pane_guide(&self, mut p: Vec3, mut d: Vec3, first: &bvh::Hit<'_>) -> Vec3 {
        let mut hit = first;
        let mut next;
        for _ in 0..12 {
            if hit.face.alpha >= 0.999 {
                return self.albedo(hit);
            }
            let Some(ray) = refract(d, hit.normal, hit.entering) else { break };
            p += hit.distance * d - hit.normal * self.scene.epsilon;
            d = ray;
            let Some(surface) = self.cast(p, d) else { break };
            next = surface;
            hit = &next;
        }
        self.albedo(first)
    }
    fn pixel(&self, x: usize, y: usize, spp: usize) -> Pixel {
        // Keep the camera sequence independent of material-dependent bounce counts.
        let seed = (y * self.width + x) as u32;
        let mut rng = Sampler(seed);
        let mut sum = Vec3::ZERO;
        let mut coverage = 0.;
        for i in 0..spp {
            let sx = (i as f32 + rng.next()) / spp as f32;
            let sy = ((i as f32 * 0.618034) + rng.next() / spp as f32).fract();
            let clip = Vec3::new(
                2. * (x as f32 + sx) / self.width as f32 - 1.,
                1. - 2. * (y as f32 + sy) / self.height as f32,
                0.,
            );
            let origin = self.inverse.project_point3(clip);
            let d = (self.inverse.project_point3(clip + 0.5 * Vec3::Z) - origin).normalize();
            let offset = rng.disk(self.forward) * self.aperture;
            let ray = (d * self.focus / d.dot(self.forward) - offset).normalize();
            let mut path = Sampler(seed ^ (i as u32 + 1).wrapping_mul(0x9e3779b9));
            let (light, alpha) = self.sample(origin + offset, ray, &mut path);
            sum += light;
            coverage += alpha;
        }
        // Geometry and visibility guide the spatial reconstruction. Gather
        // radiance before tone mapping to keep dark glazing from losing light.
        let clip = Vec3::new(
            2. * (x as f32 + 0.5) / self.width as f32 - 1.,
            1. - 2. * (y as f32 + 0.5) / self.height as f32,
            0.,
        );
        let origin = self.inverse.project_point3(clip);
        let d = (self.inverse.project_point3(clip + 0.5 * Vec3::Z) - origin).normalize();
        let alpha = coverage / spp as f32;
        let radiance = if coverage > 0. { sum * (self.exposure / coverage) } else { Vec3::ZERO };
        if let Some(hit) = self.cast(origin, d) {
            let p = origin + hit.distance * d + self.scene.epsilon * hit.normal;
            let sun = if hit.face.alpha < 0.999 || hit.normal.dot(self.sun) <= 0. {
                0.
            } else if self.shadows_enabled {
                self.sun_visibility(p, self.sun).max_element()
            } else {
                1.
            };
            Pixel {
                alpha,
                radiance,
                normal: hit.normal,
                albedo: self.pane_guide(origin, d, &hit),
                emission: self.emitted(hit.face.index),
                depth: hit.distance,
                sun,
            }
        } else {
            Pixel {
                alpha,
                radiance,
                normal: Vec3::ZERO,
                albedo: Vec3::ZERO,
                emission: Vec3::ZERO,
                depth: 0.,
                sun: 0.,
            }
        }
    }
}
fn transmission(f: &bvh::Triangle) -> Vec3 {
    // Clear panes have two interfaces. Fresnel already accounts for the
    // reflected energy; apply only absorption and tint to the transmitted ray.
    let density = f.alpha * f.alpha;
    Vec3::ONE.lerp(f.base, density * 0.5) * (1. - density).sqrt()
}
#[wasm_bindgen]
impl Still {
    #[wasm_bindgen(constructor)]
    pub fn new(vertices: &[f32], sky: Vec<u8>, stride: usize, params: &[f32]) -> Self {
        Self::placed(vertices, sky, stride, params, &[])
    }
    pub fn placed(vertices: &[f32], sky: Vec<u8>, stride: usize, params: &[f32], placements: &[f32]) -> Self {
        let inverse = Mat4::from_cols_slice(&params[..16]);
        let sun = Vec3::from_slice(&params[16..]);
        Self {
            // Keep projection and sample seeds in full-image coordinates.
            region: if params.len() == 34 {
                std::array::from_fn(|i| params[30 + i] as usize)
            } else { [0, 0, params[21] as usize, params[22] as usize] },
            highlights: 0.,
            atmosphere: [1., 1., 1., 1., 1., 1., 0., 0.],
            scene: Scene::placed(vertices, placements),
            detail: detail::Detail::default(),
            atlas: vec![],
            asset_base: 0,
            tiles: vec![],
            emitters: vec![],
            sky_height: sky.len() / (stride * 4),
            sky,
            stride,
            inverse,
            sun,
            sun_color: sunlight(sun),
            shadows_enabled: true,
            fixtures: vec![],
            exposure: params[19],
            transparent: false,
            visible: params[20] > 0.,
            style: params.get(28).copied().unwrap_or_default() as u8,
            metres: params.get(29).copied().unwrap_or(1.),
            width: params[21] as usize,
            height: params[22] as usize,
            aperture: params[23] * 0.0005,
            focus: params[24],
            forward: Vec3::from_slice(&params[25..]),
        }
    }

    /// Switch cameras without rebuilding the acceleration structure or texture layers.
    pub fn set_frame(&mut self, params: &[f32], sky: Vec<u8>, stride: usize) {
        let sky = if sky.is_empty() {
            std::mem::take(&mut self.sky)
        } else {
            sky
        };
        let mut frame = Self::new(&[], sky, stride, params);
        std::mem::swap(&mut self.scene, &mut frame.scene);
        frame.shadows_enabled = self.shadows_enabled;
        frame.asset_base = self.asset_base;
        frame.atlas = std::mem::take(&mut self.atlas);
        frame.tiles = std::mem::take(&mut self.tiles);
        frame.detail = std::mem::take(&mut self.detail);
        frame.emitters = std::mem::take(&mut self.emitters);
        *self = frame;
    }
    pub fn set_fixtures(&mut self, rows: &[f32]) {
        self.fixtures = rows.chunks_exact(16).map(fixtures::Light::from_row).collect();
    }
    /// Rendering preference only. Physical sun/visibility guides and
    /// individual authored fixture shadow flags remain independent.
    pub fn set_shadows_enabled(&mut self, enabled: bool) {
        self.shadows_enabled = enabled;
    }
    pub fn set_transparent(&mut self, enabled: bool) {
        self.transparent = enabled;
    }
    pub fn grade(&mut self, settings: &[f32]) {
        self.atmosphere.copy_from_slice(&settings[..8]);
        self.highlights = settings.get(8).copied().unwrap_or_default();
        self.sun_color = settings[3] * sunlight(self.sun);
    }
    pub fn surface_detail(&mut self, layers: Vec<u8>, settings: Vec<f32>) {
        self.detail = detail::Detail { layers, settings };
    }
    pub fn emission(&mut self, radiance: Vec<f32>) {
        self.emitters = radiance;
    }
    pub fn textures(&mut self, tiles: Vec<f32>, atlas: Vec<u8>, asset_base: usize) {
        self.asset_base = asset_base;
        self.tiles = tiles;
        self.atlas = atlas;
    }
    pub fn strip(&self, start: usize, rows: usize, spp: usize, denoise: bool) -> Vec<u8> {
        self.strip_until(start, rows, spp, denoise, || false).unwrap()
    }
}

impl Still {
    fn strip_until(&self, start: usize, rows: usize, spp: usize, denoise: bool, cancelled: impl Fn() -> bool) -> Option<Vec<u8>> {
        let [left, top, width, _] = self.region;
        let start = start + top;
        let radius = if denoise { HALO } else { 0 };
        let first = start.saturating_sub(radius);
        let last = (start + rows + radius).min(self.height);
        let x0 = left.saturating_sub(radius);
        let x1 = (left + width + radius).min(self.width);
        let pitch = x1 - x0;
        let mut pixels = Vec::with_capacity((last - first) * pitch);
        for y in first..last {
            for x in x0..x1 {
                if cancelled() { return None; }
                pixels.push(self.pixel(x, y, spp));
            }
        }
        let mut out = Vec::with_capacity(rows * width * 4);
        for y in start..start + rows {
            for x in left..left + width {
                if cancelled() { return None; }
                let c = &pixels[(y - first) * pitch + x - x0];
                let mut sum = c.radiance;
                let mut total = 1.;
                if denoise && c.depth > 0. {
                    for j in y.saturating_sub(radius)..(y + radius + 1).min(last) {
                        for i in x.saturating_sub(radius)..(x + radius + 1).min(self.width) {
                            let q = &pixels[(j - first) * pitch + i - x0];
                            if c.normal.dot(q.normal) < 0.94
                                || c.albedo != q.albedo
                                || c.emission != q.emission
                                || q.alpha == 0.
                                || q.depth == 0.
                            {
                                continue;
                            }
                            let distance = (x.abs_diff(i).pow(2) + y.abs_diff(j).pow(2)) as f32;
                            let dz = (q.depth - c.depth) / c.depth;
                            let ds = q.sun - c.sun;
                            let w = 1.
                                / (1. + 0.045 * distance + 800. * dz * dz + 48. * ds * ds).powi(2);
                            sum += w * q.radiance;
                            total += w;
                        }
                    }
                }
                let a = &self.atmosphere;
                let haze = a[7] * (1. - (-c.depth * a[6]).exp());
                let color = encode(sum / total, a, self.highlights);
                let sky = encode(Vec3::new(0.68, 0.74, 0.82) * self.exposure, a, self.highlights);
                out.extend(
                    (color.lerp(sky, haze) * 255.)
                        .to_array()
                        .map(|v| v.round() as u8),
                );
                out.push((c.alpha * 255.).round() as u8);
            }
        }
        Some(out)
    }
}

#[test]
fn grading_is_snapshot_local_and_reversible() {
    let mut params = Mat4::IDENTITY.to_cols_array().to_vec();
    params.extend([0., 0., 1., 1., 1., 4., 4., 0., 10., 0., 0., 1.]);
    let mut still = Still::new(&[], vec![60, 22, 10, 255], 1, &params);
    let direct = still.sun_color;
    let original = still.atmosphere;
    let neutral = encode(Vec3::new(0.4, 0.2, 0.1), &original, 0.);
    assert!(neutral.x > neutral.z);
    still.grade(&[1., 1., 1., 0., 1., 0., 0.1, 0.6]);
    let mono = encode(Vec3::new(0.4, 0.2, 0.1), &still.atmosphere, 0.);
    assert_eq!(mono.x, mono.z);
    assert_eq!(still.sun_color, Vec3::ZERO);
    still.grade(&original);
    assert_eq!(still.sun_color, direct);
    assert_eq!(encode(Vec3::new(0.4, 0.2, 0.1), &still.atmosphere, 0.), neutral);
}

#[test]
fn glass_bends_and_has_total_internal_reflection() {
    let d = Vec3::new(0.8, 0., -0.6);
    let through = refract(d, Vec3::Z, true).unwrap();
    assert!(through.x < d.x);
    assert!(refract(through, Vec3::Z, false).unwrap().distance(d) < 1e-5);
    assert!(refract(d, Vec3::Z, false).is_none());
}
#[test]
fn strips_are_repeatable_and_do_not_seam() {
    let mut params = Mat4::IDENTITY.to_cols_array().to_vec();
    params.extend([0., 0., 1., 1., 1., 8., 8., 0., 10., 0., 0., 1.]);
    let still = Still::new(&[], vec![32, 80, 64, 255, 50, 66, 80, 255], 1, &params);
    for denoise in [false, true] {
        let full = still.strip(0, 8, 4, denoise);
        assert_eq!(full, [still.strip(0, 4, 4, denoise), still.strip(4, 4, 4, denoise)].concat());
        assert_ne!(full[0], 0);
    }
}

#[test]
fn opaque_and_glazed_sun_paths_differ() {
    let mut params = Mat4::IDENTITY.to_cols_array().to_vec();
    params.extend([0., 0., 1., 1., 1., 8., 8., 0., 10., 0., 0., 1.]);
    let render = |opacity| {
        let mut v = vec![];
        for (x, y) in [(-1., -1.), (1., -1.), (0., 1.)] {
            v.extend([x, y, 1., 0., 0., -1., 0.4, 0.7, 1., opacity, 0., 0.4]);
        }
        Still::new(&v, vec![32, 80, 64, 255], 1, &params)
    };
    assert_eq!(render(1.).sun_visibility(Vec3::ZERO, Vec3::Z), Vec3::ZERO);
    let glass = render(0.3).sun_visibility(Vec3::ZERO, Vec3::Z);
    assert!(glass.x > 0. && glass.z > glass.x && glass.z < 1.);
}

#[test]
fn solar_render_shadow_toggle_is_not_a_sun_or_science_toggle() {
    let mut params = Mat4::IDENTITY.to_cols_array().to_vec();
    params.extend([0., 0., 1., 1., 1., 8., 8., 0., 10., 0., 0., 1.]);
    let mut v = vec![];
    for (x,y) in [(-1.,-1.),(1.,-1.),(0.,1.)] {
        v.extend([x,y,1.,0.,0.,-1.,0.4,0.7,1.,1.,0.,0.4]);
    }
    let mut still = Still::new(&v, vec![32,80,64,255], 1, &params);
    let blocked = Vec3::ZERO;
    let exposed = Vec3::new(3.,0.,0.);
    let direct = still.sun_color;
    assert!(direct.min_element() > 0.);
    assert_eq!(still.solar_incident(blocked, Vec3::Z), Vec3::ZERO);
    assert_eq!(still.solar_incident(exposed, Vec3::Z), direct);
    still.set_shadows_enabled(false);
    assert_eq!(still.solar_incident(blocked, Vec3::Z), direct);
    assert_eq!(still.solar_incident(exposed, Vec3::Z), direct);
    assert_eq!(still.sun_visibility(blocked, Vec3::Z), Vec3::ZERO);
    still.set_frame(&params, vec![], 1);
    assert_eq!(still.solar_incident(blocked, Vec3::Z), direct);
    still.set_shadows_enabled(true);
    assert_eq!(still.solar_incident(blocked, Vec3::Z), Vec3::ZERO);
}

#[test]
fn solar_render_shadow_toggle_changes_real_color_without_switching_off_direct_sun() {
    let mut params = Mat4::IDENTITY.to_cols_array().to_vec();
    params.extend([0., 0., 1., 1., 1., 8., 8., 0., 10., 0., 0., -1.]);
    let mut v = vec![];
    // Cast a solar shadow onto the floor, while the below-blocker
    // camera ray reaches the floor for both test positions.
    for (z, scale) in [(0., 4.), (1., 1.)] {
        for (x,y) in [(-scale,-scale),(scale,-scale),(0.,scale)] {
            v.extend([x,y,z,0.,0.,1.,0.4,0.7,1.,1.,0.,0.4]);
        }
    }
    let mut still = Still::new(&v, vec![0,0,0,255], 1, &params);
    let sample = |s: &Still, x| s.trace(Vec3::new(x,0.,0.5), -Vec3::Z, &mut Sampler(23));
    let blocked = sample(&still,0.);
    let exposed = sample(&still,1.5);
    assert!(exposed.min_element() > blocked.min_element());
    still.set_shadows_enabled(false);
    assert!(sample(&still,0.).min_element() > blocked.min_element());
    // Keep unblocked direct sun and the same Monte Carlo path exactly.
    assert_eq!(sample(&still,1.5), exposed);
    still.set_shadows_enabled(true);
    assert_eq!(sample(&still,0.), blocked);
}

#[test]
fn mirror_sees_environment_even_when_background_hidden() {
    let mut params = Mat4::IDENTITY.to_cols_array().to_vec();
    params.extend([0., 0., 1., 1., 0., 8., 8., 0., 10., 0., 0., 1.]);
    let mut v = vec![];
    for (x, y) in [(-1., -1.), (1., -1.), (0., 1.)] {
        v.extend([x, y, 1., 0., 0., -1., 1., 1., 1., 1., 1., 0.]);
    }
    let scene = Still::new(&v, vec![100, 40, 20, 255], 1, &params);
    let reflected = scene.trace(Vec3::ZERO, Vec3::Z, &mut Sampler(3));
    assert_eq!(reflected, scene.environment(-Vec3::Z));
    assert_ne!(
        reflected,
        scene.trace(Vec3::ZERO, -Vec3::Z, &mut Sampler(3))
    );
}

#[test]
fn finishes_interpolate_unwrapped_uv_before_sampling_layers() {
    let mut params = Mat4::IDENTITY.to_cols_array().to_vec();
    params.extend([0., 0., 1., 1., 0., 8., 8., 0., 10., 0., 0., 1.]);
    let mut vertices = vec![];
    for (x, y) in [(-1., -1.), (1., -1.), (0., 1.)] {
        vertices.extend([x, y, 1., 0., 0., -1., 1., 1., 1., 1., 0., 0.5]);
    }
    let mut still = Still::new(&vertices, vec![100, 40, 20, 255], 1, &params);
    let mut atlas = vec![0; 17 * FINISH_BYTES];
    let slots = [(0, Vec3::X), (5, Vec3::Y), (12, Vec3::Z), (16, Vec3::ONE)];
    for (slot, color) in slots {
        let start = slot * FINISH_BYTES;
        atlas[start..start + 3].copy_from_slice(&(color * 255.).to_array().map(|c| c as u8));
    }
    // Place the central hit exactly on the first texel centre.
    let h = 0.5 / super::FINISH_SIDE as f32;
    still.textures(
        vec![1., -1. + h, -1. - h, 1. + h, -1. - h, h, 1. - h, 0., 0., 0., 0., 0., 0.],
        atlas,
        0,
    );
    let center = still.scene.cast(Vec3::ZERO, Vec3::Z).unwrap();
    let edge = still.scene.cast(Vec3::new(-0.25, 0., 0.), Vec3::Z).unwrap();
    for (slot, expected) in slots {
        still.tiles[0] = (slot + 1) as f32;
        assert_eq!(still.albedo(&center), expected);
        assert_eq!(still.albedo(&edge), Vec3::ZERO);
    }
}

#[test]
fn reconstruction_is_optional_and_preserves_strip_boundaries() {
    let mut params = Mat4::IDENTITY.to_cols_array().to_vec();
    params.extend([0., 0., -1., 1., 1., 16., 16., 0., 10., 0., 0., 1.]);
    let mut v = vec![];
    for (x, y) in [(-4., -4.), (4., -4.), (0., 4.)] {
        v.extend([x, y, 1., 0., 0., -1., 0.4, 0.7, 1., 1., 0., 0.4]);
    }
    let still = Still::new(&v, vec![255, 40, 20, 255, 5, 30, 120, 255], 2, &params);
    let raw = still.strip(0, 16, 4, false);
    let clean = still.strip(0, 16, 4, true);
    assert_ne!(raw, clean);
    for (filter, expected) in [(false, raw), (true, clean)] {
        let bands = [still.strip(0, 6, 4, filter), still.strip(6, 10, 4, filter)];
        assert_eq!(expected, bands.concat());
    }
}

#[test]
fn emissive_surface_lights_a_receiver_and_clay_disables_emission() {
    let mut vertices = Vec::new();
    for z in [0., 2.] {
        for [x, y] in [[-8., -8.], [8., -8.], [8., 8.], [-8., -8.], [8., 8.], [-8., 8.]] {
            vertices.extend([x, y, z, 0., 0., 1., 0.6, 0.6, 0.6, 1., 0., 1.]);
        }
    }
    let mut params = Mat4::IDENTITY.to_cols_array().to_vec();
    params.extend([0., 0., 1., 1., 1., 4., 4., 0., 10., 0., 0., 1.]);
    let mut still = Still::new(&vertices, vec![0, 0, 0, 255], 1, &params);
    still.grade(&[1., 1., 1., 0., 1., 1., 0., 0.]);
    still.emission(vec![0., 0., 0., 0., 0., 0., 3., 0.4, 0., 3., 0.4, 0.]);
    let eye = Vec3::Z;
    let measure = |s: &Still, d| {
        (0..64).map(|seed| s.trace(eye, d, &mut Sampler(seed))).sum::<Vec3>() / 64.
    };
    let panel = measure(&still, Vec3::Z);
    let receiver = measure(&still, -Vec3::Z);
    assert!(panel.x >= 3.);
    assert!(receiver.x > 1. && receiver.x > receiver.y * 5.);
    assert_eq!(receiver.z, 0.);
    still.style = 1;
    assert_eq!(measure(&still, Vec3::Z), Vec3::ZERO);
    assert_eq!(measure(&still, -Vec3::Z), Vec3::ZERO);
}

#[test]
fn asset_layers_keep_sampler_modes_and_stay_after_architectural_finishes() {
    let mut params = Mat4::IDENTITY.to_cols_array().to_vec();
    params.extend([0., 0., 1., 1., 0., 4., 4., 0., 10., 0., 0., 1.]);
    let mut vertices = Vec::new();
    for [x, y] in [[-1., -1.], [1., -1.], [0., 1.]] {
        vertices.extend([x, y, 1., 0., 0., 1., 1., 1., 1., 1., 0., 1.]);
    }
    let mut still = Still::new(&vertices, vec![0, 0, 0, 255], 1, &params);
    let mut atlas = vec![0u8; 2 * FINISH_BYTES];
    for (i, pixel) in atlas.chunks_exact_mut(4).enumerate() {
        let y = (i / crate::FINISH_SIDE) % crate::FINISH_SIDE;
        let x = i % crate::FINISH_SIDE;
        let color = if i < FINISH_BYTES / 4 || y != 0 {
            [0, 255, 0, 255]
        } else if x < crate::FINISH_SIDE / 2 {
            [255, 0, 0, 255]
        } else {
            [0, 0, 255, 255]
        };
        pixel.copy_from_slice(&color);
    }
    still.textures(vec![-1., 1.25, -0.3, 1.25, -0.3, 1.25, -0.3, 2., 1., 0., 0., 0., 0.], atlas, 1);
    let hit = still.scene.cast(Vec3::ZERO, Vec3::Z).unwrap();
    assert_eq!(still.albedo(&hit), Vec3::Z);
    for u in [1, 3, 5] {
        still.tiles[u] = -0.25;
    }
    assert_eq!(still.albedo(&hit), Vec3::X);
    still.tiles[0] = 1.;
    assert_eq!(still.albedo(&hit), Vec3::Y);
}

#[test]
fn triple_glazing_guides_reconstruction_by_the_room_and_keeps_front_depth() {
    let mut params = Mat4::IDENTITY.to_cols_array().to_vec();
    params.extend([0., 0., 1., 1., 1., 1., 1., 0., 10., 0., 0., 1.]);
    let mut vertices = vec![];
    for i in 0..7 {
        let normal = if i % 2 == 0 { -1. } else { 1. };
        let (base, opacity) = if i < 6 {
            ([0.4, 0.7, 1.], 0.3)
        } else {
            ([1., 0., 0.], 1.)
        };
        for (x, y) in [(-2., -2.), (2., -2.), (0., 2.)] {
            vertices.extend([x, y, 1. + i as f32, 0., 0., normal]);
            vertices.extend(base);
            vertices.extend([opacity, 0., 0.05]);
        }
    }
    let still = Still::new(&vertices, vec![32, 80, 64, 255], 1, &params);
    let first = still.cast(Vec3::ZERO, Vec3::Z).unwrap();
    assert_eq!(first.distance, 1.);
    assert_eq!(still.pane_guide(Vec3::ZERO, Vec3::Z, &first), Vec3::X);
    let through = still.visibility(Vec3::ZERO, Vec3::Z, 6.5);
    assert!(through.x > 0.5 && through.x < through.z && through.z < 1.);
    assert_eq!(still.sun_visibility(Vec3::ZERO, Vec3::Z), Vec3::ZERO);
}
