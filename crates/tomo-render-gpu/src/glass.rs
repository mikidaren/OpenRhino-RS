//! Indices only. The original display order and native face ordinals stay intact.
pub struct Panes {
    centers: Vec<[f32; 3]>,
    order: Vec<u32>,
    indices: Vec<u32>,
    direction: Option<[f32; 3]>,
}
impl Panes {
    pub fn new(vertices: &[f32]) -> Self {
        let centers: Vec<_> = vertices
            .chunks_exact(36)
            .map(|v| std::array::from_fn(|i| (v[i] + v[i + 12] + v[i + 24]) / 3.))
            .collect();
        Self {
            order: (0..centers.len() as u32).collect(),
            indices: Vec::with_capacity(3 * centers.len()),
            centers,
            direction: None,
        }
    }

    pub fn back_to_front(&mut self, forward: [f32; 3], base: u32) -> Option<&[u32]> {
        if self.direction == Some(forward) {
            return None;
        }
        self.direction = Some(forward);
        let depth = |i: u32| {
            let p = self.centers[i as usize];
            p[0] * forward[0] + p[1] * forward[1] + p[2] * forward[2]
        };
        self.order
            .sort_unstable_by(|&a, &b| depth(b).total_cmp(&depth(a)).then(a.cmp(&b)));
        self.indices.clear();
        for &i in &self.order {
            let j = base + 3 * i;
            self.indices.extend([j, j + 1, j + 2]);
        }
        Some(&self.indices)
    }
}
#[test]
fn reversing_view_reorders_panes_without_touching_solid_prefix() {
    let mut v = [0.; 72];
    for vertex in v[36..].chunks_exact_mut(12) {
        vertex[0] = 1.;
    }
    let mut panes = Panes::new(&v);
    assert_eq!(
        panes.back_to_front([1., 0., 0.], 6).unwrap(),
        [9, 10, 11, 6, 7, 8]
    );
    assert!(panes.back_to_front([1., 0., 0.], 6).is_none());
    assert_eq!(
        panes.back_to_front([-1., 0., 0.], 6).unwrap(),
        [6, 7, 8, 9, 10, 11]
    );
}
