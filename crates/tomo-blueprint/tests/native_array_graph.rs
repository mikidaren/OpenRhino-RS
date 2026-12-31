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

// Native ArrayBatch assigns fresh body-qualified topology IDs to copied
// members. Compare the complete analytic carrier and trim values and their
// incidence after canonicalizing by the respective native table order.
fn assert_same_translated_geometry(
    a: &tomo_nurbs::brep::v2::BrepBodyV2,
    b: &tomo_nurbs::brep::v2::BrepBodyV2,
) {
    use tomo_nurbs::brep::v2::validate::validate;
    validate(a, 1e-9).unwrap();
    validate(b, 1e-9).unwrap();
    assert_eq!(a.placement, b.placement);
    let mut a = a.clone();
    a.id = b.id.clone();
    fn map_ids<I: Ord + Clone>(
        a: impl Iterator<Item = I>,
        b: impl Iterator<Item = I>,
    ) -> std::collections::BTreeMap<I, I> {
        a.zip(b).collect()
    }
    assert_eq!(
        (
            a.shells.len(),
            a.faces.len(),
            a.loops.len(),
            a.coedges.len(),
            a.edges.len(),
            a.vertices.len()
        ),
        (
            b.shells.len(),
            b.faces.len(),
            b.loops.len(),
            b.coedges.len(),
            b.edges.len(),
            b.vertices.len()
        )
    );
    let shells = map_ids(
        a.shells.iter().map(|r| r.id.clone()),
        b.shells.iter().map(|r| r.id.clone()),
    );
    let faces = map_ids(
        a.faces.iter().map(|r| r.id.clone()),
        b.faces.iter().map(|r| r.id.clone()),
    );
    let loops = map_ids(
        a.loops.iter().map(|r| r.id.clone()),
        b.loops.iter().map(|r| r.id.clone()),
    );
    let uses = map_ids(
        a.coedges.iter().map(|r| r.id.clone()),
        b.coedges.iter().map(|r| r.id.clone()),
    );
    let edges = map_ids(
        a.edges.iter().map(|r| r.id.clone()),
        b.edges.iter().map(|r| r.id.clone()),
    );
    let vertices = map_ids(
        a.vertices.iter().map(|r| r.id.clone()),
        b.vertices.iter().map(|r| r.id.clone()),
    );
    for r in &mut a.shells {
        r.id = shells[&r.id].clone();
        for f in &mut r.faces {
            *f = faces[f].clone();
        }
    }
    for r in &mut a.faces {
        r.id = faces[&r.id].clone();
        if let Some(l) = &mut r.outer_loop {
            *l = loops[l].clone();
        }
        for l in &mut r.inner_loops {
            *l = loops[l].clone();
        }
    }
    for r in &mut a.loops {
        r.id = loops[&r.id].clone();
        for c in &mut r.coedges {
            *c = uses[c].clone();
        }
    }
    for r in &mut a.coedges {
        r.id = uses[&r.id].clone();
        r.edge = edges[&r.edge].clone();
        if let Some(c) = &mut r.twin {
            *c = uses[c].clone();
        }
    }
    for r in &mut a.edges {
        r.id = edges[&r.id].clone();
        r.start = vertices[&r.start].clone();
        r.end = vertices[&r.end].clone();
    }
    for r in &mut a.vertices {
        r.id = vertices[&r.id].clone();
    }
    assert_eq!(
        &a, b,
        "native geometry and all owned incidence must remain unchanged"
    );
}

#[test]
fn decimal_seating_grid_preserves_authored_spacing_and_native_body_placement() {
    // Actual parameter-driven concourse seating module: 6×3 independent solids,
    // from a single prototype, with ordinary non-dyadic architectural spacing.
    let center = Vec3::new(-76. * 0.29, 54. * 0.25, 0.55);
    let step_x = Vec3::new(76. * 0.092, 0., 0.);
    let step_y = Vec3::new(0., 2.5, 2.5 * 0.44);
    let graph = g(
        vec![
            n(
                "source",
                "solid.box",
                &[
                    ("center", PinValue::Vec3(center)),
                    ("width", PinValue::Float(76. * 0.092 * 0.96)),
                    ("depth", PinValue::Float(2.5 * 0.92)),
                    ("height", PinValue::Float(1.1)),
                ],
            ),
            n(
                "array",
                "transform.rectangular_array",
                &[
                    ("count_x", PinValue::Int(6)),
                    ("count_y", PinValue::Int(3)),
                    ("step_x", PinValue::Vec3(step_x)),
                    ("step_y", PinValue::Vec3(step_y)),
                ],
            ),
        ],
        &[("source", "geometry", "array", "geometry")],
    );
    let original = tomo_blueprint::evaluator::brep_v2_bridge::evaluate_exact_node(
        &graph,
        "source",
        BodyId("prototype".into()),
    )
    .unwrap();
    let positions = (0..3)
        .flat_map(|j| (0..6).map(move |i| step_x * i as f64 + step_y * j as f64))
        .collect::<Vec<_>>();
    // Native explicit moves from the source must be admitted independently.
    let expected = positions
        .iter()
        .map(|&delta| original.moved_in_world(delta).unwrap())
        .collect::<Vec<_>>();
    for (j, b) in expected.iter().enumerate() {
        assert!((measure(b).unwrap().centroid - center - positions[j]).length() < 1e-9);
    }
    let result = preview(&graph, "array");
    assert_eq!(result.len(), 18);
    for (expected, actual) in expected.iter().zip(&result) {
        assert_same_translated_geometry(expected, actual);
    }
    assert_ne!(result[0].faces[0].id, result[1].faces[0].id);
    let ids = (0..18)
        .map(|i| BodyId(format!("seat:{i}")))
        .collect::<Vec<_>>();
    let pins = ids
        .iter()
        .enumerate()
        .map(|(i, b)| ExactBakePin {
            node: "array",
            port: "geometry",
            body: b,
            item: Some(i),
        })
        .collect::<Vec<_>>();
    let baked = evaluate_exact_bake_pins(&graph, &pins).unwrap();
    let mut doc = KernelSessionV2::new("seats").unwrap();
    doc.import_bodies_atomic_at(0, baked.clone()).unwrap();
    let mut cold =
        KernelSessionV2::import_checkpoint_json("cold", &doc.export_checkpoint_json().unwrap())
            .unwrap();
    for b in &baked {
        assert_eq!(cold.body(&EntityIdV2::from(&b.id)).unwrap(), b);
    }
    cold.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(cold.entities().count(), 0);
    cold.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(cold.entities().count(), 18);
}

#[test]
fn rotated_decimal_grid_copies_an_ordered_two_member_group_without_rebuilding_geometry() {
    let (sin, cos) = 30_f64.to_radians().sin_cos();
    let x = Vec3::new(cos, sin, 0.) * 2.37;
    let y = Vec3::new(-sin, cos, 0.42) * 1.19;
    let graph = g(
        vec![
            n(
                "box",
                "solid.box",
                &[("center", PinValue::Vec3(Vec3::new(0.15, 0.23, 0.75)))],
            ),
            n(
                "rot",
                "transform.rotate_z",
                &[("angle_deg", PinValue::Float(30.))],
            ),
            n(
                "members",
                "list.copy_to_points",
                &[(
                    "points",
                    PinValue::Vec3List(vec![Vec3::zero(), Vec3::new(0., 0., 3.2)]),
                )],
            ),
            n(
                "array",
                "transform.rectangular_array",
                &[
                    ("count_x", PinValue::Int(4)),
                    ("count_y", PinValue::Int(3)),
                    ("step_x", PinValue::Vec3(x)),
                    ("step_y", PinValue::Vec3(y)),
                ],
            ),
        ],
        &[
            ("box", "geometry", "rot", "geometry"),
            ("rot", "geometry", "members", "geometry"),
            ("members", "geometry", "array", "geometry"),
        ],
    );
    let source = preview(&graph, "members");
    assert_eq!(source.len(), 2);
    let result = preview(&graph, "array");
    assert_eq!(result.len(), 24);
    for (j, b) in result.iter().enumerate() {
        let station = j / 2;
        let shift = x * (station % 4) as f64 + y * (station / 4) as f64;
        let expected = source[j % 2].moved_in_world(shift).unwrap();
        assert_same_translated_geometry(&expected, b);
        assert!((center(b) - center(&source[j % 2]) - shift).length() < 1e-9);
    }
}
