use super::*;

    #[test]
    fn all_presets_evaluate_without_errors() {
        let presets = preset_blueprints();
        assert_eq!(presets.len(), 5);
        for graph in &presets {
            assert_preset_ok(graph);
        }
    }

    #[test]
    fn twisted_tower_preset_contents() {
        let graph = preset_blueprints()
            .into_iter()
            .find(|g| g.name == "Twisted Parametric Tower")
            .expect("tower preset");
        let result = assert_preset_ok(&graph);
        assert!(has_mesh(&result, "TowerFacade"));
        assert!(has_mesh(&result, "StructuralCore"));
        assert!(has_mesh(&result, "Plinth"));
        assert!(!result.freecad_sync_requested);
    }

    #[test]
    fn pavilion_preset_contents() {
        let graph = preset_blueprints()
            .into_iter()
            .find(|g| g.name == "Ribbed Parametric Pavilion")
            .expect("pavilion preset");
        let result = assert_preset_ok(&graph);
        assert!(has_mesh(&result, "TimberRibs"));
        assert!(has_mesh(&result, "Deck"));
        assert!(!result.curves.is_empty(), "curve preview missing");
    }

    #[test]
    fn flange_preset_contents() {
        let graph = preset_blueprints()
            .into_iter()
            .find(|g| g.name == "Mechanical Flange")
            .expect("flange preset");
        let result = assert_preset_ok(&graph);
        assert!(has_mesh(&result, "FlangeBody"));
        assert!(has_mesh(&result, "BoltPattern"));
        assert!(!result.freecad_sync_requested);
    }

    #[test]
    fn legacy_freecad_sync_node_is_noop_passthrough() {
        // Old graphs may still contain the retired `freecad.sync` node:
        // it must load, pass exec through to downstream nodes, produce
        // no error, and never request a sync.
        let graph = BlueprintGraph {
            version: "1.0".to_string(),
            name: "Legacy FreeCAD Test".to_string(),
            description: "Legacy retired node passthrough".to_string(),
            nodes: vec![
                node("event", "event.on_build", vec![]),
                node(
                    "legacy_sync",
                    "freecad.sync",
                    vec![("enabled", PinValue::Bool(true))],
                ),
                node(
                    "vp_after",
                    "output.viewport",
                    vec![
                        (
                            "geometry",
                            PinValue::Geometry(make_box(2.0, 2.0, 2.0, Vec3::zero())),
                        ),
                        ("name", PinValue::String("AfterLegacy".to_string())),
                    ],
                ),
            ],
            wires: vec![
                wire("w1", "event", "exec", "legacy_sync", "exec"),
                wire("w2", "legacy_sync", "exec", "vp_after", "exec"),
            ],
        };
        // Legacy graph load: JSON round-trip parses the retired kind.
        let text = serde_json::to_string(&graph).unwrap();
        let loaded: BlueprintGraph = serde_json::from_str(&text).unwrap();
        let result = evaluate_graph(&loaded);
        assert_no_errors(&result);
        assert!(has_mesh(&result, "AfterLegacy"));
        assert!(!result.freecad_sync_requested);
    }

    #[test]
    fn branch_flow_selects_true_path() {
        let result = evaluate_graph(&branch_graph(true));
        assert_no_errors(&result);
        assert!(has_mesh(&result, "TrueBranch"));
        assert!(!has_mesh(&result, "FalseBranch"));
    }

    #[test]
    fn branch_flow_selects_false_path() {
        let result = evaluate_graph(&branch_graph(false));
        assert_no_errors(&result);
        assert!(has_mesh(&result, "FalseBranch"));
        assert!(!has_mesh(&result, "TrueBranch"));
    }

    #[test]
    fn fallback_without_event_executes_viewport_with_lazy_slider() {
        let graph = BlueprintGraph {
            version: "1.0".to_string(),
            name: "Fallback Test".to_string(),
            description: "No event; viewport fallback".to_string(),
            nodes: vec![
                node(
                    "width_slider",
                    "input.float_slider",
                    vec![
                        ("value", PinValue::Float(4.0)),
                        ("min", PinValue::Float(0.0)),
                        ("max", PinValue::Float(10.0)),
                    ],
                ),
                node(
                    "box",
                    "solid.box",
                    vec![
                        ("depth", PinValue::Float(3.0)),
                        ("height", PinValue::Float(2.0)),
                        ("center", PinValue::Vec3(Vec3::zero())),
                    ],
                ),
                node(
                    "vp",
                    "output.viewport",
                    vec![("name", PinValue::String("SlidBox".to_string()))],
                ),
            ],
            wires: vec![
                wire("w1", "width_slider", "value", "box", "width"),
                wire("w2", "box", "geometry", "vp", "geometry"),
            ],
        };
        let result = evaluate_graph(&graph);
        assert_no_errors(&result);
        assert_eq!(result.meshes.len(), 1);
        let mesh = &result.meshes[0];
        assert!(mesh_is_valid(mesh));
        let min_x = mesh
            .positions
            .iter()
            .map(|p| p[0])
            .fold(f32::INFINITY, f32::min);
        let max_x = mesh
            .positions
            .iter()
            .map(|p| p[0])
            .fold(f32::NEG_INFINITY, f32::max);
        assert!(
            (max_x - min_x - 4.0).abs() < 1e-4,
            "box width {min_x}..{max_x}"
        );
    }

    #[test]
    fn pure_cycle_is_reported_not_hung() {
        let graph = BlueprintGraph {
            version: "1.0".to_string(),
            name: "Cycle Test".to_string(),
            description: "Pure cycle".to_string(),
            nodes: vec![
                node("add_a", "math.add", vec![("b", PinValue::Float(1.0))]),
                node("add_b", "math.add", vec![("b", PinValue::Float(2.0))]),
                node(
                    "box",
                    "solid.box",
                    vec![
                        ("depth", PinValue::Float(2.0)),
                        ("height", PinValue::Float(2.0)),
                        ("center", PinValue::Vec3(Vec3::zero())),
                    ],
                ),
                node(
                    "vp",
                    "output.viewport",
                    vec![("name", PinValue::String("CycleBox".to_string()))],
                ),
            ],
            wires: vec![
                wire("w1", "add_b", "result", "add_a", "a"),
                wire("w2", "add_a", "result", "add_b", "a"),
                wire("w3", "add_a", "result", "box", "width"),
                wire("w4", "box", "geometry", "vp", "geometry"),
            ],
        };
        let result = evaluate_graph(&graph);
        assert!(
            result
                .diagnostics
                .iter()
                .any(|d| d.severity == "error" && d.message.contains("Cycle")),
            "expected cycle diagnostic, got {:?}",
            result.diagnostics
        );
    }

    #[test]
    fn preset_json_round_trip() {
        for graph in preset_blueprints() {
            let text = serde_json::to_string(&graph).unwrap();
            let back: BlueprintGraph = serde_json::from_str(&text).unwrap();
            assert_eq!(graph, back);
            let result = evaluate_graph(&back);
            assert_no_errors(&result);
            assert!(!result.meshes.is_empty());
        }
    }



    #[test]
    fn finite_viewport_fanout_is_not_limited_to_256_outputs() {
        let mut graph = BlueprintGraph {
            version: "1.0".into(),
            name: "Large finite viewport fanout".into(),
            description: String::new(),
            nodes: vec![node("box", "solid.box", vec![])],
            wires: vec![],
        };
        for i in 0..300 {
            let id = format!("out-{i}");
            graph.nodes.push(node(
                &id,
                "output.viewport",
                vec![("name", PinValue::String(id.clone()))],
            ));
            graph.wires.push(wire(&format!("data-{i}"), "box", "geometry", &id, "geometry"));
        }
        let result = evaluate_graph(&graph);
        assert_no_errors(&result);
        assert_eq!(result.meshes.len(), 300);
        for (i, mesh) in result.meshes.iter().enumerate() {
            assert_eq!(mesh.name, format!("out-{i}"));
        }
    }

    #[test]
    fn deep_finite_exec_sequence_finishes_instead_of_budget_rejection() {
        let mut graph = BlueprintGraph {
            version: "1.0".into(),
            name: "Deep finite execution sequence".into(),
            description: String::new(),
            nodes: vec![node("start", "event.on_build", vec![]), node("box", "solid.box", vec![])],
            wires: vec![],
        };
        let mut previous = "start".to_owned();
        let mut pin = "exec";
        for i in 0..1024 {
            let id = format!("sequence-{i}");
            graph.nodes.push(node(&id, "flow.sequence", vec![]));
            graph.wires.push(wire(&format!("step-{i}"), &previous, pin, &id, "exec"));
            previous = id;
            pin = "then_0";
        }
        graph.nodes.push(node("finish", "output.viewport", vec![("name", PinValue::String("Finished".into()))]));
        graph.wires.push(wire("last", &previous, pin, "finish", "exec"));
        graph.wires.push(wire("data", "box", "geometry", "finish", "geometry"));
        let result = evaluate_graph(&graph);
        assert_no_errors(&result);
        assert_eq!(result.meshes.len(), 1);
        assert_eq!(result.meshes[0].name, "Finished");
    }

    #[test]
    fn exec_cycle_is_diagnosed_without_losing_healthy_siblings_or_dag_revisits() {
        let mut graph = BlueprintGraph {
            version: "1.0".into(),
            name: "Cycle and DAG fanout".into(),
            description: String::new(),
            nodes: vec![
                node("start", "event.on_build", vec![]),
                node("sequence", "flow.sequence", vec![]),
                node("cyclic", "flow.sequence", vec![]),
                node("box", "solid.box", vec![]),
            ],
            wires: vec![
                wire("root", "start", "exec", "sequence", "exec"),
                wire("cycle_branch", "sequence", "then_0", "cyclic", "exec"),
                wire("cycle_back", "cyclic", "then_0", "cyclic", "exec"),
                wire("healthy_1", "sequence", "then_1", "first", "exec"),
                wire("healthy_2", "sequence", "then_2", "second", "exec"),
                wire("shared_1", "first", "exec", "shared", "exec"),
                wire("shared_2", "second", "exec", "shared", "exec"),
            ],
        };
        for id in ["first", "second", "shared"] {
            graph.nodes.push(node(id, "output.viewport", vec![("name", PinValue::String(id.into()))]));
            graph.wires.push(wire(&format!("data-{id}"), "box", "geometry", id, "geometry"));
        }
        let result = evaluate_graph(&graph);
        let errors = result.diagnostics.iter().filter(|d| d.severity == "error").collect::<Vec<_>>();
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert_eq!(errors[0].node_id.as_deref(), Some("cyclic"));
        assert!(errors[0].message.to_lowercase().contains("cycle"));
        let names = result.meshes.iter().map(|m| m.name.as_str()).collect::<Vec<_>>();
        assert_eq!(names, ["first", "shared", "second", "shared"]);
    }
