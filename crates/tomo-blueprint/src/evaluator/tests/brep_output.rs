use super::*;

    #[test]
    fn pin_coercion_helpers_lift_and_tessellate() {
        // pin_as_mesh tessellates a B-Rep with smooth normals.
        let brep = BrepSolid::cylinder(Vec3::zero(), 2.0, 4.0);
        let mesh = pin_as_mesh(&PinValue::Brep(brep.clone())).expect("brep tessellates");
        assert!(mesh_is_valid(&mesh));
        assert!(mesh.triangle_count() > 8);
        assert_eq!(mesh.normals.len(), mesh.positions.len());
        // BrepList tessellates into one merged mesh.
        let merged = pin_as_mesh(&PinValue::BrepList(vec![brep.clone(), brep.clone()]))
            .expect("brep list tessellates");
        assert!(merged.triangle_count() > mesh.triangle_count());

        // pin_as_brep wraps a NurbsSurface into an open single-face solid.
        let surface = NurbsSurface::plane(Plane::xy(), 4.0, 2.0);
        let solid = pin_as_brep(&PinValue::NurbsSurface(surface)).expect("surface wraps");
        assert_eq!(solid.faces.len(), 1);
        assert!(!solid.closed);

        // pin_as_nurbs_curve lifts a sampled Curve into an exact curve.
        let curve = Curve {
            points: vec![Vec3::zero(), Vec3::new(5.0, 0.0, 0.0)],
            closed: false,
            kind: CurveKind::Line,
        };
        let nurbs = pin_as_nurbs_curve(&PinValue::Curve(curve)).expect("curve lifts");
        let (a, b) = nurbs.domain();
        assert_vec_approx(nurbs.evaluate(a), Vec3::zero(), 1e-9);
        assert_vec_approx(nurbs.evaluate(b), Vec3::new(5.0, 0.0, 0.0), 1e-9);
    }

    #[test]
    fn viewport_brep_input_pushes_exact_solid_and_styled_mesh() {
        let brep = BrepSolid::cylinder(Vec3::zero(), 2.0, 5.0);
        let graph = BlueprintGraph {
            version: "1.0".to_string(),
            name: "Viewport Brep Test".to_string(),
            description: "Exact Brep wired into output.viewport".to_string(),
            nodes: vec![
                node("event", "event.on_build", vec![]),
                node(
                    "vp",
                    "output.viewport",
                    vec![
                        ("geometry", PinValue::Brep(brep.clone())),
                        ("name", PinValue::String("ExactCylinder".to_string())),
                        ("layer", PinValue::String("Nurbs".to_string())),
                        ("r", PinValue::Int(200)),
                        ("g", PinValue::Int(60)),
                        ("b", PinValue::Int(90)),
                    ],
                ),
            ],
            wires: vec![wire("w1", "event", "exec", "vp", "exec")],
        };
        let result = evaluate_graph(&graph);
        assert_no_errors(&result);
        assert_eq!(result.nurbs_solids.len(), 1, "exact solid must be pushed");
        assert!(
            crate::types::brep_solid_eq(&result.nurbs_solids[0], &brep),
            "the pushed solid must be exact, not a reconstruction"
        );
        assert_eq!(result.meshes.len(), 1);
        let mesh = &result.meshes[0];
        assert_eq!(mesh.name, "ExactCylinder");
        assert_eq!(mesh.layer, "Nurbs");
        assert_eq!(mesh.color, [200, 60, 90]);
        assert!(mesh_is_valid(mesh));
        let (volume, _) = tomo_geom::mesh_volume_and_area(mesh);
        let expected = std::f64::consts::PI * 2.0 * 2.0 * 5.0;
        assert!(
            volume > expected * 0.9 && volume < expected * 1.1,
            "cylinder volume {volume} vs {expected}"
        );
    }

    #[test]
    fn viewport_brep_pin_outputs_wired_upstream_solid() {
        let brep = BrepSolid::box_solid(Vec3::zero(), 2.0, 2.0, 2.0);
        let graph = BlueprintGraph {
            version: "1.0".to_string(),
            name: "Viewport Brep Pin Test".to_string(),
            description: "Exact Brep wired to the optional brep pin".to_string(),
            nodes: vec![
                node(
                    "move",
                    "transform.move",
                    vec![
                        ("geometry", PinValue::Brep(brep.clone())),
                        ("offset", PinValue::Vec3(Vec3::new(0.0, 0.0, 3.0))),
                    ],
                ),
                node("vp", "output.viewport", vec![]),
            ],
            wires: vec![wire("w1", "move", "geometry", "vp", "brep")],
        };
        let result = evaluate_graph(&graph);
        assert_no_errors(&result);
        assert_eq!(result.nurbs_solids.len(), 1);
        let bbox = result.nurbs_solids[0].bounding_box();
        assert!((bbox.min.z - 2.0).abs() < 1e-6, "min.z {}", bbox.min.z);
        assert!((bbox.max.z - 4.0).abs() < 1e-6, "max.z {}", bbox.max.z);
        assert_eq!(result.meshes.len(), 1);
        assert!(mesh_is_valid(&result.meshes[0]));
    }

    #[test]
    fn transform_chain_preserves_brep_exactly() {
        let brep = BrepSolid::box_solid(Vec3::zero(), 2.0, 2.0, 2.0);
        let graph = BlueprintGraph {
            version: "1.0".to_string(),
            name: "Brep Transform Chain Test".to_string(),
            description: "move -> rotate_z -> scale on an exact solid".to_string(),
            nodes: vec![
                node("event", "event.on_build", vec![]),
                node(
                    "move",
                    "transform.move",
                    vec![
                        ("geometry", PinValue::Brep(brep.clone())),
                        ("offset", PinValue::Vec3(Vec3::new(10.0, 0.0, 0.0))),
                    ],
                ),
                node(
                    "rot",
                    "transform.rotate_z",
                    vec![
                        ("angle_deg", PinValue::Float(90.0)),
                        ("center", PinValue::Vec3(Vec3::zero())),
                    ],
                ),
                node(
                    "scale",
                    "transform.scale",
                    vec![
                        ("factor", PinValue::Vec3(Vec3::new(2.0, 2.0, 2.0))),
                        ("center", PinValue::Vec3(Vec3::zero())),
                    ],
                ),
                node("vp", "output.viewport", vec![]),
            ],
            wires: vec![
                wire("w1", "event", "exec", "vp", "exec"),
                wire("w2", "move", "geometry", "rot", "geometry"),
                wire("w3", "rot", "geometry", "scale", "geometry"),
                wire("w4", "scale", "geometry", "vp", "geometry"),
            ],
        };
        let result = evaluate_graph(&graph);
        assert_no_errors(&result);
        assert_eq!(result.nurbs_solids.len(), 1);
        // (10,0,0) rotated 90 degrees about Z lands on (0,10,0); scaling
        // by 2 around the origin widens the box to +/-2 on every axis.
        let bbox = result.nurbs_solids[0].bounding_box();
        assert!((bbox.min.x + 2.0).abs() < 1e-6, "min.x {}", bbox.min.x);
        assert!((bbox.max.x - 2.0).abs() < 1e-6, "max.x {}", bbox.max.x);
        assert!((bbox.min.y - 18.0).abs() < 1e-6, "min.y {}", bbox.min.y);
        assert!((bbox.max.y - 22.0).abs() < 1e-6, "max.y {}", bbox.max.y);
        assert!((bbox.min.z + 2.0).abs() < 1e-6, "min.z {}", bbox.min.z);
        assert!((bbox.max.z - 2.0).abs() < 1e-6, "max.z {}", bbox.max.z);
        assert_eq!(result.meshes.len(), 1);
        assert!(mesh_is_valid(&result.meshes[0]));
    }

    #[test]
    fn set_color_and_pbr_style_brep_for_viewport() {
        let brep = BrepSolid::box_solid(Vec3::zero(), 2.0, 2.0, 2.0);
        let graph = BlueprintGraph {
            version: "1.0".to_string(),
            name: "Brep Styling Test".to_string(),
            description: "set_color and material.pbr pass a Brep through".to_string(),
            nodes: vec![
                node("event", "event.on_build", vec![]),
                node(
                    "tint",
                    "transform.set_color",
                    vec![
                        ("geometry", PinValue::Brep(brep.clone())),
                        ("r", PinValue::Float(210.0)),
                        ("g", PinValue::Float(45.0)),
                        ("b", PinValue::Float(60.0)),
                    ],
                ),
                node(
                    "pbr",
                    "material.pbr",
                    vec![
                        ("opacity", PinValue::Float(0.4)),
                        ("roughness", PinValue::Float(0.2)),
                        ("metalness", PinValue::Float(0.9)),
                    ],
                ),
                node("vp", "output.viewport", vec![]),
            ],
            wires: vec![
                wire("w1", "event", "exec", "vp", "exec"),
                wire("w2", "tint", "geometry", "pbr", "geometry"),
                wire("w3", "pbr", "geometry", "vp", "geometry"),
            ],
        };
        let result = evaluate_graph(&graph);
        assert_no_errors(&result);
        assert_eq!(
            result.nurbs_solids.len(),
            1,
            "styling must not drop the Brep"
        );
        assert!(
            crate::types::brep_solid_eq(&result.nurbs_solids[0], &brep),
            "styling must not rebuild the solid"
        );
        assert_eq!(result.meshes.len(), 1);
        let mesh = &result.meshes[0];
        assert_eq!(mesh.color, [210, 45, 60], "color from set_color");
        assert!(
            (mesh.opacity - 0.4).abs() < 1e-4,
            "opacity {}",
            mesh.opacity
        );
        assert!(
            (mesh.roughness - 0.2).abs() < 1e-4,
            "roughness {}",
            mesh.roughness
        );
        assert!(
            (mesh.metalness - 0.9).abs() < 1e-4,
            "metalness {}",
            mesh.metalness
        );
    }

    #[test]
    fn nurbs_brep_output_node_styles_solids_and_meshes() {
        let cylinder = BrepSolid::cylinder(Vec3::zero(), 1.0, 4.0);
        let cap = BrepSolid::box_solid(Vec3::new(0.0, 0.0, 6.0), 2.0, 2.0, 2.0);
        let graph = BlueprintGraph {
            version: "1.0".to_string(),
            name: "Nurbs Brep Output Test".to_string(),
            description: "output.nurbs_brep with a BrepList".to_string(),
            nodes: vec![
                node("event", "event.on_build", vec![]),
                node(
                    "nb",
                    "output.nurbs_brep",
                    vec![
                        (
                            "brep",
                            PinValue::BrepList(vec![cylinder.clone(), cap.clone()]),
                        ),
                        ("name", PinValue::String("TwinSolids".to_string())),
                        ("layer", PinValue::String("Exact".to_string())),
                        ("r", PinValue::Int(90)),
                        ("g", PinValue::Int(140)),
                        ("b", PinValue::Int(220)),
                        ("opacity", PinValue::Float(0.5)),
                        ("roughness", PinValue::Float(0.3)),
                        ("metalness", PinValue::Float(0.1)),
                    ],
                ),
            ],
            wires: vec![wire("w1", "event", "exec", "nb", "exec")],
        };
        let result = evaluate_graph(&graph);
        assert_no_errors(&result);
        assert_eq!(result.nurbs_solids.len(), 2);
        assert!(crate::types::brep_solid_eq(
            &result.nurbs_solids[0],
            &cylinder
        ));
        assert!(crate::types::brep_solid_eq(&result.nurbs_solids[1], &cap));
        assert_eq!(result.meshes.len(), 2);
        for mesh in &result.meshes {
            assert!(mesh_is_valid(mesh));
            assert_eq!(mesh.layer, "Exact");
            assert_eq!(mesh.color, [90, 140, 220]);
            assert!((mesh.opacity - 0.5).abs() < 1e-4);
            assert!((mesh.roughness - 0.3).abs() < 1e-4);
            assert!((mesh.metalness - 0.1).abs() < 1e-4);
        }
        assert_eq!(result.meshes[0].name, "TwinSolids");
        assert_eq!(result.meshes[1].name, "TwinSolids 1");
    }

    #[test]
    fn curve_preview_passes_nurbs_curve_through() {
        let nurbs = NurbsCurve::line(Vec3::zero(), Vec3::new(5.0, 0.0, 0.0));
        let graph = BlueprintGraph {
            version: "1.0".to_string(),
            name: "Nurbs Curve Preview Test".to_string(),
            description: "output.curve_preview with an exact NURBS curve".to_string(),
            nodes: vec![
                node("event", "event.on_build", vec![]),
                node(
                    "cp",
                    "output.curve_preview",
                    vec![("curve", PinValue::NurbsCurve(nurbs.clone()))],
                ),
            ],
            wires: vec![wire("w1", "event", "exec", "cp", "exec")],
        };
        let result = evaluate_graph(&graph);
        assert_no_errors(&result);
        assert_eq!(result.curves.len(), 1);
        let preview = &result.curves[0];
        assert_eq!(preview.kind, CurveKind::Nurbs);
        assert_eq!(preview.points.len(), 64);
        assert_vec_approx(preview.points[0], Vec3::zero(), 1e-9);
        assert_vec_approx(preview.points[63], Vec3::new(5.0, 0.0, 0.0), 1e-9);
        assert_eq!(result.nurbs_curves.len(), 1);
        assert_eq!(result.nurbs_curves[0], nurbs);
    }

    #[test]
    fn transform_translate_alias_moves_brep() {
        let brep = BrepSolid::box_solid(Vec3::zero(), 2.0, 2.0, 2.0);
        let graph = BlueprintGraph {
            version: "1.0".to_string(),
            name: "Translate Alias Test".to_string(),
            description: "transform.translate aliases transform.move".to_string(),
            nodes: vec![
                node(
                    "shift",
                    "transform.translate",
                    vec![
                        ("geometry", PinValue::Brep(brep)),
                        ("offset", PinValue::Vec3(Vec3::new(0.0, 5.0, 0.0))),
                    ],
                ),
                node("vp", "output.viewport", vec![]),
            ],
            wires: vec![wire("w1", "shift", "geometry", "vp", "geometry")],
        };
        let result = evaluate_graph(&graph);
        assert_no_errors(&result);
        assert_eq!(result.nurbs_solids.len(), 1);
        let bbox = result.nurbs_solids[0].bounding_box();
        assert!((bbox.min.y - 4.0).abs() < 1e-6, "min.y {}", bbox.min.y);
        assert!((bbox.max.y - 6.0).abs() < 1e-6, "max.y {}", bbox.max.y);
    }

    #[test]
    fn scale_curve_similarity_and_nonlinear_refusal() {
        let mut graph = BlueprintGraph {
            version: "1.0".to_string(),
            name: "Scale profile".to_string(),
            description: String::new(),
            nodes: vec![
                node("event", "event.on_build", vec![]),
                node("rect", "curve.rectangle", vec![
                    ("width", PinValue::Float(4.0)),
                    ("depth", PinValue::Float(2.0)),
                    ("center", PinValue::Vec3(Vec3::zero())),
                ]),
                node("s", "transform.scale", vec![
                    ("factor", PinValue::Vec3(Vec3::new(2.0, 2.0, 2.0))),
                    ("center", PinValue::Vec3(Vec3::new(1.0, 2.0, 0.0))),
                ]),
                node("wall", "solid.extrude", vec![
                    ("direction", PinValue::Vec3(Vec3::new(0.0, 0.0, 3.0))),
                    ("cap", PinValue::Bool(true)),
                ]),
                node("cp", "output.curve_preview", vec![]),
                node("vp", "output.viewport", vec![]),
            ],
            wires: vec![
                wire("a", "event", "exec", "vp", "exec"),
                wire("b", "event", "exec", "cp", "exec"),
                wire("c", "rect", "curve", "s", "geometry"),
                wire("d", "s", "geometry", "wall", "curve"),
                wire("e", "s", "geometry", "cp", "curve"),
                wire("f", "wall", "geometry", "vp", "geometry"),
            ],
        };
        let out = evaluate_graph(&graph);
        assert_no_errors(&out);
        assert_eq!(out.curves[0].kind, CurveKind::Rectangle);
        assert!(out.curves[0].closed);
        assert_eq!(out.meshes.len(), 1);
        let bounds = out.meshes[0].bounding_box();
        assert_vec_approx(bounds.min, Vec3::new(-5.0, -4.0, 0.0), 1e-6);
        assert_vec_approx(bounds.max, Vec3::new(3.0, 0.0, 3.0), 1e-6);
        for (kind, message) in [("transform.scale", "uniform"), ("transform.twist", "Extrude first")] {
            graph.nodes[2] = node("s", kind, vec![("factor", PinValue::Vec3(Vec3::new(1.0, 2.0, 1.0)))]);
            let rejected = evaluate_graph(&graph);
            assert!(rejected.meshes.iter().all(|m| m.positions.is_empty()));
            assert!(rejected.diagnostics.iter().any(|d| d.message.contains(message)));
        }
    }

    #[test]
    fn rotate_axis_preserves_rectangle_for_extrude() {
        let graph = BlueprintGraph {
            version: "1.0".to_string(),
            name: "Rotate profile".to_string(),
            description: String::new(),
            nodes: vec![
                node("event", "event.on_build", vec![]),
                node("rect", "curve.rectangle", vec![
                    ("width", PinValue::Float(4.0)),
                    ("depth", PinValue::Float(2.0)),
                    ("center", PinValue::Vec3(Vec3::zero())),
                ]),
                node("rot", "transform.rotate_axis", vec![
                    ("axis", PinValue::Vec3(Vec3::new(0.0, 0.0, 2.0))),
                    ("origin", PinValue::Vec3(Vec3::new(1.0, 2.0, 0.0))),
                    ("angle_deg", PinValue::Float(90.0)),
                ]),
                node("wall", "solid.extrude", vec![
                    ("direction", PinValue::Vec3(Vec3::new(0.0, 0.0, 3.0))),
                    ("cap", PinValue::Bool(true)),
                ]),
                node("cp", "output.curve_preview", vec![]),
                node("vp", "output.viewport", vec![]),
            ],
            wires: vec![
                wire("a", "event", "exec", "vp", "exec"),
                wire("b", "event", "exec", "cp", "exec"),
                wire("c", "rect", "curve", "rot", "geometry"),
                wire("d", "rot", "geometry", "wall", "curve"),
                wire("e", "rot", "geometry", "cp", "curve"),
                wire("f", "wall", "geometry", "vp", "geometry"),
            ],
        };
        let out = evaluate_graph(&graph);
        assert_no_errors(&out);
        assert_eq!(out.curves.len(), 1);
        assert_eq!(out.curves[0].kind, CurveKind::Rectangle);
        assert!(out.curves[0].closed);
        assert_vec_approx(out.curves[0].points[0], Vec3::new(4.0, -1.0, 0.0), 1e-9);
        assert_eq!(out.meshes.len(), 1);
        assert!(mesh_is_valid(&out.meshes[0]));
        let bounds = out.meshes[0].bounding_box();
        assert_vec_approx(bounds.min, Vec3::new(2.0, -1.0, 0.0), 1e-6);
        assert_vec_approx(bounds.max, Vec3::new(4.0, 3.0, 3.0), 1e-6);
    }

