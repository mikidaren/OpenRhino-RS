//! Geometric fold derivatives and sparse soft contacts.
use std::collections::HashMap;

use super::{norm, unit, State};
use tomo_geom::Vec3;

/// Signed fold angle and derivatives at the shared oriented edge AB and
/// opposite vertices C/D. Normals represent the two facets ABC and BAD.
pub(super) fn hinge(points: &[Vec3], [a, b, c, d]: [usize; 4]) -> Option<(f64, [Vec3; 4])> {
    let e = points[b] - points[a];
    let u = points[c] - points[a];
    let v = points[d] - points[a];
    let n1 = e.cross(u);
    let n2 = v.cross(e);
    let (le, l1, l2) = (norm(e), norm(n1), norm(n2));
    if [le, l1, l2].into_iter().any(|x| x == 0. || !x.is_finite()) {
        return None;
    }
    let (h, p, q) = (unit(e, le), unit(n1, l1), unit(n2, l2));
    let axes = p.cross(q);
    let sin = h.dot(axes);
    let cos = p.dot(q);
    let norm2 = sin * sin + cos * cos;
    if !norm2.is_finite() || norm2 <= f64::EPSILON {
        return None;
    }

    // Differentiate atan2(sin, cos), then the normalizations and cross
    // products. This treats positive and negative folds consistently at
    // tilted hinges and avoids 12 finite-difference probes per evaluation.
    let (gs, gc) = (cos / norm2, -sin / norm2);
    let unnormalize = |g: Vec3, n: Vec3, l: f64| unit(g - n * n.dot(g), l);
    let gh = unnormalize(axes * gs, h, le);
    let gp = unnormalize(q.cross(h) * gs + q * gc, p, l1);
    let gq = unnormalize(h.cross(p) * gs + p * gc, q, l2);
    let db = gh + u.cross(gp) + gq.cross(v);
    let dc = gp.cross(e);
    let dd = e.cross(gq);
    Some((sin.atan2(cos), [-(db + dc + dd), db, dc, dd]))
}

#[derive(Clone, Copy)]
pub(super) struct ContactSet<'a> {
    ids: &'a [usize],
    radii: &'a [f64],
    cell_width: f64,
    stiffness: f64,
}

impl<'a> ContactSet<'a> {
    pub(super) fn new(ids: &'a [usize], radii: &'a [f64], stiffness: f64) -> Option<Self> {
        if radii.len() != ids.len() && radii.len() != 1 {
            return None;
        }
        if radii
            .iter()
            .any(|r| !r.is_finite() || *r < 0. || *r > f64::MAX / 2.)
        {
            return None;
        }
        let cell_width = 2. * radii.iter().copied().fold(0., f64::max);
        Some(Self {
            ids,
            radii,
            cell_width,
            stiffness,
        })
    }

    fn radius(&self, local: usize) -> f64 {
        self.radii[if self.radii.len() == 1 { 0 } else { local }]
    }

    pub(super) fn apply(self, points: &[Vec3], state: &mut State) {
        if self.cell_width == 0. || self.ids.len() < 2 {
            return;
        }
        let base = points[self.ids[0]];
        let mut cells: HashMap<[i64; 3], Vec<usize>> = HashMap::new();
        for (local, &particle) in self.ids.iter().enumerate() {
            let delta = points[particle] - base;
            let [x, y, z] =
                [delta.x, delta.y, delta.z].map(|v| (v / self.cell_width).floor() as i64);
            // Any overlapping pair is closer than one cell width. Search
            // equal/adjacent cells only, and add the current item afterwards
            // so each pair is visited once in a stable order. We never
            // iterate the randomized HashMap itself.
            for dx in -1..=1 {
                for dy in -1..=1 {
                    for dz in -1..=1 {
                        let (Some(x), Some(y), Some(z)) =
                            (x.checked_add(dx), y.checked_add(dy), z.checked_add(dz))
                        else {
                            continue;
                        };
                        if let Some(earlier) = cells.get(&[x, y, z]) {
                            for &other_local in earlier {
                                let other = self.ids[other_local];
                                let delta = points[particle] - points[other];
                                let distance = norm(delta);
                                let depth =
                                    self.radius(local) + self.radius(other_local) - distance;
                                if depth <= 0. {
                                    continue;
                                }
                                state.max_penetration = state.max_penetration.max(depth);
                                let direction = if distance > 0. {
                                    unit(delta, distance)
                                } else if particle > other {
                                    Vec3::unit_x()
                                } else {
                                    -Vec3::unit_x()
                                };
                                state.energy += 0.5 * self.stiffness * depth * depth;
                                let g = direction * (self.stiffness * depth);
                                state.add(particle, -g);
                                state.add(other, g);
                            }
                        }
                    }
                }
            }
            cells.entry([x, y, z]).or_default().push(local);
        }
    }
}
