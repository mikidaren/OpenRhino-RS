// Add beside the independent fixture's main.rs and register:
// #[cfg(test)]
// #[path = "closed_ridge_six_eaves_tests.rs"]
// mod closed_ridge_six_eaves_tests;
use super::*;
use crate::brep::v2::tessellate::tessellate;

type PointBits = [u32; 3];
type EdgeBits = [PointBits; 2];

fn packed_segment(a: [f32; 3], b: [f32; 3]) -> EdgeBits {
    let mut p = [a.map(f32::to_bits), b.map(f32::to_bits)];
    p.sort_unstable();
    p
}

struct Eave {
    id: &'static str,
    roof: &'static str,
    wall: &'static str,
    along: usize,
    fixed: f32,
    range: [f32; 2],
}

const EAVES: [Eave; 6] = [
    Eave {
        id: "ts",
        roof: "roof:s",
        wall: "wall:s",
        along: 0,
        fixed: 0.,
        range: [0., 2.],
    },
    Eave {
        id: "te0",
        roof: "roof:s",
        wall: "wall:e",
        along: 1,
        fixed: 2.,
        range: [0., 1.],
    },
    Eave {
        id: "te1",
        roof: "roof:n",
        wall: "wall:e",
        along: 1,
        fixed: 2.,
        range: [1., 2.],
    },
    Eave {
        id: "tn",
        roof: "roof:n",
        wall: "wall:n",
        along: 0,
        fixed: 2.,
        range: [0., 2.],
    },
    Eave {
        id: "tw1",
        roof: "roof:n",
        wall: "wall:w",
        along: 1,
        fixed: 0.,
        range: [1., 2.],
    },
    Eave {
        id: "tw0",
        roof: "roof:s",
        wall: "wall:w",
        along: 1,
        fixed: 0.,
        range: [0., 1.],
    },
];

impl Eave {
    fn range_on_support(&self, p: EdgeBits) -> Option<[f32; 2]> {
        let [a, b] = p.map(|xyz| xyz.map(f32::from_bits));
        let fixed_axis = 1 - self.along;
        if a[2] != 2. || b[2] != 2. || a[fixed_axis] != self.fixed || b[fixed_axis] != self.fixed {
            return None;
        }
        let (a, b) = (a[self.along], b[self.along]);
        let span = [a.min(b), a.max(b)];
        // Ignore a shared point at the end of two adjacent eaves, but
        // catch a single wall segment that jumps across y=1 into both.
        (span[0].max(self.range[0]) < span[1].min(self.range[1])).then_some(span)
    }

    fn assert_not_straddling(&self, span: [f32; 2], owner: &str) {
        assert!(
            self.range[0] <= span[0] && span[1] <= self.range[1],
            "{} {owner} straddles an authored eave endpoint: {span:?} vs {:?}",
            self.id,
            self.range,
        );
    }

    fn point(&self, t: f32) -> PointBits {
        let mut p = [self.fixed, self.fixed, 2.];
        p[self.along] = t;
        p.map(f32::to_bits)
    }
}

/// Compare only boundary segments of each packed triangle submesh. An
/// internal two-use diagonal is not evidence of a shared eave, even if
/// coincident with the analytic eave line after f32 packing.
pub fn require_all_six_eave_chains(b: &BrepBodyV2, display: &BodyDisplay) {
    assert_eq!(
        display.mesh.indices.len(),
        3 * display.triangle_face_ids.len()
    );
    assert_eq!(display.mesh.edges.len(), 2 * display.edge_segment_ids.len());
    let mut triangle_uses = BTreeMap::<&str, BTreeMap<EdgeBits, (usize, i32)>>::new();
    for (tri, face) in display
        .mesh
        .indices
        .chunks_exact(3)
        .zip(&display.triangle_face_ids)
    {
        let p = [tri[0], tri[1], tri[2]].map(|i| display.mesh.positions[i as usize]);
        let uses = triangle_uses.entry(face.0.as_str()).or_default();
        for (a, c) in [(p[0], p[1]), (p[1], p[2]), (p[2], p[0])] {
            let key = packed_segment(a, c);
            if key[0] == key[1] {
                continue;
            }
            let entry = uses.entry(key).or_default();
            entry.0 += 1;
            entry.1 += if a.map(f32::to_bits) == key[0] { 1 } else { -1 };
        }
    }

    for e in EAVES {
        let mut owners = BTreeSet::new();
        for f in &b.faces {
            for l in f.outer_loop.iter().chain(&f.inner_loops) {
                let ring = b.loops.iter().find(|r| &r.id == l).unwrap();
                for id in &ring.coedges {
                    let c = b.coedges.iter().find(|c| &c.id == id).unwrap();
                    if c.edge.0 == e.id {
                        assert!(
                            owners.insert(f.id.0.as_str()),
                            "duplicate owner of {}",
                            e.id
                        );
                    }
                }
            }
        }
        assert_eq!(
            owners,
            BTreeSet::from([e.roof, e.wall]),
            "{} topology",
            e.id
        );

        let mut expected = BTreeSet::new();
        let mut chain = Vec::new();
        for (pair, id) in display
            .mesh
            .edges
            .chunks_exact(2)
            .zip(&display.edge_segment_ids)
        {
            let key = packed_segment(pair[0], pair[1]);
            if let Some(span) = e.range_on_support(key) {
                e.assert_not_straddling(span, id.0.as_str());
                assert_eq!(id.0, e.id, "unexpected picking owner on eave geometry");
                assert!(expected.insert(key), "{} duplicate wire segment", e.id);
                let [a, c] = key;
                let (lo, hi) = if f32::from_bits(a[e.along]) <= f32::from_bits(c[e.along]) {
                    (a, c)
                } else {
                    (c, a)
                };
                chain.push((span[0], lo, hi));
            } else {
                assert_ne!(
                    id.0, e.id,
                    "{} picked wire is off the eave or collapsed",
                    e.id
                );
            }
        }
        chain.sort_by(|x, y| x.0.total_cmp(&y.0));
        assert!(!chain.is_empty(), "{} needs an actual wire polyline", e.id);
        assert_eq!(
            chain.first().unwrap().1,
            e.point(e.range[0]),
            "{} start",
            e.id
        );
        assert_eq!(chain.last().unwrap().2, e.point(e.range[1]), "{} end", e.id);
        for p in chain.windows(2) {
            assert_eq!(
                p[0].2, p[1].1,
                "{} wire gap or overlapping/T-junction",
                e.id
            );
        }

        let mut surfaces = BTreeMap::<&str, BTreeSet<EdgeBits>>::new();
        for (&face, uses) in &triangle_uses {
            for (&segment, &(count, direction_sum)) in uses {
                let Some(span) = e.range_on_support(segment) else {
                    continue;
                };
                if count == 2 && direction_sum == 0 {
                    continue; // interior diagonal, not an eave boundary
                }
                assert_eq!(count, 1, "{} {face} duplicate/nonmanifold boundary", e.id);
                e.assert_not_straddling(span, face);
                assert!(surfaces.entry(face).or_default().insert(segment));
            }
        }
        assert_eq!(
            surfaces.keys().copied().collect::<BTreeSet<_>>(),
            owners,
            "{} should border only its designated roof/wall faces",
            e.id,
        );
        for face in owners {
            assert_eq!(
                surfaces.get(face),
                Some(&expected),
                "{} {face} must use the exact same packed wire chain, not a coarser chord",
                e.id,
            );
        }
    }
}

#[test]
fn closed_ridge_each_eave_uses_the_same_bitwise_chain_on_its_roof_and_wall() {
    for w in [1.] {
        let body = fixture(w);
        for tolerance in [0.05, 0.0125] {
            let display = tessellate(&body, tolerance).unwrap();
            require_all_six_eave_chains(&body, &display);
        }
    }
}
