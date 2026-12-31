use tomo_blueprint::{
    evaluator::brep_v2_bridge::{
        bake_exact_node, evaluate_exact_batch, evaluate_exact_node, evaluate_exact_preview_batch,
        ExactOutputPin,
    },
    BlueprintGraph, NodeInstance, PinValue, Wire,
};
use tomo_geom::{Plane, Vec3};
use tomo_nurbs::brep::v2::{
    command::{EntityIdV2, KernelCommandV2},
    measure::measure,
    session::KernelSessionV2,
    tessellate::tessellate,
    validate, BodyId, RigidPlacement, ShellKind, Surface3D,
};

fn node(id: &str, kind: &str, params: &[(&str, PinValue)]) -> NodeInstance {
    NodeInstance {
        id: id.into(),
        kind: kind.into(),
        position: [0.; 2],
        params: params
            .iter()
            .map(|(p, v)| ((*p).into(), v.clone()))
            .collect(),
        label: None,
    }
}

fn graph(nodes: Vec<NodeInstance>, wires: &[(&str, &str, &str, &str)]) -> BlueprintGraph {
    BlueprintGraph {
        version: "1".into(),
        name: "Native Blueprint shapes".into(),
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

fn output(node: &str) -> ExactOutputPin {
    ExactOutputPin {
        node: node.into(),
        port: "geometry".into(),
        body: BodyId("preview:member".into()),
    }
}

#[test]
fn native_shape_nodes_match_closed_user_commands() {
    let base = Vec3::new(0.15, 0.23, 3.001);
    let f = PinValue::Float;
    let p = PinValue::Vec3;
    let id = BodyId("authored:shape".into());
    let placement = RigidPlacement::try_from(Plane {
        origin: base,
        ..Plane::xy()
    })
    .unwrap();
    for (kind, params, command) in [
        (
            "solid.tube",
            vec![
                ("base", p(base)),
                ("outer_radius", f(2.5)),
                ("inner_radius", f(1.2)),
                ("height", f(4.2)),
            ],
            KernelCommandV2::Tube {
                id: id.clone(),
                placement,
                outer_radius: 2.5,
                inner_radius: 1.2,
                height: 4.2,
            },
        ),
        (
            "solid.tcone",
            vec![
                ("base", p(base)),
                ("bottom_radius", f(2.5)),
                ("top_radius", f(1.1)),
                ("height", f(4.2)),
            ],
            KernelCommandV2::TruncatedCone {
                id: id.clone(),
                placement,
                bottom_radius: 2.5,
                top_radius: 1.1,
                height: 4.2,
            },
        ),
        (
            "solid.pyramid",
            vec![
                ("base", p(base)),
                ("sides", PinValue::Int(5)),
                ("top_radius", f(0.7)),
            ],
            KernelCommandV2::Pyramid {
                id: id.clone(),
                placement,
                sides: 5,
                radius: 2.,
                height: 4.,
                top_radius: 0.7,
            },
        ),
        (
            "solid.ellipsoid",
            vec![
                ("center", p(base)),
                ("rx", f(2.4)),
                ("ry", f(3.2)),
                ("rz", f(1.5)),
            ],
            KernelCommandV2::Ellipsoid {
                id: id.clone(),
                placement,
                radius_x: 2.4,
                radius_y: 3.2,
                radius_z: 1.5,
            },
        ),
        (
            "solid.paraboloid",
            vec![("origin", p(base)), ("radius", f(2.4)), ("height", f(3.7))],
            KernelCommandV2::Paraboloid {
                id: id.clone(),
                placement,
                radius: 2.4,
                height: 3.7,
            },
        ),
        (
            "solid.truncated_pyramid",
            vec![
                ("origin", p(base)),
                ("count", PinValue::Int(5)),
                ("distance", f(0.8)),
            ],
            KernelCommandV2::Pyramid {
                id: id.clone(),
                placement,
                sides: 5,
                radius: 3.,
                height: 4.,
                top_radius: 0.8,
            },
        ),
    ] {
        let g = graph(vec![node("member", kind, &params)], &[]);
        let body =
            evaluate_exact_node(&g, "member", id.clone()).unwrap_or_else(|e| panic!("{kind}: {e}"));
        assert_eq!(body.id, id);
        assert_eq!(body.placement.world_point(Vec3::zero()).unwrap(), base);
        let mut direct = KernelSessionV2::new("direct-command").unwrap();
        direct.execute(command).unwrap();
        assert_eq!(
            direct.body(&EntityIdV2::from(&id)).unwrap(),
            &body,
            "{kind}"
        );
        assert!(!body.shells.is_empty());
        assert!(
            body.shells
                .iter()
                .all(|shell| shell.kind != ShellKind::Open),
            "{kind}"
        );
        validate::validate(&body, 1e-9).unwrap();
        assert!(measure(&body).unwrap().volume > 0.0, "{kind}");
        assert!(
            tessellate(&body, 0.025).unwrap().mesh.triangle_count() > 0,
            "{kind}"
        );
        let preview = evaluate_exact_preview_batch(&g, &[output("member")]).unwrap();
        assert_eq!(preview.bodies.len(), 1);
        assert!(
            preview.diagnostics.is_empty(),
            "{kind}: {:?}",
            preview.diagnostics
        );
        let mut session = KernelSessionV2::new("scene").unwrap();
        bake_exact_node(&g, "member", id.clone(), &mut session, 0).unwrap();
        let checkpoint = session.export_checkpoint_json().unwrap();
        let cold = KernelSessionV2::import_checkpoint_json("cold", &checkpoint).unwrap();
        assert_eq!(cold.body(&EntityIdV2::from(&id)).unwrap(), &body);
    }
}

#[test]
fn native_pipe_accepts_a_real_circle_not_its_chord() {
    let center = Vec3::new(0.15, 0.23, 3.001);
    let g = graph(
        vec![
            node(
                "ring",
                "curve.circle",
                &[
                    ("center", PinValue::Vec3(center)),
                    ("radius", PinValue::Float(2.5)),
                ],
            ),
            node("tube", "solid.pipe", &[("radius", PinValue::Float(0.16))]),
        ],
        &[("ring", "curve", "tube", "curve")],
    );
    let body = evaluate_exact_batch(&g, &[output("tube")])
        .unwrap()
        .pop()
        .unwrap();
    assert_eq!(body.placement.world_point(Vec3::zero()).unwrap(), center);
    assert!(body
        .faces
        .iter()
        .any(|f| matches!(f.surface, Surface3D::Torus { .. })));
    assert!(body
        .shells
        .iter()
        .all(|shell| shell.kind != ShellKind::Open));
}

#[test]
fn native_pipe_keeps_the_declared_oblique_curve_plane() {
    let angle = 30_f64.to_radians();
    let frame = Plane {
        origin: Vec3::new(0.15, 0.23, 3.001),
        x_axis: Vec3::unit_x(),
        y_axis: Vec3::new(0., angle.cos(), angle.sin()),
        normal: Vec3::new(0., -angle.sin(), angle.cos()),
    };
    let g = graph(
        vec![
            node(
                "ring",
                "curve.circle_plane",
                &[
                    ("plane", PinValue::Plane(frame)),
                    ("radius", PinValue::Float(3.5)),
                ],
            ),
            node("tube", "solid.pipe", &[("radius", PinValue::Float(0.2))]),
        ],
        &[("ring", "curve", "tube", "curve")],
    );
    let body = evaluate_exact_batch(&g, &[output("tube")])
        .unwrap()
        .pop()
        .unwrap();
    assert_eq!(body.placement.frame(), frame);
    let expected = std::f64::consts::TAU * std::f64::consts::PI * 3.5 * 0.2_f64.powi(2);
    assert!((measure(&body).unwrap().volume - expected).abs() < 1e-9);
    assert!(tessellate(&body, 0.025).unwrap().mesh.triangle_count() > 0);
}

#[test]
fn web_paraboloid_alias_wire_and_old_defaults_match_native_geometry() {
    let g = graph(
        vec![
            node(
                "center",
                "input.vec3",
                &[("x", PinValue::Float(2.0)), ("z", PinValue::Float(1.0))],
            ),
            node(
                "shape",
                "solid.paraboloid",
                &[("u_steps", PinValue::Int(24))],
            ),
        ],
        &[("center", "vec", "shape", "center")],
    );
    let body = evaluate_exact_batch(&g, &[output("shape")])
        .unwrap()
        .pop()
        .unwrap();
    assert_eq!(body.placement.frame().origin, Vec3::new(2., 0., 1.));
    let mut session = KernelSessionV2::new("direct-paraboloid").unwrap();
    session
        .execute(KernelCommandV2::Paraboloid {
            id: body.id.clone(),
            placement: RigidPlacement::try_from(Plane {
                origin: Vec3::new(2., 0., 1.),
                ..Plane::xy()
            })
            .unwrap(),
            radius: 5.,
            height: 3.,
        })
        .unwrap();
    assert_eq!(session.body(&EntityIdV2::from(&body.id)).unwrap(), &body);
    assert_eq!(body.shells[0].kind, ShellKind::Outer);
}

#[test]
fn web_pyramid_aliases_and_rotation_wire_match_actual_native_command() {
    let base = Vec3::new(2., 3., 1.);
    let mut g = graph(
        vec![
            node(
                "angle",
                "input.float_literal",
                &[("value", PinValue::Float(30.))],
            ),
            node(
                "top",
                "input.float_literal",
                &[("value", PinValue::Float(1.2))],
            ),
            node(
                "shape",
                "solid.truncated_pyramid",
                &[
                    ("base", PinValue::Vec3(base)),
                    ("sides", PinValue::Int(5)),
                    ("bottom_radius", PinValue::Float(2.4)),
                    ("top_radius", PinValue::Float(0.5)),
                    ("height", PinValue::Float(4.2)),
                ],
            ),
        ],
        &[
            ("angle", "value", "shape", "rotation_deg"),
            ("top", "value", "shape", "top_radius"),
        ],
    );
    let body = evaluate_exact_batch(&g, &[output("shape")])
        .unwrap()
        .pop()
        .unwrap();
    let (sin, cos) = 30_f64.to_radians().sin_cos();
    let placement = RigidPlacement::try_from(Plane {
        origin: base,
        x_axis: Vec3::new(cos, sin, 0.),
        y_axis: Vec3::new(-sin, cos, 0.),
        normal: Vec3::unit_z(),
    })
    .unwrap();
    let mut session = KernelSessionV2::new("direct").unwrap();
    session
        .execute(KernelCommandV2::Pyramid {
            id: body.id.clone(),
            placement,
            radius: 2.4,
            top_radius: 1.2,
            height: 4.2,
            sides: 5,
        })
        .unwrap();
    assert_eq!(session.body(&EntityIdV2::from(&body.id)).unwrap(), &body);
    g.nodes.push(node("viewport", "output.viewport", &[]));
    g.wires.push(Wire {
        id: "viewport-wire".into(),
        from_node: "shape".into(),
        from_pin: "geometry".into(),
        to_node: "viewport".into(),
        to_pin: "geometry".into(),
    });
    let rotated = tomo_blueprint::evaluate_graph(&g);
    assert_eq!(rotated.meshes.len(), 1);
    g.nodes[0]
        .params
        .insert("value".into(), PinValue::Float(0.));
    let zero = tomo_blueprint::evaluate_graph(&g);
    assert_eq!(zero.meshes.len(), 1);
    let point = |p: [f32; 3]| Vec3::new(p[0] as f64, p[1] as f64, p[2] as f64);
    let expected = (point(zero.meshes[0].positions[0]) - base).rotate_z_deg(30.) + base;
    assert!(point(rotated.meshes[0].positions[0]).distance(expected) < 1e-5);
}
