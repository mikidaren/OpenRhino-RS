use super::{bvh::Hit, Still};
use glam::Vec3;

impl Still {
    // Barycentric gradients point from each edge into the triangle. Dividing a
    // weight by its gradient length gives a distance in model units.
    pub(super) fn rounded(&self, hit: &Hit, n: Vec3) -> Vec3 {
        let f = hit.face;
        let row = f.index * crate::TILE_STRIDE;
        if self.tiles.get(row + 7).is_none_or(|m| *m >= 0.) {
            return n;
        }
        let mask = -self.tiles[row + 7] as u32;
        let radius = self.tiles[row + 8];
        let cross = f.u.cross(f.v);
        let dual = cross / cross.length_squared();
        let b = f.v.cross(dual);
        let c = dual.cross(f.u);
        let mut delta = Vec3::ZERO;
        for (i, g) in [-b - c, b, c].into_iter().enumerate() {
            let bits = mask >> i;
            if bits & 9 == 0 { continue; }
            let inv = g.length_recip();
            let t = hit.weights[i] * inv / radius;
            if t < 1. {
                let sign = if bits & 1 != 0 { -1. } else { 1. };
                delta += g * (sign * inv * (1. - t) / (1. + t));
            }
        }
        if delta == Vec3::ZERO { n } else { (n + delta * hit.normal.dot(f.n[0]).signum()).normalize() }
    }
}
