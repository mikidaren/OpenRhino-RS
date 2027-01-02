use tomo_blueprint::{
    evaluator::brep_v2_bridge::{bake_exact_node, evaluate_exact_node},
    BlueprintGraph, NodeInstance, PinValue, Wire,
};
use tomo_geom::Vec3;
use tomo_nurbs::brep::v2::{
    command::{EntityIdV2, KernelCommandV2},
    session::KernelSessionV2,
    step_io::{read_step, write_step, StepSchema},
    validate, BodyId, ShellKind, Surface3D,
};
fn pt(x: f64, y: f64, z: f64) -> PinValue {
    PinValue::Vec3(Vec3::new(x, y, z))
}
fn node(id: &str, kind: &str, params: &[(&str, PinValue)]) -> NodeInstance {
    NodeInstance {
        id: id.into(),
        kind: kind.into(),
        position: [0., 0.],
        params: params
            .iter()
            .map(|(k, v)| (k.to_string(), v.clone()))
            .collect(),
        label: None,
    }
}
fn line(id: &str, a: PinValue, b: PinValue) -> NodeInstance {
    node(id, "curve.line", &[("start", a), ("end", b)])
}
fn wire(a: &str, p: &str, b: &str, q: &str) -> Wire {
    Wire {
        id: format!("{a}:{p}/{b}:{q}"),
        from_node: a.into(),
        from_pin: p.into(),
        to_node: b.into(),
        to_pin: q.into(),
    }
}
fn graph(nodes: Vec<NodeInstance>, wires: Vec<Wire>) -> BlueprintGraph {
    BlueprintGraph {
        version: "1".into(),
        name: "exact-shapes".into(),
        description: String::new(),
        nodes,
        wires,
    }
}
fn loft() -> BlueprintGraph {
    graph(
        vec![
            line("eave", pt(0., 0., 0.), pt(6., 0., 0.)),
            line("ridge", pt(0., 3., 1.), pt(6., 3., 2.)),
            node("s0", "list.collect_curves", &[]),
            node("sections", "list.collect_curves", &[]),
            node("roof", "nurbs.loft", &[]),
        ],
        vec![
            wire("eave", "curve", "s0", "c1"),
            wire("s0", "curves", "sections", "list_a"),
            wire("ridge", "curve", "sections", "c10"),
            wire("sections", "curves", "roof", "curves"),
        ],
    )
}
fn key() -> BodyId {
    BodyId("doc:section".into())
}
#[test]
fn exact_shape_graph_loft_open_step_and_session() {
    let g = loft();
    let b = evaluate_exact_node(&g, "roof", key()).unwrap();
    assert_eq!(b.shells.len(), 1);
    assert_eq!(b.shells[0].kind, ShellKind::Open);
    assert!(matches!(b.faces[0].surface, Surface3D::NurbsSurface { .. }));
    validate::validate(&b, 1e-9).unwrap();
    for schema in [StepSchema::Ap214, StepSchema::Ap242] {
        let text = write_step(&b, schema).unwrap();
        assert!(
            text.contains("OPEN_SHELL")
                && !text.contains("CLOSED_SHELL")
                && !text.contains("FACETED_BREP")
        );
        assert_eq!(read_step(&text).unwrap(), b);
    }
    let entity = EntityIdV2(key().0);
    let mut s = KernelSessionV2::new("project").unwrap();
    bake_exact_node(&g, "roof", key(), &mut s, 0).unwrap();
    assert_eq!(s.body(&entity).unwrap(), &b);
    s.execute(KernelCommandV2::Undo {}).unwrap();
    assert!(s.entity(&entity).is_none());
    s.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(s.body(&entity).unwrap(), &b);
}
#[test]
fn exact_shape_graph_rational_sweep_preserves_weights() {
    let g = graph(
        vec![
            line("rail", pt(0., 0., 0.), pt(0., 3., 0.)),
            node(
                "section",
                "nurbs.curve_high_degree",
                &[
                    (
                        "points_json",
                        PinValue::String("[[0,0,0],[1,0,1],[2,0,0]]".into()),
                    ),
                    ("weights_json", PinValue::String("[1,2,1]".into())),
                    ("degree", PinValue::Int(2)),
                ],
            ),
            node("s", "nurbs.sweep1", &[]),
        ],
        vec![
            wire("rail", "curve", "s", "rail"),
            wire("section", "curve", "s", "profile"),
        ],
    );
    let b = evaluate_exact_node(&g, "s", key()).unwrap();
    assert_eq!(b.shells[0].kind, ShellKind::Open);
    let Surface3D::NurbsSurface { surface } = &b.faces[0].surface else {
        panic!("not a NURBS face")
    };
    assert!(surface.control_points.iter().any(|p| p.weight == 2.));
    assert!(surface.control_points.iter().any(|p| p.weight == 1.));
    let mut g = g;
    g.nodes[1]
        .params
        .insert("weights_json".into(), PinValue::String("[1,2]".into()));
    assert!(evaluate_exact_node(&g, "s", key()).is_err());
}
#[test]
fn exact_shape_graph_two_rails_open_and_native_thickening() {
    let mut g = graph(
        vec![
            line("a", pt(0., 0., 0.), pt(0., 3., 0.)),
            line("b", pt(4., 0., 0.), pt(4., 3., 0.)),
            line("c", pt(0., 0., 0.), pt(4., 0., 0.)),
            node("profiles", "list.collect_curves", &[]),
            node("s", "nurbs.sweep2", &[]),
        ],
        vec![
            wire("a", "curve", "s", "rail1"),
            wire("b", "curve", "s", "rail2"),
            wire("c", "curve", "profiles", "c0"),
            wire("profiles", "curves", "s", "profiles"),
        ],
    );
    let b = evaluate_exact_node(&g, "s", key()).unwrap();
    assert_eq!(b.shells[0].kind, ShellKind::Open);
    g.nodes[4]
        .params
        .insert("thickness".into(), PinValue::Float(0.2));
    let thick = evaluate_exact_node(&g, "s", key()).unwrap();
    validate::validate(&thick, 1e-9).unwrap();
    assert_eq!(thick.shells.len(), 1);
    assert_eq!(thick.shells[0].kind, ShellKind::Outer);
    assert_eq!(thick.faces.len(), 6);
    let mass = tomo_nurbs::brep::v2::measure::volume_centroid(&thick, 1e-9).unwrap();
    assert!((mass.volume - 2.4).abs() < 1e-9, "{mass:?}");
    // A section ending away from the other rail cannot define the strip cap.
    g.nodes[2].params.insert("end".into(), pt(3., 0., 0.));
    assert!(evaluate_exact_node(&g, "s", key()).is_err());
}
#[test]
fn exact_shape_graph_revolve_rounds_and_capped_profile() {
    for kind in ["nurbs.cylinder", "nurbs.sphere", "nurbs.torus"] {
        let g = graph(vec![node("s", kind, &[])], vec![]);
        let b = evaluate_exact_node(&g, "s", key()).unwrap();
        assert_eq!(b.shells[0].kind, ShellKind::Outer);
        assert_eq!(
            read_step(&write_step(&b, StepSchema::Ap242).unwrap()).unwrap(),
            b
        );
    }
    let g = graph(
        vec![
            node("c", "curve.circle", &[]),
            node("s", "nurbs.extrude", &[]),
        ],
        vec![wire("c", "curve", "s", "curve")],
    );
    assert_eq!(
        evaluate_exact_node(&g, "s", key()).unwrap().shells[0].kind,
        ShellKind::Outer
    );
    let g = graph(
        vec![
            line("c", pt(2., 0., 0.), pt(2., 0., 3.)),
            node("s", "nurbs.revolve", &[("angle_deg", PinValue::Float(90.))]),
        ],
        vec![wire("c", "curve", "s", "curve")],
    );
    assert_eq!(
        evaluate_exact_node(&g, "s", key()).unwrap().shells[0].kind,
        ShellKind::Open
    );
}
#[test]
fn exact_shape_graph_invalid_late_section_never_bakes_partial() {
    for mutation in 0..5 {
        let mut g = loft();
        match mutation {
            0 => g.wires.push(wire("missing", "curve", "sections", "c11")),
            1 => g.wires.push(wire("ridge", "curve", "sections", "c10")),
            2 => g.wires.push(wire("sections", "curves", "s0", "list_a")),
            3 => {
                g.nodes[4]
                    .params
                    .insert("polyline4_v1".into(), PinValue::Bool(true));
            }
            _ => g.wires[2].from_pin = "count".into(),
        }
        let mut s = KernelSessionV2::new("project").unwrap();
        assert!(bake_exact_node(&g, "roof", key(), &mut s, 0).is_err());
        assert_eq!(
            (s.entities().count(), s.revision(), s.history_depths()),
            (0, 0, (0, 0))
        );
    }
}

#[test]
fn exact_shape_graph_polygon_extrusion_uses_authored_edges() {
    use tomo_nurbs::brep::v2::measure::measure;
    let mut g = graph(
        vec![
            node(
                "p",
                "curve.polyline",
                &[
                    ("closed", PinValue::Bool(true)),
                    (
                        "points_json",
                        PinValue::String("[[1,2,3],[5,2,3],[5,5,3],[1,2,3]]".into()),
                    ),
                ],
            ),
            node("s", "solid.extrude", &[("direction", pt(0., 0., 6.))]),
        ],
        vec![wire("p", "curve", "s", "curve")],
    );
    let b = evaluate_exact_node(&g, "s", key()).unwrap();
    assert_eq!(b.shells[0].kind, ShellKind::Outer);
    assert_eq!(b.faces.len(), 5);
    let m = measure(&b).unwrap();
    assert_eq!(m.volume, 36.);
    assert_eq!(m.centroid.z, 6.);
    // The present STEP reader/writer cannot certify identical trims for
    // this diagonal edge. Preserve the closed canonical solid, but never
    // present a lossy or triangulated exchange as a successful round trip.
    for schema in [StepSchema::Ap214, StepSchema::Ap242] {
        match write_step(&b, schema) {
            Ok(text) => assert_eq!(read_step(&text).unwrap(), b),
            Err(tomo_nurbs::brep::v2::BrepV2Error::UnsupportedInterchange(_)) => (),
            Err(e) => panic!("unexpected export error: {e}"),
        }
    }
    g.nodes[0].params.insert(
        "points_json".into(),
        PinValue::String("[[1,2,3],[5,2,3],[5,3,3],[3,3,3],[3,5,3],[1,5,3]]".into()),
    );
    let concave = evaluate_exact_node(&g, "s", key()).unwrap();
    assert_eq!(measure(&concave).unwrap().volume, 48.);
    for schema in [StepSchema::Ap214, StepSchema::Ap242] {
        assert_eq!(
            read_step(&write_step(&concave, schema).unwrap()).unwrap(),
            concave
        );
    }
    // Three noncollinear points define a planar profile, even outside XY.
    g.nodes[0].params.insert(
        "points_json".into(),
        PinValue::String("[[1,2,3],[5,2,3],[5,4,4]]".into()),
    );
    let tilted = evaluate_exact_node(&g, "s", key()).unwrap();
    assert_eq!(tilted.shells[0].kind, ShellKind::Outer);
    assert_eq!(tilted.faces.len(), 5);
    assert!((measure(&tilted).unwrap().volume - 24.).abs() < 1e-10);
    let frame = tilted.placement.frame();
    let source = [Vec3::new(1., 2., 3.), Vec3::new(5., 2., 3.), Vec3::new(5., 4., 4.)];
    let delta = Vec3::new(0., 0., 6.);
    assert_eq!(tilted.vertices.len(), 6);
    for expected in source.into_iter().flat_map(|p| [p, p + delta]) {
        assert!(tilted.vertices.iter().any(|v| {
            let p = v.position;
            let world = frame.origin + frame.x_axis * p.x + frame.y_axis * p.y + frame.normal * p.z;
            (world - expected).length() < 1e-10
        }));
    }
    let mut session = KernelSessionV2::new("tilted-profile").unwrap();
    bake_exact_node(&g, "s", key(), &mut session, 0).unwrap();

    g.nodes[1].params.insert("cap".into(), PinValue::Bool(false));
    let open_id = BodyId("tilted:open".into());
    let open = evaluate_exact_node(&g, "s", open_id.clone()).unwrap();
    assert_eq!(open.shells.len(), 1);
    assert_eq!(open.shells[0].kind, ShellKind::Open);
    assert_eq!(open.faces.len(), 3);
    assert_eq!(open.coedges.iter().filter(|edge| edge.twin.is_none()).count(), 6);
    assert_eq!(open.vertices, tilted.vertices);
    assert_eq!(open.edges, tilted.edges);
    assert_eq!(open.placement, tilted.placement);
    bake_exact_node(&g, "s", open_id.clone(), &mut session, 1).unwrap();

    // The fourth point is off the plane defined by the first three.
    g.nodes[0].params.insert(
        "points_json".into(),
        PinValue::String("[[1,2,3],[5,2,3],[5,4,4],[1,4,3]]".into()),
    );
    for cap in [true, false] {
        g.nodes[1].params.insert("cap".into(), PinValue::Bool(cap));
        assert!(bake_exact_node(&g, "s", BodyId("tilted:invalid".into()), &mut session, 2).is_err());
        assert_eq!((session.entities().count(), session.revision(), session.history_depths()), (2, 2, (2, 0)));
        assert_eq!(session.body(&EntityIdV2::from(&key())).unwrap(), &tilted);
        assert_eq!(session.body(&EntityIdV2::from(&open_id)).unwrap(), &open);
    }
}

#[test]
fn exact_shape_graph_ruled_closed_loft_requires_corner_correspondence() {
    use tomo_nurbs::brep::v2::measure::measure;
    let rect = |id: &str, center| {
        node(
            id,
            "curve.rectangle",
            &[
                ("center", center),
                ("width", PinValue::Float(4.)),
                ("depth", PinValue::Float(2.)),
            ],
        )
    };
    let mut g = graph(
        vec![
            rect("a", pt(0., 0., 2.)),
            rect("b", pt(0., 0., 7.)),
            node("s", "solid.loft_sections", &[]),
        ],
        vec![wire("a", "curve", "s", "a"), wire("b", "curve", "s", "d")],
    );
    let b = evaluate_exact_node(&g, "s", key()).unwrap();
    assert_eq!(b.shells[0].kind, ShellKind::Outer);
    assert_eq!(measure(&b).unwrap().volume, 40.);
    for schema in [StepSchema::Ap214, StepSchema::Ap242] {
        assert_eq!(read_step(&write_step(&b, schema).unwrap()).unwrap(), b);
    }
    g.nodes[1]
        .params
        .insert("width".into(), PinValue::Float(2.));
    let tapered = evaluate_exact_node(&g, "s", key()).unwrap();
    assert_eq!(tapered.shells[0].kind, ShellKind::Outer);
    assert!((tomo_nurbs::brep::v2::measure::volume_centroid(&tapered,1e-9).unwrap().volume-30.).abs()<1e-8);
    assert_eq!((tapered.vertices.len(),tapered.faces.len()),(8,6));
    g.nodes[1]
        .params
        .insert("width".into(), PinValue::Float(4.));
    g.nodes[2]
        .params
        .insert("smooth".into(), PinValue::Bool(true));
    assert!(evaluate_exact_node(&g, "s", key()).is_err());
}

#[test]
fn exact_shape_graph_closed_rail_sweeps_roundtrip_step_and_history() {
    use tomo_nurbs::brep::v2::measure::measure;
    for (kind, params, volume) in [
        (
            "solid.pipe",
            vec![("radius", PinValue::Float(1.))],
            6. * std::f64::consts::PI,
        ),
        (
            "solid.sweep_rect",
            vec![
                ("width", PinValue::Float(2.)),
                ("depth", PinValue::Float(4.)),
                ("up", pt(0., 0., 1.)),
            ],
            48.,
        ),
    ] {
        let mut g = graph(
            vec![
                line("rail", pt(1., 2., 3.), pt(7., 2., 3.)),
                node("s", kind, &params),
            ],
            vec![wire("rail", "curve", "s", "curve")],
        );
        let b = evaluate_exact_node(&g, "s", key()).unwrap();
        assert_eq!(b.shells[0].kind, ShellKind::Outer);
        let m = measure(&b).unwrap();
        assert!((m.volume - volume).abs() < 1e-12);
        assert_eq!(m.centroid, Vec3::new(4., 2., 3.));
        if kind == "solid.pipe" {
            assert!(b
                .faces
                .iter()
                .any(|f| matches!(f.surface, Surface3D::Cylinder { .. })));
        }
        if kind == "solid.sweep_rect" {
            let w = b.placement.world_point(b.vertices[0].position).unwrap();
            assert_eq!(w, Vec3::new(1., 1., 1.));
        }
        for schema in [StepSchema::Ap214, StepSchema::Ap242] {
            assert_eq!(read_step(&write_step(&b, schema).unwrap()).unwrap(), b);
        }
        let mut session = KernelSessionV2::new("doc").unwrap();
        bake_exact_node(&g, "s", key(), &mut session, 0).unwrap();
        session.execute(KernelCommandV2::Undo {}).unwrap();
        let checkpoint = session.export_checkpoint_json().unwrap();
        let mut reopened =
            KernelSessionV2::import_checkpoint_json("reopened", &checkpoint).unwrap();
        assert_eq!(reopened.history_depths(), (0, 1));
        reopened.execute(KernelCommandV2::Redo {}).unwrap();
        assert_eq!(reopened.body(&EntityIdV2(key().0)).unwrap(), &b);
        g.nodes[0] = node(
            "rail",
            "curve.polyline",
            &[(
                "points_json",
                PinValue::String("[[1,2,3],[3,4,4],[7,2,3]]".into()),
            )],
        );
        assert!(matches!(
            evaluate_exact_node(&g, "s", key()),
            Err(
                tomo_blueprint::evaluator::brep_v2_bridge::ExactNodeError::Geometry(
                    tomo_nurbs::brep::v2::BrepV2Error::UnsupportedGeometry { .. }
                )
            )
        ));
        g.nodes[0] = line("rail", pt(1e20, 0., 0.), pt(1e20, 5., 0.));
        assert!(evaluate_exact_node(&g, "s", key()).is_err());
    }
}
