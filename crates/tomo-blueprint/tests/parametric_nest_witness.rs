//! Native execution of the same editable .orbp used by the browser proof.
use tomo_blueprint::{evaluate_graph, BlueprintGraph, EvaluationResult, PinValue};

const FIXTURE: &str = include_str!("../../../apps/desktop/proofs/fixtures/parametric-nest.orbp");

#[derive(Clone, Copy)]
struct Design {
    rx: f64,
    ry: f64,
    floor: f64,
    levels: usize,
    sectors: usize,
    opening: f64,
    section: f64,
    rise: f64,
}

const BASE: Design = Design {
    rx: 76.,
    ry: 54.,
    floor: 9.,
    levels: 4,
    sectors: 16,
    opening: 0.57,
    section: 0.85,
    rise: 4.,
};

impl Design {
    fn set(self, graph: &mut BlueprintGraph) {
        let params = [
            ("semi-major", PinValue::Float(self.rx)),
            ("semi-minor", PinValue::Float(self.ry)),
            ("level-height", PinValue::Float(self.floor)),
            ("ring-levels", PinValue::Int(self.levels as i64)),
            ("sector-count", PinValue::Int(self.sectors as i64)),
            ("opening-ratio", PinValue::Float(self.opening)),
            ("beam-section", PinValue::Float(self.section)),
            ("roof-rise", PinValue::Float(self.rise)),
        ];
        for (id, value) in params {
            graph
                .nodes
                .iter_mut()
                .find(|node| node.id == id)
                .expect("every architectural parameter is a named input")
                .params
                .insert("value".into(), value);
        }
    }

    fn make_point(self, sector: isize, elevation: f64, ratio: f64) -> [f64; 3] {
        let t = sector.rem_euclid(self.sectors as isize) as f64 * std::f64::consts::TAU
            / self.sectors as f64;
        [
            t.cos() * self.rx * ratio,
            t.sin() * self.ry * ratio,
            elevation,
        ]
    }

    fn expected(self, group: usize, index: usize) -> ([f64; 3], [f64; 3]) {
        let sector = (index % self.sectors) as isize;
        let tier = (index / self.sectors) as f64;
        let z = tier * self.floor;
        let eave = (self.levels - 1) as f64 * self.floor;
        let roof = eave + self.rise;
        let point = |j, h| self.make_point(j, h, 1.);
        let opening = |j| self.make_point(j, roof, self.opening);
        match group {
            0 => (point(sector, z), point(sector + 1, z)),
            1 => (point(sector, z), point(sector + 2, z + self.floor)),
            2 => (point(sector, z), point(sector - 2, z + self.floor)),
            3 => (point(sector, eave), opening(sector + 2)),
            4 => (point(sector, eave), opening(sector - 2)),
            5 => (opening(sector), opening(sector + 1)),
            _ => unreachable!(),
        }
    }
}

fn mean(points: &[[f32; 3]], indices: [usize; 4]) -> [f64; 3] {
    std::array::from_fn(|coord| {
        indices
            .iter()
            .map(|&index| points[index][coord] as f64)
            .sum::<f64>()
            / 4.
    })
}

fn distance(a: [f32; 3], b: [f32; 3]) -> f64 {
    a.into_iter()
        .zip(b)
        .map(|(x, y)| (x as f64 - y as f64).powi(2))
        .sum::<f64>()
        .sqrt()
}

fn assert_preview(design: Design, result: &EvaluationResult) {
    assert!(
        result.diagnostics.is_empty(),
        "topology must not silently drop a member: {:?}",
        result.diagnostics
    );
    assert_eq!(result.meshes.len(), 6);
    let expected_counts = [
        design.levels * design.sectors,
        (design.levels - 1) * design.sectors,
        (design.levels - 1) * design.sectors,
        design.sectors,
        design.sectors,
        design.sectors,
    ];
    for (group, (mesh, count)) in result.meshes.iter().zip(expected_counts).enumerate() {
        assert_eq!(mesh.indices.len(), count * 36, "12 triangles per member");
        assert_eq!(mesh.edges.len(), count * 24, "12 edges per member");
        let valid = mesh
            .indices
            .iter()
            .all(|&index| (index as usize) < mesh.positions.len());
        assert!(valid, "all mesh indices reference actual vertices");
        for (index, beam) in mesh.edges.chunks_exact(24).enumerate() {
            let (start, end) = design.expected(group, index);
            let actual = [mean(beam, [0, 6, 12, 18]), mean(beam, [2, 8, 14, 20])];
            for (got, expected) in actual.into_iter().zip([start, end]) {
                for (v, e) in got.into_iter().zip(expected) {
                    assert!((v - e).abs() < 2e-5, "member {group}/{index}: {v} != {e}");
                }
            }
            assert!((distance(beam[0], beam[1]) - design.section).abs() < 2e-5);
            assert!((distance(beam[6], beam[7]) - design.section).abs() < 2e-5);
        }
    }
}

fn graph() -> BlueprintGraph {
    let graph: BlueprintGraph = serde_json::from_str(FIXTURE).expect("editable .orbp fixture");
    assert!(graph
        .nodes
        .iter()
        .flat_map(|node| node.params.values())
        .all(|value| matches!(
            value,
            PinValue::Bool(_) | PinValue::Int(_) | PinValue::Float(_) | PinValue::String(_)
        )));
    graph
}

#[test]
fn untouched_nest_is_a_complete_parametric_preview() {
    let result = evaluate_graph(&graph());
    assert_preview(BASE, &result);
    eprintln!(
        "Native baseline: {} beam members, {:.2} ms",
        BASE.sectors * (3 * BASE.levels + 1),
        result.total_duration_ms
    );
}

#[test]
fn slider_changes_and_cold_deserialization_recompute_all_members() {
    let mut graph = graph();
    for design in [
        Design { rx: 87., ..BASE },
        Design { ry: 44., ..BASE },
        Design {
            floor: 11.5,
            ..BASE
        },
        Design { levels: 3, ..BASE },
        Design {
            sectors: 19,
            ..BASE
        },
        Design {
            opening: 0.72,
            ..BASE
        },
        Design {
            section: 1.3,
            ..BASE
        },
        Design { rise: 7.25, ..BASE },
        Design {
            sectors: 19,
            levels: 2,
            rx: 91.,
            ry: 43.,
            opening: 0.65,
            ..BASE
        },
    ] {
        design.set(&mut graph);
        let before_save = evaluate_graph(&graph);
        assert_preview(design, &before_save);
        let archive = serde_json::to_vec(&graph).unwrap();
        let cold: BlueprintGraph = serde_json::from_slice(&archive).unwrap();
        let after_reopen = evaluate_graph(&cold);
        assert_preview(design, &after_reopen);
        for (first, second) in before_save.meshes.iter().zip(&after_reopen.meshes) {
            // Check deterministic geometry; independent evaluations may mint new mesh IDs.
            assert_eq!(first.positions, second.positions);
            assert_eq!(first.indices, second.indices);
            assert_eq!(first.edges, second.edges);
        }
    }
}

mod exact_fixture {
    use super::*;
    use tomo_blueprint::evaluator::brep_v2_bridge::{
        evaluate_exact_bake_pins, evaluate_exact_preview_batch, ExactBakePin, ExactOutputPin,
        ExactPreviewBatch,
    };
    use tomo_geom::Vec3;
    use tomo_nurbs::brep::v2::{
        command::{EntityIdV2, KernelCommandV2},
        measure::measure,
        session::KernelSessionV2,
        BodyId, ShellKind,
    };

    const GROUPS: [&str; 6] = [
        "outer-rings",
        "facade-ascending",
        "facade-descending",
        "roof-ascending",
        "roof-descending",
        "inner-rim",
    ];

    fn to_point([x, y, z]: [f64; 3]) -> Vec3 {
        Vec3::new(x, y, z)
    }

    fn pins() -> Vec<ExactOutputPin> {
        GROUPS
            .into_iter()
            .map(|name| ExactOutputPin {
                node: name.into(),
                port: "geometry".into(),
                body: BodyId(format!("proof:{name}")),
            })
            .collect()
    }

    fn preview(graph: &BlueprintGraph, design: Design) -> ExactPreviewBatch {
        let pins = pins();
        let rendered = evaluate_exact_preview_batch(graph, &pins).unwrap();
        assert!(
            rendered.diagnostics.is_empty(),
            "{:?}",
            rendered.diagnostics
        );
        assert_eq!(rendered.groups.len(), GROUPS.len());
        assert_eq!(
            rendered.bodies.len(),
            design.sectors * (3 * design.levels + 1)
        );
        let counts = [
            design.levels * design.sectors,
            (design.levels - 1) * design.sectors,
            (design.levels - 1) * design.sectors,
            design.sectors,
            design.sectors,
            design.sectors,
        ];
        let mut bodies = rendered.bodies.iter();
        for (group_index, (group, count)) in rendered.groups.iter().zip(counts).enumerate() {
            assert_eq!(group.body, pins[group_index].body);
            assert_eq!(group.members.len(), count);
            for (i, id) in group.members.iter().enumerate() {
                let body = bodies.next().unwrap();
                assert_eq!(&body.id, id);
                assert_eq!(body.shells.len(), 1);
                assert_eq!(body.shells[0].kind, ShellKind::Outer);
                assert_eq!(
                    (body.vertices.len(), body.edges.len(), body.faces.len()),
                    (8, 12, 6)
                );
                assert!(body.coedges.iter().all(|edge| edge.twin.is_some()));
                let (a, b) = design.expected(group_index, i);
                let a = to_point(a);
                let b = to_point(b);
                let mass = measure(body).unwrap();
                let volume = a.distance(b) * design.section.powi(2);
                assert!(
                    (mass.volume - volume).abs() < 1e-8,
                    "{id:?}: {} != {volume}",
                    mass.volume
                );
                assert!(mass.centroid.distance((a + b) * 0.5) < 1e-9, "{id:?}");
            }
        }
        assert!(bodies.next().is_none());
        rendered
    }

    #[test]
    fn six_native_families_preview_remain_editable_and_bake_as_one_undoable_transaction() {
        let mut graph = graph();
        let start = std::time::Instant::now();
        let baseline = preview(&graph, BASE);
        let baseline_elapsed = start.elapsed();
        let changed = Design {
            sectors: 19,
            rx: 88.,
            opening: 0.73,
            ..BASE
        };
        changed.set(&mut graph);
        let restored: BlueprintGraph =
            serde_json::from_slice(&serde_json::to_vec(&graph).unwrap()).unwrap();
        let tuned = preview(&restored, changed);
        let expected: Vec<_> = tuned
            .groups
            .iter()
            .zip(GROUPS)
            .flat_map(|(group, node)| {
                group
                    .members
                    .iter()
                    .enumerate()
                    .map(move |(i, id)| (node, i, id))
            })
            .collect();
        let pins: Vec<_> = expected
            .iter()
            .map(|&(node, item, id)| ExactBakePin {
                node,
                port: "geometry",
                body: id,
                item: Some(item),
            })
            .collect();

        let mut session = KernelSessionV2::new("parametric-nest").unwrap();
        assert_eq!(session.history_depths(), (0, 0));
        let exact = evaluate_exact_bake_pins(&restored, &pins).unwrap();
        assert_eq!(
            exact, tuned.bodies,
            "preview must not change authored geometry"
        );
        session.import_bodies_atomic_at(0, exact).unwrap();
        assert_eq!(session.history_depths(), (1, 0));
        assert_eq!(session.entities().count(), 247);
        session.execute(KernelCommandV2::Undo {}).unwrap();
        assert_eq!(session.entities().count(), 0);
        let archive = session.export_checkpoint_json().unwrap();
        let mut cold = KernelSessionV2::import_checkpoint_json("cold-nest", &archive).unwrap();
        cold.execute(KernelCommandV2::Redo {}).unwrap();
        assert_eq!(cold.history_depths(), (1, 0));
        assert_eq!(cold.entities().count(), 247);
        for body in &tuned.bodies {
            assert_eq!(cold.body(&EntityIdV2(body.id.0.clone())).unwrap(), body);
        }
        eprintln!(
            "Exact Blueprint: {} baseline B-Reps ({:.1} ms), {} tuned/cold B-Reps, {} B checkpoint",
            baseline.bodies.len(),
            baseline_elapsed.as_secs_f64() * 1000.,
            tuned.bodies.len(),
            archive.len()
        );
    }

    #[test]
    fn physics_inner_ring_relaxes_while_exact_roof_members_follow() {
        use tomo_nurbs::brep::v2::BrepBodyV2;
        const PHYSICS_GRAPH: &str =
            include_str!("../../../apps/desktop/proofs/fixtures/parametric-nest-relaxed.orbp");

        fn cap_centres(body: &BrepBodyV2) -> [Vec3; 2] {
            let [lo, hi] = body
                .vertices
                .iter()
                .fold([f64::INFINITY, f64::NEG_INFINITY], |[lo, hi], v| {
                    [lo.min(v.position.z), hi.max(v.position.z)]
                });
            assert!(hi > lo);
            [lo, hi].map(|z| {
                let ring: Vec<_> = body
                    .vertices
                    .iter()
                    .filter(|v| (v.position.z - z).abs() < 1e-9)
                    .map(|v| body.placement.world_point(v.position).unwrap())
                    .collect();
                assert_eq!(ring.len(), 4);
                ring.into_iter()
                    .fold(Vec3::zero(), |sum, vertex| sum + vertex)
                    * 0.25
            })
        }

        let mut graph: BlueprintGraph = serde_json::from_str(PHYSICS_GRAPH).unwrap();
        let closed = preview(&graph, BASE);
        graph
            .nodes
            .iter_mut()
            .find(|node| node.id == "inner-ring-load")
            .unwrap()
            .params
            .insert("value".into(), PinValue::Float(-0.25));
        let state = serde_json::to_vec(&graph).unwrap();
        let cold: BlueprintGraph = serde_json::from_slice(&state).unwrap();
        let start = std::time::Instant::now();
        let gravity = evaluate_exact_preview_batch(&cold, &pins()).unwrap();
        assert!(gravity.diagnostics.is_empty(), "{:?}", gravity.diagnostics);
        assert_eq!(gravity.bodies.len(), closed.bodies.len());
        let n = BASE.sectors;
        let roof_start = (3 * BASE.levels - 2) * n;
        let inner_rim_start = roof_start + 2 * n;
        // No change to any outer ring or façade member.
        assert_eq!(gravity.bodies[..roof_start], closed.bodies[..roof_start]);
        assert!(gravity.bodies[roof_start..].iter().all(|body| {
            body.shells[0].kind == ShellKind::Outer
                && body.vertices.len() == 8
                && body.coedges.iter().all(|e| e.twin.is_some())
        }));
        let loaded: Vec<_> = gravity.bodies[inner_rim_start..]
            .iter()
            .map(cap_centres)
            .collect();
        let level = BASE.floor * (BASE.levels - 1) as f64 + BASE.rise;
        let mut sag: f64 = 0.;
        for i in 0..n {
            // Closed ring, and both roof-crossing sets really meet the new nodes.
            assert!(loaded[i][1].distance(loaded[(i + 1) % n][0]) < 1e-8);
            let plus = cap_centres(&gravity.bodies[roof_start + i]);
            let minus = cap_centres(&gravity.bodies[roof_start + n + i]);
            assert!(plus[1].distance(loaded[(i + 2) % n][0]) < 1e-8);
            assert!(minus[1].distance(loaded[(i + n - 2) % n][0]) < 1e-8);
            let eave = to_point(BASE.make_point(i as isize, level - BASE.rise, 1.));
            assert!(plus[0].distance(eave) < 1e-8 && minus[0].distance(eave) < 1e-8);
            if i % (n / 4) == 0 {
                let anchor = to_point(BASE.make_point(i as isize, level, BASE.opening));
                assert!(loaded[i][0].distance(anchor) < 1e-8);
            } else {
                assert!(loaded[i][0].z < level);
                sag = sag.max(level - loaded[i][0].z);
            }
        }
        assert!(
            (1. ..20.).contains(&sag),
            "unexpected relative form-finding sag: {sag}"
        );
        assert_eq!(
            evaluate_exact_preview_batch(&graph, &pins())
                .unwrap()
                .bodies,
            gravity.bodies,
            "cold reopen must reproduce the same relaxed native roof"
        );
        eprintln!(
            "Concept form-finding: 4 fixed anchors, 12 relaxed inner nodes, {sag:.3} m maximum sag, {:.1} ms, {} closed B-Reps",
            start.elapsed().as_secs_f64() * 1000.,
            gravity.bodies.len()
        );
    }
}
