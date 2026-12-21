use super::*;

    #[test]
    fn math_pow_lerp_clamp_nodes() {
        let graph = BlueprintGraph {
            version: "1.0".to_string(),
            name: "Math Node Test".to_string(),
            description: "math.pow, math.lerp and math.clamp".to_string(),
            nodes: vec![
                node(
                    "pow",
                    "math.pow",
                    vec![
                        ("base", PinValue::Float(3.0)),
                        ("exp", PinValue::Float(2.0)),
                    ],
                ),
                node("pow_default", "math.pow", vec![]),
                node(
                    "lerp",
                    "math.lerp",
                    vec![
                        ("a", PinValue::Float(2.0)),
                        ("b", PinValue::Float(6.0)),
                        ("t", PinValue::Float(0.25)),
                    ],
                ),
                node(
                    "clamp_high",
                    "math.clamp",
                    vec![
                        ("value", PinValue::Float(5.0)),
                        ("min", PinValue::Float(0.0)),
                        ("max", PinValue::Float(2.0)),
                    ],
                ),
                node(
                    "clamp_low",
                    "math.clamp",
                    vec![
                        ("value", PinValue::Float(-3.0)),
                        ("min", PinValue::Float(0.0)),
                        ("max", PinValue::Float(1.0)),
                    ],
                ),
                node(
                    "clamp_swapped",
                    "math.clamp",
                    vec![
                        ("value", PinValue::Float(0.5)),
                        ("min", PinValue::Float(1.0)),
                        ("max", PinValue::Float(0.0)),
                    ],
                ),
            ],
            wires: Vec::new(),
        };
        assert!((float_output(&graph, "pow") - 9.0).abs() < 1e-9);
        // No params: catalog defaults base 2, exp 2.
        assert!((float_output(&graph, "pow_default") - 4.0).abs() < 1e-9);
        assert!((float_output(&graph, "lerp") - 3.0).abs() < 1e-9);
        assert!((float_output(&graph, "clamp_high") - 2.0).abs() < 1e-9);
        assert!((float_output(&graph, "clamp_low") - 0.0).abs() < 1e-9);
        // Inverted bounds clamp into the same range instead of panicking.
        assert!((float_output(&graph, "clamp_swapped") - 0.5).abs() < 1e-9);
    }

    #[test]
    fn graph_mapper_shapes_a_float_list() {
        fn values(graph: &BlueprintGraph, id: &str) -> Vec<f64> {
            match Evaluator::new(graph).evaluate_output(id, "values") {
                PinValue::FloatList(list) => list,
                other => panic!("expected FloatList from '{id}', got {other:?}"),
            }
        }
        let graph = BlueprintGraph {
            version: "1.0".to_string(),
            name: "Graph Mapper".to_string(),
            description: "math.graph_mapper".to_string(),
            nodes: vec![
                node(
                    "bezier",
                    "math.graph_mapper",
                    vec![
                        ("values", PinValue::FloatList(vec![0.0, 5.0, 10.0])),
                        ("kind", PinValue::String("bezier".to_string())),
                        ("p0", PinValue::Float(0.5)),
                        ("p1", PinValue::Float(0.5)),
                    ],
                ),
                node(
                    "gaussian",
                    "math.graph_mapper",
                    vec![
                        ("values", PinValue::FloatList(vec![0.0, 5.0, 10.0])),
                        ("kind", PinValue::String("gaussian".to_string())),
                        ("p0", PinValue::Float(0.5)),
                        ("p1", PinValue::Float(0.2)),
                    ],
                ),
                node(
                    "sine",
                    "math.graph_mapper",
                    vec![
                        ("values", PinValue::FloatList(vec![0.0, 1.0])),
                        ("kind", PinValue::String("sine".to_string())),
                        ("p0", PinValue::Float(0.0)),
                        ("p1", PinValue::Float(0.5)),
                    ],
                ),
                node(
                    "power",
                    "math.graph_mapper",
                    vec![
                        ("values", PinValue::FloatList(vec![0.0, 5.0, 10.0])),
                        ("kind", PinValue::String("power".to_string())),
                        ("p0", PinValue::Float(2.0)),
                        ("p1", PinValue::Float(0.0)),
                    ],
                ),
                node(
                    "unknown",
                    "math.graph_mapper",
                    vec![
                        ("values", PinValue::FloatList(vec![1.0, 2.0, 3.0])),
                        ("kind", PinValue::String("spiral".to_string())),
                    ],
                ),
                node(
                    "default_kind",
                    "math.graph_mapper",
                    vec![("values", PinValue::FloatList(vec![0.0, 10.0]))],
                ),
            ],
            wires: Vec::new(),
        };

        // bezier with p0 = p1 = 0.5 is the identity over normalized input.
        let bezier = values(&graph, "bezier");
        assert_eq!(bezier.len(), 3);
        assert!((bezier[0] - 0.0).abs() < 1e-6);
        assert!((bezier[1] - 0.5).abs() < 1e-6);
        assert!((bezier[2] - 1.0).abs() < 1e-6);

        // gaussian peaks at the middle (t = 0.5 = p0) and falls off.
        let gaussian = values(&graph, "gaussian");
        assert!(gaussian[1] > gaussian[0] && gaussian[1] > gaussian[2]);
        assert!((gaussian[1] - 1.0).abs() < 1e-6);

        // sine from 0 to pi at t = 0..1 gives 0 and 1.
        let sine = values(&graph, "sine");
        assert!((sine[0] - 0.0).abs() < 1e-6);
        assert!((sine[1] - 1.0).abs() < 1e-6);

        // power t^2 over 0, 0.5, 1 gives 0, 0.25, 1.
        let power = values(&graph, "power");
        assert!((power[0] - 0.0).abs() < 1e-6);
        assert!((power[1] - 0.25).abs() < 1e-6);
        assert!((power[2] - 1.0).abs() < 1e-6);

        // Unknown kind leaves values unchanged.
        let unknown = values(&graph, "unknown");
        assert_eq!(unknown, vec![1.0, 2.0, 3.0]);

        // Missing kind defaults to bezier (identity).
        let default_kind = values(&graph, "default_kind");
        assert!((default_kind[0] - 0.0).abs() < 1e-6);
        assert!((default_kind[1] - 1.0).abs() < 1e-6);
    }

    #[test]
    fn curve_plane_polyline_nurbs_and_rotate_axis_nodes() {
        let graph = BlueprintGraph {
            version: "1.0".to_string(),
            name: "New Curve Node Test".to_string(),
            description: "Plane curves, JSON points and curve rotation".to_string(),
            nodes: vec![
                node(
                    "arc_plane",
                    "curve.arc_plane",
                    vec![
                        ("plane", PinValue::Plane(Plane::xz())),
                        ("radius", PinValue::Float(5.0)),
                        ("start_deg", PinValue::Float(0.0)),
                        ("end_deg", PinValue::Float(180.0)),
                        ("segments", PinValue::Int(24)),
                    ],
                ),
                node(
                    "circle_plane",
                    "curve.circle_plane",
                    vec![
                        ("plane", PinValue::Plane(Plane::xz())),
                        ("radius", PinValue::Float(2.0)),
                        ("segments", PinValue::Int(8)),
                    ],
                ),
                node(
                    "rectangle_plane",
                    "curve.rectangle_plane",
                    vec![
                        ("plane", PinValue::Plane(Plane::xz())),
                        ("width", PinValue::Float(4.0)),
                        ("depth", PinValue::Float(2.0)),
                    ],
                ),
                node("polyline_default", "curve.polyline", vec![]),
                node(
                    "polyline_obj",
                    "curve.polyline",
                    vec![
                        (
                            "points_json",
                            PinValue::String(
                                "[{\"x\":0,\"y\":1,\"z\":2},{\"x\":3,\"y\":4,\"z\":5}]".to_string(),
                            ),
                        ),
                        ("closed", PinValue::Bool(true)),
                    ],
                ),
                node("nurbs_default", "curve.nurbs_points", vec![]),
                node(
                    "line",
                    "curve.line",
                    vec![
                        ("start", PinValue::Vec3(Vec3::new(1.0, 0.0, 0.0))),
                        ("end", PinValue::Vec3(Vec3::new(2.0, 0.0, 0.0))),
                    ],
                ),
                node("rotated", "curve.rotate_axis", vec![]),
            ],
            wires: vec![wire("w1", "line", "curve", "rotated", "curve")],
        };

        // Vertical XZ arc: y == 0 everywhere, peak z == radius.
        let arc = curve_output(&graph, "arc_plane");
        assert_eq!(arc.points.len(), 25);
        assert_eq!(arc.kind, CurveKind::Arc);
        for point in &arc.points {
            assert!(
                point.y.abs() < 1e-9,
                "arc point {point:?} leaves the XZ plane"
            );
        }
        assert_vec_approx(arc.points[0], Vec3::new(5.0, 0.0, 0.0), 1e-9);
        assert_vec_approx(arc.points[24], Vec3::new(-5.0, 0.0, 0.0), 1e-9);
        let peak = arc
            .points
            .iter()
            .map(|p| p.z)
            .fold(f64::NEG_INFINITY, f64::max);
        assert!((peak - 5.0).abs() < 1e-9, "arc peak {peak}");

        let circle = curve_output(&graph, "circle_plane");
        assert_eq!(circle.points.len(), 8);
        assert!(circle.closed);
        for point in &circle.points {
            assert!(
                point.y.abs() < 1e-9,
                "circle point {point:?} leaves the XZ plane"
            );
        }
        assert_vec_approx(circle.points[0], Vec3::new(2.0, 0.0, 0.0), 1e-9);
        assert_vec_approx(circle.points[4], Vec3::new(-2.0, 0.0, 0.0), 1e-9);

        let rectangle = curve_output(&graph, "rectangle_plane");
        assert_eq!(rectangle.points.len(), 4);
        assert!(rectangle.closed);
        assert_vec_approx(rectangle.points[0], Vec3::new(-2.0, 0.0, -1.0), 1e-9);
        assert_vec_approx(rectangle.points[2], Vec3::new(2.0, 0.0, 1.0), 1e-9);
        assert!((rectangle.length() - 12.0).abs() < 1e-9);

        // No params: catalog default JSON points.
        let polyline = curve_output(&graph, "polyline_default");
        assert_eq!(polyline.kind, CurveKind::Polyline);
        assert!(!polyline.closed);
        assert_eq!(
            polyline.points,
            vec![
                Vec3::new(0.0, 0.0, 0.0),
                Vec3::new(5.0, 0.0, 0.0),
                Vec3::new(5.0, 0.0, 5.0),
            ]
        );

        let obj = curve_output(&graph, "polyline_obj");
        assert!(obj.closed);
        assert_eq!(
            obj.points,
            vec![Vec3::new(0.0, 1.0, 2.0), Vec3::new(3.0, 4.0, 5.0)]
        );

        // No params: catalog default control points sampled 32 times.
        let nurbs = curve_output(&graph, "nurbs_default");
        assert_eq!(nurbs.kind, CurveKind::Nurbs);
        assert_eq!(nurbs.points.len(), 32);
        assert_vec_approx(nurbs.points[0], Vec3::new(0.0, 0.0, 0.0), 1e-9);
        assert_vec_approx(nurbs.points[31], Vec3::new(8.0, 0.0, 0.0), 1e-9);

        // No params on the rotation node: origin (0,0,0), axis +Z, 90 degrees.
        let rotated = curve_output(&graph, "rotated");
        assert_vec_approx(rotated.points[0], Vec3::new(0.0, 1.0, 0.0), 1e-9);
        assert_vec_approx(rotated.points[1], Vec3::new(0.0, 2.0, 0.0), 1e-9);
    }

    #[test]
    fn arc_plane_sweep_rect_vertical_arch() {
        let graph = BlueprintGraph {
            version: "1.0".to_string(),
            name: "Sweep Node Test".to_string(),
            description: "XZ arc swept with a rectangular section".to_string(),
            nodes: vec![
                node(
                    "arc",
                    "curve.arc_plane",
                    vec![
                        ("plane", PinValue::Plane(Plane::xz())),
                        ("radius", PinValue::Float(5.0)),
                        ("start_deg", PinValue::Float(0.0)),
                        ("end_deg", PinValue::Float(180.0)),
                        ("segments", PinValue::Int(24)),
                    ],
                ),
                node(
                    "sweep",
                    "solid.sweep_rect",
                    vec![
                        ("width", PinValue::Float(0.4)),
                        ("depth", PinValue::Float(0.2)),
                        ("up", PinValue::Vec3(Vec3::new(0.0, 1.0, 0.0))),
                    ],
                ),
                node("vp", "output.viewport", vec![]),
            ],
            wires: vec![
                wire("w1", "arc", "curve", "sweep", "curve"),
                wire("w2", "sweep", "geometry", "vp", "geometry"),
            ],
        };
        let mesh = single_mesh(&graph);
        assert_eq!(mesh.name, "Sweep");
        // Width (0.4) lies in the XZ arch plane, depth (0.2) along Y.
        let bbox = mesh.bounding_box();
        assert!((bbox.min.x - (-5.2)).abs() < 0.02, "min.x {}", bbox.min.x);
        assert!((bbox.max.x - 5.2).abs() < 0.02, "max.x {}", bbox.max.x);
        assert!((bbox.min.y - (-0.1)).abs() < 1e-4, "min.y {}", bbox.min.y);
        assert!((bbox.max.y - 0.1).abs() < 1e-4, "max.y {}", bbox.max.y);
        assert!(bbox.min.z.abs() < 0.02, "min.z {}", bbox.min.z);
        assert!((bbox.max.z - 5.2).abs() < 0.02, "max.z {}", bbox.max.z);
        let (volume, _) = tomo_geom::mesh_volume_and_area(&mesh);
        assert!(volume > 1.1 && volume < 1.4, "sweep volume {volume}");
    }

    #[test]
    fn beam_node_params_and_defaults() {
        let mesh = single_mesh(&solid_viewport_graph(
            "beam",
            "solid.beam",
            vec![
                ("start", PinValue::Vec3(Vec3::zero())),
                ("end", PinValue::Vec3(Vec3::new(0.0, 0.0, 5.0))),
                ("width", PinValue::Float(0.4)),
                ("depth", PinValue::Float(0.4)),
                ("end_width", PinValue::Float(0.0)),
                ("end_depth", PinValue::Float(0.0)),
            ],
        ));
        assert_eq!(mesh.name, "Beam");
        assert_eq!(mesh.triangle_count(), 12);
        assert_bbox(&mesh, Vec3::new(-0.2, -0.2, 0.0), Vec3::new(0.2, 0.2, 5.0));
        let (volume, _) = tomo_geom::mesh_volume_and_area(&mesh);
        assert!((volume - 0.8).abs() < 1e-4, "volume {volume}");

        // No params: catalog defaults are the same vertical 0.4 x 0.4 beam.
        let mesh = single_mesh(&solid_viewport_graph("beam", "solid.beam", vec![]));
        assert_bbox(&mesh, Vec3::new(-0.2, -0.2, 0.0), Vec3::new(0.2, 0.2, 5.0));
    }

    #[test]
    fn loft_sections_node_lofts_two_rectangles() {
        let graph = BlueprintGraph {
            version: "1.0".to_string(),
            name: "Loft Sections Node Test".to_string(),
            description: "Two rectangle sections lofted into a capped frustum".to_string(),
            nodes: vec![
                node(
                    "bottom",
                    "curve.rectangle",
                    vec![
                        ("center", PinValue::Vec3(Vec3::zero())),
                        ("width", PinValue::Float(2.0)),
                        ("depth", PinValue::Float(2.0)),
                    ],
                ),
                node(
                    "top",
                    "curve.rectangle",
                    vec![
                        ("center", PinValue::Vec3(Vec3::new(0.0, 0.0, 3.0))),
                        ("width", PinValue::Float(4.0)),
                        ("depth", PinValue::Float(4.0)),
                    ],
                ),
                node("loft", "solid.loft_sections", vec![]),
                node("vp", "output.viewport", vec![]),
            ],
            wires: vec![
                wire("w1", "bottom", "curve", "loft", "a"),
                wire("w2", "top", "curve", "loft", "b"),
                wire("w3", "loft", "geometry", "vp", "geometry"),
            ],
        };
        let mesh = single_mesh(&graph);
        assert_eq!(mesh.name, "Loft");
        assert_eq!(mesh.triangle_count(), 16);
        assert_bbox(&mesh, Vec3::new(-2.0, -2.0, 0.0), Vec3::new(2.0, 2.0, 3.0));
        // A1 = 4, A2 = 16, L = 3 -> 3/3 * (4 + 16 + 8) = 28.
        let (volume, _) = tomo_geom::mesh_volume_and_area(&mesh);
        assert!((volume - 28.0).abs() < 1e-4, "volume {volume}");
    }

    #[test]
    fn transform_rotate_axis_node_rotates_around_x() {
        let graph = BlueprintGraph {
            version: "1.0".to_string(),
            name: "Rotate Axis Node Test".to_string(),
            description: "Box rotated 90 degrees about the X axis".to_string(),
            nodes: vec![
                node(
                    "box",
                    "solid.box",
                    vec![
                        ("width", PinValue::Float(2.0)),
                        ("depth", PinValue::Float(2.0)),
                        ("height", PinValue::Float(2.0)),
                        ("center", PinValue::Vec3(Vec3::new(0.0, 3.0, 0.0))),
                    ],
                ),
                node(
                    "rotated",
                    "transform.rotate_axis",
                    vec![
                        ("origin", PinValue::Vec3(Vec3::zero())),
                        ("axis", PinValue::Vec3(Vec3::unit_x())),
                        ("angle_deg", PinValue::Float(90.0)),
                    ],
                ),
                node("vp", "output.viewport", vec![]),
            ],
            wires: vec![
                wire("w1", "box", "geometry", "rotated", "geometry"),
                wire("w2", "rotated", "geometry", "vp", "geometry"),
            ],
        };
        let mesh = single_mesh(&graph);
        assert_eq!(mesh.triangle_count(), 12);
        // (x, y, z) -> (x, -z, y): y in 2..4 becomes z, z in -1..1 becomes -y.
        assert_bbox(&mesh, Vec3::new(-1.0, -1.0, 2.0), Vec3::new(1.0, 1.0, 4.0));
        let (volume, _) = tomo_geom::mesh_volume_and_area(&mesh);
        assert!((volume - 8.0).abs() < 1e-4, "volume {volume}");
    }

