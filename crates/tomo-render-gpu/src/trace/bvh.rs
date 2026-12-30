//! Stackless binary hierarchy over an immutable snapshot of render triangles.
//! The jump after each subtree is also the next node on a bounds miss.
use glam::Vec3;

pub struct Triangle {
    a: Vec3,
    pub(super) u: Vec3,
    pub(super) v: Vec3,
    pub(super) n: [Vec3; 3],
    pub index: usize,
    pub base: Vec3,
    pub(super) color_delta: [Vec3; 2],
    pub metal: f32,
    pub rough: f32,
    pub alpha: f32,
}
struct Node {
    lo: Vec3,
    hi: Vec3,
    skip: usize,
    first: usize,
    count: usize,
}
pub struct Scene {
    faces: Vec<Triangle>,
    nodes: Vec<Node>,
    groups: Vec<(Scene, Vec<glam::Mat4>)>,
    pub epsilon: f32,
}
pub struct Hit<'a> {
    pub face: &'a Triangle,
    pub distance: f32,
    pub weights: Vec3,
    pub normal: Vec3,
    pub entering: bool,
}
impl Scene {
    pub(super) fn source_faces(&self) -> usize {
        self.faces.len() + self.groups.iter().map(|(s, _)| s.faces.len()).sum::<usize>()
    }
    #[cfg(test)]
    pub fn new(data: &[f32]) -> Self {
        Self::placed(data, &[])
    }
    pub fn placed(data: &[f32], placements: &[f32]) -> Self {
        let mut groups = vec![];
        let mut start = data.len() / 12;
        let mut end = start;
        for run in crate::instances::runs(placements) {
            start = start.min(run.vertices.start);
            end = run.vertices.end;
            let local = Self::build(data, run.vertices.start / 3..end / 3);
            groups.push((local, run.matrices.iter().map(|m| m.inverse()).collect()));
        }
        let mut scene = Self::build(data, (0..start / 3).chain(end / 3..data.len() / 36));
        for (local, _) in &groups {
            scene.epsilon = scene.epsilon.max(local.epsilon);
        }
        scene.groups = groups;
        scene
    }
    fn build(data: &[f32], indices: impl Iterator<Item = usize>) -> Self {
        let faces: Vec<_> = indices
            .map(|index| {
                let row = &data[index * 36..];
                let at = |i| Vec3::from_slice(&row[i..]);
                let a = at(0);
                Triangle {
                    index,
                    a,
                    u: at(12) - a,
                    v: at(24) - a,
                    n: [at(3), at(15), at(27)],
                    base: at(6),
                    color_delta: [at(18) - at(6), at(30) - at(6)],
                    alpha: row[9],
                    metal: row[10],
                    rough: row[11],
                }
            })
            .collect();
        let count = faces.len();
        let mut scene = Self {
            faces,
            nodes: vec![],
            groups: vec![],
            epsilon: 0.,
        };
        if count != 0 {
            scene.split(0, count);
            let root = &scene.nodes[0];
            scene.epsilon = (root.hi - root.lo).max_element() * 1.0e-6;
        }
        scene
    }
    fn split(&mut self, first: usize, count: usize) {
        let mut lo = Vec3::splat(f32::INFINITY);
        let mut hi = -lo;
        let rows = &mut self.faces[first..first + count];
        for f in rows.iter() {
            lo = lo.min(f.a).min(f.a + f.u).min(f.a + f.v);
            hi = hi.max(f.a).max(f.a + f.u).max(f.a + f.v);
        }
        let index = self.nodes.len();
        let leaf = count <= 4;
        self.nodes.push(Node {
            lo,
            hi,
            first,
            count: if leaf { count } else { 0 },
            skip: index + 1,
        });
        if !leaf {
            let axis = (hi - lo).max_position();
            let center = |f: &Triangle| f.a[axis] + (f.u[axis] + f.v[axis]) / 3.;
            rows.select_nth_unstable_by(count / 2, |a, b| center(a).total_cmp(&center(b)));
            self.split(first, count / 2);
            self.split(first + count / 2, count - count / 2);
            self.nodes[index].skip = self.nodes.len();
        }
    }
    #[cfg(test)]
    pub fn cast(&self, origin: Vec3, dir: Vec3) -> Option<Hit<'_>> {
        self.cast_masked(origin, dir, super::Masks::default())
    }
    pub fn cast_masked(&self, origin: Vec3, dir: Vec3, masks: super::Masks<'_>) -> Option<Hit<'_>> {
        let mut result = self.local_hit(origin, dir, masks, f32::INFINITY, self.epsilon);
        for (local, transforms) in &self.groups {
            for inverse in transforms {
                let best = result.as_ref().map_or(f32::INFINITY, |h| h.distance);
                // Keep the ray parameter in world units under anisotropic scaling.
                if let Some(mut hit) = local.local_hit(
                    inverse.transform_point3(origin),
                    inverse.transform_vector3(dir),
                    masks,
                    best,
                    self.epsilon,
                ) {
                    hit.normal = inverse
                        .transpose()
                        .transform_vector3(hit.normal)
                        .normalize_or_zero();
                    result = Some(hit);
                }
            }
        }
        result
    }
    fn local_hit(
        &self,
        origin: Vec3,
        dir: Vec3,
        masks: super::Masks<'_>,
        mut best: f32,
        epsilon: f32,
    ) -> Option<Hit<'_>> {
        let inv = dir.recip();
        let mut result = None;
        let mut i = 0;
        while i < self.nodes.len() {
            let node = &self.nodes[i];
            let a = (node.lo - origin) * inv;
            let b = (node.hi - origin) * inv;
            let near = a.min(b).max_element().max(0.);
            let far = a.max(b).min_element();
            if near > far || near >= best {
                i = node.skip;
                continue;
            }
            i += 1;
            for face in &self.faces[node.first..node.first + node.count] {
                let p = dir.cross(face.v);
                let det = face.u.dot(p);
                if det == 0. {
                    continue;
                }
                let delta = origin - face.a;
                let u = delta.dot(p) / det;
                if !(0.0..=1.).contains(&u) {
                    continue;
                }
                let q = delta.cross(face.u);
                let v = dir.dot(q) / det;
                if v < 0. || u + v > 1. {
                    continue;
                }
                let distance = face.v.dot(q) / det;
                if distance <= epsilon * 0.25 || distance >= best {
                    continue;
                }
                let weights = Vec3::new(1. - u - v, u, v);
                if !masks.covers(face.index, weights) {
                    continue;
                }
                best = distance;
                let n = (face.n[0] * weights.x + face.n[1] * u + face.n[2] * v).normalize_or_zero();
                let entering = dir.dot(n) < 0.;
                result = Some(Hit {
                    face,
                    distance,
                    weights,
                    normal: if entering { n } else { -n },
                    entering,
                });
            }
        }
        result
    }
}

#[test]
fn closest_of_unsorted_layers_from_either_side() {
    let mut data = vec![];
    for z in [5., 3., 9., 2., 1., 8., 4.] {
        for (x, y) in [(-1., -1.), (1., -1.), (0., 1.)] {
            data.extend([x, y, z, 0., 0., 1., 1., 1., 1., 1., 0., 1.]);
        }
    }
    let scene = Scene::new(&data);
    assert_eq!(scene.cast(Vec3::ZERO, Vec3::Z).unwrap().distance, 1.);
    assert_eq!(scene.cast(12. * Vec3::Z, -Vec3::Z).unwrap().distance, 3.);
    assert!(scene.cast(3. * Vec3::X, Vec3::Z).is_none());
}

#[test]
fn mask_skips_front_face_before_committing_nearest_distance() {
    let mut vertices = Vec::new();
    for z in [1., 2.] {
        for [x, y] in [[-1., -1.], [1., -1.], [0., 1.]] {
            vertices.extend([x, y, z, 0., 0., -1., 1., 1., 1., 1., 0., 1.]);
        }
    }
    let scene = Scene::new(&vertices);
    let mut tiles = [0.; 2 * crate::TILE_STRIDE];
    tiles[..13].copy_from_slice(&[-1., 0., 0., 0., 0., 0., 0., 0., 0., 0.5, 1., 1., 1.]);
    let mut maps = vec![0; crate::FINISH_BYTES];
    // Repeat at the seam interpolates the opaque first and transparent last column.
    for row in maps.chunks_exact_mut(crate::FINISH_SIDE * 4) {
        row[3] = 255;
    }
    let hit = |tiles: &[f32]| {
        scene
            .cast_masked(
                Vec3::ZERO,
                Vec3::Z,
                super::Masks {
                    tiles,
                    maps: &maps,
                    finishes: &[],
                },
            )
            .unwrap()
            .face
            .index
    };
    assert_eq!(hit(&tiles), 0); // equal to cutoff is covered
    tiles[12] = 0.5;
    assert_eq!(hit(&tiles), 1);
    tiles[7] = 1.; // clamp samples only the first column
    assert_eq!(hit(&tiles), 0);
}

#[test]
fn shared_face_preserves_world_distance_and_indices_between_opaque_and_glass() {
    let mut vertices = vec![];
    for z in [8., 0., 6.] {
        for [x, y] in [[-1., -1.], [1., -1.], [0., 1.]] {
            vertices.extend([x, y, z, 1., 0., -1., 1., 1., 1., 1., 0., 1.]);
        }
    }
    let mut placements = vec![3., 3., 2., 1.];
    for x in [-4., 4.] {
        placements.extend(
            (glam::Mat4::from_translation(Vec3::new(x, 0., 2.))
                * glam::Mat4::from_scale(Vec3::new(2., 1., 4.)))
            .to_cols_array(),
        );
    }
    let scene = Scene::placed(&vertices, &placements);
    assert_eq!(scene.faces.len(), 2);
    assert_eq!(scene.groups[0].0.faces.len(), 1);
    for x in [-4., 4.] {
        let hit = scene.cast(Vec3::X * x, Vec3::Z).unwrap();
        assert_eq!(hit.face.index, 1);
        assert_eq!(hit.distance, 2.);
        assert!(hit
            .normal
            .abs_diff_eq(Vec3::new(2., 0., -1.).normalize(), 1e-6));
    }
    assert_eq!(scene.cast(Vec3::ZERO, Vec3::Z).unwrap().face.index, 2);
}
