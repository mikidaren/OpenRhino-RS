use super::*;
    #[test]
    fn cli_fillet_and_chamfer_edge_keep_volume() {
        let mut doc = box_doc();
        let message = doc.apply_command("FilletEdge 0.5 3").unwrap()["message"]
            .as_str()
            .unwrap()
            .to_string();
        assert!(message.contains("Filleted"), "{message}");
        assert_eq!(doc.meshes.len(), 1);
        // Rounding convex edges trims a little material; the result
        // stays a beveled box with (almost) the same volume.
        assert!(doc.volume() > 0.85 * 64.0 && doc.volume() <= 64.0 + 1e-2,
            "fillet volume {}", doc.volume());

        let mut doc = box_doc();
        doc.apply_command("ChamferEdge 0.5").unwrap();
        assert_eq!(doc.meshes.len(), 1);
        assert!(doc.volume() > 0.85 * 64.0 && doc.volume() <= 64.0 + 1e-2,
            "chamfer volume {}", doc.volume());

        // A non-convex pass on an already-beveled mesh still succeeds.
        doc.apply_command("Fillet 0.25").unwrap();
        doc.apply_command("Chamfer").unwrap();

        // Invalid parameters and a missing mesh are errors.
        assert!(box_doc().apply_command("FilletEdge -1").is_err());
        assert!(box_doc().apply_command("ChamferEdge 0").is_err());
        assert!(SceneDoc::default().apply_command("FilletEdge 1").is_err());
        assert!(SceneDoc::default().apply_command("ChamferEdge 1").is_err());
    }

    #[test]
    fn cli_shell_hollows_a_box() {
        let mut doc = box_doc();
        doc.apply_command("Shell 0.5").unwrap();
        assert_eq!(doc.meshes.len(), 1);
        // The enclosed volume is the wall material: the 4x4x4 outer box
        // minus the 3x3x3 inner cavity = 37, with the rim walls closing it.
        assert!(doc.meshes[0].triangle_count() > 12);
        approx_tol(doc.volume(), 64.0 - 27.0, 0.5);

        // A flat 10x10 sheet becomes a 0.5-thick slab.
        let mut doc = SceneDoc::default();
        doc.apply_command("Plane 10 10").unwrap();
        doc.apply_command("Shell 0.5").unwrap();
        approx_tol(doc.volume(), 50.0, 0.5);

        assert!(box_doc().apply_command("Shell 0").is_err());
        assert!(SceneDoc::default().apply_command("Shell 1").is_err());
    }

    #[test]
    fn cli_wirecut_splits_with_last_curve() {
        let mut doc = box_doc();
        // A 2x2 wire in the z=0 plane through an 4x4x4 box: the prism
        // cuts a 2x2 column (height 4 -> 16) out of the box (48 left).
        doc.apply_command("Rectangle 2 2").unwrap();
        doc.apply_command("WireCut").unwrap();
        assert_eq!(doc.meshes.len(), 2);
        assert_eq!(doc.meshes[0].name, "Box_outside");
        assert_eq!(doc.meshes[1].name, "Box_inside");
        approx_tol(mesh_volume(&doc.meshes[0]), 48.0, 0.5);
        approx_tol(mesh_volume(&doc.meshes[1]), 16.0, 0.5);
        approx_tol(doc.volume(), 64.0, 0.5);

        // Needs both a curve and a mesh.
        assert!(box_doc().apply_command("WireCut").is_err());
        let mut doc = SceneDoc::default();
        doc.apply_command("Rectangle 2 2").unwrap();
        assert!(doc.apply_command("WireCut").is_err());
    }

    #[test]
    fn cli_booleansplit_preserves_parallel_exact_authority_without_guessing_ownership() {
        let mut doc = split_boxes("Box 4 4 4 2,0,0");
        doc.apply_command("Box 2 2 2 20,0,0").unwrap();
        let before = doc.clone();
        let error = doc.apply_command("BooleanSplit a=Target b=Cutter").unwrap_err();
        assert!(error.contains("exact or SubD authority"), "{error}");
        assert_eq!(doc, before);
        assert_eq!(doc.nurbs_solids.len(), 3);
    }

    #[test]
    fn cli_booleansplit_never_infers_or_shifts_operands() {
        let mut doc = split_boxes("Box 4 4 4 2,0,0");
        for command in ["BooleanSplit","BooleanSplit 0","BooleanSplit a=Target",
            "BooleanSplit 0 0","BooleanSplit a=Target b=Target",
            "BooleanSplit a=Target a=Cutter b=Target","BooleanSplit 0 1 2"] {
            let before = doc.clone();
            assert!(doc.apply_command(command).is_err(), "{command}");
            assert_eq!(doc, before, "{command}");
        }
        doc.meshes[0].name = "Same".into();
        doc.meshes[1].name = "Same".into();
        let before = doc.clone();
        assert!(doc.apply_command("BooleanSplit Same Same").is_err());
        assert_eq!(doc, before);
        doc.nurbs_solids.clear();
        doc.meshes[0].name = "Cutter".into();
        doc.meshes[1].name = "0".into();
        let before = doc.clone();
        assert!(doc.apply_command("BooleanSplit 0 1").is_err());
        assert_eq!(doc, before);
    }

    #[test]
    fn cli_booleansplit_does_not_discard_per_vertex_or_legend_data_on_either_operand() {
        for operand in [0, 1] {
            for colors in [false, true] {
                let mut doc = split_boxes("Box 4 4 4 2,0,0");
                doc.nurbs_solids.clear();
                let mesh = &mut doc.meshes[operand];
                if colors {
                    mesh.vertex_colors = vec![[10, 20, 30]; mesh.positions.len()];
                } else {
                    mesh.heatmap_meta = Some(tomo_geom::HeatmapMetadata {
                        title: "fixture".into(), unit: "units".into(), min_value: 0., max_value: 1.,
                        palette: "viridis".into(),
                    });
                }
                let before = doc.clone();
                let err = doc.apply_command("BooleanSplit 0 1").unwrap_err();
                assert!(err.contains("per-vertex colors or heatmap data"), "{err}");
                assert_eq!(doc, before);
            }
        }
    }

    #[test]
    fn cli_booleansplit_respects_curve_and_block_reference_namespace() {
        let mut doc = split_boxes("Box 4 4 4 2,0,0");
        doc.nurbs_solids.clear();
        doc.apply_command("Line 0,0,0 1,0,0").unwrap();
        doc.selection = vec!["curve:0".into()];
        doc.meshes[0].id = "curve:0".into();
        let before = doc.clone();
        assert!(doc.apply_command("BooleanSplit 0 1").is_err());
        assert_eq!(doc, before);

        doc.meshes[0].id = "subject".into();
        doc.meshes[0].name = "curve:0".into();
        let before = doc.clone();
        assert!(doc.apply_command("BooleanSplit curve:0 1").is_err());
        assert_eq!(doc, before);

        doc.block_instances.push(BlockInstance {
            name: "Definition".into(), members: vec!["future-id".into(), "subject".into()],
        });
        let before = doc.clone();
        assert!(doc.apply_command("BooleanSplit 0 1").is_err());
        assert_eq!(doc, before);
        assert!(doc.split_output_id_reserved("curve:0"));
        assert!(doc.split_output_id_reserved("curve:99"));
        assert!(doc.split_output_id_reserved("future-id"));
        assert!(!doc.split_output_id_reserved("free-id"));
    }

    #[test]
    fn cli_booleansplit_refuses_no_two_closed_results_or_lost_exact_pairing() {
        for tool in ["Box 4 4 4 8,0,0","Box 4 4 4 4,0,0","Box 6 6 6",
            "Box 2 2 2","Box 2 4 4","Box 4 4 4 2,2,2"] {
            let mut doc = split_boxes(tool);
            doc.nurbs_solids.clear(); // Test refusal in the ordinary mesh lane independently of B-Rep.
            let before = doc.clone();
            assert!(doc.apply_command("BooleanSplit 0 1").is_err(), "{tool}");
            assert_eq!(doc, before, "{tool}");
        }
        for invalid in ["open input","lost exact authority","locked","grouped"] {
            let mut doc = split_boxes("Box 4 4 4 2,0,0");
            match invalid {
                "open input" => doc.meshes[0].indices.drain(0..3).for_each(drop),
                "lost exact authority" => {doc.nurbs_solids.pop();},
                "locked" => doc.locked.push(doc.meshes[0].id.clone()),
                "grouped" => {doc.groups.insert("Group".into(), vec![doc.meshes[0].id.clone()]);},
                _ => unreachable!(),
            }
            if invalid != "lost exact authority" { doc.nurbs_solids.clear(); }
            let before = doc.clone();
            assert!(doc.apply_command("BooleanSplit 0 1").is_err(), "{invalid}");
            assert_eq!(doc, before, "{invalid}");
        }
    }

    #[test]
    fn cli_booleansplit_certifies_independent_mesh_inputs_without_new_brep_authority() {
        let mut doc = split_boxes("Box 2 4 4 1.5,0,0");
        doc.apply_command("Box 2 2 2 20,0,0").unwrap();
        let unrelated = doc.meshes[2].clone();
        doc.nurbs_solids.clear();
        let a = &mut doc.meshes[0];
        a.color = [12, 34, 56];
        a.opacity = 0.72;
        a.roughness = 0.31;
        a.metalness = 0.23;
        let result = doc.apply_command("BooleanSplit a=Target b=Cutter").unwrap();
        assert!(result["message"].as_str().unwrap().contains("two verified closed pieces"));
        assert!(doc.nurbs_solids.is_empty());
        assert_eq!(doc.meshes.len(), 3);
        assert_eq!(doc.meshes[0], unrelated);
        assert!(doc.meshes.iter().all(|m| mesh_watertight_diagnostics(m).is_watertight));
        for mesh in &doc.meshes[1..] {
            assert_eq!(mesh.color, [12, 34, 56]);
            assert_eq!((mesh.opacity, mesh.roughness, mesh.metalness), (0.72, 0.31, 0.23));
        }
        approx_tol(mesh_volume(&doc.meshes[1]), 40.0, 1e-10);
        approx_tol(mesh_volume(&doc.meshes[2]), 24.0, 1e-10);
    }

    #[test]
    fn cli_cap_closes_an_open_hole() {
        // A box with its top face removed is open; cap restores it.
        let mut doc = box_doc();
        let open = delete_coplanar_top(&doc.meshes[0]);
        let before = open.triangle_count();
        doc.meshes[0] = open;
        doc.apply_command("Cap").unwrap();
        let after = doc.meshes[0].triangle_count();
        assert!(after > before, "cap should add triangles: {before} -> {after}");
        approx_tol(doc.volume(), 64.0, 1e-2);

        // CapHoles alias; a closed mesh stays closed.
        doc.apply_command("CapHoles").unwrap();
        approx_tol(doc.volume(), 64.0, 1e-2);

        assert!(SceneDoc::default().apply_command("Cap").is_err());
    }

    /// Removes every triangle of the box's top face (normal +z at z=2).
    #[test]
    fn cli_merge_coplanar_faces_reduces_triangles() {
        // A 2x2 grid of quads in one plane: 8 coplanar triangles that
        // merge into a single face (2 triangles).
        let mut grid = TriMesh::new("Grid");
        for i in 0..2 {
            for j in 0..2 {
                let (x0, y0) = (i as f64, j as f64);
                let (x1, y1) = (x0 + 1.0, y0 + 1.0);
                grid.add_quad(
                    Vec3::new(x0, y0, 0.0),
                    Vec3::new(x1, y0, 0.0),
                    Vec3::new(x1, y1, 0.0),
                    Vec3::new(x0, y1, 0.0),
                );
            }
        }
        grid.compute_flat_normals();
        assert_eq!(grid.triangle_count(), 8);
        let mut doc = SceneDoc::default();
        doc.meshes.push(grid);
        doc.apply_command("MergeCoplanar").unwrap();
        // The coplanar group collapses to the outer boundary loop; the
        // exact count depends on the ear-clipping fallback, but it is
        // strictly fewer triangles and the area is preserved.
        let merged = doc.meshes[0].triangle_count();
        assert!(merged < 8, "merge should reduce triangles: 8 -> {merged}");
        approx_tol(doc.surface_area(), 4.0, 1e-6);

        // On a box every face is already 2 triangles: the command
        // succeeds and keeps the geometry intact.
        let mut doc = box_doc();
        doc.apply_command("MergeFaces").unwrap();
        approx_tol(doc.volume(), 64.0, 1e-2);

        // A missing mesh is an error.
        assert!(SceneDoc::default().apply_command("MergeCoplanar").is_err());
    }

    #[test]
    fn cli_selection_commands() {
        let mut doc = SceneDoc::default();
        doc.apply_command("Box 2 2 2").unwrap();
        doc.apply_command("Box 1 1 1 5,0,0").unwrap();
        doc.apply_command("Circle 1").unwrap();

        doc.apply_command("SelAll").unwrap();
        assert_eq!(doc.selection.len(), 3);

        doc.apply_command("SelCrv").unwrap();
        assert_eq!(doc.selection, vec!["curve:0".to_string()]);

        doc.meshes[0].name = "Panel A".to_string();
        doc.meshes[1].name = "Panel B".to_string();
        doc.apply_command("SelName Panel*").unwrap();
        assert_eq!(doc.selection.len(), 2);
        doc.apply_command("SelName box").unwrap();
        assert!(doc.selection.is_empty());

        doc.meshes[0].layer = "Wood".to_string();
        doc.apply_command("SelLayer Wood").unwrap();
        assert_eq!(doc.selection, vec![doc.meshes[0].id.clone()]);

        assert!(doc.apply_command("SelLayer").is_err());
        assert!(doc.apply_command("SelName").is_err());
    }

    #[test]
    fn cli_group_and_ungroup() {
        let mut doc = SceneDoc::default();
        doc.apply_command("Box 2 2 2").unwrap();
        doc.apply_command("Box 2 2 2 4,0,0").unwrap();
        doc.apply_command("SelAll").unwrap();
        doc.apply_command("Group").unwrap();
        assert_eq!(doc.groups.len(), 1);
        assert_eq!(doc.groups["Group 1"].len(), 2);

        doc.apply_command("Group Wooden").unwrap();
        assert_eq!(doc.groups["Wooden"].len(), 2);

        doc.apply_command("Ungroup Wooden").unwrap();
        assert!(!doc.groups.contains_key("Wooden"));

        // The selection still holds the group members.
        doc.apply_command("Ungroup").unwrap();
        assert!(doc.groups.is_empty());
        assert!(doc.apply_command("Ungroup").is_err());
        assert!(doc.apply_command("Ungroup Nope").is_err());
    }

    #[test]
    fn cli_block_insert_and_explode() {
        let mut doc = SceneDoc::default();
        doc.apply_command("Box 2 2 2").unwrap();
        doc.apply_command("Block Widget").unwrap();
        assert!(doc.meshes.is_empty());
        assert_eq!(doc.blocks.len(), 1);
        assert_eq!(doc.blocks["Widget"].meshes.len(), 1);

        doc.apply_command("Insert Widget 10,0,0").unwrap();
        assert_eq!(doc.meshes.len(), 1);
        assert_eq!(doc.block_instances.len(), 1);
        approx_tol(doc.bounding_box().unwrap().min.x, 9.0, 1e-6);

        doc.apply_command("Insert Widget").unwrap();
        assert_eq!(doc.meshes.len(), 2);
        assert_eq!(doc.block_instances.len(), 2);
        // Distinct instance ids even though both copy the same definition.
        assert_ne!(doc.meshes[0].id, doc.meshes[1].id);

        doc.apply_command("ExplodeBlock Widget").unwrap();
        assert_eq!(doc.block_instances.len(), 1);
        assert_eq!(doc.meshes.len(), 2);
        doc.apply_command("ExplodeBlock").unwrap();
        assert!(doc.block_instances.is_empty());

        assert!(doc.apply_command("ExplodeBlock").is_err());
        assert!(doc.apply_command("Insert Nope").is_err());
        assert!(SceneDoc::default().apply_command("Block Empty").is_err());

        // Curves are blocked/inserted too, with references renumbered.
        let mut doc = SceneDoc::default();
        doc.apply_command("Circle 2").unwrap();
        doc.apply_command("Block Ring").unwrap();
        assert!(doc.curves.is_empty());
        assert_eq!(doc.blocks["Ring"].curves.len(), 1);
        doc.apply_command("Insert Ring 5,0,0").unwrap();
        assert_eq!(doc.curves.len(), 1);
        approx_tol(doc.curves[0].points[0].x, 7.0, 1e-9);
        assert_eq!(doc.block_instances[0].members, vec!["curve:0".to_string()]);
        doc.apply_command("ExplodeBlock Ring").unwrap();
        assert!(doc.block_instances.is_empty());
    }

    #[test]
    fn cli_cplane_sets_and_reports() {
        let mut doc = SceneDoc::default();
        assert_eq!(doc.cplane.normal, Vec3::unit_z());

        let message = doc.apply_command("CPlane front").unwrap()["message"]
            .as_str()
            .unwrap()
            .to_string();
        assert!(message.contains("CPlane set"), "{message}");
        assert_eq!(doc.cplane.normal, Vec3::unit_y());

        doc.apply_command("CPlane 1,2,3 0,1,0").unwrap();
        assert_eq!(doc.cplane.origin, Vec3::new(1.0, 2.0, 3.0));
        assert_eq!(doc.cplane.normal, Vec3::unit_y());

        doc.apply_command("CPlane origin=0,0,0 normal=0,0,2").unwrap();
        assert_eq!(doc.cplane.origin, Vec3::zero());
        assert_eq!(doc.cplane.normal, Vec3::unit_z());

        let report = doc.apply_command("CPlane").unwrap()["message"]
            .as_str()
            .unwrap()
            .to_string();
        assert!(report.contains("origin"), "{report}");

        assert!(doc.apply_command("CPlane 0,0,0 0,0,0").is_err());
        assert!(doc.apply_command("CPlane sideways").is_err());
    }

    #[test]
    fn cli_hide_show_isolate_lock_unlock() {
        let mut doc = SceneDoc::default();
        doc.apply_command("Box 1 1 1").unwrap();
        doc.apply_command("Box 1 1 1 3,0,0").unwrap();
        doc.apply_command("Box 1 1 1 6,0,0").unwrap();
        doc.meshes[0].name = "A".to_string();
        doc.meshes[1].name = "B".to_string();
        doc.meshes[2].name = "C".to_string();

        doc.apply_command("SelName A").unwrap();
        doc.apply_command("Hide").unwrap();
        assert_eq!(doc.hidden.len(), 1);
        doc.apply_command("Show").unwrap();
        assert!(doc.hidden.is_empty());

        doc.apply_command("SelName B").unwrap();
        doc.apply_command("Isolate").unwrap();
        assert_eq!(doc.hidden.len(), 2);
        doc.apply_command("Show all").unwrap();
        assert!(doc.hidden.is_empty());

        doc.apply_command("SelName C").unwrap();
        doc.apply_command("Lock").unwrap();
        assert_eq!(doc.locked.len(), 1);
        doc.apply_command("Unlock").unwrap();
        assert!(doc.locked.is_empty());

        assert!(SceneDoc::default().apply_command("Hide").is_err());
        assert!(SceneDoc::default().apply_command("Lock").is_err());
        assert!(SceneDoc::default().apply_command("Isolate").is_err());
    }

    #[test]
    fn cli_layer_assignment_and_state() {
        let mut doc = SceneDoc::default();
        doc.apply_command("Box 2 2 2").unwrap();
        doc.apply_command("Box 2 2 2 4,0,0").unwrap();
        doc.apply_command("SelAll").unwrap();

        doc.apply_command("Layer Wooden").unwrap();
        assert!(doc.meshes.iter().all(|mesh| mesh.layer == "Wooden"));
        assert_eq!(doc.layers.len(), 1);
        assert_eq!(doc.layers[0].name, "Wooden");

        doc.apply_command("Layer Wooden hide").unwrap();
        assert!(!doc.layers[0].visible);
        assert_eq!(doc.hidden.len(), 2);
        doc.apply_command("Layer Wooden show").unwrap();
        assert!(doc.layers[0].visible);
        assert!(doc.hidden.is_empty());

        doc.apply_command("Layer Wooden color=255,0,0").unwrap();
        assert_eq!(doc.layers[0].color, Some([255, 0, 0]));
        assert!(doc.meshes.iter().all(|mesh| mesh.color == [255, 0, 0]));

        doc.apply_command("Layer Wooden lock").unwrap();
        assert!(doc.layers[0].locked);
        assert_eq!(doc.locked.len(), 2);
        doc.apply_command("Unlock").unwrap();
        assert!(doc.locked.is_empty());

        let report = doc.apply_command("Layer").unwrap()["message"]
            .as_str()
            .unwrap()
            .to_string();
        assert!(report.contains("Wooden"), "{report}");

        doc.apply_command("Layer Wooden delete").unwrap();
        assert!(doc.layers.is_empty());
        assert!(doc.meshes.iter().all(|mesh| mesh.layer == "Default"));

        // A layer can be created without any object.
        doc.apply_command("Layer Empty show").unwrap();
        assert_eq!(doc.layers.len(), 1);
        assert!(doc.apply_command("Layer Empty sideways").is_err());
    }

    #[test]
    fn cli_contour_and_section_create_curves() {
        // `Contour 1` on a 4x4x4 box (z in -2..2) sections at the
        // interior levels z = -1, 0, 1.
        let mut doc = box_doc();
        let message = doc.apply_command("Contour 1").unwrap()["message"]
            .as_str()
            .unwrap()
            .to_string();
        assert!(message.contains("contour"), "{message}");
        assert_eq!(doc.curves.len(), 3, "contour curves: {message}");
        for curve in &doc.curves {
            assert!(curve.points.len() >= 4);
            let z = curve.points[0].z;
            assert!(
                curve.points.iter().all(|p| (p.z - z).abs() < 1e-9),
                "contour loop is not planar at one z"
            );
            assert!(z == -1.0 || z == 0.0 || z == 1.0, "unexpected level {z}");
        }

        // `Section 0,0,0` slices the box with the single z=0 plane.
        let mut doc = box_doc();
        let message = doc.apply_command("Section 0,0,0").unwrap()["message"]
            .as_str()
            .unwrap()
            .to_string();
        assert!(message.contains("section"), "{message}");
        assert_eq!(doc.curves.len(), 1);
        assert!(doc.curves[0].points.len() >= 4);
        assert!(
            doc.curves[0]
                .points
                .iter()
                .all(|p| p.z.abs() < 1e-9),
            "section loop must lie in the z=0 plane"
        );

        // Usage errors are errors, not empty results.
        assert!(box_doc().apply_command("Contour 0").is_err());
        assert!(box_doc().apply_command("Contour -1").is_err());
        assert!(box_doc().apply_command("Section").is_err());
    }

    #[test]
    fn cli_silhouette_creates_edge_curves() {
        let mut doc = box_doc();
        let message = doc.apply_command("Silhouette 0,0,1").unwrap()["message"]
            .as_str()
            .unwrap()
            .to_string();
        assert!(message.contains("silhouette"), "{message}");
        assert!(!doc.curves.is_empty(), "silhouette produced no curves");
        assert!(
            doc.curves.iter().all(|curve| curve.points.len() == 2),
            "silhouette edges are stored as two-point curves"
        );

        // The default view direction also works.
        let mut doc = box_doc();
        doc.apply_command("Silhouette").unwrap();
        assert!(!doc.curves.is_empty());
    }

    #[test]
    fn cli_make2d_scene_command_exports_svg_and_dxf() {
        let svg_path = std::env::temp_dir().join(format!(
            "tomo_cli_scene_make2d_{}.svg",
            std::process::id()
        ));
        let dxf_path = std::env::temp_dir().join(format!(
            "tomo_cli_scene_make2d_{}.dxf",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&svg_path);
        let _ = std::fs::remove_file(&dxf_path);

        let mut doc = box_doc();
        let message =
            doc.apply_command(&format!("Make2D top {}", svg_path.display()))
                .unwrap()["message"]
                .as_str()
                .unwrap()
                .to_string();
        assert!(message.contains("Make2D top:"), "{message}");
        assert!(message.contains("exported to"), "{message}");
        let svg = std::fs::read_to_string(&svg_path).unwrap();
        assert!(svg.contains("<svg"), "missing svg root");
        assert!(svg.contains("Make2D-Visible"), "missing visible group");

        // The `hidden` token keeps occluded segments and DXF exports.
        let mut doc = box_doc();
        let message = doc
            .apply_command(&format!(
                "Make2D front {} hidden",
                dxf_path.display()
            ))
            .unwrap()["message"]
            .as_str()
            .unwrap()
            .to_string();
        assert!(message.contains("Make2D front:"), "{message}");
        assert!(
            !message.contains(", 0 hidden"),
            "expected hidden segments in: {message}"
        );
        let dxf = std::fs::read_to_string(&dxf_path).unwrap();
        assert!(dxf.contains("ENTITIES"), "missing DXF entities section");
        assert!(dxf.contains("Make2D_Visible"), "missing visible layer");

        // No output path: 4view is the default and only reports counts.
        let mut doc = box_doc();
        let message = doc.apply_command("Make2D 4view").unwrap()["message"]
            .as_str()
            .unwrap()
            .to_string();
        assert!(message.contains("Make2D 4view:"), "{message}");

        // Unsupported output extensions are errors.
        assert!(box_doc().apply_command("Make2D top out.png").is_err());

        let _ = std::fs::remove_file(&svg_path);
        let _ = std::fs::remove_file(&dxf_path);
    }

    #[test]
    fn cli_shrinkwrap_wraps_all_meshes_into_one() {
        let mut doc = box_doc();
        let message = doc.apply_command("ShrinkWrap 1 0.25 2").unwrap()["message"]
            .as_str().unwrap().to_string();
        assert!(message.contains("ShrinkWrap"), "{message}");
        assert_eq!(doc.meshes.len(), 1);
        assert!(doc.meshes[0].triangle_count() > 0);
        let volume = mesh_volume(&doc.meshes[0]);
        assert!(volume > 64.0 && volume < 95.0, "shrinkwrap volume {volume}");
        assert!(SceneDoc::default().apply_command("ShrinkWrap").is_err());
        assert!(box_doc().apply_command("ShrinkWrap 0").is_err());
    }

    #[test]
    fn cli_quadremesh_creates_subd_from_last_mesh() {
        let mut doc = box_doc();
        let message = doc.apply_command("QuadRemesh 6 0").unwrap()["message"]
            .as_str().unwrap().to_string();
        assert!(message.contains("QuadRemesh"), "{message}");
        assert_eq!(doc.subd_meshes.len(), 1);
        assert!(doc.subd_meshes[0].face_count() >= 4);
        doc.subd_meshes[0].validate().unwrap();
        assert!(SceneDoc::default().apply_command("QuadRemesh").is_err());
    }

    #[test]
    fn cli_multipipe_builds_subd_tube_from_curves() {
        let mut doc = SceneDoc::default();
        doc.apply_command("Line 0,0,0 3,0,0").unwrap();
        doc.apply_command("Line 3,0,0 3,3,0").unwrap();
        let message = doc.apply_command("MultiPipe 0.5 6").unwrap()["message"]
            .as_str().unwrap().to_string();
        assert!(message.contains("MultiPipe"), "{message}");
        assert_eq!(doc.subd_meshes.len(), 1);
        assert!(doc.subd_meshes[0].is_closed());
        doc.subd_meshes[0].validate().unwrap();
        assert!(SceneDoc::default().apply_command("MultiPipe").is_err());
    }

    #[test]
    fn cli_knife_cuts_last_subd_mesh() {
        let mut doc = SceneDoc::default();
        doc.apply_command("SubDBox 4 4 4").unwrap();
        let faces_before = doc.subd_meshes[0].face_count();
        let message = doc.apply_command("Knife 0,0,0 0,0,1").unwrap()["message"]
            .as_str().unwrap().to_string();
        assert!(message.contains("Knife"), "{message}");
        assert!(doc.subd_meshes[0].face_count() > 0);
        assert_ne!(doc.subd_meshes[0].face_count(), faces_before);
        doc.subd_meshes[0].validate().unwrap();
        assert!(box_doc().apply_command("Knife").is_err());
    }

    #[test]
    fn cli_soft_transform_moves_subd_vertices_within_radius() {
        let mut doc = SceneDoc::default();
        doc.apply_command("SubDPlane 4 4 3 3").unwrap();
        let message = doc.apply_command("SoftTransform 0,0,0 0,0,1 3").unwrap()["message"]
            .as_str().unwrap().to_string();
        assert!(message.contains("SoftTransform"), "{message}");
        let max_z = doc.subd_meshes[0].vertices.iter().map(|p| p.z).fold(f64::NEG_INFINITY, f64::max);
        assert!(max_z > 0.01 && max_z <= 1.0, "soft transform max_z {max_z}");
        assert!(box_doc().apply_command("SoftTransform 0,0,0 0,0,1 2").is_err());
    }

    #[test]
    fn cli_elmo_rebuilds_last_nurbs_curve() {
        let mut doc = SceneDoc::default();
        doc.apply_command("Line 0,0,0 10,0,0").unwrap();
        let message = doc.apply_command("Elmo 6 3 0").unwrap()["message"]
            .as_str().unwrap().to_string();
        assert!(message.contains("Elmo"), "{message}");
        let rebuilt = &doc.nurbs_curves.last().unwrap();
        assert_eq!(rebuilt.control_points.len(), 6);
        assert_eq!(rebuilt.degree, 3);
        approx_tol(rebuilt.evaluate(0.0).distance(Vec3::zero()), 0.0, 1e-6);
        approx_tol(rebuilt.evaluate(1.0).x, 10.0, 1e-6);
        assert!(doc.apply_command("Elmo 1 3 0").is_err());
        assert!(SceneDoc::default().apply_command("Elmo").is_err());
    }

    #[test]
    fn cli_inflatecrv_offsets_last_nurbs_curve() {
        let mut doc = SceneDoc::default();
        doc.apply_command("Circle 2").unwrap();
        let message = doc.apply_command("InflateCrv 0.5").unwrap()["message"]
            .as_str().unwrap().to_string();
        assert!(message.contains("InflateCrv"), "{message}");
        let inflated = doc.nurbs_curves.last().unwrap();
        approx_tol(inflated.evaluate(0.0).length(), 2.5, 0.02);
        approx_tol(inflated.evaluate(0.5).length(), 2.5, 0.02);
        assert!(SceneDoc::default().apply_command("InflateCrv").is_err());
    }

    #[test]
    fn cli_stretchcrv_stretches_last_nurbs_curve() {
        let mut doc = SceneDoc::default();
        doc.apply_command("Line 0,0,0 10,0,0").unwrap();
        let message = doc.apply_command("StretchCrv 15 end").unwrap()["message"]
            .as_str().unwrap().to_string();
        assert!(message.contains("StretchCrv"), "{message}");
        let stretched = doc.nurbs_curves.last().unwrap();
        approx_tol(stretched.approximate_length(65), 15.0, 1e-6);
        approx_tol(stretched.evaluate(1.0).x, 15.0, 1e-6);

        let mut doc = SceneDoc::default();
        doc.apply_command("Line 0,0,0 10,0,0").unwrap();
        doc.apply_command("StretchCrv 4 start").unwrap();
        let shrunk = doc.nurbs_curves.last().unwrap();
        approx_tol(shrunk.approximate_length(65), 4.0, 1e-6);
        approx_tol(shrunk.evaluate(1.0).x, 10.0, 1e-6);

        // Closed curves cannot be stretched.
        let mut doc = SceneDoc::default();
        doc.apply_command("Circle 2").unwrap();
        assert!(doc.apply_command("StretchCrv 20").is_err());
    }

    #[test]
    fn cli_project_pull_and_isocurve_add_curves() {
        let mut doc = SceneDoc::default();
        doc.apply_command("Plane 10 10").unwrap();
        doc.apply_command("Line -2,0,2 2,0,2").unwrap();

        let before = doc.curves.len();
        let message = doc.apply_command("Project 0,0,-1 24").unwrap()["message"]
            .as_str().unwrap().to_string();
        assert!(message.contains("Project created"), "{message}");
        assert!(doc.curves.len() > before);
        let projected = doc.curves.last().unwrap();
        assert!(
            projected.points.iter().all(|p| p.z.abs() < 1e-6),
            "projected curve must land on the z=0 plane"
        );

        let message = doc.apply_command("Pull 24").unwrap()["message"]
            .as_str().unwrap().to_string();
        assert!(message.contains("Pull created"), "{message}");
        let pulled = doc.curves.last().unwrap();
        assert!(pulled.points.iter().all(|p| p.z.abs() < 1e-6));

        let message = doc.apply_command("ExtractIsoCurve u 0.5").unwrap()["message"]
            .as_str().unwrap().to_string();
        assert!(message.contains("ExtractIsoCurve u=0.5"), "{message}");
        assert!(doc.curves.last().unwrap().points.len() >= 2);
        doc.apply_command("ExtractIsoCurve v 0.25").unwrap();

        // Project/Pull need a curve first.
        assert!(SceneDoc::default().apply_command("Project").is_err());
        assert!(SceneDoc::default().apply_command("Pull").is_err());
    }

    #[test]
    fn cli_global_edge_continuity_reports_box_edges() {
        let mut doc = box_doc();
        let message = doc.apply_command("GlobalEdgeContinuity 0.01 95 9").unwrap()["message"]
            .as_str().unwrap().to_string();
        assert!(message.contains("GlobalEdgeContinuity"), "{message}");
        assert!(message.contains("shared edge"), "{message}");
        assert!(message.contains("G0 pass"), "{message}");
        assert!(SceneDoc::default().apply_command("GlobalEdgeContinuity").is_err());
        assert!(box_doc().apply_command("GlobalEdgeContinuity -1").is_err());
    }

    #[test]
    fn cli_clash_detects_overlap_and_misses_far_meshes() {
        let mut doc = SceneDoc::default();
        doc.apply_command("Box 4 4 4").unwrap();
        doc.apply_command("Box 4 4 4 1,0,0").unwrap();
        let message = doc.apply_command("Clash").unwrap()["message"]
            .as_str().unwrap().to_string();
        assert!(message.contains("Clash detected"), "{message}");

        let mut doc = SceneDoc::default();
        doc.apply_command("Box 4 4 4").unwrap();
        doc.apply_command("Box 4 4 4 20,0,0").unwrap();
        let message = doc.apply_command("Clash").unwrap()["message"]
            .as_str().unwrap().to_string();
        assert!(message.contains("No clash"), "{message}");

        assert!(box_doc().apply_command("Clash").is_err());
    }

    #[test]
    fn cli_hydrostatics_reports_submerged_volume() {
        let mut doc = box_doc();
        let message = doc.apply_command("Hydrostatics 0").unwrap()["message"]
            .as_str().unwrap().to_string();
        assert!(message.contains("Hydrostatics"), "{message}");
        assert!(message.contains("volume 32."), "{message}");

        let message = doc.apply_command("Hydrostatics 5").unwrap()["message"]
            .as_str().unwrap().to_string();
        assert!(message.contains("volume 64."), "{message}");
        let message = doc.apply_command("Hydrostatics -5").unwrap()["message"]
            .as_str().unwrap().to_string();
        assert!(message.contains("volume 0."), "{message}");
        assert!(SceneDoc::default().apply_command("Hydrostatics").is_err());
    }

