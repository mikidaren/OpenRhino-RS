use super::{bvh::Hit, finish};
use crate::{FINISH_BYTES, TILE_STRIDE};
use glam::Vec3;

// Each source slot names a compact linear layer (one based), normal gain,
// roughness gain and the authored mean roughness. Unmapped slots use zero.
#[derive(Default)]
pub(super) struct Detail {
    pub layers: Vec<u8>,
    pub settings: Vec<f32>,
}

impl Detail {
    pub fn shade(&self, hit: &Hit<'_>, tiles: &[f32]) -> (Vec3, f32, f32) {
        let f = hit.face;
        let unchanged = (hit.normal, f.rough, f.metal);
        if self.layers.is_empty() || f.alpha < 0.999 {
            return unchanged;
        }
        let t = &tiles[f.index * TILE_STRIDE..];
        let Some(slot) = (t[0] as usize).checked_sub(1) else {
            return unchanged;
        };
        let Some(&[layer, strength, variation, mean]) = self.settings.get(slot * 4..slot * 4 + 4) else {
            return unchanged;
        };
        if layer == 0. {
            return unchanged;
        }
        let u = Vec3::new(t[1], t[3], t[5]);
        let v = Vec3::new(t[2], t[4], t[6]);
        let pixels = &self.layers[(layer.abs() as usize - 1) * FINISH_BYTES..];
        let data = finish::linear_data(pixels, hit.weights.dot(u), -hit.weights.dot(v));
        let metal = if layer < 0. {
            finish::metal(pixels, hit.weights.dot(u), -hit.weights.dot(v))
        } else { f.metal };
        let rough = (f.rough + variation * (data.z - mean)).clamp(0.04, 1.);
        let (du, dv) = (u - Vec3::splat(u.x), v - Vec3::splat(v.x));
        let det = du.y * dv.z - du.z * dv.y;
        if strength == 0. || det == 0. {
            return (hit.normal, rough, metal);
        }
        // Solve dP/dU and dP/dV separately, preserving reflected UVs and
        // keeping rectangular tiles from stretching tangent-space slopes.
        let tangent = (f.u * dv.z - f.v * dv.y).normalize() * det.signum();
        let bitangent = (f.v * du.y - f.u * du.z).normalize() * det.signum();
        let xy = data.truncate() * 2. - glam::Vec2::ONE;
        let z = (1. - xy.length_squared()).max(0.).sqrt();
        let n = hit.normal * z + strength * (tangent * xy.x + bitangent * xy.y);
        (n.normalize(), rough, metal)
    }
}

#[test]
fn signed_uv_axes_preserve_strength_and_linear_roughness() {
    use super::bvh::Scene;
    let mut vertices = vec![];
    for (x, y) in [(0., 0.), (2., 0.), (0., 1.)] {
        vertices.extend([x, y, 0., 0., 0., 1., 1., 1., 1., 1., 0., 0.5]);
    }
    let scene = Scene::new(&vertices);
    let hit = scene.cast(Vec3::new(0.5, 0.25, 1.), -Vec3::Z).unwrap();
    let detail = Detail {
        layers: [204, 153, 51, 255].repeat(FINISH_BYTES / 4),
        settings: vec![1., 1., 0.5, 0.5],
    };
    for (u,v) in [(2.,1.),(-2.,1.),(2.,-1.)] {
        let (n, r, _) = detail.shade(&hit, &[1., 0., 0., u, 0., 0., v]);
        assert!((n.x - u.signum() * 0.6).abs() < 1e-5);
        assert!((n.y - v.signum() * 0.2).abs() < 1e-5);
        assert!((r - 0.35).abs() < 1e-5);
    }
    let (rotated, _, _) = detail.shade(&hit, &[1., 0., 0., 0., -2., 1., 0.]);
    assert!(rotated.distance(Vec3::new(-0.2, 0.6, 0.6f32.sqrt())) < 1e-5);
    assert_eq!(detail.shade(&hit, &[13., 0., 0., 1., 0., 0., 1.]), (hit.normal, 0.5, 0.));
}
