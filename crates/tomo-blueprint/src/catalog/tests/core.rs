use super::*;
    #[test]
    fn catalog_kinds_are_unique_and_complete() {
        let catalog = node_catalog();
        let kinds: HashSet<&str> = catalog.iter().map(|s| s.kind.as_str()).collect();
        assert_eq!(kinds.len(), catalog.len(), "duplicate node kinds");
        assert_eq!(catalog.len(), 340);
        for kind in [
            "event.on_build",
            "flow.branch",
            "flow.sequence",
            "input.float_slider",
            "input.int_slider",
            "input.float_literal",
            "input.int_literal",
            "input.float_list",
            "input.bool_list",
            "input.bool_toggle",
            "input.vec3",
            "input.plane",
            "math.add",
            "math.sub",
            "math.mul",
            "math.div",
            "math.pow",
            "math.expression_scalar",
            "math.lerp",
            "math.clamp",
            "math.remap",
            "math.sin_cos",
            "math.make_vec3",
            "math.break_vec3",
            "math.construct_domain",
            "math.deconstruct_domain",
            "math.graph_mapper",
            "vector.unit_x",
            "vector.unit_y",
            "vector.unit_z",
            "vector.between_points",
            "vector.add",
            "vector.subtract",
            "vector.dot",
            "vector.cross",
            "vector.length",
            "vector.unitize",
            "vector.amplitude",
            "vector.angle",
            "vector.rotate",
            "vector.display",
            "plane.construct",
            "plane.deconstruct",
            "plane.closest_point",
            "list.vectors_between_points",
            "list.vector_lengths",
            "tree.vector_lengths",
            "physics.anchor",
            "physics.spring",
            "physics.load",
            "physics.angle",
            "physics.planarize",
            "physics.merge_goals",
            "physics.solve",
            "physics.grid_mesh",
            "physics.on_plane",
            "physics.hinge",
            "physics.direction_angle",
            "physics.sphere_collision",
            "tree.partition_points",
            "tree.flatten_points",
            "tree.graft_points",
            "tree.simplify_points",
            "tree.shift_points",
            "tree.replace_point_path_prefix",
            "list.cross_reference_points",
            "physics.clamp_length",
            "physics.equalize_lengths",
            "curve.line",
            "curve.circle",
            "curve.rectangle",
            "curve.polygon",
            "curve.arc",
            "curve.helix",
            "curve.nurbs_wave",
            "curve.arc_plane",
            "curve.circle_plane",
            "curve.rectangle_plane",
            "curve.polyline",
            "curve.nurbs_points",
            "curve.rotate_axis",
            "solid.box",
            "solid.cylinder",
            "solid.sphere",
            "solid.cone",
            "solid.torus",
            "solid.plane",
            "solid.extrude",
            "solid.cap_holes",
            "solid.revolve",
            "solid.pipe",
            "solid.loft_tower",
            "solid.beam",
            "solid.sweep_rect",
            "solid.loft_sections",
            "nurbs.cylinder",
            "nurbs.sphere",
            "nurbs.torus",
            "nurbs.revolve",
            "nurbs.loft",
            "nurbs.sweep1",
            "nurbs.extrude",
            "nurbs.curve_high_degree",
            "nurbs.crv_2view",
            "nurbs.blend_curves",
            "nurbs.rebuild_curve",
            "nurbs.perp_frames",
            "nurbs.sweep2",
            "nurbs.network_srf",
            "nurbs.blend_srf",
            "nurbs.planar_trimmed",
            "nurbs.trim_srf",
            "nurbs.split_surfaces",
            "nurbs.project_curve",
            "nurbs.offset_shell",
            "nurbs.fillet_corner",
            "nurbs.offset_curve",
            "nurbs.iso_curve",
            "curve.project_to_srf",
            "curve.pull_to_srf",
            "curve.extract_isocurve",
            "nurbs.curvature_sample",
            "subd.box",
            "subd.sphere",
            "subd.cylinder",
            "subd.torus",
            "subd.extrude_box",
            "subd.to_nurbs_box",
            "transform.move",
            "transform.rotate_z",
            "transform.rotate_axis",
            "transform.scale",
            "transform.twist",
            "transform.bend",
            "transform.taper",
            "transform.stretch",
            "transform.shear",
            "transform.cage_edit",
            "transform.linear_array",
            "transform.rectangular_array",
            "transform.polar_array",
            "transform.merge",
            "transform.mirror",
            "list.range",
            "list.domain_range",
            "list.series",
            "list.length",
            "list.get_float",
            "list.reverse_float",
            "list.remap",
            "list.eval_expr",
            "list.make_vec3",
            "list.curve_divide",
            "list.cull_bool_points",
            "list.beams_between",
            "list.copy_to_points",
            "list.loft_curve_list",
            "list.polyline_from_points",
            "list.nurbs_from_points",
            "output.viewport",
            "output.curve_preview",
            "output.nurbs_brep",
            "output.export_step",
            "transform.set_color",
            "panel.shell",
            "panel.quad_grid",
            "panel.diagrid",
            "panel.diagrid_brep",
            "panel.hex_grid",
            "panel.louvers",
            "arch.box_frame",
            "arch.window_bay",
            "arch.fluted_pier",
            "arch.tapered_piloti",
            "arch.wall_openings",
            "arch.curved_wall_opening",
            "arch.stair_flight",
            "arch.extrude_profile",
            "list.array_2d",
            "list.collect_curves",
            "list.collect_curves_dynamic",
            "list.collect_geometry",
            "transform.scale_xyz",
            "solid.chamfer_box",
            "arch.level_stack",
            "transform.color_pattern",
            "transform.orient",
            "material.pbr",
            "solid.boolean_union",
            "solid.boolean_difference",
            "solid.boolean_intersection",
            "solid.slice_plane",
            "solid.fillet_edge",
            "brep.deconstruct_topology",
            "brep.select_edges",
            "brep.select_faces",
            "solid.fillet_edges_exact",
            "solid.chamfer_edges_exact",
            "solid.shell_openings_exact",
            "brep.extract_faces",
            "solid.chamfer_edge",
            "solid.shell",
            "solid.offset",
            "solid.boolean_split",
            "solid.ellipsoid",
            "solid.tcone",
            "solid.pyramid",
            "solid.tube",
            "arch.sweep_profile",
            "arch.glass_curtain",
            "block.instance_array",
            "curve.srf_srf_intersect",
            "solid.unroll_srf",
            "curve.nurbs_contour",
            "math.brep_mass_props",
            "solid.brep_split_plane",
            "math.srf_curvature",
            "curve.voronoi_2d",
            "solid.delaunay_mesh",
            "solid.convex_hull_3d",
            "solid.diagrid_frame",
            "solid.waffle_ribs",
            "math.attractor_field",
            "solid.geodesic_dome",
            "curve.hex_grid",
            "solid.spiral_stair",
            "solid.voxel_massing",
            "math.solar_incidence",
            "curve.mesh_short_path",
            "curve.isolines_2d",
            "curve.boolean_2d",
            "curve.offset_2d_miter",
            "math.section_props_2d",
            "curve.shadow_footprint",
            "solid.code_stair_run",
            "list.cull_pattern",
            "list.dispatch",
            "list.shift",
            "list.weave",
            "list.jitter",
            "list.sub_list",
            "math.sun_position",
            "solid.minimal_surface",
            "solid.tensile_membrane",
            "solid.space_frame",
            "solid.louvre_facade",
            "curve.streamlines_2d",
            "curve.medial_axis_2d",
            "math.viewshed_isovist",
            "math.daylight_factor",
            "math.una_reach_gravity",
            "math.una_betweenness",
            "math.una_closeness_straightness",
            "math.una_huff_patronage",
            "solid.commercial_cluster",
            "math.vga_analysis",
            "math.axial_analysis",
            "curve.syntax_agents",
            "solid.commercial_floorplan",
            "solid.heatmap_grid",
            "math.tregenza_sky_dome",
            "math.solar_radiation_grid",
            "math.wind_canyon",
            "math.utci_comfort",
            "solid.solar_courtyard",
            "solid.wind_streamlines",
            "math.egress_dijkstra",
            "math.daylight_depth_check",
            "solid.core_floorplan",
            "solid.parking_layout",
        ] {
            find(&catalog, kind);
        }
    }

    #[test]
    fn catalog_pin_shapes() {
        let catalog = node_catalog();

        let expression = find(&catalog, "math.expression_scalar");
        assert!(expression.is_pure);
        assert_eq!(expression.category, NodeCategory::Math);
        assert_eq!(
            expression.inputs.iter().map(|p| (p.id.as_str(), p.pin_type, &p.default_value)).collect::<Vec<_>>(),
            vec![("v0", PinType::Float, &None), ("v1", PinType::Float, &None)],
        );
        assert_eq!(
            expression.outputs.iter().map(|p| (p.id.as_str(), p.pin_type, &p.default_value)).collect::<Vec<_>>(),
            vec![("result", PinType::Float, &None)],
        );

        let event = find(&catalog, "event.on_build");
        assert_eq!(event.title, "Event BeginBuild");
        assert!(!event.is_pure);
        assert_eq!(event.outputs.len(), 1);
        assert_eq!(event.outputs[0].id, "exec");
        assert_eq!(event.outputs[0].pin_type, PinType::Exec);
        assert_eq!(event.outputs[0].direction, PinDirection::Output);

        let branch = find(&catalog, "flow.branch");
        assert!(!branch.is_pure);
        assert_eq!(
            branch
                .inputs
                .iter()
                .map(|p| p.id.as_str())
                .collect::<Vec<_>>(),
            vec!["exec", "condition"]
        );
        assert_eq!(branch.inputs[1].pin_type, PinType::Bool);
        assert_eq!(
            branch
                .outputs
                .iter()
                .map(|p| p.id.as_str())
                .collect::<Vec<_>>(),
            vec!["true_exec", "false_exec"]
        );

        let seq = find(&catalog, "flow.sequence");
        assert_eq!(
            seq.outputs
                .iter()
                .map(|p| p.id.as_str())
                .collect::<Vec<_>>(),
            vec!["then_0", "then_1", "then_2"]
        );

        let loft = find(&catalog, "solid.loft_tower");
        assert!(loft.is_pure);
        assert_eq!(
            loft.outputs
                .iter()
                .map(|p| (p.id.as_str(), p.pin_type))
                .collect::<Vec<_>>(),
            vec![
                ("geometry", PinType::Geometry),
                ("curves", PinType::CurveList)
            ]
        );

        let viewport = find(&catalog, "output.viewport");
        assert!(!viewport.is_pure);
        assert_eq!(
            viewport
                .inputs
                .iter()
                .map(|p| p.id.as_str())
                .collect::<Vec<_>>(),
            vec!["exec", "geometry", "name", "layer", "r", "g", "b"]
        );
        assert_eq!(viewport.outputs[0].id, "exec");

        let cone = find(&catalog, "solid.cone");
        assert!(cone.is_pure);
        assert_eq!(
            cone.inputs
                .iter()
                .map(|p| (p.id.as_str(), p.pin_type, p.default_value.clone()))
                .collect::<Vec<_>>(),
            vec![
                ("radius", PinType::Float, Some(PinValue::Float(4.0))),
                ("height", PinType::Float, Some(PinValue::Float(10.0))),
                ("segments", PinType::Int, Some(PinValue::Int(24))),
                ("base", PinType::Vec3, Some(PinValue::Vec3(Vec3::zero()))),
            ]
        );
        assert_eq!(cone.outputs.len(), 1);
        assert_eq!(cone.outputs[0].pin_type, PinType::Geometry);

        let torus = find(&catalog, "solid.torus");
        assert!(torus.is_pure);
        assert_eq!(
            torus
                .inputs
                .iter()
                .map(|p| p.default_value.clone())
                .collect::<Vec<_>>(),
            vec![
                Some(PinValue::Float(6.0)),
                Some(PinValue::Float(1.8)),
                Some(PinValue::Int(28)),
                Some(PinValue::Int(16)),
                Some(PinValue::Vec3(Vec3::zero())),
            ]
        );

        let plane = find(&catalog, "solid.plane");
        assert!(plane.is_pure);
        assert_eq!(
            plane
                .inputs
                .iter()
                .map(|p| p.default_value.clone())
                .collect::<Vec<_>>(),
            vec![
                Some(PinValue::Float(20.0)),
                Some(PinValue::Float(20.0)),
                Some(PinValue::Vec3(Vec3::zero())),
                None,
            ]
        );

        let mirror = find(&catalog, "transform.mirror");
        assert!(mirror.is_pure);
        assert_eq!(
            mirror
                .inputs
                .iter()
                .map(|p| (p.id.as_str(), p.pin_type))
                .collect::<Vec<_>>(),
            vec![
                ("geometry", PinType::Geometry),
                ("origin", PinType::Vec3),
                ("normal", PinType::Vec3),
            ]
        );
        assert_eq!(
            mirror.inputs[2].default_value,
            Some(PinValue::Vec3(Vec3::unit_x()))
        );
        assert_eq!(mirror.outputs[0].pin_type, PinType::Geometry);

        let slider = find(&catalog, "input.float_slider");
        assert!(slider.is_pure);
        assert_eq!(slider.outputs[0].pin_type, PinType::Float);

        // List nodes: pure, List category, list-typed pins with spec defaults.
        for kind in [
            "list.range",
            "list.series",
            "list.length",
            "list.get_float",
            "list.reverse_float",
            "list.remap",
            "list.eval_expr",
            "list.make_vec3",
            "list.curve_divide",
            "list.beams_between",
            "list.copy_to_points",
            "list.loft_curve_list",
            "list.polyline_from_points",
            "list.nurbs_from_points",
            "list.collect_curves",
            "list.collect_curves_dynamic",
            "list.collect_geometry",
        ] {
            let node = find(&catalog, kind);
            assert!(node.is_pure, "{kind} must be pure");
            assert_eq!(
                node.category,
                crate::types::NodeCategory::List,
                "{kind} category"
            );
        }

        let range = find(&catalog, "list.range");
        assert_eq!(
            range
                .inputs
                .iter()
                .map(|p| (p.id.as_str(), p.pin_type, p.default_value.clone()))
                .collect::<Vec<_>>(),
            vec![
                ("start", PinType::Float, Some(PinValue::Float(0.0))),
                ("end", PinType::Float, Some(PinValue::Float(10.0))),
                ("count", PinType::Int, Some(PinValue::Int(5))),
                ("count_is_steps", PinType::Bool, Some(PinValue::Bool(false))),
            ]
        );
        assert_eq!(range.outputs[0].pin_type, PinType::FloatList);

        let eval = find(&catalog, "list.eval_expr");
        assert_eq!(
            eval.inputs[1].default_value,
            Some(PinValue::String("t".to_string()))
        );

        let divide = find(&catalog, "list.curve_divide");
        assert_eq!(
            divide
                .outputs
                .iter()
                .map(|p| (p.id.as_str(), p.pin_type))
                .collect::<Vec<_>>(),
            vec![
                ("points", PinType::Vec3List),
                ("params", PinType::FloatList)
            ]
        );

        let beams = find(&catalog, "list.beams_between");
        assert_eq!(
            beams
                .inputs
                .iter()
                .map(|p| (p.id.as_str(), p.pin_type))
                .collect::<Vec<_>>(),
            vec![
                ("starts", PinType::Vec3List),
                ("ends", PinType::Vec3List),
                ("width", PinType::Float),
                ("depth", PinType::Float),
            ]
        );

        let loft = find(&catalog, "list.loft_curve_list");
        assert_eq!(loft.inputs[0].pin_type, PinType::CurveList);
        assert_eq!(loft.inputs[1].default_value, Some(PinValue::Bool(true)));

        let collect_curves = find(&catalog, "list.collect_curves");
        assert!(collect_curves.is_pure);
        assert_eq!(collect_curves.inputs.len(), 14);
        assert_eq!(collect_curves.inputs[0].pin_type, PinType::CurveList);
        assert_eq!(collect_curves.inputs[1].pin_type, PinType::CurveList);
        assert_eq!(collect_curves.inputs[2].pin_type, PinType::Curve);
        assert_eq!(collect_curves.inputs[13].id, "c11");
        assert_eq!(
            collect_curves
                .outputs
                .iter()
                .map(|p| (p.id.as_str(), p.pin_type))
                .collect::<Vec<_>>(),
            vec![("curves", PinType::CurveList), ("count", PinType::Int)]
        );

        let collect_geometry = find(&catalog, "list.collect_geometry");
        assert!(collect_geometry.is_pure);
        assert_eq!(collect_geometry.inputs.len(), 10);
        assert_eq!(collect_geometry.inputs[0].pin_type, PinType::GeometryList);
        assert_eq!(collect_geometry.inputs[9].id, "merge");
        assert_eq!(
            collect_geometry.inputs[9].default_value,
            Some(PinValue::Bool(true))
        );
        assert_eq!(
            collect_geometry
                .outputs
                .iter()
                .map(|p| (p.id.as_str(), p.pin_type))
                .collect::<Vec<_>>(),
            vec![
                ("list", PinType::GeometryList),
                ("geometry", PinType::Geometry)
            ]
        );

        let scale_xyz = find(&catalog, "transform.scale_xyz");
        assert!(scale_xyz.is_pure);
        assert_eq!(scale_xyz.category, crate::types::NodeCategory::Transform);
        assert_eq!(
            scale_xyz
                .inputs
                .iter()
                .map(|p| (p.id.as_str(), p.pin_type, p.default_value.clone()))
                .collect::<Vec<_>>(),
            vec![
                (
                    "geometry",
                    PinType::Geometry,
                    scale_xyz.inputs[0].default_value.clone()
                ),
                ("sx", PinType::Float, Some(PinValue::Float(1.0))),
                ("sy", PinType::Float, Some(PinValue::Float(1.0))),
                ("sz", PinType::Float, Some(PinValue::Float(1.0))),
                ("center", PinType::Vec3, Some(PinValue::Vec3(Vec3::zero()))),
            ]
        );
        assert_eq!(scale_xyz.outputs.len(), 1);
        assert_eq!(scale_xyz.outputs[0].pin_type, PinType::Geometry);
    }

    #[test]
    fn r6_solid_and_udt_node_shapes() {
        let catalog = node_catalog();

        for kind in [
            "solid.fillet_edge",
            "solid.chamfer_edge",
            "solid.shell",
            "solid.boolean_split",
            "solid.ellipsoid",
            "solid.tcone",
            "solid.pyramid",
            "solid.tube",
        ] {
            let node = find(&catalog, kind);
            assert!(node.is_pure, "{kind} must be pure");
            assert_eq!(
                node.category,
                crate::types::NodeCategory::Solid,
                "{kind} category"
            );
        }
        for kind in [
            "transform.bend",
            "transform.taper",
            "transform.stretch",
            "transform.shear",
            "transform.cage_edit",
        ] {
            let node = find(&catalog, kind);
            assert!(node.is_pure, "{kind} must be pure");
            assert_eq!(
                node.category,
                crate::types::NodeCategory::Transform,
                "{kind} category"
            );
            assert_eq!(node.inputs[0].id, "geometry");
            assert_eq!(node.inputs[0].pin_type, PinType::Geometry);
            assert_eq!(node.outputs.len(), 1, "{kind} outputs");
            assert_eq!(node.outputs[0].pin_type, PinType::Geometry);
        }

        let split = find(&catalog, "solid.boolean_split");
        assert_eq!(
            split
                .outputs
                .iter()
                .map(|p| (p.id.as_str(), p.pin_type))
                .collect::<Vec<_>>(),
            vec![
                ("outside", PinType::Geometry),
                ("inside", PinType::Geometry)
            ]
        );

        let tube = find(&catalog, "solid.tube");
        assert_eq!(
            tube.inputs
                .iter()
                .map(|p| (p.id.as_str(), p.pin_type))
                .collect::<Vec<_>>(),
            vec![
                ("base", PinType::Vec3),
                ("outer_radius", PinType::Float),
                ("inner_radius", PinType::Float),
                ("height", PinType::Float),
                ("u_steps", PinType::Int),
                ("v_steps", PinType::Int),
            ]
        );

        let cage = find(&catalog, "transform.cage_edit");
        assert_eq!(cage.inputs.len(), 7);
        assert_eq!(cage.inputs[3].default_value, Some(PinValue::Int(1)));
        assert_eq!(cage.inputs[6].id, "displacements");
        assert_eq!(cage.inputs[6].pin_type, PinType::Vec3List);
    }
    #[test]
    fn nurbs_high_order_pin_shapes() {
        let catalog = node_catalog();

        let high_degree = find(&catalog, "nurbs.curve_high_degree");
        assert!(high_degree.is_pure);
        assert_eq!(high_degree.category, crate::types::NodeCategory::Curve);
        assert_eq!(
            high_degree
                .inputs
                .iter()
                .map(|p| (p.id.as_str(), p.pin_type))
                .collect::<Vec<_>>(),
            vec![
                ("points_json", PinType::String),
                ("weights_json", PinType::String),
                ("degree", PinType::Int),
                ("closed", PinType::Bool),
            ]
        );
        assert_eq!(high_degree.inputs[2].default_value, Some(PinValue::Int(3)));
        assert_eq!(
            high_degree.inputs[1].default_value,
            Some(PinValue::String(String::new()))
        );
        assert_eq!(
            high_degree
                .outputs
                .iter()
                .map(|p| (p.id.as_str(), p.pin_type))
                .collect::<Vec<_>>(),
            vec![
                ("nurbs_curve", PinType::NurbsCurve),
                ("curve", PinType::Curve),
            ]
        );

        for (kind, inputs) in [
            (
                "nurbs.crv_2view",
                vec![
                    ("plan_curve", PinType::Curve),
                    ("elev_curve", PinType::Curve),
                    ("samples", PinType::Int),
                ],
            ),
            (
                "nurbs.rebuild_curve",
                vec![
                    ("curve", PinType::Curve),
                    ("degree", PinType::Int),
                    ("ctrl_count", PinType::Int),
                ],
            ),
            (
                "nurbs.blend_curves",
                vec![
                    ("c0", PinType::Curve),
                    ("c1", PinType::Curve),
                    ("g2", PinType::Bool),
                    ("bulge0", PinType::Float),
                    ("bulge1", PinType::Float),
                ],
            ),
        ] {
            let node = find(&catalog, kind);
            assert!(node.is_pure, "{kind} must be pure");
            assert_eq!(
                node.inputs
                    .iter()
                    .map(|p| (p.id.as_str(), p.pin_type))
                    .collect::<Vec<_>>(),
                inputs,
                "{kind} inputs"
            );
            assert_eq!(node.outputs.len(), 2, "{kind} outputs");
            assert_eq!(node.outputs[0].pin_type, PinType::NurbsCurve);
            assert_eq!(node.outputs[1].pin_type, PinType::Curve);
        }

        let crv = find(&catalog, "nurbs.crv_2view");
        assert_eq!(crv.inputs[2].default_value, Some(PinValue::Int(48)));
        let rebuild = find(&catalog, "nurbs.rebuild_curve");
        assert_eq!(rebuild.inputs[1].default_value, Some(PinValue::Int(3)));
        assert_eq!(rebuild.inputs[2].default_value, Some(PinValue::Int(16)));
        let blend = find(&catalog, "nurbs.blend_curves");
        assert_eq!(blend.inputs[2].default_value, Some(PinValue::Bool(false)));

        let perp = find(&catalog, "nurbs.perp_frames");
        assert!(perp.is_pure);
        assert_eq!(
            perp.outputs
                .iter()
                .map(|p| (p.id.as_str(), p.pin_type))
                .collect::<Vec<_>>(),
            vec![
                ("points", PinType::Vec3List),
                ("tangents", PinType::Vec3List),
                ("normals", PinType::Vec3List),
                ("binormals", PinType::Vec3List),
            ]
        );
        assert_eq!(perp.inputs[1].default_value, Some(PinValue::Int(16)));
    }

    #[test]
    fn nurbs_surface_and_brep_pin_shapes() {
        let catalog = node_catalog();

        for kind in ["nurbs.sweep2", "nurbs.network_srf", "nurbs.blend_srf"] {
            let node = find(&catalog, kind);
            assert!(node.is_pure, "{kind} must be pure");
            assert_eq!(node.category, crate::types::NodeCategory::Solid);
            assert_eq!(
                node.outputs
                    .iter()
                    .map(|p| (p.id.as_str(), p.pin_type))
                    .collect::<Vec<_>>(),
                vec![
                    ("surface", PinType::NurbsSurface),
                    ("brep", PinType::Brep),
                    ("geometry", PinType::Geometry),
                ],
                "{kind} outputs"
            );
            assert!(node.inputs.iter().any(|p| p.id == "u_samples"));
            assert!(node.inputs.iter().any(|p| p.id == "v_samples"));
            let thickness = node.inputs.iter().find(|p| p.id == "thickness").unwrap();
            assert_eq!(thickness.pin_type, PinType::Float);
        }

        let sweep2 = find(&catalog, "nurbs.sweep2");
        assert_eq!(
            sweep2
                .inputs
                .iter()
                .map(|p| p.id.as_str())
                .collect::<Vec<_>>(),
            vec![
                "rail1",
                "rail2",
                "profiles",
                "u_samples",
                "v_samples",
                "thickness",
            ]
        );
        assert_eq!(
            sweep2.inputs[2].pin_type,
            PinType::CurveList,
            "profiles is a curve list"
        );
        assert_eq!(sweep2.inputs[5].default_value, Some(PinValue::Float(0.0)));

        let blend_srf = find(&catalog, "nurbs.blend_srf");
        assert_eq!(
            blend_srf
                .inputs
                .iter()
                .map(|p| (p.id.as_str(), p.pin_type))
                .collect::<Vec<_>>(),
            vec![
                ("srf_a", PinType::Brep),
                ("srf_b", PinType::Brep),
                ("edge_a", PinType::Int),
                ("edge_b", PinType::Int),
                ("bulge", PinType::Float),
                ("g2", PinType::Bool),
                ("u_samples", PinType::Int),
                ("v_samples", PinType::Int),
                ("thickness", PinType::Float),
            ]
        );

        for kind in [
            "nurbs.planar_trimmed",
            "nurbs.trim_srf",
            "nurbs.offset_shell",
        ] {
            let node = find(&catalog, kind);
            assert!(node.is_pure, "{kind} must be pure");
            assert_eq!(
                node.outputs
                    .iter()
                    .map(|p| (p.id.as_str(), p.pin_type))
                    .collect::<Vec<_>>(),
                vec![("brep", PinType::Brep), ("geometry", PinType::Geometry),],
                "{kind} outputs"
            );
        }

        let trim = find(&catalog, "nurbs.trim_srf");
        assert_eq!(trim.inputs[0].id, "surface");
        assert_eq!(trim.inputs[0].pin_type, PinType::Brep);
        assert_eq!(trim.inputs[2].pin_type, PinType::CurveList);
        assert_eq!(trim.inputs.last().unwrap().id,"uv_space");
        assert_eq!(trim.inputs.last().unwrap().default_value,Some(PinValue::Bool(false)));
        let split=find(&catalog,"nurbs.split_surfaces");
        assert_eq!(split.outputs.iter().map(|p|(p.id.as_str(),p.pin_type)).collect::<Vec<_>>(),vec![("patch_low",PinType::Geometry),("patch_high",PinType::Geometry),("plane_low",PinType::Geometry),("plane_high",PinType::Geometry)]);
        let shell = find(&catalog, "nurbs.offset_shell");
        assert_eq!(shell.inputs[1].id, "thickness");
        assert_eq!(shell.inputs[1].default_value, Some(PinValue::Float(0.5)));

        let project = find(&catalog, "nurbs.project_curve");
        assert_eq!(project.category, crate::types::NodeCategory::Curve);
        assert_eq!(
            project
                .inputs
                .iter()
                .map(|p| (p.id.as_str(), p.pin_type))
                .collect::<Vec<_>>(),
            vec![
                ("curve", PinType::Curve),
                ("surface", PinType::Brep),
                ("samples", PinType::Int),
            ]
        );
        assert_eq!(project.outputs[0].pin_type, PinType::NurbsCurve);
        assert_eq!(project.inputs[2].default_value, Some(PinValue::Int(48)));

        // Every upgraded NURBS node now carries a `brep` output pin.
        for kind in [
            "nurbs.cylinder",
            "nurbs.sphere",
            "nurbs.torus",
            "nurbs.revolve",
            "nurbs.loft",
            "nurbs.sweep1",
            "nurbs.extrude",
        ] {
            let node = find(&catalog, kind);
            assert!(node.is_pure, "{kind} must be pure");
            assert_eq!(
                node.outputs
                    .iter()
                    .map(|p| (p.id.as_str(), p.pin_type))
                    .collect::<Vec<_>>(),
                vec![("geometry", PinType::Geometry), ("brep", PinType::Brep),],
                "{kind} outputs"
            );
        }

        let output = find(&catalog, "output.nurbs_brep");
        assert!(!output.is_pure);
        assert_eq!(output.category, crate::types::NodeCategory::Output);
        assert_eq!(
            output
                .inputs
                .iter()
                .map(|p| (p.id.as_str(), p.pin_type))
                .collect::<Vec<_>>(),
            vec![
                ("exec", PinType::Exec),
                ("brep", PinType::Brep),
                ("name", PinType::String),
                ("layer", PinType::String),
                ("r", PinType::Int),
                ("g", PinType::Int),
                ("b", PinType::Int),
                ("opacity", PinType::Float),
                ("roughness", PinType::Float),
                ("metalness", PinType::Float),
            ]
        );
        assert_eq!(output.outputs[0].pin_type, PinType::Exec);
    }

    #[test]
    fn catalog_serializes_to_json() {
        let catalog = node_catalog();
        let text = serde_json::to_string(&catalog).unwrap();
        let back: Vec<NodeSpec> = serde_json::from_str(&text).unwrap();
        assert_eq!(catalog, back);
    }


