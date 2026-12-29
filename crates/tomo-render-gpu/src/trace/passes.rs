use super::*;

impl Still {
    // Scale the short visibility ray by the model extent, as for the BVH bias.
    pub(super) fn contact(&self, p: Vec3, n: Vec3, rng: &mut Sampler) -> f32 {
        let direction = rng.diffuse(n);
        let reach = self.scene.epsilon * 25000.;
        let Some(q) = self.cast(p, direction) else {
            return 0.;
        };
        (1. - q.distance / reach).max(0.).powi(2) * q.face.alpha
    }
}

#[wasm_bindgen]
impl Still {
    /// One camera sample for all guides. Store a 24-bit material label,
    /// linear 16-bit axial depth and 8-bit visibility, followed by world and view normals.
    /// View axes point right, up and toward the viewer. Black denotes a miss.
    pub fn guides(&self, first: usize, rows: usize, ids: &[u32], far: f32) -> Vec<u8> {
        self.guides_until(first, rows, ids, far, || false).unwrap()
    }
}

impl Still {
    pub(super) fn guides_until(&self, first: usize, rows: usize, ids: &[u32], far: f32, cancelled: impl Fn() -> bool) -> Option<Vec<u8>> {
        let mut bytes = Vec::with_capacity(rows * self.width * 12);
        let right = self.inverse.x_axis.truncate().normalize();
        let up = right.cross(self.forward);
        for y in first..first + rows {
            for x in 0..self.width {
                if cancelled() { return None; }
                let clip = Vec3::new(
                    2. * (x as f32 + 0.5) / self.width as f32 - 1.,
                    1. - 2. * (y as f32 + 0.5) / self.height as f32,
                    0.,
                );
                let o = self.inverse.project_point3(clip);
                let ray = (self.inverse.project_point3(clip + Vec3::Z * 0.5) - o).normalize();
                let Some(hit) = self.cast(o, ray) else {
                    bytes.extend([0, 0, 0, 255, 255, 255, 0, 0, 0, 0, 0, 0]);
                    continue;
                };
                let label = ids[hit.face.index];
                bytes.extend(&label.to_be_bytes()[1..]);
                let depth = (hit.distance * ray.dot(self.forward) / far).clamp(0., 1.);
                bytes.extend(((depth * 65534.).round() as u16).to_be_bytes());
                let mut rng = Sampler((y * self.width + x) as u32);
                let p = o + ray * hit.distance + self.scene.epsilon * hit.normal;
                let occlusion = (0..24)
                    .map(|_| self.contact(p, hit.normal, &mut rng))
                    .sum::<f32>()
                    / 24.;
                bytes.push(((1. - occlusion) * 255.).round() as u8);
                let n = hit.normal;
                let view = Vec3::new(n.dot(right), n.dot(up), -n.dot(self.forward));
                for normal in [n, view] {
                    bytes.extend(normal.to_array().map(|v| ((v + 1.) * 127.5).round() as u8));
                }
            }
        }
        Some(bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn scene(alpha: f32) -> Still {
        let mut params = Mat4::IDENTITY.to_cols_array().to_vec();
        params.extend([0., 0., -1., 1., 1., 4., 4., 0., 10., 0., 0., 1., 1.]);
        let mut v = vec![];
        for (x, y) in [(-4., -4.), (4., -4.), (0., 4.)] {
            v.extend([x, y, 1., 0., 0., -1., 0.1, 0.6, 0.3, alpha, 1., 0.15]);
        }
        Still::new(&v, vec![32, 40, 60, 255], 1, &params)
    }
    #[test]
    fn clay_preserves_glass_and_uses_neutral_opaque_albedo() {
        for alpha in [0.35, 1.] {
            let s = scene(alpha);
            let hit = s.scene.cast(Vec3::ZERO, Vec3::Z).unwrap();
            let c = s.albedo(&hit);
            assert_eq!(
                c,
                if alpha < 1. {
                    hit.face.base
                } else {
                    Vec3::splat(0.76)
                }
            );
        }
    }
    #[test]
    fn guides_have_exact_labels_axial_depth_and_unoccluded_white() {
        let s = scene(1.);
        let block = s.guides(0, 4, &[0xabcdef], 2.);
        assert_eq!(block, [0xab, 0xcd, 0xef, 0x7f, 0xff, 255, 128, 128, 0, 128, 128, 255].repeat(16));
        assert_eq!(
            block,
            [
                s.guides(0, 1, &[0xabcdef], 2.),
                s.guides(1, 3, &[0xabcdef], 2.)
            ]
            .concat()
        );
    }

    #[test]
    fn transparent_stills_keep_glass_and_exclude_sky_from_coverage() {
        let mut s = scene(0.36);
        s.set_transparent(true);
        let glass = s.strip(0, 4, 128, true);
        assert!(glass.chunks_exact(4).all(|p| (45..100).contains(&p[3])));
        assert_eq!(glass, [s.strip(0, 2, 128, true), s.strip(2, 2, 128, true)].concat());
        s.inverse = Mat4::from_translation(Vec3::X * 10.);
        assert_eq!(s.strip(0, 4, 8, true), [0; 64]);
        assert_eq!(s.guides(0, 1, &[1], 2.), [0,0,0,255,255,255,0,0,0,0,0,0].repeat(4));
        s.set_transparent(false);
        assert!(s.strip(0, 4, 8, false).chunks_exact(4).all(|p| p[3] == 255));
        let mut solid = scene(1.);
        let original = solid.strip(0, 4, 8, true);
        solid.set_transparent(true);
        assert_eq!(original, solid.strip(0, 4, 8, true));
    }

    #[test]
    fn clay_and_color_share_subpixel_coverage() {
        let mut s = scene(1.);
        s.set_transparent(true);
        s.inverse = Mat4::from_scale(Vec3::new(4., 4., 1.));
        let alpha = |s: &Still| s.strip(0, 4, 32, true).into_iter().skip(3).step_by(4).collect::<Vec<_>>();
        let clay = alpha(&s);
        assert!(clay.iter().any(|&a| a > 0 && a < 255));
        s.style = 0;
        assert_eq!(clay, alpha(&s));
    }

    #[test]
    fn physical_models_keep_glass_and_grain_scale() {
        let mut s = scene(0.36);
        for style in [1, 2, 3] {
            s.style = style;
            let hit = s.scene.cast(Vec3::ZERO, Vec3::Z).unwrap();
            assert_eq!(s.albedo(&hit), hit.face.base);
            s.metres = 1.;
            let color = s.model_tint(Vec3::ONE);
            s.metres = 0.001;
            assert_eq!(color, s.model_tint(Vec3::splat(1000.)));
        }
    }
}
