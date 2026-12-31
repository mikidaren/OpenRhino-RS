//! Discrete area and enclosed-volume potentials. These are conservative
//! relative form-finding energies, not finite-element constitutive models.

use std::collections::{BTreeMap, BTreeSet};

use super::{norm, unit, State};
use tomo_geom::Vec3;

pub(super) fn valid_triangles(points: &[Vec3], triangles: &[[usize; 3]]) -> bool {
    let mut seen = BTreeSet::new();
    triangles.iter().all(|&[a, b, c]| {
        let mut key = [a, b, c];
        key.sort_unstable();
        a < points.len()
            && b < points.len()
            && c < points.len()
            && a != b
            && b != c
            && a != c
            && seen.insert(key)
    })
}

/// E = gamma * A. Differentiate true area, not an edge-length surrogate.
/// At exactly zero area the norm admits the zero subgradient.
pub(super) fn apply_area(
    points: &[Vec3],
    triangles: &[[usize; 3]],
    tension: f64,
    state: &mut State,
) -> Option<()> {
    if tension == 0. {
        return Some(());
    }
    for &[a, b, c] in triangles {
        let u = points[b] - points[a];
        let v = points[c] - points[a];
        let cross = u.cross(v);
        let twice = norm(cross);
        if !twice.is_finite() {
            return None;
        }
        state.energy += 0.5 * tension * twice;
        if twice == 0. {
            continue;
        }
        let n = unit(cross, twice);
        let gb = v.cross(n) * (0.5 * tension);
        let gc = n.cross(u) * (0.5 * tension);
        state.add(a, -(gb + gc));
        state.add(b, gb);
        state.add(c, gc);
    }
    Some(())
}

/// Each consistently wound connected closed component owns its own fixed
/// translation reference and initial orientation; disconnected shells can
/// therefore be mixed and even use opposite global orientations.
struct Component {
    faces: Vec<usize>,
    origin: Vec3,
    sign: f64,
}

pub(super) struct PressureShell<'a> {
    triangles: &'a [[usize; 3]],
    components: Vec<Component>,
    pressure: f64,
}

fn triple(points: &[Vec3], ids: [usize; 3], origin: Vec3) -> (Vec3, Vec3, Vec3) {
    let [a, b, c] = ids;
    (points[a] - origin, points[b] - origin, points[c] - origin)
}

impl<'a> PressureShell<'a> {
    pub(super) fn new(points: &[Vec3], triangles: &'a [[usize; 3]], pressure: f64) -> Option<Self> {
        if !valid_triangles(points, triangles) || triangles.is_empty() {
            return None;
        }
        // In a closed orientable triangle shell every undirected edge must
        // occur exactly twice, once in each direction. Build deterministic
        // face connectivity from those edges, never comparing all face pairs.
        let mut edges: BTreeMap<(usize, usize), (usize, bool, Option<usize>)> = BTreeMap::new();
        for (face, &[a, b, c]) in triangles.iter().enumerate() {
            for (u, v) in [(a, b), (b, c), (c, a)] {
                let key = (u.min(v), u.max(v));
                let forward = u < v;
                if let Some((_, direction, other)) = edges.get_mut(&key) {
                    if *direction == forward || other.is_some() {
                        return None;
                    }
                    *other = Some(face);
                } else {
                    edges.insert(key, (face, forward, None));
                }
            }
        }
        let mut neighbors = vec![Vec::new(); triangles.len()];
        for (_, (a, _, b)) in edges {
            let b = b?;
            neighbors[a].push(b);
            neighbors[b].push(a);
        }
        let mut seen = vec![false; triangles.len()];
        let mut components = vec![];
        for start in 0..triangles.len() {
            if seen[start] {
                continue;
            }
            seen[start] = true;
            let mut faces = vec![start];
            let mut next = 0;
            while next < faces.len() {
                for &j in &neighbors[faces[next]] {
                    if !seen[j] {
                        seen[j] = true;
                        faces.push(j);
                    }
                }
                next += 1;
            }
            // Fixed origin reduces cancellation for real survey coordinates;
            // sorting preserves input order, independent of hash iteration.
            faces.sort_unstable();
            let origin = points[triangles[start][0]];
            let six_volume: f64 = faces
                .iter()
                .map(|&i| {
                    let (a, b, c) = triple(points, triangles[i], origin);
                    a.dot(b.cross(c))
                })
                .sum();
            if six_volume == 0. || !six_volume.is_finite() {
                return None;
            }
            components.push(Component {
                faces,
                origin,
                sign: six_volume.signum(),
            });
        }
        Some(Self {
            triangles,
            components,
            pressure,
        })
    }

    /// E=-pV for a closed shell. Holding the reference origin fixed makes
    /// the three scalar-triple-product derivatives exact, and their sum over
    /// a consistently wound shell is translation invariant.
    pub(super) fn apply(&self, points: &[Vec3], state: &mut State) -> Option<()> {
        if self.pressure == 0. {
            return Some(());
        }
        for component in &self.components {
            let mut volume = 0.;
            let factor = -self.pressure * component.sign / 6.;
            for &face in &component.faces {
                let ids = self.triangles[face];
                let (a, b, c) = triple(points, ids, component.origin);
                let bc = b.cross(c);
                volume += a.dot(bc);
                state.add(ids[0], bc * factor);
                state.add(ids[1], c.cross(a) * factor);
                state.add(ids[2], a.cross(b) * factor);
            }
            // The original orientation must retain nonzero enclosed signed
            // volume. A collapsed or globally inverted trial is not accepted.
            if !(component.sign * volume > 0.) || !volume.is_finite() {
                return None;
            }
            state.energy += factor * volume;
        }
        Some(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check_gradient(points: &[Vec3], goal: impl Fn(&[Vec3], &mut State) -> Option<()>) {
        let mut analytical = State::new(points.len());
        goal(points, &mut analytical).unwrap();
        let h = 1e-5;
        for i in 0..points.len() {
            for axis in [Vec3::unit_x(), Vec3::unit_y(), Vec3::unit_z()] {
                let mut plus = points.to_vec();
                let mut minus = points.to_vec();
                plus[i] = plus[i] + axis * h;
                minus[i] = minus[i] - axis * h;
                let mut hi = State::new(points.len());
                let mut lo = State::new(points.len());
                goal(&plus, &mut hi).unwrap();
                goal(&minus, &mut lo).unwrap();
                let expected = (hi.energy - lo.energy) / (2. * h);
                assert!((analytical.gradient[i].dot(axis) - expected).abs() < 1e-7);
            }
        }
        assert!(
            norm(
                analytical
                    .gradient
                    .iter()
                    .fold(Vec3::zero(), |sum, &g| sum + g)
            ) < 1e-12
        );
    }

    #[test]
    fn area_and_signed_pressure_gradients_match_finite_differences() {
        let points = [
            Vec3::new(3.1, 5.2, -2.3),
            Vec3::new(5.2, 4.9, -2.1),
            Vec3::new(4.2, 7.3, -2.2),
            Vec3::new(3.5, 5.6, 1.),
        ];
        let triangles = [[0, 2, 1], [0, 1, 3], [0, 3, 2], [1, 2, 3]];
        check_gradient(&points, |p, s| apply_area(p, &triangles, 2.1, s));
        for pressure in [2.4, -2.4] {
            let shell = PressureShell::new(&points, &triangles, pressure).unwrap();
            check_gradient(&points, |p, s| shell.apply(p, s));
        }
    }
}
