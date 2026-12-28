//! One-bounce diffuse light from luminous geometry in the realtime renderer.
use glam::Vec3;
use std::collections::BTreeMap;

const LIMIT: usize = 24;
pub const FLOATS: usize = 4 + LIMIT * 12;
#[derive(Clone, Copy)]
struct Patch {
    center: Vec3,
    normal: Vec3,
    power: Vec3,
    area: f32,
}
impl Patch {
    fn triangle(triangle: &[f32], emission: &[f32]) -> Option<Self> {
        let radiance = Vec3::from_slice(emission);
        if radiance.max_element() <= 0. {
            return None;
        }
        let a = Vec3::from_slice(triangle);
        let b = Vec3::from_slice(&triangle[12..]);
        let c = Vec3::from_slice(&triangle[24..]);
        let cross = (b - a).cross(c - a);
        let area = 0.5 * cross.length();
        if area == 0. {
            return None;
        }
        let normal = cross / (area * 2.);
        let axis = normal.abs().max_position();
        let normal = normal * normal[axis].signum();
        Some(Self {
            center: (a + b + c) / 3.,
            normal,
            power: area * radiance,
            area,
        })
    }
    fn combine(&mut self, other: Patch) {
        let total = self.area + other.area;
        self.center = self.center.lerp(other.center, other.area / total);
        self.normal = self.normal.lerp(other.normal, other.area / total);
        self.power += other.power;
        self.area = total;
    }
}

pub fn patches(vertices: &[f32], emission: &[f32]) -> [f32; FLOATS] {
    let mut result = [0.; FLOATS];
    let mut rows: Vec<_> = vertices
        .chunks_exact(36)
        .zip(emission.chunks_exact(3))
        .filter_map(|(triangle, radiance)| Patch::triangle(triangle, radiance))
        .collect();
    if rows.len() > LIMIT {
        let min = rows.iter().map(|p| p.center).reduce(Vec3::min).unwrap();
        let max = rows.iter().map(|p| p.center).reduce(Vec3::max).unwrap();
        let span = (max - min).max_element().max(f32::EPSILON);
        for divisions in [8, 4, 2, 1] {
            let mut buckets = BTreeMap::new();
            for &p in &rows {
                let [x, y, z] = (((p.center - min) / span * divisions as f32)
                    .as_ivec3()
                    .min(glam::IVec3::splat(divisions - 1)))
                .to_array();
                buckets
                    .entry((x, y, z, p.normal.abs().max_position()))
                    .and_modify(|row: &mut Patch| row.combine(p))
                    .or_insert(p);
            }
            if buckets.len() <= LIMIT {
                rows = buckets.into_values().collect();
                break;
            }
        }
    }
    result[0] = rows.len() as f32;
    for (row, dst) in rows.iter().zip(result[4..].chunks_exact_mut(12)) {
        dst[..3].copy_from_slice(&row.center.to_array());
        dst[3] = row.area;
        dst[4..7].copy_from_slice(&row.normal.normalize().to_array());
        dst[8..11].copy_from_slice(&row.power.to_array());
    }
    result
}

#[test]
fn grouping_preserves_area_and_power_at_any_tessellation_density() {
    let mut triangles = Vec::new();
    let mut emission = Vec::new();
    for i in 0..100 {
        let x = i as f32 / 100.;
        for p in [[x, 0., 0.], [x + 0.01, 0., 0.], [x, 0.1, 0.]] {
            triangles.extend(p);
            triangles.extend([0.; 9]);
        }
        emission.extend([12., 4., 1.]);
    }
    let data = patches(&triangles, &emission);
    assert!(data[0] > 1. && data[0] <= LIMIT as f32);
    let totals = |axis| data[4..].chunks_exact(12).map(|row| row[axis]).sum::<f32>();
    assert!((totals(3) - 0.05).abs() < 1e-6);
    assert!((totals(8) - 0.6).abs() < 1e-6);
    assert!((totals(9) - 0.2).abs() < 1e-6);
    assert_eq!(patches(&triangles, &[])[0], 0.);
}
