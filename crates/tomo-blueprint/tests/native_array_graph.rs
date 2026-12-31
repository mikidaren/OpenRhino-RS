use tomo_blueprint::{
    evaluator::brep_v2_bridge::{
        evaluate_exact_bake_pins, evaluate_exact_preview_batch, ExactBakePin, ExactOutputPin,
    },
    BlueprintGraph, NodeInstance, PinValue, Wire,
};
use tomo_geom::Vec3;
use tomo_nurbs::brep::v2::{
    command::{EntityIdV2, KernelCommandV2},
    measure::measure,
    session::KernelSessionV2,
    BodyId, ShellKind,
};
fn n(id: &str, kind: &str, p: &[(&str, PinValue)]) -> NodeInstance {
    NodeInstance {
        id: id.into(),
        kind: kind.into(),
        position: [0.; 2],
        params: p.iter().map(|(k, v)| ((*k).into(), v.clone())).collect(),
        label: None,
    }
}
fn g(nodes: Vec<NodeInstance>, links: &[(&str, &str, &str, &str)]) -> BlueprintGraph {
    BlueprintGraph {
        version: "1".into(),
        name: "array-fixture".into(),
        description: String::new(),
        nodes,
        wires: links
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
fn preview(graph: &BlueprintGraph, node: &str) -> Vec<tomo_nurbs::brep::v2::BrepBodyV2> {
    let p = evaluate_exact_preview_batch(
        graph,
        &[ExactOutputPin {
            node: node.into(),
            port: "geometry".into(),
            body: BodyId("preview".into()),
        }],
    )
    .unwrap();
    assert!(p.diagnostics.is_empty(), "{:?}", p.diagnostics);
    assert_eq!(p.groups.len(), 1);
    assert_eq!(p.groups[0].members.len(), p.bodies.len());
    p.bodies
}
fn center(b: &tomo_nurbs::brep::v2::BrepBodyV2) -> Vec3 {
    measure(b).unwrap().centroid
}
#[test]
fn array_group_linear_then_copy_to_points_preserves_every_ordered_leaf() {
    let v = PinValue::Vec3;
    let i = PinValue::Int;
    let points = vec![Vec3::new(0., 0., 0.), Vec3::new(1., 2., 3.)];
    let graph = g(
        vec![
            n(
                "spheres",
                "solid.sphere",
                &[
                    ("center", PinValue::Vec3List(points.clone())),
                    ("radius", PinValue::Float(0.2)),
                ],
            ),
            n(
                "line",
                "transform.linear_array",
                &[("count", i(3)), ("step", v(Vec3::new(4.2, 0.15, 0.23)))],
            ),
            n(
                "copies",
                "list.copy_to_points",
                &[(
                    "points",
                    PinValue::Vec3List(vec![Vec3::zero(), Vec3::new(0., 5., 0.)]),
                )],
            ),
        ],
        &[
            ("spheres", "geometry", "line", "geometry"),
            ("line", "geometry", "copies", "geometry"),
        ],
    );
    let bodies = preview(&graph, "copies");
    assert_eq!(bodies.len(), 12);
    let expected: Vec<_> = (0..2)
        .flat_map(|j| {
            let points = points.clone();
            (0..3).flat_map(move |k| {
                let points = points.clone();
                points.into_iter().map(move |p| {
                    p + Vec3::new(4.2, 0.15, 0.23) * k as f64 + Vec3::new(0., 5., 0.) * j as f64
                })
            })
        })
        .collect();
    for (b, p) in bodies.iter().zip(expected) {
        assert!(center(b).distance(p) < 1e-8);
    }
    let ids: Vec<_> = (0..bodies.len())
        .map(|i| BodyId(format!("bake:{i}")))
        .collect();
    let pins: Vec<_> = ids
        .iter()
        .enumerate()
        .map(|(i, b)| ExactBakePin {
            node: "copies",
            port: "geometry",
            body: b,
            item: Some(i),
        })
        .collect();
    let out = evaluate_exact_bake_pins(&graph, &pins).unwrap();
    let mut doc = KernelSessionV2::new("array").unwrap();
    doc.import_bodies_atomic_at(0, out.clone()).unwrap();
    let mut doc =
        KernelSessionV2::import_checkpoint_json("cold", &doc.export_checkpoint_json().unwrap())
            .unwrap();
    for b in out {
        assert_eq!(doc.body(&EntityIdV2::from(&b.id)).unwrap(), &b);
    }
    doc.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(doc.entities().count(), 0);
    doc.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(doc.entities().count(), 12);
}
#[test]
fn polar_full_and_partial_preserve_original_station_and_true_axis() {
    let p = Vec3::new(3., 0., 0.);
    let axis = Vec3::new(0., 1., 1.);
    let mut graph = g(
        vec![
            n("source", "solid.sphere", &[("center", PinValue::Vec3(p))]),
            n(
                "array",
                "transform.polar_array",
                &[
                    ("count", PinValue::Int(4)),
                    ("axis", PinValue::Vec3(axis)),
                    ("total_angle_deg", PinValue::Float(120.)),
                ],
            ),
        ],
        &[("source", "geometry", "array", "geometry")],
    );
    for angle in [120., 360., -120.] {
        graph.nodes[1]
            .params
            .insert("total_angle_deg".into(), PinValue::Float(angle));
        let bodies = preview(&graph, "array");
        assert_eq!(bodies.len(), 4);
        let step = angle / if angle.abs() >= 360. { 4. } else { 3. };
        for (j, b) in bodies.iter().enumerate() {
            let expected = p.rotate_axis(axis, (step * j as f64).to_radians());
            assert!(center(b).distance(expected) < 1e-8, "station {j}");
        }
    }
}
#[test]
fn rectangular_array_and_group_offset_preserve_x_fastest() {
    let i = PinValue::Int;
    let graph = g(
        vec![
            n("source", "solid.box", &[]),
            n(
                "array",
                "transform.rectangular_array",
                &[("count_x", i(2)), ("count_y", i(3)), ("count_z", i(2))],
            ),
            n(
                "offset",
                "solid.offset",
                &[("signed_distance", PinValue::Float(0.25))],
            ),
        ],
        &[
            ("source", "geometry", "array", "geometry"),
            ("array", "geometry", "offset", "geometry"),
        ],
    );
    let bodies = preview(&graph, "offset");
    assert_eq!(bodies.len(), 12);
    for (j, b) in bodies.iter().enumerate() {
        let expected = Vec3::new(
            (j % 2) as f64 * 3.,
            ((j / 2) % 3) as f64 * 3.,
            (j / 6) as f64 * 3.,
        );
        let props = measure(b).unwrap();
        assert!(props.centroid.distance(expected) < 1e-9);
        assert!((props.volume - 2.5_f64.powi(3)).abs() < 1e-8);
    }
}
#[test]
fn grouped_shell_and_cap_use_real_closed_geometry() {
    let mut graph = g(
        vec![
            n("source", "solid.box", &[]),
            n(
                "array",
                "transform.linear_array",
                &[("count", PinValue::Int(2))],
            ),
            n(
                "shell",
                "solid.shell",
                &[("thickness", PinValue::Float(0.25))],
            ),
        ],
        &[
            ("source", "geometry", "array", "geometry"),
            ("array", "geometry", "shell", "geometry"),
        ],
    );
    let shells = preview(&graph, "shell");
    assert_eq!(shells.len(), 2);
    for s in shells {
        assert_eq!(s.shells.len(), 2);
        assert!((measure(&s).unwrap().volume - (8. - 1.5_f64.powi(3))).abs() < 1e-9);
    }
    graph = g(
        vec![
            n(
                "profile",
                "curve.rectangle",
                &[
                    ("width", PinValue::Float(2.)),
                    ("depth", PinValue::Float(3.)),
                ],
            ),
            n(
                "open",
                "solid.extrude",
                &[
                    ("direction", PinValue::Vec3(Vec3::new(0., 0., 2.))),
                    ("cap", PinValue::Bool(false)),
                ],
            ),
            n(
                "array",
                "transform.linear_array",
                &[("count", PinValue::Int(2))],
            ),
            n("cap", "solid.cap_holes", &[]),
        ],
        &[
            ("profile", "curve", "open", "curve"),
            ("open", "geometry", "array", "geometry"),
            ("array", "geometry", "cap", "geometry"),
        ],
    );
    for b in preview(&graph, "cap") {
        assert!(b.shells.iter().all(|s| s.kind != ShellKind::Open));
        assert!((measure(&b).unwrap().volume - 12.).abs() < 1e-9);
    }
}

#[test]
fn zero_and_signed_offset_and_one_station_are_not_special_mesh_cases() {
    let mut graph = g(
        vec![
            n("source", "solid.box", &[]),
            n(
                "array",
                "transform.linear_array",
                &[
                    ("count", PinValue::Int(1)),
                    ("step", PinValue::Vec3(Vec3::zero())),
                ],
            ),
            n("offset", "solid.offset", &[]),
        ],
        &[
            ("source", "geometry", "array", "geometry"),
            ("array", "geometry", "offset", "geometry"),
        ],
    );
    for (d, expected) in [(0.25, 2.5_f64.powi(3)), (0.0, 8.), (-0.25, 1.5_f64.powi(3))] {
        graph.nodes[2]
            .params
            .insert("signed_distance".into(), PinValue::Float(d));
        let bodies = preview(&graph, "offset");
        assert_eq!(bodies.len(), 1);
        assert!((measure(&bodies[0]).unwrap().volume - expected).abs() < 1e-9);
    }
}
