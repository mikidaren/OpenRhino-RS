use tomo_blueprint::{
    evaluator::brep_v2_bridge::{evaluate_exact_preview_batch, ExactOutputPin},
    BlueprintGraph, NodeInstance, PinValue, TreeBranch, Wire,
};
use tomo_geom::Vec3;
use tomo_nurbs::brep::v2::{BodyId, ShellKind};
fn node(id: &str, kind: &str, params: &[(&str, PinValue)]) -> NodeInstance {
    NodeInstance {
        id: id.into(),
        kind: kind.into(),
        position: [0.; 2],
        label: None,
        params: params
            .iter()
            .map(|(k, v)| ((*k).into(), v.clone()))
            .collect(),
    }
}
fn graph(nodes: Vec<NodeInstance>, wires: &[(&str, &str, &str, &str)]) -> BlueprintGraph {
    BlueprintGraph {
        version: "1".into(),
        name: "Point tree flow".into(),
        description: String::new(),
        nodes,
        wires: wires
            .iter()
            .map(|&(a, x, b, y)| Wire {
                id: format!("{a}.{x}/{b}.{y}"),
                from_node: a.into(),
                from_pin: x.into(),
                to_node: b.into(),
                to_pin: y.into(),
            })
            .collect(),
    }
}
fn pt(x: f64, y: f64, z: f64) -> Vec3 {
    Vec3::new(x, y, z)
}
fn branch(path: &[i32], items: &[Vec3]) -> TreeBranch<Vec3> {
    TreeBranch {
        path: path.to_vec(),
        items: items.to_vec(),
    }
}
fn preview(g: &BlueprintGraph) -> tomo_blueprint::evaluator::brep_v2_bridge::ExactPreviewBatch {
    let r = evaluate_exact_preview_batch(
        g,
        &[ExactOutputPin {
            node: "sink".into(),
            port: "geometry".into(),
            body: BodyId("flow".into()),
        }],
    )
    .unwrap();
    assert!(r.diagnostics.is_empty(), "{:?}", r.diagnostics);
    r
}
#[test]
fn partition_shift_flatten_drives_every_ring_beam_without_duplicate_trig_streams() {
    let points = [
        pt(0., 0., 0.),
        pt(4., 0., 0.),
        pt(4., 4., 0.),
        pt(0., 4., 0.),
        pt(0., 0., 3.),
        pt(4., 0., 3.),
        pt(4., 4., 3.),
        pt(0., 4., 3.),
    ];
    let mut g = graph(
        vec![
            node(
                "partition",
                "tree.partition_points",
                &[
                    ("points", PinValue::Vec3List(points.to_vec())),
                    ("size", PinValue::Int(4)),
                ],
            ),
            node("shift", "tree.shift_points", &[]),
            node("starts", "tree.flatten_points", &[]),
            node("ends", "tree.flatten_points", &[]),
            node(
                "sink",
                "list.beams_between",
                &[
                    ("width", PinValue::Float(0.2)),
                    ("depth", PinValue::Float(0.2)),
                ],
            ),
        ],
        &[
            ("partition", "points", "shift", "points"),
            ("partition", "points", "starts", "points"),
            ("shift", "points", "ends", "points"),
            ("starts", "points", "sink", "starts"),
            ("ends", "points", "sink", "ends"),
        ],
    );
    for offset in [1, -1, 3] {
        g.nodes[1]
            .params
            .insert("offset".into(), PinValue::Int(offset));
        let r = preview(&g);
        assert_eq!(r.bodies.len(), 8);
        for (i, b) in r.bodies.iter().enumerate() {
            let start = points[i];
            let end = points[(i / 4) * 4 + ((i % 4) as i64 + offset).rem_euclid(4) as usize];
            let c = pt(0.1, 0.1, 0.);
            assert_eq!(b.shells[0].kind, ShellKind::Outer);
            assert!(b.placement.world_point(c).unwrap().distance(start) < 1e-9);
            assert!(
                b.placement
                    .world_point(c + Vec3::unit_z() * start.distance(end))
                    .unwrap()
                    .distance(end)
                    < 1e-9
            );
        }
    }
}
#[test]
fn graft_simplify_and_prefix_replace_preserve_empty_paths_and_authored_order() {
    let p = pt(3., 4., 5.);
    let q = pt(8., 2., 1.);
    let r = pt(5., 6., 7.);
    let tree = PinValue::Vec3Tree(vec![
        branch(&[8, 4, 9], &[p, q]),
        branch(&[8, 1, 9], &[]),
        branch(&[8, 6, 9], &[r]),
    ]);
    let g = graph(
        vec![
            node("simple", "tree.simplify_points", &[("points", tree)]),
            node("graft", "tree.graft_points", &[]),
            node(
                "prefix",
                "tree.replace_point_path_prefix",
                &[
                    ("from_prefix", PinValue::String("4".into())),
                    ("to_prefix", PinValue::String("12;3".into())),
                ],
            ),
            node("sink", "tree.sphere", &[("radius", PinValue::Float(0.125))]),
        ],
        &[
            ("simple", "points", "graft", "points"),
            ("graft", "points", "prefix", "points"),
            ("prefix", "points", "sink", "centers"),
        ],
    );
    let result = preview(&g);
    let branches = result.groups[0].branches.as_ref().unwrap();
    assert_eq!(
        branches
            .iter()
            .map(|b| (b.path.clone(), b.count))
            .collect::<Vec<_>>(),
        vec![
            (vec![12, 3, 0], 1),
            (vec![12, 3, 1], 1),
            (vec![1], 0),
            (vec![6, 0], 1)
        ]
    );
    assert_eq!(
        result
            .bodies
            .iter()
            .map(|b| b.placement.frame().origin)
            .collect::<Vec<_>>(),
        vec![p, q, r]
    );
}
#[test]
fn prefix_collision_merges_without_losing_any_items() {
    let p = pt(1., 2., 3.);
    let q = pt(4., 5., 6.);
    let g = graph(
        vec![
            node(
                "prefix",
                "tree.replace_point_path_prefix",
                &[
                    (
                        "points",
                        PinValue::Vec3Tree(vec![branch(&[0, 2], &[p]), branch(&[1, 2], &[q])]),
                    ),
                    ("from_prefix", PinValue::String("0".into())),
                    ("to_prefix", PinValue::String("1".into())),
                ],
            ),
            node("sink", "tree.sphere", &[]),
        ],
        &[("prefix", "points", "sink", "centers")],
    );
    let r = preview(&g);
    assert_eq!(r.bodies.len(), 2);
    let b = r.groups[0].branches.as_ref().unwrap();
    assert_eq!(b.len(), 1);
    assert_eq!(b[0].path, vec![1, 2]);
    assert_eq!(b[0].count, 2);
}
#[test]
fn cross_reference_pairs_cartesian_product_in_a_major_b_minor_order() {
    let a = [pt(1., 0., 0.), pt(4., 0., 0.)];
    let b = [pt(0., 1., 3.), pt(0., 5., 3.), pt(0., 9., 3.)];
    let g = graph(
        vec![
            node(
                "cross",
                "list.cross_reference_points",
                &[
                    ("a", PinValue::Vec3List(a.to_vec())),
                    ("b", PinValue::Vec3List(b.to_vec())),
                ],
            ),
            node(
                "sink",
                "list.beams_between",
                &[
                    ("width", PinValue::Float(0.2)),
                    ("depth", PinValue::Float(0.2)),
                ],
            ),
        ],
        &[
            ("cross", "a", "sink", "starts"),
            ("cross", "b", "sink", "ends"),
        ],
    );
    let r = preview(&g);
    assert_eq!(r.bodies.len(), 6);
    for (i, body) in r.bodies.iter().enumerate() {
        let (start, end) = (a[i / 3], b[i % 3]);
        let c = pt(0.1, 0.1, 0.);
        assert!(body.placement.world_point(c).unwrap().distance(start) < 1e-9);
        assert!(
            body.placement
                .world_point(c + Vec3::unit_z() * start.distance(end))
                .unwrap()
                .distance(end)
                < 1e-9
        );
    }
}
#[test]
fn partial_partition_and_nonwrapped_shift_keep_final_short_branch() {
    let points = (0..5).map(|i| pt(i as f64, 0., 0.)).collect::<Vec<_>>();
    let g = graph(
        vec![
            node(
                "p",
                "tree.partition_points",
                &[
                    ("points", PinValue::Vec3List(points)),
                    ("size", PinValue::Int(3)),
                ],
            ),
            node(
                "s",
                "tree.shift_points",
                &[
                    ("offset", PinValue::Int(-1)),
                    ("wrap", PinValue::Bool(false)),
                ],
            ),
            node("sink", "tree.sphere", &[]),
        ],
        &[
            ("p", "points", "s", "points"),
            ("s", "points", "sink", "centers"),
        ],
    );
    let r = preview(&g);
    assert_eq!(
        r.bodies
            .iter()
            .map(|b| b.placement.frame().origin)
            .collect::<Vec<_>>(),
        vec![pt(0., 0., 0.), pt(1., 0., 0.), pt(3., 0., 0.)]
    );
    assert_eq!(
        r.groups[0]
            .branches
            .as_ref()
            .unwrap()
            .iter()
            .map(|b| b.count)
            .collect::<Vec<_>>(),
        vec![2, 1]
    );
}
