    use super::*;
    use crate::graph::{BlueprintGraph, NodeInstance, Wire};
    use crate::presets::preset_blueprints;

    fn mesh_is_valid(mesh: &TriMesh) -> bool {
        mesh.triangle_count() > 0
            && !mesh.indices.is_empty()
            && mesh.indices.len() % 3 == 0
            && mesh
                .positions
                .iter()
                .all(|p| p.iter().all(|x| x.is_finite()))
            && mesh.normals.iter().all(|n| n.iter().all(|x| x.is_finite()))
            && mesh
                .indices
                .iter()
                .all(|&i| (i as usize) < mesh.positions.len())
    }

    fn assert_no_errors(result: &EvaluationResult) {
        let errors: Vec<&EvalDiagnostic> = result
            .diagnostics
            .iter()
            .filter(|d| d.severity == "error")
            .collect();
        assert!(errors.is_empty(), "unexpected errors: {errors:?}");
    }

    fn assert_preset_ok(graph: &BlueprintGraph) -> EvaluationResult {
        let result = evaluate_graph(graph);
        assert_no_errors(&result);
        assert!(
            !result.timings.is_empty(),
            "preset {} produced no timings",
            graph.name
        );
        assert!(
            !result.meshes.is_empty(),
            "preset {} produced no meshes",
            graph.name
        );
        for mesh in &result.meshes {
            assert!(
                mesh_is_valid(mesh),
                "preset {} produced invalid mesh '{}'",
                graph.name,
                mesh.name
            );
        }
        result
    }

    fn has_mesh(result: &EvaluationResult, name: &str) -> bool {
        result.meshes.iter().any(|m| m.name == name)
    }

    fn node(id: &str, kind: &str, params: Vec<(&str, PinValue)>) -> NodeInstance {
        NodeInstance {
            id: id.to_string(),
            kind: kind.to_string(),
            position: [0.0, 0.0],
            params: params
                .into_iter()
                .map(|(k, v)| (k.to_string(), v))
                .collect(),
            label: None,
        }
    }

    fn wire(id: &str, from_node: &str, from_pin: &str, to_node: &str, to_pin: &str) -> Wire {
        Wire {
            id: id.to_string(),
            from_node: from_node.to_string(),
            from_pin: from_pin.to_string(),
            to_node: to_node.to_string(),
            to_pin: to_pin.to_string(),
        }
    }

    #[test]
    fn legacy_scalar_expression_uses_strict_values_without_losing_independent_outputs() {
        let mut graph = BlueprintGraph {
            version: "1".into(),
            name: "Scalar Expression effects".into(),
            description: String::new(),
            nodes: vec![
                node("start", "event.on_build", vec![]),
                node("source", "input.float_literal", vec![("value", PinValue::Float(4.))]),
                node("expression", "math.expression_scalar", vec![("expression", PinValue::String("2*x-1".into()))]),
                node("affected", "solid.box", vec![]),
                node("affected_output", "output.viewport", vec![("name", PinValue::String("Affected".into()))]),
                node("independent", "solid.box", vec![]),
                node("independent_output", "output.viewport", vec![("name", PinValue::String("Independent".into()))]),
            ],
            wires: vec![
                wire("w1", "start", "exec", "affected_output", "exec"),
                wire("w2", "affected_output", "exec", "independent_output", "exec"),
                wire("w3", "source", "value", "expression", "v0"),
                wire("w4", "expression", "result", "affected", "width"),
                wire("w5", "affected", "geometry", "affected_output", "geometry"),
                wire("w6", "independent", "geometry", "independent_output", "geometry"),
            ],
        };
        let good = evaluate_graph(&graph);
        assert_no_errors(&good);
        assert!(has_mesh(&good, "Independent"));
        let affected = good.meshes.iter().find(|mesh| mesh.name == "Affected").unwrap();
        let lo = affected.positions.iter().map(|p| p[0]).fold(f32::INFINITY, f32::min);
        let hi = affected.positions.iter().map(|p| p[0]).fold(f32::NEG_INFINITY, f32::max);
        assert_eq!(hi - lo, 7.0);

        graph.nodes.push(node("unused", "math.expression_scalar", vec![("expression", PinValue::String("1/0".into()))]));
        graph.wires.push(wire("w7", "unused", "result", "expression", "v1"));
        let unused = evaluate_graph(&graph);
        assert_eq!(unused.meshes.len(), 2);
        assert!(has_mesh(&unused, "Affected") && has_mesh(&unused, "Independent"));
        assert!(unused.diagnostics.iter().any(|d| d.severity == "error" && d.node_id.as_deref() == Some("unused")));
        graph.nodes.pop();
        graph.wires.pop();

        for invalid in ["x/0", "y", "1e999"] {
            graph.nodes[2].params.insert("expression".into(), PinValue::String(invalid.into()));
            let result = evaluate_graph(&graph);
            assert_eq!(result.meshes.len(), 1, "{invalid}");
            assert!(has_mesh(&result, "Independent"));
            assert!(result.diagnostics.iter().any(|d| d.severity == "error" && d.node_id.as_deref() == Some("expression")));
        }
        graph.nodes[2].kind = "gh.unmapped".into();
        graph.nodes[2].params.insert("gh_expression_original".into(), PinValue::String("original".into()));
        let preserved = evaluate_graph(&graph);
        assert_eq!(preserved.meshes.len(), 1);
        assert!(has_mesh(&preserved, "Independent"));
        assert!(preserved.diagnostics.iter().any(|d| d.severity == "error" && d.node_id.as_deref() == Some("expression") && d.message.contains("preserved")));
    }

    fn branch_graph(condition: bool) -> BlueprintGraph {
        let box_mesh = || PinValue::Geometry(make_box(2.0, 2.0, 2.0, Vec3::zero()));
        BlueprintGraph {
            version: "1.0".to_string(),
            name: "Branch Test".to_string(),
            description: "Branch flow test".to_string(),
            nodes: vec![
                node("event", "event.on_build", vec![]),
                node(
                    "branch",
                    "flow.branch",
                    vec![("condition", PinValue::Bool(condition))],
                ),
                node(
                    "vp_true",
                    "output.viewport",
                    vec![
                        ("geometry", box_mesh()),
                        ("name", PinValue::String("TrueBranch".to_string())),
                    ],
                ),
                node(
                    "vp_false",
                    "output.viewport",
                    vec![
                        ("geometry", box_mesh()),
                        ("name", PinValue::String("FalseBranch".to_string())),
                    ],
                ),
            ],
            wires: vec![
                wire("w1", "event", "exec", "branch", "exec"),
                wire("w2", "branch", "true_exec", "vp_true", "exec"),
                wire("w3", "branch", "false_exec", "vp_false", "exec"),
            ],
        }
    }

    fn solid_viewport_graph(id: &str, kind: &str, params: Vec<(&str, PinValue)>) -> BlueprintGraph {
        BlueprintGraph {
            version: "1.0".to_string(),
            name: "New Solid Node Test".to_string(),
            description: "Single pure solid node feeding a viewport".to_string(),
            nodes: vec![
                node(id, kind, params),
                node("vp", "output.viewport", vec![]),
            ],
            wires: vec![wire("w1", id, "geometry", "vp", "geometry")],
        }
    }

    fn assert_bbox(mesh: &TriMesh, min: Vec3, max: Vec3) {
        let bbox = mesh.bounding_box();
        for (actual, expected) in [(bbox.min, min), (bbox.max, max)] {
            assert!(
                (actual.x - expected.x).abs() < 1e-4
                    && (actual.y - expected.y).abs() < 1e-4
                    && (actual.z - expected.z).abs() < 1e-4,
                "bbox {actual:?} != {expected:?}"
            );
        }
    }

    fn single_mesh(graph: &BlueprintGraph) -> TriMesh {
        let result = evaluate_graph(graph);
        assert_no_errors(&result);
        assert_eq!(result.meshes.len(), 1);
        let mesh = result.meshes.into_iter().next().unwrap();
        assert!(mesh_is_valid(&mesh));
        mesh
    }

    fn output_value(graph: &BlueprintGraph, node_id: &str, pin_id: &str) -> PinValue {
        let mut evaluator = Evaluator::new(graph);
        evaluator.evaluate_output(node_id, pin_id)
    }

    fn curve_output(graph: &BlueprintGraph, node_id: &str) -> Curve {
        match output_value(graph, node_id, "curve") {
            PinValue::Curve(curve) => curve,
            other => panic!("expected a curve output from '{node_id}', got {other:?}"),
        }
    }

    fn float_output(graph: &BlueprintGraph, node_id: &str) -> f64 {
        match output_value(graph, node_id, "result") {
            PinValue::Float(value) => value,
            other => panic!("expected a float output from '{node_id}', got {other:?}"),
        }
    }

    fn assert_vec_approx(actual: Vec3, expected: Vec3, tol: f64) {
        assert!(
            (actual.x - expected.x).abs() < tol
                && (actual.y - expected.y).abs() < tol
                && (actual.z - expected.z).abs() < tol,
            "vec {actual:?} != {expected:?} (tol {tol})"
        );
    }


mod presets_flow;
mod solid_geometry;
mod curve_math;
mod brep_output;
mod graph_regressions;
