use super::*;
use glam::{DVec3, DVec4};

// Clip before dividing by w so a segment crossing the eye cannot flip across the frame.
fn clip(a: DVec4, b: DVec4) -> Option<(f64, f64)> {
    let planes = |p: DVec4| [p.w + p.x, p.w - p.x, p.w + p.y, p.w - p.y, p.z, p.w - p.z];
    let (mut lo, mut hi) = (0_f64, 1_f64);
    for (s, t) in planes(a).into_iter().zip(planes(b)) {
        if s < 0. && t < 0. {
            return None;
        }
        if s < 0. {
            lo = lo.max(s / (s - t));
        }
        if t < 0. {
            hi = hi.min(s / (s - t));
        }
    }
    (hi > lo).then_some((lo, hi))
}

#[wasm_bindgen]
impl Still {
    /// Native display segments only. Test visibility on the stroke centreline
    /// against the same masked BVH as the guides, including at silhouettes.
    pub fn linework(&self, segments: &[f32], width: f32) -> Vec<u8> {
        let mut mask = vec![0_u8; self.width * self.height];
        let inverse = self.inverse.as_dmat4();
        let projection = inverse.inverse();
        let size = glam::DVec2::new(self.width as f64, self.height as f64);
        let screen = |p: DVec4| glam::DVec2::new(1. + p.x / p.w, 1. - p.y / p.w) * size * 0.5;
        let radius = (width as f64 + 1.) * 0.5;
        for pair in segments.chunks_exact(6) {
            let start = Vec3::from_slice(pair).as_dvec3();
            let end = Vec3::from_slice(&pair[3..]).as_dvec3();
            let a = projection * start.extend(1.);
            let b = projection * end.extend(1.);
            let Some((lo, hi)) = clip(a, b) else {
                continue;
            };
            let left = a.lerp(b, lo);
            let right = a.lerp(b, hi);
            let p = screen(left);
            let q = screen(right);
            let steps = ((q - p).length() * 2.).ceil() as usize;
            if steps == 0 {
                continue;
            }
            for i in 0..=steps {
                let u = i as f64 / steps as f64;
                let v = u * left.w / ((1. - u) * right.w + u * left.w);
                let target = start.lerp(end, lo + v * (hi - lo));
                let s = p.lerp(q, u);
                let ray_origin = inverse.project_point3(DVec3::new(
                    2. * s.x / size.x - 1.,
                    1. - 2. * s.y / size.y,
                    0.,
                ));
                let ray = (target - ray_origin).as_vec3();
                let distance = ray.length();
                if distance > 0.
                    && self
                        .cast(ray_origin.as_vec3(), ray / distance)
                        .is_some_and(|h| {
                            h.distance + 2. * self.scene.epsilon + distance * f32::EPSILON * 8.
                                < distance
                        })
                {
                    continue;
                }
                for y in (s.y - radius) as usize..((s.y + radius).ceil() as usize).min(self.height)
                {
                    for x in
                        (s.x - radius) as usize..((s.x + radius).ceil() as usize).min(self.width)
                    {
                        let center = glam::DVec2::new(x as f64 + 0.5, y as f64 + 0.5);
                        let t = ((center - p).dot(q - p) / (q - p).length_squared()).clamp(0., 1.);
                        if (t - u).abs() * steps as f64 > 0.51 {
                            continue;
                        }
                        let coverage = (radius - center.distance(p.lerp(q, t))).clamp(0., 1.);
                        let pixel = &mut mask[y * self.width + x];
                        *pixel = (*pixel).max((255. * coverage).round() as u8);
                    }
                }
            }
        }
        mask
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn linework_clips_to_frame_and_hides_edges_behind_the_front_face() {
        let mut params = Mat4::IDENTITY.to_cols_array().to_vec();
        params.extend([0., 0., -1., 1., 1., 8., 8., 0., 10., 0., 0., 1., 0.]);
        let mut vertices = vec![];
        for (x, y) in [(-2., -2.), (2., -2.), (0., 3.)] {
            vertices.extend([x, y, 0.5, 0., 0., -1., 1., 1., 1., 1., 0., 1.]);
        }
        let still = Still::new(&vertices, vec![0; 4], 1, &params);
        let edge = |z| still.linework(&[-2., 0., z, 2., 0., z], 1.);
        assert_eq!(
            edge(0.5),
            [vec![0; 24], vec![128; 16], vec![0; 24]].concat()
        );
        for z in [-0.25, 0.6, 1.5] {
            assert_eq!(edge(z), [0; 64]);
        }
    }
}
