use super::*;
use crate::Wire;
use tomo_nurbs::brep::v2::{
    command::{EntityIdV2, KernelOutputV2, KernelStepSchemaV2},
    measure::{measure, volume_centroid},
    step_io::read_step,
};
fn node(id: &str, kind: &str, p: &[(&str, PinValue)]) -> NodeInstance {
    NodeInstance {
        id: id.into(),
        kind: kind.into(),
        position: [0., 0.],
        params: p.iter().map(|(k, v)| (k.to_string(), v.clone())).collect(),
        label: None,
    }
}
fn wire(a: &str, out: &str, b: &str, pin: &str) -> Wire {
    Wire {
        id: format!("{a}.{out}/{b}.{pin}"),
        from_node: a.into(),
        from_pin: out.into(),
        to_node: b.into(),
        to_pin: pin.into(),
    }
}
fn graph(nodes: Vec<NodeInstance>, wires: Vec<Wire>) -> BlueprintGraph {
    BlueprintGraph {
        version: "1".into(),
        name: "Exact Blueprint".into(),
        description: String::new(),
        nodes,
        wires,
    }
}
fn id(s: &str) -> BodyId {
    BodyId(s.into())
}

#[test]
fn cut_opening_from_parametric_extrusion_and_save_editable_boundary() {
    let mut g = graph(
        vec![
            node(
                "host",
                "solid.box",
                &[
                    ("width", PinValue::Float(8.)),
                    ("depth", PinValue::Float(8.)),
                    ("height", PinValue::Float(8.)),
                    ("center", PinValue::Vec3(Vec3::new(100., 196., 28.))),
                ],
            ),
            node(
                "width",
                "input.float_slider",
                &[("value", PinValue::Float(2.))],
            ),
            node(
                "outline",
                "curve.rectangle",
                &[
                    ("depth", PinValue::Float(3.)),
                    ("center", PinValue::Vec3(Vec3::new(99., 195.5, 8.))),
                ],
            ),
            node(
                "tool",
                "solid.extrude",
                &[("direction", PinValue::Vec3(Vec3::new(0., 0., 32.)))],
            ),
            node("out", "solid.boolean_difference", &[]),
        ],
        vec![
            wire("width", "value", "outline", "width"),
            wire("outline", "curve", "tool", "curve"),
            wire("host", "geometry", "out", "a"),
            wire("tool", "geometry", "out", "b"),
        ],
    );
    let intended = id("architecture:opening");
    let entity = EntityIdV2::from(&intended);
    // A 48 m tool puts the first transverse contact at 1/3 of its
    // parameter range; the general planar Boolean fallback solves it cleanly
    // in 3D coordinates with exact volume 464.0.
    let tool = g.nodes.iter_mut().find(|n| n.id == "tool").unwrap();
    tool.params
        .insert("direction".into(), PinValue::Vec3(Vec3::new(0., 0., 48.)));
    let body48 = evaluate_exact_node(&g, "out", intended.clone()).unwrap();
    let m48 = measure(&body48).unwrap();
    assert!((m48.volume - 464.).abs() < 1e-6, "vol={}", m48.volume);
    let tool = g.nodes.iter_mut().find(|n| n.id == "tool").unwrap();
    tool.params
        .insert("direction".into(), PinValue::Vec3(Vec3::new(0., 0., 32.)));
    let body = &evaluate_exact_node(&g, "out", intended.clone()).unwrap();
    assert_eq!(body.id, intended);
    let chi = body.vertices.len() as isize - body.edges.len() as isize
        + body
            .faces
            .iter()
            .map(|f| 1 - f.inner_loops.len() as isize)
            .sum::<isize>();
    assert_eq!(chi, 0);
    let m = measure(body).unwrap();
    assert!((m.volume - 464.).abs() < 1e-10);
    assert!((m.area - 452.).abs() < 1e-10);
    assert!((m.centroid - Vec3::new(96. + 119. / 29., 192. + 235. / 58., 28.)).length() < 1e-10);
    let mut session = KernelSessionV2::new("building").unwrap();
    let receipt = bake_exact_node(&g, "out", intended, &mut session, 0).unwrap();
    assert_eq!(receipt.revision, 1);
    assert_eq!(session.entities().count(), 1);
    for schema in [KernelStepSchemaV2::Ap214, KernelStepSchemaV2::Ap242] {
        let KernelOutputV2::Step { text } = session
            .execute(KernelCommandV2::ExportStep {
                entity: entity.clone(),
                schema,
            })
            .unwrap()
            .output
        else {
            panic!("expected exact STEP")
        };
        assert!(!text.contains("FACETED_BREP"));
        assert_eq!(read_step(&text).unwrap(), *body);
    }
    session.execute(KernelCommandV2::Undo {}).unwrap();
    assert!(session.entity(&entity).is_none());
    session.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(session.body(&entity).unwrap(), body);
}

#[test]
fn overlapping_graph_solids_call_all_three_exact_boolean_operations() {
    let mut g = graph(
        vec![
            node(
                "a",
                "solid.box",
                &[
                    ("width", PinValue::Float(8.)),
                    ("depth", PinValue::Float(8.)),
                    ("height", PinValue::Float(8.)),
                    ("center", PinValue::Vec3(Vec3::new(4., 4., 4.))),
                ],
            ),
            node(
                "b",
                "solid.box",
                &[
                    ("width", PinValue::Float(8.)),
                    ("depth", PinValue::Float(16.)),
                    ("height", PinValue::Float(8.)),
                    ("center", PinValue::Vec3(Vec3::new(8., 10., 10.))),
                ],
            ),
            node("out", "solid.boolean_union", &[]),
        ],
        vec![
            wire("a", "geometry", "out", "a"),
            wire("b", "geometry", "out", "b"),
        ],
    );
    for (kind, volume) in [
        ("solid.boolean_union", 1488.),
        ("solid.boolean_intersection", 48.),
        ("solid.boolean_difference", 464.),
    ] {
        g.nodes[2].kind = kind.into();
        let q = evaluate_exact_node(&g, "out", id("out")).unwrap();
        assert_eq!(q.id, id("out"));
        assert!((measure(&q).unwrap().volume - volume).abs() < 1e-10);
    }
}

#[test]
fn exact_boolean_single_result_contract_has_no_mesh_or_partial_bake() {
    let mut g = graph(
        vec![
            node("a", "solid.box", &[]),
            node(
                "b",
                "solid.box",
                &[("center", PinValue::Vec3(Vec3::new(9., 0., 0.)))],
            ),
            node("out", "solid.boolean_union", &[]),
        ],
        vec![
            wire("a", "geometry", "out", "a"),
            wire("b", "geometry", "out", "b"),
        ],
    );
    let mut s = KernelSessionV2::new("reject").unwrap();
    for change in 0..5 {
        match change {
            1 => g.nodes[2].kind = "solid.boolean_intersection".into(), // empty, not a placeholder
            2 => g.wires[1].from_pin = "mesh".into(),                   // unknown port
            3 => {
                g.wires[1].from_pin = "geometry".into();
                g.wires[1].from_node = "out".into();
            } // cycle
            4 => {
                g.wires[1].from_node = "b".into();
                g.nodes[1].kind = "solid.sphere".into();
            } // not a supported B-Rep family
            _ => {} // disconnected union yields two bodies; refuse for singleton output
        }
        assert!(bake_exact_node(&g, "out", id("never"), &mut s, 0).is_err());
        assert_eq!(
            (s.revision(), s.entities().count(), s.history_depths()),
            (0, 0, (0, 0))
        );
    }
    assert!(exact_sub(1e17, 1.).is_err());
}

#[test]
fn moved_rotated_world_scale_and_mirror_keep_exact_geometry() {
    let vv = |x, y, z| PinValue::Vec3(Vec3::new(x, y, z));
    let mut g = graph(
        vec![
            node(
                "box",
                "solid.box",
                &[
                    ("width", PinValue::Float(4.)),
                    ("depth", PinValue::Float(2.)),
                    ("height", PinValue::Float(2.)),
                    ("center", vv(2., 0., 0.)),
                ],
            ),
            node("t", "transform.move", &[("offset", vv(1., 0., 0.))]),
            node(
                "r",
                "transform.rotate_z",
                &[("angle_deg", PinValue::Float(90.))],
            ),
            node(
                "s",
                "transform.scale_xyz",
                &[
                    ("sx", PinValue::Float(2.)),
                    ("sy", PinValue::Float(3.)),
                    ("center", vv(1., 1., 0.)),
                ],
            ),
            node(
                "m",
                "transform.mirror",
                &[("origin", vv(2., 0., 0.)), ("normal", vv(4., 0., 0.))],
            ),
        ],
        vec![
            wire("box", "geometry", "t", "geometry"),
            wire("t", "geometry", "r", "geometry"),
            wire("r", "geometry", "s", "geometry"),
            wire("s", "geometry", "m", "geometry"),
        ],
    );
    for (node, centroid, volume) in [
        ("t", Vec3::new(3., 0., 0.), 16.),
        ("r", Vec3::new(0., 3., 0.), 16.),
        ("s", Vec3::new(-1., 7., 0.), 96.),
        ("m", Vec3::new(5., 7., 0.), 96.),
    ] {
        let b = evaluate_exact_node(&g, node, id("result")).unwrap();
        let m = measure(&b).unwrap();
        assert!((m.centroid - centroid).length() < 1e-12, "{node} {m:?}");
        assert!((m.volume - volume).abs() < 1e-12);
    }
    g.nodes[2].kind = "transform.rotate_axis".into();
    g.nodes[2].params.insert("axis".into(), vv(0., 0., 1.));
    g.nodes[3].kind = "transform.scale".into();
    g.nodes[3].params.insert("factor".into(), vv(2., 3., 1.));
    assert!(
        (measure(&evaluate_exact_node(&g, "m", id("alternate")).unwrap())
            .unwrap()
            .centroid
            - Vec3::new(5., 7., 0.))
        .length()
            < 1e-12
    );
    g.nodes[4].params.insert("normal".into(), vv(1., 1., 0.));
    let reflected = evaluate_exact_node(&g, "m", id("oblique")).unwrap();
    assert_eq!((reflected.vertices.len(), reflected.edges.len(), reflected.faces.len()), (8, 12, 6));
    let mass = measure(&reflected).unwrap();
    assert!((mass.centroid - Vec3::new(-5., 3., 0.)).length() < 1e-12);
    assert!((mass.volume - 96.).abs() < 1e-12);

    // The plane x + y = 2 maps (x, y, z) to (2 - y, 2 - x, z).
    let world: Vec<_> = reflected.vertices.iter()
        .map(|v| reflected.placement.world_point(v.position).unwrap())
        .collect();
    for x in [-11., 1.] {
        for y in [1., 5.] {
            for z in [-1., 1.] {
                let corner = Vec3::new(x, y, z);
                assert!(
                    world.iter().any(|v| (*v - corner).length() < 1e-12),
                    "missing reflected world corner {corner:?}"
                );
            }
        }
    }
}

#[test]
fn graph_batch_extruded_footprint_history_reopens_atomically_and_rejects_bad_last_output() {
    let g = graph(
        vec![
            node("column", "solid.box", &[]),
            node(
                "footprint",
                "arch.extrude_profile",
                &[
                    (
                        "points",
                        PinValue::Vec3List(vec![
                            Vec3::new(0., 0., 3.),
                            Vec3::new(4., 0., 5.),
                            Vec3::new(4., 2., 1.),
                            Vec3::new(0., 2., 0.),
                        ]),
                    ),
                    ("height", PinValue::Float(3.)),
                    ("origin", PinValue::Vec3(Vec3::new(10., 3., 2.))),
                ],
            ),
            node(
                "m",
                "transform.move",
                &[("offset", PinValue::Vec3(Vec3::new(0., 0., 4.)))],
            ),
        ],
        vec![wire("footprint", "geometry", "m", "geometry")],
    );
    let selected = [("column", id("cad:C1")), ("m", id("cad:L1"))];
    let mut session = KernelSessionV2::new("build").unwrap();
    let before = session.export_checkpoint_json().unwrap();
    assert!(bake_exact_batch(
        &g,
        &[selected[0].clone(), ("missing", id("bad"))],
        &mut session,
        0
    )
    .is_err());
    assert!(bake_exact_batch(
        &g,
        &[selected[0].clone(), selected[0].clone()],
        &mut session,
        0
    )
    .is_err());
    assert_eq!(session.export_checkpoint_json().unwrap(), before);
    assert_eq!(
        bake_exact_batch(&g, &selected, &mut session, 0)
            .unwrap()
            .revision,
        1
    );
    let snapshot = session.export_checkpoint_json().unwrap();
    assert!(bake_exact_batch(&g, &selected, &mut session, 0).is_err());
    assert_eq!(session.export_checkpoint_json().unwrap(), snapshot);
    let mut reopened = KernelSessionV2::import_checkpoint_json("reopen", &snapshot).unwrap();
    let target = EntityIdV2::from(&selected[1].1);
    assert_eq!(reopened.entities().count(), 2);
    let body = reopened.body(&target).unwrap().clone();
    let m = measure(&body).unwrap();
    assert!((m.volume - 24.).abs() < 1e-12);
    assert!((m.centroid - Vec3::new(12., 4., 7.5)).length() < 1e-12);
    reopened.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(reopened.entities().count(), 0);
    reopened.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(reopened.body(&target).unwrap(), &body);
}

#[test]
fn two_split_ports_partition_volume_and_batch_never_bakes_cutter() {
    let mut g = graph(
        vec![
            node(
                "a",
                "solid.box",
                &[
                    ("center", PinValue::Vec3(Vec3::new(4., 4., 4.))),
                    ("width", PinValue::Float(8.)),
                    ("depth", PinValue::Float(8.)),
                    ("height", PinValue::Float(8.)),
                ],
            ),
            node(
                "b",
                "solid.box",
                &[
                    ("center", PinValue::Vec3(Vec3::new(8., 10., 10.))),
                    ("width", PinValue::Float(8.)),
                    ("depth", PinValue::Float(16.)),
                    ("height", PinValue::Float(8.)),
                ],
            ),
            node("s", "solid.boolean_split", &[]),
            node(
                "m",
                "transform.move",
                &[("offset", PinValue::Vec3(Vec3::new(0., 0., 10.)))],
            ),
        ],
        vec![
            wire("a", "geometry", "s", "a"),
            wire("b", "geometry", "s", "b"),
            wire("s", "inside", "m", "geometry"),
        ],
    );
    let mut s = KernelSessionV2::new("split").unwrap();
    let o = id("outside");
    let i = id("inside");
    bake_exact_ports(&g, [("s", "outside", &o), ("s", "inside", &i)], &mut s, 0).unwrap();
    assert_eq!(s.entities().count(), 2);
    assert_eq!(s.history_depths(), (1, 0));
    let outside = measure(s.body(&EntityIdV2::from(&o)).unwrap()).unwrap();
    let inside = measure(s.body(&EntityIdV2::from(&i)).unwrap()).unwrap();
    assert_eq!(outside.volume, 464.);
    assert_eq!(inside.volume, 48.);
    let moved = measure(&evaluate_exact_node(&g, "m", id("m")).unwrap()).unwrap();
    assert_eq!(moved.volume, inside.volume);
    assert_eq!(moved.centroid, inside.centroid + Vec3::new(0., 0., 10.));
    assert!(evaluate_exact_node(&g, "s", id("x")).is_err());
    g.wires[2].from_pin = "neither".into();
    assert!(evaluate_exact_node(&g, "m", id("m")).is_err());
}

#[test]
fn architectural_footprint_wired_lists_project_to_xy_without_mesh_approximation() {
    let g = graph(
        vec![
            node(
                "p",
                "list.make_vec3",
                &[
                    ("xs", PinValue::FloatList(vec![0., 4., 4., 0.])),
                    ("ys", PinValue::FloatList(vec![0., 0., 2., 2.])),
                    ("zs", PinValue::Float(4.)),
                ],
            ),
            node(
                "b",
                "arch.extrude_profile",
                &[("height", PinValue::Float(6.))],
            ),
        ],
        vec![wire("p", "points", "b", "points")],
    );
    let b = evaluate_exact_node(&g, "b", id("slab")).unwrap();
    let m = measure(&b).unwrap();
    assert_eq!(m.volume, 48.);
    assert_eq!(m.centroid, Vec3::new(2., 1., 3.));
}

#[test]
fn beam_orientation_level_stack_creates_distinct_documents_in_one_revision() {
    let v = |a, b, c| PinValue::Vec3(Vec3::new(a, b, c));
    let mut g = graph(
        vec![
            node(
                "beam",
                "solid.beam",
                &[
                    ("start", v(0., 0., 0.)),
                    ("end", v(4., 0., 0.)),
                    ("width", PinValue::Float(2.)),
                    ("depth", PinValue::Float(1.)),
                ],
            ),
            node(
                "orient",
                "transform.orient",
                &[
                    ("facing_deg", PinValue::Float(90.)),
                    ("origin", v(10., 20., 3.)),
                ],
            ),
            node(
                "floors",
                "arch.level_stack",
                &[
                    ("levels_csv", PinValue::String("5, -2, 0".into())),
                    ("merge", PinValue::Bool(true)),
                ],
            ),
        ],
        vec![
            wire("beam", "geometry", "orient", "geometry"),
            wire("orient", "geometry", "floors", "geometry"),
        ],
    );
    let ids = [id("L2"), id("B1"), id("L1")];
    let mut doc = KernelSessionV2::new("tower").unwrap();
    bake_exact_geometry_list(&g, "floors", "list", &ids, &mut doc, 0).unwrap();
    assert_eq!(doc.history_depths(), (1, 0));
    for (id, z) in ids.iter().zip([8., 1., 3.]) {
        let e = EntityIdV2::from(id);
        let b = doc.body(&e).unwrap().clone();
        assert_eq!(&b.id, id);
        let m = measure(&b).unwrap();
        assert_eq!(m.volume, 8.);
        assert_eq!(m.centroid, Vec3::new(10., 22., z));
        for schema in [KernelStepSchemaV2::Ap214, KernelStepSchemaV2::Ap242] {
            let b = b.clone();
            let KernelOutputV2::Step { text } = doc
                .execute(KernelCommandV2::ExportStep {
                    entity: e.clone(),
                    schema,
                })
                .unwrap()
                .output
            else {
                panic!("expected STEP")
            };
            assert_eq!(read_step(&text).unwrap(), b);
            let _ = doc.body(&e).unwrap();
        }
    }
    let snapshot = doc.export_checkpoint_json().unwrap();
    let mut reopened = KernelSessionV2::import_checkpoint_json("reopened", &snapshot).unwrap();
    reopened.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(reopened.entities().count(), 0);
    reopened.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(reopened.entities().count(), 3);
    assert!(evaluate_exact_node(&g, "floors", id("invented-singleton")).is_err());
    g.nodes[2]
        .params
        .insert("levels_csv".into(), PinValue::String("0,broken,4".into()));
    assert!(bake_exact_geometry_list(
        &g,
        "floors",
        "list",
        &[id("1"), id("2"), id("3")],
        &mut doc,
        1
    )
    .is_err());
    assert_eq!(snapshot, doc.export_checkpoint_json().unwrap());
    g.nodes[2]
        .params
        .insert("levels_csv".into(), PinValue::String("".into()));
    assert!(
        evaluate_exact_geometry_list(&g, "floors", "list", &[id("not-a-default-floor")]).is_err()
    );
    g.nodes[0]
        .params
        .insert("end_width".into(), PinValue::Float(3.5));
    let tapered = evaluate_exact_node(&g, "beam", id("tapered")).unwrap();
    assert!((volume_centroid(&tapered, 1e-9).unwrap().volume - 11.).abs() < 1e-9);
}

#[test]
fn graph_shell_clamps_nothing_and_preserves_the_internal_void() {
    let mut g = graph(
        vec![
            node(
                "a",
                "solid.box",
                &[
                    ("width", PinValue::Float(6.)),
                    ("depth", PinValue::Float(4.)),
                    ("height", PinValue::Float(2.)),
                ],
            ),
            node("b", "solid.shell", &[("thickness", PinValue::Float(0.25))]),
        ],
        vec![wire("a", "geometry", "b", "geometry")],
    );
    let b = evaluate_exact_node(&g, "b", id("shell")).unwrap();
    assert_eq!(b.shells.len(), 2);
    assert_eq!(measure(&b).unwrap().volume, 48. - 5.5 * 3.5 * 1.5);
    g.nodes[1]
        .params
        .insert("thickness".into(), PinValue::Float(1.25));
    assert!(evaluate_exact_node(&g, "b", id("overcut")).is_err());
}

#[test]
fn pure_port_batch_is_strict_ordered_and_independent_of_prior_geometry_resolutions() {
    let spec = |n: &str, p: &str, b: &str| ExactOutputPin {
        node: n.into(),
        port: p.into(),
        body: id(b),
    };
    assert!(serde_json::from_str::<ExactOutputPin>(
        r#"{"node":"u","port":"geometry","body":"u","mesh":[]}"#
    )
    .is_err());
    let mut g = graph(
        vec![
            node("one", "solid.box", &[]),
            node("move", "transform.move", &[]),
            node(
                "a",
                "solid.box",
                &[
                    ("center", PinValue::Vec3(Vec3::new(4., 4., 4.))),
                    ("width", PinValue::Float(8.)),
                    ("depth", PinValue::Float(8.)),
                    ("height", PinValue::Float(8.)),
                ],
            ),
            node(
                "b",
                "solid.box",
                &[
                    ("center", PinValue::Vec3(Vec3::new(8., 10., 10.))),
                    ("width", PinValue::Float(8.)),
                    ("depth", PinValue::Float(16.)),
                    ("height", PinValue::Float(8.)),
                ],
            ),
            node("op", "solid.boolean_union", &[]),
        ],
        vec![
            wire("one", "geometry", "move", "geometry"),
            wire("a", "geometry", "op", "a"),
            wire("b", "geometry", "op", "b"),
        ],
    );
    let op = spec("op", "geometry", "document:A");
    let first = spec("move", "geometry", "document:B");
    let standalone = evaluate_exact_port(&g, "op", "geometry", op.body.clone()).unwrap();
    let ordered = evaluate_exact_batch(&g, &[first.clone(), op.clone()]).unwrap();
    g.nodes.reverse();
    g.wires.reverse();
    let swapped = evaluate_exact_batch(&g, &[op.clone(), first.clone()]).unwrap();
    assert_eq!(ordered[1], standalone);
    assert_eq!(swapped[0], standalone);
    assert_eq!(ordered[0], swapped[1]);
    assert!(evaluate_exact_batch(&g, &[first.clone(), first]).is_err());
    assert!(evaluate_exact_batch(&g, &[spec("op", "geometry", "")]).is_err());
    let unknown = spec("op", "brep", "document:C");
    assert!(evaluate_exact_batch(&g, &[op, unknown]).is_err());
}

#[test]
fn canonical_pipe_to_facade_levels_keeps_analytic_cylinders_and_exact_native_port_contract() {
    use tomo_nurbs::brep::v2::{ShellKind, Surface3D};
    let v = |x, y, z| PinValue::Vec3(Vec3::new(x, y, z));
    let mut g = graph(
        vec![
            node(
                "rail",
                "curve.line",
                &[("start", v(0., 0., 0.)), ("end", v(0., 0., 4.))],
            ),
            node("pipe", "solid.pipe", &[("radius", PinValue::Float(0.5))]),
            node(
                "o",
                "transform.orient",
                &[
                    ("tilt_deg", PinValue::Float(90.)),
                    ("facing_deg", PinValue::Float(90.)),
                    ("origin", v(1., 2., 3.)),
                ],
            ),
            node(
                "stack",
                "arch.level_stack",
                &[("levels_csv", PinValue::String("0,5".into()))],
            ),
            node("n", "nurbs.sphere", &[("radius", PinValue::Float(2.))]),
        ],
        vec![
            wire("rail", "curve", "pipe", "curve"),
            wire("pipe", "geometry", "o", "geometry"),
            wire("o", "geometry", "stack", "geometry"),
        ],
    );
    let a = evaluate_exact_port(&g, "n", "brep", id("S")).unwrap();
    let b = evaluate_exact_port(&g, "n", "geometry", id("S")).unwrap();
    assert_eq!(a, b);
    assert!(a
        .faces
        .iter()
        .all(|f| matches!(f.surface, Surface3D::Sphere { .. })));
    assert!(evaluate_exact_port(&g, "pipe", "brep", id("x")).is_err());
    assert!(evaluate_exact_port(&g, "n", "mesh", id("x")).is_err());
    let ids = [id("P01"), id("P02")];
    let mut s = KernelSessionV2::new("facade").unwrap();
    assert_eq!(
        bake_exact_geometry_list(&g, "stack", "list", &ids, &mut s, 0)
            .unwrap()
            .revision,
        1
    );
    let archive = s.export_checkpoint_json().unwrap();
    let mut s = KernelSessionV2::import_checkpoint_json("cold", &archive).unwrap();
    for (id, z) in ids.iter().zip([3., 8.]) {
        let key = EntityIdV2::from(id);
        let b = s.body(&key).unwrap().clone();
        assert_eq!(b.shells[0].kind, ShellKind::Outer);
        let cyl = b
            .faces
            .iter()
            .filter(|f| matches!(f.surface,Surface3D::Cylinder{radius,..} if radius==0.5))
            .count();
        assert_eq!(cyl, 1);
        let props = measure(&b).unwrap();
        assert!((props.volume - std::f64::consts::PI).abs() < 1e-12);
        assert_eq!(props.centroid, Vec3::new(3., 2., z));
        for schema in [KernelStepSchemaV2::Ap214, KernelStepSchemaV2::Ap242] {
            let KernelOutputV2::Step { text } = s
                .execute(KernelCommandV2::ExportStep {
                    entity: key.clone(),
                    schema,
                })
                .unwrap()
                .output
            else {
                panic!("not STEP")
            };
            assert!(text.contains("CYLINDRICAL_SURFACE"));
            assert!(!text.contains("FACETED_BREP"));
            assert_eq!(read_step(&text).unwrap(), b);
        }
    }
    g.wires[1].from_node = "n".into();
    g.wires[1].from_pin = "brep".into();
    assert!(matches!(
        evaluate_exact_node(&g, "o", id("mismatch")),
        Err(ExactNodeError::Graph { .. })
    ));
    s.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(s.entities().count(), 0);
    s.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(s.entities().count(), 2);
}

#[test]
fn default_level_stack_uses_catalog_elevations_and_needs_four_destination_ids() {
    let g = graph(
        vec![
            node("s", "solid.box", &[]),
            node("levels", "arch.level_stack", &[]),
        ],
        vec![wire("s", "geometry", "levels", "geometry")],
    );
    let ids = [id("L0"), id("L1"), id("L2"), id("L3")];
    let mut doc = KernelSessionV2::new("levels").unwrap();
    assert!(bake_exact_geometry_list(&g, "levels", "list", &ids[..3], &mut doc, 0).is_err());
    assert_eq!(doc.entities().count(), 0);
    assert_eq!(
        bake_exact_geometry_list(&g, "levels", "list", &ids, &mut doc, 0)
            .unwrap()
            .revision,
        1
    );
    for (body_id, z) in ids.iter().zip([0., 4., 8., 12.]) {
        let b = doc.body(&EntityIdV2::from(body_id)).unwrap();
        assert_eq!(&b.id, body_id);
        assert_eq!(measure(b).unwrap().centroid.z, z);
    }
    let mut malformed = g;
    malformed.nodes[1]
        .params
        .insert("levels_csv".into(), PinValue::String("0,NaN,8,12".into()));
    assert!(evaluate_exact_geometry_list(&malformed, "levels", "list", &ids).is_err());
}

#[test]
fn catalog_revolve_respects_world_z_direction_periodic_seam_no_fake_end_caps() {
    use tomo_nurbs::brep::v2::{
        step_io::{write_step, StepSchema},
        ShellKind, Surface3D,
    };
    let mut g = graph(
        vec![
            node(
                "c",
                "curve.line",
                &[
                    ("start", PinValue::Vec3(Vec3::new(2., 0., 1.))),
                    ("end", PinValue::Vec3(Vec3::new(3., 0., 4.))),
                ],
            ),
            node("r", "solid.revolve", &[]),
        ],
        vec![wire("c", "curve", "r", "curve")],
    );
    for angle in [90f64, -90., 360., -360.] {
        g.nodes[1]
            .params
            .insert("angle_deg".into(), PinValue::Float(angle));
        let b = evaluate_exact_node(&g, "r", id("belt")).unwrap();
        assert_eq!(b.shells.len(), 1);
        assert_eq!(b.shells[0].kind, ShellKind::Open);
        assert_eq!(b.faces.len(), 1);
        let f = &b.faces[0];
        assert!(
            matches!(&f.surface,Surface3D::RevolvedSurface{axis_origin,axis_direction,..} if *axis_origin==Vec3::zero() && *axis_direction==Vec3::unit_z()*angle.signum())
        );
        assert_eq!(f.domain.v.max, angle.abs().to_radians());
        assert_eq!(b.edges.len(), if angle.abs() == 360. { 3 } else { 4 });
        for schema in [StepSchema::Ap214, StepSchema::Ap242] {
            assert!(matches!(
                write_step(&b, schema),
                Err(BrepV2Error::UnsupportedInterchange(_))
            ));
        }
    }
    // This is the distinct interchange-supported envelope: rising rational
    // quadratic meridian, +Z orientation and quarter- or full-turn.
    g.nodes[0] = node(
        "c",
        "nurbs.curve_high_degree",
        &[
            ("degree", PinValue::Int(2)),
            (
                "points_json",
                PinValue::String("[[2,0,0],[3,0,1],[2,0,3]]".into()),
            ),
            ("weights_json", PinValue::String("[1,0.5,1]".into())),
        ],
    );
    for angle in [90., 360.] {
        g.nodes[1]
            .params
            .insert("angle_deg".into(), PinValue::Float(angle));
        let b = evaluate_exact_node(&g, "r", id("rational")).unwrap();
        for schema in [StepSchema::Ap214, StepSchema::Ap242] {
            let s = write_step(&b, schema).unwrap();
            assert!(s.contains("SURFACE_OF_REVOLUTION") && !s.contains("MANIFOLD_SOLID_BREP"));
            assert_eq!(read_step(&s).unwrap(), b);
        }
    }
    g.nodes[1]
        .params
        .insert("angle_deg".into(), PinValue::Float(721.));
    assert!(evaluate_exact_node(&g, "r", id("repeat")).is_err());
    g.nodes[0].kind = "curve.circle".into();
    g.nodes[1]
        .params
        .insert("angle_deg".into(), PinValue::Float(360.));
    assert!(matches!(
        evaluate_exact_node(&g, "r", id("closed")),
        Err(ExactNodeError::Geometry(
            BrepV2Error::UnsupportedGeometry { .. }
        ))
    ));
}

#[test]
fn plane_slice_front_and_back_follow_world_normal_on_rotated_body_and_commit_as_one() {
    let v = |x, y, z| PinValue::Vec3(Vec3::new(x, y, z));
    let mut g = graph(
        vec![
            node(
                "box",
                "solid.box",
                &[
                    ("center", v(2., 1., 1.)),
                    ("width", PinValue::Float(4.)),
                    ("depth", PinValue::Float(2.)),
                    ("height", PinValue::Float(2.)),
                ],
            ),
            node(
                "rot",
                "transform.rotate_z",
                &[("angle_deg", PinValue::Float(90.))],
            ),
            node("move", "transform.move", &[("offset", v(8., 10., 0.))]),
            node(
                "cut",
                "solid.slice_plane",
                &[("origin", v(0., 11., 0.)), ("normal", v(0., 2., 0.))],
            ),
        ],
        vec![
            wire("box", "geometry", "rot", "geometry"),
            wire("rot", "geometry", "move", "geometry"),
            wire("move", "geometry", "cut", "geometry"),
        ],
    );
    let mut doc = KernelSessionV2::new("slice").unwrap();
    let f = id("front");
    let b = id("back");
    bake_exact_ports(&g, [("cut", "front", &f), ("cut", "back", &b)], &mut doc, 0).unwrap();
    for (id, volume, y) in [(f, 12., 12.5), (b, 4., 10.5)] {
        let body = doc.body(&EntityIdV2::from(&id)).unwrap().clone();
        let m = measure(&body).unwrap();
        assert_eq!(m.volume, volume);
        assert_eq!(m.centroid, Vec3::new(7., y, 1.));
        assert!(body
            .faces
            .iter()
            .any(|f| f.id.0.contains("blueprint:slice")));
        for schema in [KernelStepSchemaV2::Ap214, KernelStepSchemaV2::Ap242] {
            let KernelOutputV2::Step { text } = doc
                .execute(KernelCommandV2::ExportStep {
                    entity: EntityIdV2::from(&id),
                    schema,
                })
                .unwrap()
                .output
            else {
                panic!("STEP required")
            };
            assert_eq!(read_step(&text).unwrap(), body);
        }
    }
    assert_eq!(doc.history_depths(), (1, 0));
    doc.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(doc.entities().count(), 0);
    g.nodes[3].params.insert("normal".into(), v(0., -2., 0.));
    assert_eq!(
        measure(&evaluate_exact_port(&g, "cut", "front", id("reverse")).unwrap())
            .unwrap()
            .volume,
        4.
    );
    g.nodes[3].params.insert("normal".into(), v(0., 0., 0.));
    assert!(evaluate_exact_port(&g, "cut", "front", id("bad")).is_err());
    g.nodes[3]
        .params
        .insert("cap".into(), PinValue::Bool(false));
    assert!(matches!(
        evaluate_exact_port(&g, "cut", "front", id("open")),
        Err(ExactNodeError::Geometry(
            BrepV2Error::UnsupportedGeometry { .. }
        ))
    ));
    assert!(evaluate_exact_port(&g, "cut", "geometry", id("no-single-port")).is_err());
}

#[test]
fn exact_tapered_beam_and_arc_rect_sweep_bake_true_closed_solids() {
    let v = |x, y, z| PinValue::Vec3(Vec3::new(x, y, z));
    let mut g = graph(
        vec![
            node("beam", "solid.beam", &[
                ("start", v(0.15, -0.23, 1.1)),
                ("end", v(3.15, -0.23, 5.1)),
                ("width", PinValue::Float(0.4)), ("depth", PinValue::Float(0.6)),
                ("end_width", PinValue::Float(0.8)), ("end_depth", PinValue::Float(0.3)),
            ]),
            node("arc", "curve.arc", &[
                ("center", v(4.15, -2.23, 1.1)), ("radius", PinValue::Float(5.)),
                ("start_deg", PinValue::Float(30.)), ("end_deg", PinValue::Float(120.)),
            ]),
            node("rim", "solid.sweep_rect", &[
                ("width", PinValue::Float(0.4)), ("depth", PinValue::Float(0.6)),
            ]),
        ],
        vec![wire("arc", "curve", "rim", "curve")],
    );
    let ids = [id("beam-1"), id("rim-1")];
    let outputs = [
        ExactOutputPin { node: "beam".into(), port: "geometry".into(), body: ids[0].clone() },
        ExactOutputPin { node: "rim".into(), port: "geometry".into(), body: ids[1].clone() },
    ];
    let expected = [1.3, 0.6 * std::f64::consts::PI];
    let preview = evaluate_exact_preview_batch(&g, &outputs).unwrap();
    assert!(preview.diagnostics.is_empty(), "{:?}", preview.diagnostics);
    assert_eq!(preview.bodies.len(), 2);
    for body in &preview.bodies {
        let display = tomo_nurbs::brep::v2::tessellate::tessellate(body, 0.001).unwrap();
        assert!(!display.triangle_face_ids.is_empty());
        assert!(!display.edge_segment_ids.is_empty());
    }
    let mut doc = KernelSessionV2::new("section-sweeps").unwrap();
    bake_exact_ports(&g, outputs.iter().map(|p| (p.node.as_str(), p.port.as_str(), &p.body)), &mut doc, 0).unwrap();
    assert_eq!(doc.history_depths(), (1, 0));
    for (i, id) in ids.iter().enumerate() {
        let body = doc.body(&EntityIdV2::from(id)).unwrap();
        assert_eq!((body.vertices.len(), body.edges.len(), body.faces.len()), (8, 12, 6));
        assert_eq!(body.shells[0].kind, ShellKind::Outer);
        assert!(body.coedges.iter().all(|u| body.coedges.iter().any(|v|
            u.twin.as_ref() == Some(&v.id) && v.twin.as_ref() == Some(&u.id))));
        assert!((volume_centroid(body, 1e-9).unwrap().volume - expected[i]).abs() < 1e-9);
        assert_eq!(body.edges.iter().filter(|e| matches!(e.curve, Curve3D::Arc { .. })).count(), 4 * i);
    }
    let saved = doc.export_checkpoint_json().unwrap();
    let mut cold = KernelSessionV2::import_checkpoint_json("section-sweeps", &saved).unwrap();
    assert_eq!(cold.export_checkpoint_json().unwrap(), saved);
    cold.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(cold.entities().count(), 0);
    cold.execute(KernelCommandV2::Redo {}).unwrap();
    for id in &ids {
        let entity = EntityIdV2::from(id);
        assert_eq!(cold.body(&entity).unwrap(), doc.body(&entity).unwrap());
    }

    // A native construction-plane arc may also be tilted and transformed.
    g.nodes.insert(2, node("tilt", "transform.rotate_axis", &[
        ("axis", v(1., 0., 0.)), ("angle_deg", PinValue::Float(30.)),
    ]));
    g.wires = vec![wire("arc", "curve", "tilt", "geometry"), wire("tilt", "geometry", "rim", "curve")];
    g.nodes[3].params.insert("up".into(), v(0., -0.5, 3.0_f64.sqrt() * 0.5));
    let tilted = evaluate_exact_node(&g, "rim", id("tilted-rim")).unwrap();
    assert!((volume_centroid(&tilted, 1e-9).unwrap().volume - expected[1]).abs() < 1e-9);
}

#[test]
fn native_sweep2_thickens_unequal_circular_rails_without_sampling() {
    let v = |x, y, z| PinValue::Vec3(Vec3::new(x, y, z));
    let mut g = graph(
        vec![
            node("rail1", "curve.arc", &[
                ("center", v(0.15, -0.23, 1.1)),
                ("radius", PinValue::Float(4.)),
                ("end_deg", PinValue::Float(90.)),
            ]),
            node("rail2", "curve.arc", &[
                ("center", v(0.65, -0.23, 1.1)),
                ("radius", PinValue::Float(5.)),
                ("end_deg", PinValue::Float(90.)),
            ]),
            node("strip", "nurbs.sweep2", &[("thickness", PinValue::Float(0.2))]),
        ],
        vec![wire("rail1", "curve", "strip", "rail1"), wire("rail2", "curve", "strip", "rail2")],
    );
    let proof = id("nonconcentric");
    let candidate = evaluate_exact_port(&g, "strip", "brep", proof.clone()).unwrap();
    let volume = 0.2 * (2.25 * std::f64::consts::PI + 2.25);
    assert!((volume_centroid(&candidate, 1e-9).unwrap().volume - volume).abs() < 1e-9);
    assert_eq!((candidate.vertices.len(), candidate.edges.len(), candidate.faces.len()), (8, 12, 6));
    let arcs = candidate.edges.iter().filter_map(|e| match &e.curve {
        Curve3D::Arc { radius, .. } => Some(*radius),
        _ => None,
    }).collect::<Vec<_>>();
    assert_eq!(arcs.iter().filter(|&&r| r == 4.).count(), 2);
    assert_eq!(arcs.iter().filter(|&&r| r == 5.).count(), 2);
    let world = |i: usize| candidate.placement.world_point(candidate.vertices[i].position).unwrap();
    let unique = |p: Vec3| (0..candidate.vertices.len()).any(|i| world(i).distance(p) < 1e-9);
    assert!(unique(Vec3::new(4.15, -0.23, 1.1)) && unique(Vec3::new(5.65, -0.23, 1.1)));
    assert!(unique(Vec3::new(0.15, 3.77, 1.1)) && unique(Vec3::new(0.65, 4.77, 1.1)));
    assert_eq!(candidate.coedges.len(), 24);
    assert!(candidate.coedges.iter().all(|u| candidate.coedges.iter().any(|v|
        u.twin.as_ref() == Some(&v.id) && v.twin.as_ref() == Some(&u.id))));
    let display = tomo_nurbs::brep::v2::tessellate::tessellate(&candidate, 0.001).unwrap();
    assert!(!display.triangle_face_ids.is_empty());
    let mut doc = KernelSessionV2::new("two-rail-strip").unwrap();
    bake_exact_ports(&g, [("strip", "brep", &proof)], &mut doc, 0).unwrap();
    let saved = doc.export_checkpoint_json().unwrap();
    let mut cold = KernelSessionV2::import_checkpoint_json("two-rail-strip", &saved).unwrap();
    assert_eq!(cold.export_checkpoint_json().unwrap(), saved);
    cold.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(cold.entities().count(), 0);
    cold.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(cold.body(&EntityIdV2::from(&proof)).unwrap(), &candidate);

    // Switching the same authored graph to the other side reruns native
    // construction and does not redefine the original rails.
    g.nodes[2].params.insert("thickness".into(), PinValue::Float(-0.2));
    let reversed = evaluate_exact_port(&g, "strip", "geometry", id("back-side")).unwrap();
    assert!((volume_centroid(&reversed, 1e-9).unwrap().volume - volume).abs() < 1e-9);
    for body in [&candidate, &reversed] {
        let extent = body.vertices.iter().map(|v| body.placement.world_point(v.position).unwrap().z);
        let (lo, hi) = extent.fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), z| (lo.min(z), hi.max(z)));
        assert!((hi - lo - 0.2).abs() < 1e-9);
        assert!((if body.id == proof { lo } else { hi } - 1.1).abs() < 1e-9);
    }
}
