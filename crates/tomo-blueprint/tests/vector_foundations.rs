use tomo_blueprint::{
    evaluate_graph,
    evaluator::brep_v2_bridge::{
        evaluate_exact_node, evaluate_exact_preview_batch, ExactOutputPin,
    },
    BlueprintGraph, NodeInstance, PinValue, TreeBranch, Wire,
};
use tomo_geom::Vec3;
use tomo_nurbs::brep::v2::{BodyId, BrepBodyV2, Surface3D};

fn graph(nodes: Vec<NodeInstance>, wires: Vec<Wire>) -> BlueprintGraph {
    BlueprintGraph {
        version: "1".into(),
        name: "Vector foundations".into(),
        description: String::new(),
        nodes,
        wires,
    }
}

fn node(id: &str, kind: &str, params: &[(&str, PinValue)]) -> NodeInstance {
    NodeInstance {
        id: id.into(),
        kind: kind.into(),
        position: [0.; 2],
        params: params
            .iter()
            .map(|(k, v)| ((*k).into(), v.clone()))
            .collect(),
        label: None,
    }
}

fn wire(from: &str, output: &str, to: &str, input: &str) -> Wire {
    Wire {
        id: format!("{from}.{output}-{to}.{input}"),
        from_node: from.into(),
        from_pin: output.into(),
        to_node: to.into(),
        to_pin: input.into(),
    }
}

fn v(x: f64, y: f64, z: f64) -> PinValue {
    PinValue::Vec3(Vec3::new(x, y, z))
}

fn radius(body: &BrepBodyV2) -> f64 {
    match &body.faces[0].surface {
        Surface3D::Sphere { radius, .. } => *radius,
        _ => panic!("expected a real exact sphere"),
    }
}

fn vector_near(actual: Vec3, expected: Vec3) {
    assert!(
        actual.distance(expected) < 1e-11,
        "{actual:?} != {expected:?}"
    );
}

#[test]
fn signed_unit_vectors_and_arbitrary_axis_rotate_drive_live_native_geometry() {
    let mut g = graph(
        vec![
            node(
                "factor",
                "input.float_slider",
                &[("value", PinValue::Float(-3.))],
            ),
            node("unit_x", "vector.unit_x", &[]),
            node(
                "unit_y",
                "vector.unit_y",
                &[("factor", PinValue::Float(2.))],
            ),
            node("unit_z", "vector.unit_z", &[]),
            node("add", "vector.add", &[]),
            node("sub", "vector.subtract", &[]),
            node(
                "rotate",
                "vector.rotate",
                &[("axis", v(0., 1., 1.)), ("angle_deg", PinValue::Float(90.))],
            ),
            node(
                "sphere",
                "solid.sphere",
                &[("radius", PinValue::Float(0.25))],
            ),
        ],
        vec![
            wire("factor", "value", "unit_x", "factor"),
            wire("unit_x", "vec", "add", "a"),
            wire("unit_y", "vec", "add", "b"),
            wire("add", "vec", "sub", "a"),
            wire("unit_z", "vec", "sub", "b"),
            wire("sub", "vec", "rotate", "vec"),
            wire("rotate", "vec", "sphere", "center"),
        ],
    );
    let center = |g: &BlueprintGraph| {
        evaluate_exact_node(g, "sphere", BodyId("axis-vector".into()))
            .unwrap()
            .placement
            .frame()
            .origin
    };
    let root_half = std::f64::consts::FRAC_1_SQRT_2;
    vector_near(
        center(&g),
        Vec3::new(-3. * root_half, 0.5 - 3. * root_half, 0.5 + 3. * root_half),
    );
    g.nodes[0]
        .params
        .insert("value".into(), PinValue::Float(2.));
    vector_near(
        center(&g),
        Vec3::new(-3. * root_half, 0.5 + 2. * root_half, 0.5 - 2. * root_half),
    );
}

#[test]
fn between_dot_cross_angle_and_signed_amplitude_follow_vector_math() {
    let mut g = graph(
        vec![
            node(
                "between",
                "vector.between_points",
                &[("start", v(1., 1., 1.)), ("end", v(4., 5., 1.))],
            ),
            node("unit", "vector.unitize", &[]),
            node(
                "amplitude",
                "vector.amplitude",
                &[("length", PinValue::Float(-10.))],
            ),
            node("cross", "vector.cross", &[("b", v(1., 0., 0.))]),
            node("dot", "vector.dot", &[("b", v(0., 0., 2.))]),
            node("len", "vector.length", &[]),
            node("angle", "vector.angle", &[("b", v(0., 0., 1.))]),
            node("sphere", "solid.sphere", &[]),
        ],
        vec![
            wire("between", "vec", "unit", "vec"),
            wire("unit", "vec", "amplitude", "vec"),
            wire("amplitude", "vec", "cross", "a"),
            wire("cross", "vec", "dot", "a"),
            wire("cross", "vec", "len", "vec"),
            wire("cross", "vec", "angle", "a"),
            wire("amplitude", "vec", "sphere", "center"),
            wire("dot", "dot", "sphere", "radius"),
        ],
    );
    let body =
        |g: &BlueprintGraph| evaluate_exact_node(g, "sphere", BodyId("dot-vector".into())).unwrap();
    vector_near(body(&g).placement.frame().origin, Vec3::new(-6., -8., 0.));
    assert!((radius(&body(&g)) - 16.).abs() < 1e-11);
    g.wires.pop();
    g.wires.push(wire("len", "length", "sphere", "radius"));
    assert!((radius(&body(&g)) - 8.).abs() < 1e-11);
    g.wires.pop();
    g.wires.push(wire("between", "length", "sphere", "radius"));
    assert_eq!(radius(&body(&g)), 5.);
    // A right angle remains a positive real dimension (in radians).
    g.nodes[6].params.insert("b".into(), v(0., 1., 0.));
    g.wires.pop();
    g.wires.push(wire("angle", "angle_rad", "sphere", "radius"));
    assert!((radius(&body(&g)) - std::f64::consts::FRAC_PI_2).abs() < 1e-12);
}

#[test]
fn inclined_plane_projection_preserves_local_axes_and_preview_location() {
    let g = graph(
        vec![
            node(
                "plane",
                "plane.construct",
                &[
                    ("origin", v(1., 2., 3.)),
                    ("x_axis", v(1., 1., 0.)),
                    ("y_axis", v(0., 1., 1.)),
                ],
            ),
            node("parts", "plane.deconstruct", &[]),
            node("target", "vector.add", &[("a", v(1., 2., 3.))]),
            node(
                "closest",
                "plane.closest_point",
                &[("point", v(2., 3., 1.))],
            ),
            node(
                "sphere",
                "solid.sphere",
                &[("radius", PinValue::Float(0.75))],
            ),
        ],
        vec![
            wire("plane", "plane", "parts", "plane"),
            wire("parts", "normal", "target", "b"),
            wire("plane", "plane", "closest", "plane"),
            wire("closest", "point", "sphere", "center"),
            wire("closest", "u", "sphere", "radius"),
        ],
    );
    let body = evaluate_exact_node(&g, "sphere", BodyId("inclined-projection".into())).unwrap();
    vector_near(
        body.placement.frame().origin,
        Vec3::new(8. / 3., 7. / 3., 5. / 3.),
    );
    assert!((radius(&body) - 2.0_f64.sqrt()).abs() < 1e-11);
    let mut decompose = g.clone();
    decompose.wires.retain(|w| w.to_node != "sphere");
    decompose
        .wires
        .push(wire("target", "vec", "sphere", "center"));
    let body = evaluate_exact_node(&decompose, "sphere", BodyId("inclined-normal".into())).unwrap();
    let norm = 1. / 3.0_f64.sqrt();
    vector_near(
        body.placement.frame().origin,
        Vec3::new(1. + norm, 2. - norm, 3. + norm),
    );
}

#[test]
fn vector_list_lacing_repeats_last_value_and_keeps_order_in_measurement() {
    let g = graph(
        vec![
            node(
                "vectors",
                "list.vectors_between_points",
                &[
                    (
                        "starts",
                        PinValue::Vec3List(vec![Vec3::zero(), Vec3::new(1., 2., 1.)]),
                    ),
                    (
                        "ends",
                        PinValue::Vec3List(vec![
                            Vec3::new(3., 4., 0.),
                            Vec3::new(1., 2., 4.),
                            Vec3::new(1., 2., 13.),
                        ]),
                    ),
                ],
            ),
            node("lengths", "list.vector_lengths", &[]),
            node("pick", "list.get_float", &[("index", PinValue::Int(2))]),
            node("sphere", "solid.sphere", &[]),
        ],
        vec![
            wire("vectors", "vectors", "lengths", "vectors"),
            wire("lengths", "lengths", "pick", "values"),
            wire("pick", "value", "sphere", "radius"),
        ],
    );
    for (index, expected) in [5., 3., 12.].into_iter().enumerate() {
        let mut g = g.clone();
        g.nodes[2]
            .params
            .insert("index".into(), PinValue::Int(index as i64));
        let sphere = evaluate_exact_node(&g, "sphere", BodyId("scheduled-radius".into())).unwrap();
        assert_eq!(radius(&sphere), expected);
    }
}

#[test]
fn measured_vector_tree_preserves_paths_empty_branches_and_exact_geometry() {
    let vectors = PinValue::Vec3Tree(vec![
        TreeBranch {
            path: vec![2, 9],
            items: vec![Vec3::new(3., 4., 0.), Vec3::new(0., 0., 2.)],
        },
        TreeBranch {
            path: vec![4, 1],
            items: vec![],
        },
    ]);
    let ys = PinValue::FloatTree(vec![
        TreeBranch {
            path: vec![2, 9],
            items: vec![7.],
        },
        TreeBranch {
            path: vec![4, 1],
            items: vec![11.],
        },
    ]);
    let g = graph(
        vec![
            node("lengths", "tree.vector_lengths", &[("vectors", vectors)]),
            node(
                "centers",
                "tree.make_vec3",
                &[("ys", ys), ("z", PinValue::Float(1.))],
            ),
            node(
                "spheres",
                "tree.sphere",
                &[("radius", PinValue::Float(0.25))],
            ),
        ],
        vec![
            wire("lengths", "lengths", "centers", "xs"),
            wire("centers", "points", "spheres", "centers"),
        ],
    );
    let result = evaluate_exact_preview_batch(
        &g,
        &[ExactOutputPin {
            node: "spheres".into(),
            port: "geometry".into(),
            body: BodyId("vector-tree".into()),
        }],
    )
    .unwrap();
    assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
    assert_eq!(
        result
            .bodies
            .iter()
            .map(|b| b.placement.frame().origin)
            .collect::<Vec<_>>(),
        vec![Vec3::new(5., 7., 1.), Vec3::new(2., 7., 1.)]
    );
    let branches = result.groups[0].branches.as_ref().unwrap();
    assert_eq!(
        branches
            .iter()
            .map(|b| b.path.as_slice())
            .collect::<Vec<_>>(),
        vec![&[2, 9][..], &[4, 1][..]]
    );
}

#[test]
fn ordinary_vector_direction_can_be_previewed_as_a_curve() {
    let g = graph(
        vec![
            node("begin", "event.on_build", &[]),
            node(
                "direction",
                "vector.between_points",
                &[("start", v(2., 3., 0.)), ("end", v(2., 3., 5.))],
            ),
            node("tip", "vector.add", &[("a", v(3., 4., 5.))]),
            node("shaft", "curve.line", &[("start", v(3., 4., 5.))]),
            node("preview", "output.curve_preview", &[]),
        ],
        vec![
            wire("begin", "exec", "preview", "exec"),
            wire("direction", "vec", "tip", "b"),
            wire("tip", "vec", "shaft", "end"),
            wire("shaft", "curve", "preview", "curve"),
        ],
    );
    let result = evaluate_graph(&g);
    assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
    assert_eq!(
        result.curves[0].points,
        vec![Vec3::new(3., 4., 5.), Vec3::new(3., 4., 10.)]
    );
}

#[test]
fn zero_direction_cannot_supply_a_synthetic_native_point() {
    let g = graph(
        vec![
            node("unit", "vector.unitize", &[("vec", v(0., 0., 0.))]),
            node("sphere", "solid.sphere", &[]),
        ],
        vec![wire("unit", "vec", "sphere", "center")],
    );
    let error = evaluate_exact_node(&g, "sphere", BodyId("not-a-point".into())).unwrap_err();
    assert!(
        error.to_string().contains("vector must be nonzero"),
        "{error}"
    );
}

fn design_stations(count: i64, radial: f64) -> BlueprintGraph {
    graph(
        vec![
            node(
                "count",
                "input.int_slider",
                &[("value", PinValue::Int(count))],
            ),
            node(
                "turn",
                "math.div",
                &[("a", PinValue::Float(2. * std::f64::consts::TAU))],
            ),
            node("segments", "math.mul", &[("b", PinValue::Float(1.))]),
            node(
                "station",
                "list.series",
                &[("start", PinValue::Float(std::f64::consts::FRAC_PI_2))],
            ),
            node(
                "x_angle",
                "list.eval_expr",
                &[("expr", PinValue::String("cos(t)".into()))],
            ),
            node(
                "y_angle",
                "list.eval_expr",
                &[("expr", PinValue::String("sin(t)".into()))],
            ),
            node(
                "z_band",
                "list.eval_expr",
                &[("expr", PinValue::String("floor(t/(2*pi)+0.0000001)".into()))],
            ),
            node(
                "radial",
                "input.float_slider",
                &[("value", PinValue::Float(radial))],
            ),
            node(
                "radial_extent",
                "list.remap",
                &[
                    ("in_min", PinValue::Float(-1.)),
                    ("out_min", PinValue::Float(-radial)),
                ],
            ),
            node("points", "list.make_vec3", &[]),
            node(
                "spheres",
                "solid.sphere",
                &[("radius", PinValue::Float(0.125))],
            ),
        ],
        vec![
            wire("count", "value", "turn", "b"),
            wire("count", "value", "segments", "a"),
            wire("segments", "result", "station", "count"),
            wire("turn", "result", "station", "step"),
            wire("station", "values", "x_angle", "values"),
            wire("station", "values", "y_angle", "values"),
            wire("station", "values", "z_band", "values"),
            wire("x_angle", "values", "radial_extent", "values"),
            wire("radial", "value", "radial_extent", "out_max"),
            wire("radial_extent", "values", "points", "xs"),
            wire("y_angle", "values", "points", "ys"),
            wire("z_band", "values", "points", "zs"),
            wire("points", "points", "spheres", "center"),
        ],
    )
}

#[test]
fn trig_floor_remap_and_point_list_drive_live_native_station_preview() {
    for (count, radial) in [(8, 46.125), (12, 60.5)] {
        let g = design_stations(count, radial);
        let preview = evaluate_exact_preview_batch(
            &g,
            &[ExactOutputPin {
                node: "spheres".into(),
                port: "geometry".into(),
                body: BodyId("editable-stations".into()),
            }],
        )
        .unwrap();
        assert!(preview.diagnostics.is_empty(), "{:?}", preview.diagnostics);
        assert_eq!(preview.bodies.len(), count as usize);
        for (i, body) in preview.bodies.iter().enumerate() {
            let t = std::f64::consts::FRAC_PI_2
                + (2. * std::f64::consts::TAU / count as f64) * i as f64;
            let (y, x) = t.sin_cos();
            let band = (t / std::f64::consts::TAU + 1e-7).floor();
            vector_near(
                body.placement.frame().origin,
                Vec3::new(x * radial, y, band),
            );
            assert_eq!(radius(body), 0.125);
        }
    }
}

#[test]
fn invalid_list_expression_does_not_author_exact_geometry_from_legacy_fallback() {
    let mut g = design_stations(8, 46.125);
    g.nodes[4]
        .params
        .insert("expr".into(), PinValue::String("t/(t-t)".into()));
    let preview = evaluate_exact_preview_batch(
        &g,
        &[ExactOutputPin {
            node: "spheres".into(),
            port: "geometry".into(),
            body: BodyId("invalid-stations".into()),
        }],
    )
    .unwrap();
    assert!(preview.bodies.is_empty());
    assert_eq!(preview.diagnostics.len(), 1);
    assert!(
        preview.diagnostics[0].message.contains("division by zero"),
        "{:?}",
        preview.diagnostics
    );
}

#[test]
fn shift_list_reuses_existing_wrap_direction_for_exact_stations() {
    let mut g = design_stations(8, 46.125);
    let pin = ExactOutputPin {
        node: "spheres".into(),
        port: "geometry".into(),
        body: BodyId("shifted-stations".into()),
    };
    let preview = |g: &BlueprintGraph| {
        let result = evaluate_exact_preview_batch(g, std::slice::from_ref(&pin)).unwrap();
        assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
        result
            .bodies
            .into_iter()
            .map(|b| b.placement.frame().origin)
            .collect::<Vec<_>>()
    };
    let mut expected = preview(&g);
    assert_eq!(expected.len(), 8);
    g.nodes.push(node(
        "shift",
        "list.shift",
        &[("offset", PinValue::Int(1)), ("wrap", PinValue::Bool(true))],
    ));
    g.wires.pop();
    g.wires.push(wire("points", "points", "shift", "points"));
    g.wires.push(wire("shift", "points", "spheres", "center"));
    expected.rotate_left(1);
    assert_eq!(preview(&g), expected);
    g.nodes
        .last_mut()
        .unwrap()
        .params
        .insert("wrap".into(), PinValue::Bool(false));
    expected.pop();
    assert_eq!(preview(&g), expected);
}
