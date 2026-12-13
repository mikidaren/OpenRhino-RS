use openrhino_blueprint::{evaluate_graph, BlueprintGraph, NodeInstance, PinValue, Wire};
use openrhino_geom::Vec3;

fn fixture() -> BlueprintGraph {
    let node = |id: &str, kind: &str| NodeInstance {
        id: id.into(),
        kind: kind.into(),
        params: Default::default(),
        position: [0., 0.],
        label: None,
    };
    let mut top = node("top", "curve.rectangle");
    top.params
        .insert("center".into(), PinValue::Vec3(Vec3::new(0., 0., 4.)));
    let wire = |source: &str, pin: &str, target: &str, input: &str| Wire {
        id: source.into(),
        from_node: source.into(),
        from_pin: pin.into(),
        to_node: target.into(),
        to_pin: input.into(),
    };
    BlueprintGraph {
        version: "1.0".into(),
        name: "Web loft".into(),
        description: String::new(),
        nodes: vec![
            node("loft", "solid.loft_sections"),
            node("bottom", "curve.rectangle"),
            top,
            node("vp", "output.viewport"),
        ],
        wires: vec![
            wire("bottom", "curve", "loft", "a"),
            wire("top", "curve", "loft", "b"),
            wire("loft", "geometry", "vp", "geometry"),
        ],
    }
}

fn rejected(graph: &BlueprintGraph) {
    let result = evaluate_graph(graph);
    assert!(result.meshes.iter().all(|m| m.triangle_count() == 0));
    assert!(result
        .diagnostics
        .iter()
        .any(|d| d.node_id.as_deref() == Some("loft")
            && d.severity == "error"
            && d.message.contains("Web Hermite")
            && d.message.contains("ruled")));
}

#[test]
fn native_rejects_web_hermite_not_legacy_ruled() {
    let mut graph = fixture();
    let baseline = evaluate_graph(&graph);
    assert_eq!(baseline.meshes[0].triangle_count(), 16);
    graph.nodes[0]
        .params
        .insert("smooth".into(), PinValue::Bool(true));
    rejected(&graph);
    graph.nodes[0]
        .params
        .insert("smooth".into(), PinValue::Bool(false));
    let mut ruled = evaluate_graph(&graph);
    // Each evaluation assigns a fresh UUID. Compare all other mesh fields.
    ruled.meshes[0].id.clone_from(&baseline.meshes[0].id);
    assert_eq!(ruled.meshes, baseline.meshes);
}

#[test]
fn resolved_smooth_wire_overrides_saved_false() {
    let mut graph = fixture();
    graph.nodes[0]
        .params
        .insert("smooth".into(), PinValue::Bool(false));
    graph.nodes.push(NodeInstance {
        id: "toggle".into(),
        kind: "input.bool_toggle".into(),
        position: [0., 0.],
        params: [("value".into(), PinValue::Bool(true))].into(),
        label: None,
    });
    graph.wires.push(Wire {
        id: "switch".into(),
        from_node: "toggle".into(),
        from_pin: "value".into(),
        to_node: "loft".into(),
        to_pin: "smooth".into(),
    });
    rejected(&graph);
}
