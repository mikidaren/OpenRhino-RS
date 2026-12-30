//! Scientific queries on the immutable renderer snapshot, including UV cutouts.
//! Keep distances in scene units and indices in the original packed triangle order.
use super::Still;
use glam::Vec3;
use wasm_bindgen::prelude::*;

fn rows<const N: usize>(
    data: &[f32],
    limit: usize,
    evaluate: impl Fn(Vec3, Vec3) -> [f64; N] + Sync,
) -> Result<Vec<f64>, String> {
    if data.len() % 6 != 0
        || data.chunks_exact(6).any(|r| {
            !Vec3::from_slice(r).is_finite() || Vec3::from_slice(&r[3..]).try_normalize().is_none()
        })
    {
        return Err("Expected finite xyz and a nonzero direction per row".into());
    }
    let count = data.len() / 6;
    let mut out = vec![0.; count * N];
    let fill = |input: &[f32], output: &mut [f64]| {
        for (r, dst) in input.chunks_exact(6).zip(output.chunks_exact_mut(N)) {
            dst.copy_from_slice(&evaluate(
                Vec3::from_slice(r),
                Vec3::from_slice(&r[3..]).normalize(),
            ));
        }
    };
    #[cfg(target_arch = "wasm32")]
    let workers = limit.min(1);
    #[cfg(not(target_arch = "wasm32"))]
    let workers = limit.min(super::parallel::workers()).min(count);
    if workers <= 1 {
        fill(data, &mut out);
    }
    #[cfg(not(target_arch = "wasm32"))]
    if workers > 1 {
        let chunk = count.div_ceil(workers);
        std::thread::scope(|scope| {
            for (src, dst) in data.chunks(chunk * 6).zip(out.chunks_mut(chunk * N)) {
                scope.spawn(move || fill(src, dst));
            }
        });
    }
    Ok(out)
}

#[wasm_bindgen]
impl Still {
    /// [origin xyz, direction xyz] -> [distance, source face, facing normal xyz].
    /// Misses return [-1, -1, 0, 0, 0].
    pub fn science_rays(&self, rays: &[f32], limit: usize) -> Result<Vec<f64>, String> {
        rows(rays, limit, |p, d| match self.cast(p, d) {
            Some(h) => [
                h.distance as f64,
                h.face.index as f64,
                h.normal.x as f64,
                h.normal.y as f64,
                h.normal.z as f64,
            ],
            None => [-1., -1., 0., 0., 0.],
        })
    }

    /// Probe rows [xyz, outward normal xyz]. Each result contains two distributions
    /// in order [sky (escape), vegetation, building, ground]. The first uses
    /// projected solid angle over the front hemisphere (SVF at index 0), the
    /// second uniform solid angle over the full sphere (GVI at index 5).
    /// Labels 1..3 are per source triangle, shared across placements.
    pub fn view_factors(
        &self,
        probes: &[f32],
        labels: &[u8],
        samples: u32,
        limit: usize,
    ) -> Result<Vec<f64>, String> {
        if samples == 0
            || labels.len() != self.scene.source_faces()
            || labels.iter().any(|v| !(1..=3).contains(v))
        {
            return Err(
                "Expected positive sample count and one class (1..3) per source triangle".into(),
            );
        }
        let n = f64::from(samples);
        let golden = std::f64::consts::PI * (3. - 5_f64.sqrt());
        rows(probes, limit, |p, normal| {
            let (u, v) = normal.any_orthonormal_pair();
            let class = |d| self.cast(p, d).map_or(0, |h| labels[h.face.index] as usize);
            let mut sums = [0.; 8];
            // Equal-area Fibonacci midpoints. Pair antipodes for the spherical integral.
            for i in 0..samples {
                let z = (i as f64 + 0.5) / n;
                let (s, c) = (i as f64 * golden).sin_cos();
                let d =
                    normal * z as f32 + (u * c as f32 + v * s as f32) * (1. - z * z).sqrt() as f32;
                let front = class(d);
                sums[front] += z;
                sums[4 + front] += 1.;
                sums[4 + class(-d)] += 1.;
            }
            for x in &mut sums[..4] {
                *x *= 2. / n;
            }
            for x in &mut sums[4..] {
                *x /= 2. * n;
            }
            sums
        })
    }

    /// Direct beam W/m² for [xyz, normal xyz] and a world-space vector toward
    /// the sun (Z up). DNI is measured perpendicular to the incident beam.
    pub fn direct_beam(
        &self,
        probes: &[f32],
        sun: &[f32],
        dni: f64,
        limit: usize,
    ) -> Result<Vec<f64>, String> {
        if sun.len() != 3 || !dni.is_finite() || dni < 0. {
            return Err("Expected sun xyz and nonnegative finite DNI".into());
        }
        let d = Vec3::from_slice(sun)
            .try_normalize()
            .ok_or("Invalid solar direction")?;
        rows(probes, limit, |p, n| {
            let cosine = d.dot(n).clamp(0., 1.);
            [if d.z > 0. && cosine > 0. && self.cast(p, d).is_none() {
                dni * cosine as f64
            } else {
                0.
            }]
        })
    }
}

#[cfg(test)]
mod tests;
