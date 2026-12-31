use tomo_blueprint::{
    evaluate_graph,
    evaluator::brep_v2_bridge::{
        evaluate_exact_bake_pins, evaluate_exact_preview_batch, ExactBakePin, ExactOutputPin,
    },
    BlueprintGraph, NodeInstance, PinValue as Value, Wire,
};
use tomo_geom::Vec3;
use tomo_nurbs::brep::v2::{validate, BodyId};

fn node(id: &str, kind: &str, params: &[(&str, Value)]) -> NodeInstance {
    NodeInstance {
        id: id.into(),
        kind: kind.into(),
        position: [0., 0.],
        params: params
            .iter()
            .map(|(pin, value)| (pin.to_string(), value.clone()))
            .collect(),
        label: None,
    }
}

fn wire(a: &str, from: &str, b: &str, to: &str) -> Wire {
    Wire {
        id: format!("{a}:{from}-{b}:{to}"),
        from_node: a.into(),
        from_pin: from.into(),
        to_node: b.into(),
        to_pin: to.into(),
    }
}

fn cable_graph(load: f64) -> BlueprintGraph {
    let initial = vec![
        Vec3::new(-3., 0., 4.),
        Vec3::new(0., 0., 4.),
        Vec3::new(3., 0., 4.),
    ];
    BlueprintGraph {
        version: "1".into(),
        name: "Tensioned cable".into(),
        description: String::new(),
        nodes: vec![
            node(
                "anchor",
                "physics.anchor",
                &[("indices", Value::FloatList(vec![0., 2.]))],
            ),
            node(
                "springs",
                "physics.spring",
                &[
                    ("a", Value::FloatList(vec![0., 1.])),
                    ("b", Value::FloatList(vec![1., 2.])),
                    ("rest_lengths", Value::FloatList(vec![2.])),
                    ("stiffness", Value::Float(8.)),
                ],
            ),
            node(
                "load",
                "physics.load",
                &[
                    ("indices", Value::FloatList(vec![1.])),
                    ("force", Value::Vec3(Vec3::new(0., 0., load))),
                ],
            ),
            node("merge", "physics.merge_goals", &[]),
            node(
                "solve",
                "physics.solve",
                &[("points", Value::Vec3List(initial))],
            ),
            node("cable", "list.polyline_from_points", &[]),
            node("markers", "solid.sphere", &[("radius", Value::Float(0.2))]),
            node("build", "event.on_build", &[]),
            node("display", "output.curve_preview", &[]),
        ],
        wires: vec![
            wire("anchor", "goals", "merge", "a"),
            wire("springs", "goals", "merge", "b"),
            wire("load", "goals", "merge", "c"),
            wire("merge", "goals", "solve", "goals"),
            wire("solve", "points", "cable", "points"),
            wire("solve", "points", "markers", "center"),
            wire("build", "exec", "display", "exec"),
            wire("cable", "curve", "display", "curve"),
        ],
    }
}

#[test]
fn cable_goal_nodes_produce_a_live_curve_and_matching_native_preview_and_bake() {
    for load in [-1., -2.] {
        let graph = cable_graph(load);
        // Read a normal saved graph back through the same serde contract.
        let graph = serde_json::from_str(&serde_json::to_string(&graph).unwrap()).unwrap();
        let result = evaluate_graph(&graph);
        assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
        assert_eq!(result.curves.len(), 1);
        let p = &result.curves[0].points;
        assert_eq!(p.len(), 3);
        assert_eq!(p[0], Vec3::new(-3., 0., 4.));
        assert_eq!(p[2], Vec3::new(3., 0., 4.));
        assert!(p[1].z < 4. && p[1].z > 3.5);
        let span = p[1].distance(p[0]);
        let vertical_force = 2. * 8. * (span - 2.) * (4. - p[1].z) / span;
        assert!((vertical_force + load).abs() < 1e-6);

        let preview = evaluate_exact_preview_batch(
            &graph,
            &[ExactOutputPin {
                node: "markers".into(),
                port: "geometry".into(),
                body: BodyId("markers".into()),
            }],
        )
        .unwrap();
        assert!(preview.diagnostics.is_empty(), "{:?}", preview.diagnostics);
        assert_eq!(preview.bodies.len(), 3);
        let ids: Vec<_> = preview.bodies.iter().map(|item| item.id.clone()).collect();
        for (body, p) in preview.bodies.iter().zip(p) {
            assert_eq!(body.placement.frame().origin, *p);
            validate::validate(body, 1e-9).unwrap();
        }
        let pins: Vec<_> = ids
            .iter()
            .enumerate()
            .map(|(i, id)| ExactBakePin {
                node: "markers",
                port: "geometry",
                body: id,
                item: Some(i),
            })
            .collect();
        assert_eq!(
            evaluate_exact_bake_pins(&graph, &pins).unwrap(),
            preview.bodies
        );
    }
}

#[test]
fn a_fractional_particle_index_is_reported_without_previewing_an_unconstrained_model() {
    let mut graph = cable_graph(-2.);
    let anchor = graph.nodes.iter_mut().find(|n| n.id == "anchor").unwrap();
    anchor
        .params
        .insert("indices".into(), Value::FloatList(vec![0., 1.5]));
    let ordinary = evaluate_graph(&graph);
    assert!(
        ordinary
            .diagnostics
            .iter()
            .any(|d| d.node_id.as_deref() == Some("anchor")
                && d.severity == "error"
                && d.message.contains("integer")),
        "{:?}",
        ordinary.diagnostics
    );
    assert!(ordinary.curves.is_empty());
    let preview = evaluate_exact_preview_batch(
        &graph,
        &[ExactOutputPin {
            node: "markers".into(),
            port: "geometry".into(),
            body: BodyId("markers".into()),
        }],
    )
    .unwrap();
    assert!(preview.bodies.is_empty());
    assert!(preview.diagnostics[0].message.contains("integer"));
}

#[test]
fn sphere_contacts_and_plane_goals_drive_real_native_marker_preview() {
    let graph = BlueprintGraph {
        version: "1".into(),
        name: "Clearance study".into(),
        description: String::new(),
        nodes: vec![
            node(
                "anchor",
                "physics.anchor",
                &[("indices", Value::FloatList(vec![0.]))],
            ),
            node(
                "contact",
                "physics.sphere_collision",
                &[
                    ("indices", Value::FloatList(vec![0., 1.])),
                    ("radii", Value::FloatList(vec![0.6])),
                    ("stiffness", Value::Float(4.)),
                ],
            ),
            node(
                "plane",
                "physics.on_plane",
                &[
                    ("indices", Value::FloatList(vec![1.])),
                    ("plane", Value::Plane(tomo_geom::Plane::xy())),
                    ("stiffness", Value::Float(4.)),
                ],
            ),
            node("merge", "physics.merge_goals", &[]),
            node(
                "solve",
                "physics.solve",
                &[(
                    "points",
                    Value::Vec3List(vec![Vec3::zero(), Vec3::new(0.8, 0., 0.3)]),
                )],
            ),
            node("markers", "solid.sphere", &[("radius", Value::Float(0.2))]),
        ],
        wires: vec![
            wire("anchor", "goals", "merge", "a"),
            wire("contact", "goals", "merge", "b"),
            wire("plane", "goals", "merge", "c"),
            wire("merge", "goals", "solve", "goals"),
            wire("solve", "points", "markers", "center"),
        ],
    };
    let p = evaluate_exact_preview_batch(
        &graph,
        &[ExactOutputPin {
            node: "markers".into(),
            port: "geometry".into(),
            body: BodyId("markers".into()),
        }],
    )
    .unwrap();
    assert!(p.diagnostics.is_empty(), "{:?}", p.diagnostics);
    assert_eq!(p.bodies.len(), 2);
    assert_eq!(p.bodies[0].placement.frame().origin, Vec3::zero());
    let moving = p.bodies[1].placement.frame().origin;
    assert!(
        moving.z.abs() < 1e-6 && moving.x >= 1.2 - 1e-6,
        "{moving:?}"
    );
}

#[test]
fn clamp_and_equalize_drive_native_markers_from_batch_length_goals() {
    let graph = BlueprintGraph {
        version: "1".into(),
        name: "Adjustable cable spacing".into(),
        description: String::new(),
        nodes: vec![
            node(
                "anchor",
                "physics.anchor",
                &[("indices", Value::FloatList(vec![0., 2.]))],
            ),
            node(
                "clamp",
                "physics.clamp_length",
                &[
                    ("a", Value::FloatList(vec![0., 1.])),
                    ("b", Value::FloatList(vec![1., 2.])),
                    ("max_lengths", Value::FloatList(vec![2.])),
                    ("stiffness", Value::Float(2.)),
                ],
            ),
            node(
                "equal",
                "physics.equalize_lengths",
                &[
                    ("a", Value::FloatList(vec![0., 1.])),
                    ("b", Value::FloatList(vec![1., 2.])),
                    ("stiffness", Value::Float(3.)),
                ],
            ),
            node("merge", "physics.merge_goals", &[]),
            node(
                "solve",
                "physics.solve",
                &[(
                    "points",
                    Value::Vec3List(vec![
                        Vec3::zero(),
                        Vec3::new(1., 0., 0.),
                        Vec3::new(4., 0., 0.),
                    ]),
                )],
            ),
            node("markers", "solid.sphere", &[("radius", Value::Float(0.2))]),
        ],
        wires: vec![
            wire("anchor", "goals", "merge", "a"),
            wire("clamp", "goals", "merge", "b"),
            wire("equal", "goals", "merge", "c"),
            wire("merge", "goals", "solve", "goals"),
            wire("solve", "points", "markers", "center"),
        ],
    };
    let result = evaluate_exact_preview_batch(
        &graph,
        &[ExactOutputPin {
            node: "markers".into(),
            port: "geometry".into(),
            body: BodyId("markers".into()),
        }],
    )
    .unwrap();
    assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
    assert_eq!(result.bodies.len(), 3);
    let centers: Vec<_> = result
        .bodies
        .iter()
        .map(|b| b.placement.frame().origin)
        .collect();
    assert_eq!(centers[0], Vec3::zero());
    assert_eq!(centers[2], Vec3::new(4., 0., 0.));
    assert!(centers[1].distance(Vec3::new(2., 0., 0.)) < 1e-6);
}
