use tomo_blueprint::{
    evaluator::brep_v2_bridge::{
        bake_exact_geometry_list, bake_exact_node, evaluate_exact_geometry_list, ExactNodeError,
    },
    BlueprintGraph, NodeInstance, PinValue, Wire,
};
use tomo_geom::Vec3;
use tomo_nurbs::brep::v2::{
    command::{EntityIdV2, KernelCommandV2, KernelOutputV2},
    measure::measure,
    session::KernelSessionV2,
    step_io::{read_step, write_step, StepSchema},
    BodyId, BrepV2Error, ShellKind,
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

fn stack(mut graph: BlueprintGraph, source: &str) -> BlueprintGraph {
    graph.nodes.extend([
        node(
            "rot",
            "transform.rotate_z",
            &[("angle_deg", PinValue::Float(90.))],
        ),
        node(
            "levels",
            "arch.level_stack",
            &[
                ("levels_csv", PinValue::String("8,-3,0".into())),
                ("merge", PinValue::Bool(false)),
            ],
        ),
    ]);
    graph.wires.extend([
        wire(source, "geometry", "rot", "geometry"),
        wire("rot", "geometry", "levels", "geometry"),
    ]);
    graph
}

fn sweep_stack() -> BlueprintGraph {
    stack(
        graph(
            vec![
                line("rail", pt(1., 2., 3.), pt(7., 2., 3.)),
                node(
                    "skin",
                    "solid.sweep_rect",
                    &[
                        ("width", PinValue::Float(2.)),
                        ("depth", PinValue::Float(4.)),
                    ],
                ),
            ],
            vec![wire("rail", "curve", "skin", "curve")],
        ),
        "skin",
    )
}
fn stack_ids() -> [BodyId; 3] {
    ["floor:c", "floor:a", "floor:b"].map(|id| BodyId(id.into()))
}
fn set_levels(g: &mut BlueprintGraph, csv: &str) {
    g.nodes
        .iter_mut()
        .find(|n| n.id == "levels")
        .unwrap()
        .params
        .insert("levels_csv".into(), PinValue::String(csv.into()));
}

#[test]
fn exact_level_stack_cross_lane_rect_sweep_rotate_order_lifecycle() {
    let g = sweep_stack();
    let ids = stack_ids();
    let bodies = evaluate_exact_geometry_list(&g, "levels", "list", &ids).unwrap();
    assert_eq!(bodies.len(), 3);
    for ((b, id), z) in bodies.iter().zip(&ids).zip([11., 0., 3.]) {
        assert_eq!(&b.id, id);
        assert!(b.shells.iter().all(|s| s.kind == ShellKind::Outer));
        let p = measure(b).unwrap();
        assert_eq!(p.volume, 48.);
        assert_eq!(p.centroid, Vec3::new(-2., 4., z));
        // Copies preserve the local supports; the closure below also
        // checks that each body's own topology IDs survive STEP and redo.
        assert_eq!(b.faces.len(), 6);
        assert_eq!(b.edges.len(), 12);
        assert!(b
            .faces
            .iter()
            .all(|f| matches!(f.surface, tomo_nurbs::brep::v2::Surface3D::Plane { .. })));
        for schema in [StepSchema::Ap214, StepSchema::Ap242] {
            assert_eq!(read_step(&write_step(b, schema).unwrap()).unwrap(), *b);
        }
    }
    let mut session = KernelSessionV2::new("across-lanes").unwrap();
    let reply = bake_exact_geometry_list(&g, "levels", "list", &ids, &mut session, 0).unwrap();
    assert_eq!(
        (
            reply.base_revision,
            reply.revision,
            session.history_depths()
        ),
        (0, 1, (1, 0))
    );
    let KernelOutputV2::Edited { change } = reply.output else {
        panic!("expected one transaction")
    };
    let actual: std::collections::BTreeSet<_> = change.upserted.into_iter().collect();
    assert_eq!(
        actual,
        ids.iter().map(|id| EntityIdV2(id.0.clone())).collect()
    );
    assert!(change.removed.is_empty());
    session.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(session.entities().count(), 0);
    let saved = session.export_checkpoint_json().unwrap();
    let mut restored = KernelSessionV2::import_checkpoint_json("cold", &saved).unwrap();
    restored.execute(KernelCommandV2::Redo {}).unwrap();
    for b in &bodies {
        assert_eq!(restored.body(&EntityIdV2(b.id.0.clone())).unwrap(), b);
    }
}

#[test]
fn exact_level_stack_cross_lane_late_precision_error_preserves_redo() {
    let mut session = KernelSessionV2::new("across-lanes").unwrap();
    let mut g = sweep_stack();
    // Leave a redo transaction in place to catch partial history invalidation.
    let old = graph(vec![node("box", "solid.box", &[])], vec![]);
    let old_id = EntityIdV2("previous".into());
    bake_exact_node(&old, "box", BodyId(old_id.0.clone()), &mut session, 0).unwrap();
    session.execute(KernelCommandV2::Undo {}).unwrap();
    let revision = session.revision();
    let before = session.export_checkpoint_json().unwrap();
    let ids = stack_ids();
    // The first two are representable; adding the same final finite elevation
    // to the body's authored nonzero world Z would discard it.
    set_levels(&mut g, "8,-3,1e20");
    assert!(matches!(
        bake_exact_geometry_list(&g, "levels", "list", &ids, &mut session, revision),
        Err(ExactNodeError::Geometry(
            BrepV2Error::UnsupportedDegeneracy {
                operation: "move",
                ..
            }
        ))
    ));
    assert_eq!(session.export_checkpoint_json().unwrap(), before);
    assert_eq!(
        (session.revision(), session.history_depths()),
        (revision, (0, 1))
    );
    assert_eq!(session.entities().count(), 0);
    session.execute(KernelCommandV2::Redo {}).unwrap();
    assert!(session.body(&old_id).is_ok());
}

#[test]
fn exact_level_stack_cross_lane_open_loft_is_never_a_closed_solid() {
    let mut g = stack(loft(), "roof");
    for b in evaluate_exact_geometry_list(&g, "levels", "list", &stack_ids()).unwrap() {
        assert_eq!(b.shells[0].kind, ShellKind::Open);
        for schema in [StepSchema::Ap214, StepSchema::Ap242] {
            let step = write_step(&b, schema).unwrap();
            assert!(
                step.contains("OPEN_SHELL")
                    && !step.contains("CLOSED_SHELL")
                    && !step.contains("FACETED_BREP")
            );
            assert_eq!(read_step(&step).unwrap(), b);
        }
    }
    // A consumer that needs a sealed material volume must reject this same
    // valued wire rather than changing the sheet into a closed solid.
    g.nodes.push(node(
        "sealed",
        "solid.shell",
        &[("thickness", PinValue::Float(0.125))],
    ));
    g.wires.push(wire("rot", "geometry", "sealed", "geometry"));
    let mut session = KernelSessionV2::new("sealed-check").unwrap();
    let before = session.export_checkpoint_json().unwrap();
    assert!(bake_exact_node(&g, "sealed", key(), &mut session, 0).is_err());
    assert_eq!(session.export_checkpoint_json().unwrap(), before);
}
