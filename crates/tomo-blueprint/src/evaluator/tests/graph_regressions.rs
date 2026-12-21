use super::*;

    #[test]
    fn move_polymorphic_curve_rectangle_to_extrude_and_geometry_preserved() {
        // Curve case: Rectangle -> Move -> Extrude. The Move input pin is
        // catalogued as Geometry, but the wired value is a Curve, so Move
        // must return the translated Curve (closed/kind intact) instead of
        // an empty mesh — otherwise Extrude would receive no profile.
        let graph = BlueprintGraph {
            version: "1.0".to_string(),
            name: "Polymorphic Move Curve Test".to_string(),
            description: "curve.rectangle -> transform.move -> solid.extrude".to_string(),
            nodes: vec![
                node("event", "event.on_build", vec![]),
                node(
                    "rect",
                    "curve.rectangle",
                    vec![
                        ("center", PinValue::Vec3(Vec3::zero())),
                        ("width", PinValue::Float(4.0)),
                        ("depth", PinValue::Float(2.0)),
                    ],
                ),
                node(
                    "move",
                    "transform.move",
                    vec![("offset", PinValue::Vec3(Vec3::new(1.0, 2.0, 5.0)))],
                ),
                node(
                    "extrude",
                    "solid.extrude",
                    vec![
                        ("direction", PinValue::Vec3(Vec3::new(0.0, 0.0, 3.0))),
                        ("cap", PinValue::Bool(true)),
                    ],
                ),
                node("cp", "output.curve_preview", vec![]),
                node(
                    "vp",
                    "output.viewport",
                    vec![("name", PinValue::String("MovedExtrude".to_string()))],
                ),
            ],
            wires: vec![
                wire("w1", "event", "exec", "vp", "exec"),
                wire("w2", "event", "exec", "cp", "exec"),
                wire("w3", "rect", "curve", "move", "geometry"),
                wire("w4", "move", "geometry", "extrude", "curve"),
                wire("w5", "move", "geometry", "cp", "curve"),
                wire("w6", "extrude", "geometry", "vp", "geometry"),
            ],
        };
        let result = evaluate_graph(&graph);
        assert_no_errors(&result);
        // The moved curve preview proves Move returned a translated Curve
        // with its properties intact, not a flattened/empty mesh.
        assert_eq!(result.curves.len(), 1);
        let moved = &result.curves[0];
        assert_eq!(moved.kind, CurveKind::Rectangle);
        assert!(moved.closed);
        assert_eq!(moved.points.len(), 4);
        assert_vec_approx(moved.points[0], Vec3::new(-1.0, 1.0, 5.0), 1e-9);
        assert_vec_approx(moved.points[2], Vec3::new(3.0, 3.0, 5.0), 1e-9);
        // Extrude consumed that curve: a capped solid from z=5 to z=8 over
        // the translated rectangle footprint (x -1..3, y 1..3).
        assert_eq!(result.meshes.len(), 1);
        assert!(has_mesh(&result, "MovedExtrude"));
        let mesh = &result.meshes[0];
        assert!(mesh_is_valid(mesh));
        let bbox = mesh.bounding_box();
        assert!((bbox.min.x + 1.0).abs() < 1e-6, "min.x {}", bbox.min.x);
        assert!((bbox.max.x - 3.0).abs() < 1e-6, "max.x {}", bbox.max.x);
        assert!((bbox.min.y - 1.0).abs() < 1e-6, "min.y {}", bbox.min.y);
        assert!((bbox.max.y - 3.0).abs() < 1e-6, "max.y {}", bbox.max.y);
        assert!((bbox.min.z - 5.0).abs() < 1e-6, "min.z {}", bbox.min.z);
        assert!((bbox.max.z - 8.0).abs() < 1e-6, "max.z {}", bbox.max.z);

        // Geometry case preserved: a mesh input still moves as Geometry,
        // with normals and mesh properties untouched by the translation.
        let mut source = make_box(2.0, 2.0, 2.0, Vec3::zero());
        source.name = "KeepMe".to_string();
        source.layer = "KeepLayer".to_string();
        source.color = [10, 20, 30];
        let source_normals = source.normals.clone();
        let graph = BlueprintGraph {
            version: "1.0".to_string(),
            name: "Polymorphic Move Geometry Test".to_string(),
            description: "transform.move on a Geometry mesh".to_string(),
            nodes: vec![
                node(
                    "move",
                    "transform.move",
                    vec![
                        ("geometry", PinValue::Geometry(source)),
                        ("offset", PinValue::Vec3(Vec3::new(0.0, 0.0, 7.0))),
                    ],
                ),
                node("vp", "output.viewport", vec![]),
            ],
            wires: vec![wire("w1", "move", "geometry", "vp", "geometry")],
        };
        let result = evaluate_graph(&graph);
        assert_no_errors(&result);
        assert_eq!(result.meshes.len(), 1);
        let mesh = &result.meshes[0];
        assert!(mesh_is_valid(mesh));
        assert_eq!(mesh.name, "KeepMe");
        assert_eq!(mesh.layer, "KeepLayer");
        assert_eq!(mesh.color, [10, 20, 30]);
        assert_eq!(mesh.normals, source_normals, "translation must not touch normals");
        let bbox = mesh.bounding_box();
        assert!((bbox.min.z - 6.0).abs() < 1e-6, "min.z {}", bbox.min.z);
        assert!((bbox.max.z - 8.0).abs() < 1e-6, "max.z {}", bbox.max.z);
    }

    #[test]
    fn b1_first_input_survives_reorder_disconnect_and_reload() {
        let mut graph = BlueprintGraph {
            version: "1.0".into(),
            name: "Legacy multi-source".into(),
            description: String::new(),
            nodes: vec![
                node("A", "list.series", vec![("start", PinValue::Float(1.0)), ("count", PinValue::Int(2))]),
                node("B", "list.series", vec![("start", PinValue::Float(3.0)), ("count", PinValue::Int(1))]),
                node("count", "list.length", vec![]),
            ],
            wires: vec![
                wire("wa", "A", "values", "count", "values"),
                wire("wb", "B", "values", "count", "values"),
            ],
        };
        for (length, used, ignored) in [(2, "wa", "wb"), (1, "wb", "wa")] {
            let saved = serde_json::to_string(&graph).unwrap();
            let loaded: BlueprintGraph = serde_json::from_str(&saved).unwrap();
            let mut evaluator = Evaluator::new(&loaded);
            assert_eq!(evaluator.evaluate_output("count", "count").as_i64(), Some(length));
            assert_eq!(evaluator.diagnostics.len(), 1);
            let d = &evaluator.diagnostics[0];
            assert_eq!(d.node_id.as_deref(), Some("count"));
            assert_eq!(d.severity, "warning");
            for part in ["count.values", "A.values", "B.values", "FloatList"] {
                assert!(d.message.contains(part));
            }
            assert!(d.message.contains(&format!("first saved wire {used}")));
            assert!(d.message.contains(&format!("Ignored wire {ignored}")));
            assert_eq!(loaded, graph);
            graph.wires.reverse();
        }
        graph.wires.remove(0);
        let mut evaluator = Evaluator::new(&graph);
        assert_eq!(evaluator.evaluate_output("count", "count").as_i64(), Some(1));
        assert!(evaluator.diagnostics.is_empty());
    }

    #[test]
    fn b1_scalar_duplicates_warn_once_per_shadowed_wire_not_exec() {
        let graph = BlueprintGraph {
            version: "1.0".into(),
            name: "Legacy scalar".into(),
            description: String::new(),
            nodes: vec![
                node("count", "list.length", vec![]),
                node("box", "solid.box", vec![]),
                node("event", "event.on_build", vec![]),
                node("vp", "output.viewport", vec![]),
            ],
            wires: vec![
                wire("width", "count", "count", "box", "width"),
                wire("ignored-1", "count", "count", "box", "width"),
                wire("ignored-2", "count", "count", "box", "width"),
                wire("run-1", "event", "exec", "vp", "exec"),
                wire("run-2", "event", "exec", "vp", "exec"),
            ],
        };
        let evaluator = Evaluator::new(&graph);
        assert_eq!(evaluator.diagnostics.len(), 2);
        for (i, d) in evaluator.diagnostics.iter().enumerate() {
            assert!(d.message.contains("box.width"));
            assert!(d.message.contains(&format!("ignored-{}", i + 1)));
        }
    }

    #[test]
    fn extrude_refuses_curve_list_instead_of_using_only_the_first_profile() {
        let mut graph = BlueprintGraph {
            version: "1.0".into(),
            name: "Single profile only".into(),
            description: String::new(),
            nodes: vec![
                node("event", "event.on_build", vec![]),
                node("a", "curve.rectangle", vec![]),
                node("b", "curve.rectangle", vec![]),
                node("collect", "list.collect_curves", vec![]),
                node("wall", "solid.extrude", vec![]),
                node("vp", "output.viewport", vec![]),
            ],
            wires: vec![
                wire("exec", "event", "exec", "vp", "exec"),
                wire("output", "wall", "geometry", "vp", "geometry"),
                wire("profiles", "collect", "curves", "wall", "curve"),
            ],
        };
        // Cardinality is a property of the port, not the current list length.
        for count in 0..=2 {
            let result = evaluate_graph(&graph);
            assert!(result.meshes.iter().all(|m| m.positions.is_empty()));
            assert!(result.diagnostics.iter().any(|d| {
                d.node_id.as_deref() == Some("wall")
                    && d.severity == "warning"
                    && d.message.contains("Wire profiles: collect.curves → wall.curve")
                    && d.message.contains("CurveList")
            }));
            if count == 0 {
                graph.wires.push(wire("first", "a", "curve", "collect", "c0"));
            } else if count == 1 {
                graph.wires.push(wire("second", "b", "curve", "collect", "c1"));
            }
        }
    }

    #[test]
    fn extrude_diagnoses_a_mesh_on_a_polymorphic_move_wire() {
        let graph = BlueprintGraph {
            version: "1.0".to_string(),
            name: "Extrude requires a curve".to_string(),
            description: String::new(),
            nodes: vec![
                node("event", "event.on_build", vec![]),
                node(
                    "move",
                    "transform.move",
                    vec![("geometry", PinValue::Geometry(make_box(2.0, 2.0, 2.0, Vec3::zero())))],
                ),
                node("extrude", "solid.extrude", vec![]),
                node("vp", "output.viewport", vec![]),
            ],
            wires: vec![
                wire("w1", "event", "exec", "vp", "exec"),
                wire("w2", "move", "geometry", "extrude", "curve"),
                wire("w3", "extrude", "geometry", "vp", "geometry"),
            ],
        };
        let result = evaluate_graph(&graph);
        assert!(result.meshes.iter().all(|mesh| mesh.positions.is_empty()));
        assert!(result.diagnostics.iter().any(|d| {
            d.node_id.as_deref() == Some("extrude")
                && d.severity == "error"
                && d.message.contains("received Geometry")
                && d.message.contains("Wire w2: move.geometry → extrude.curve")
        }));
    }

    #[test]
    fn viewport_without_brep_input_keeps_legacy_mesh_path() {
        // A viewport with no exact geometry must behave exactly as
        // before: the legacy geometry path runs, nothing lands in
        // `nurbs_solids`, and no error is raised.
        let graph = BlueprintGraph {
            version: "1.0".to_string(),
            name: "Empty Viewport Test".to_string(),
            description: "No geometry wired".to_string(),
            nodes: vec![
                node("event", "event.on_build", vec![]),
                node("vp", "output.viewport", vec![]),
            ],
            wires: vec![wire("w1", "event", "exec", "vp", "exec")],
        };
        let result = evaluate_graph(&graph);
        assert_no_errors(&result);
        assert!(result.nurbs_solids.is_empty());
        assert!(result.nurbs_curves.is_empty());
    }

    #[test]
    fn empty_graph_warns() {
        let graph = BlueprintGraph {
            version: "1.0".to_string(),
            name: "Empty".to_string(),
            description: String::new(),
            nodes: Vec::new(),
            wires: Vec::new(),
        };
        let result = evaluate_graph(&graph);
        assert!(result.meshes.is_empty());
        assert!(!result.diagnostics.is_empty());
    }
