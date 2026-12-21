use super::*;
    #[test]
    fn rhino_alias_table_expands_all_user_aliases() {
        let cases = [
            ("m 1,0,0", "move"),
            ("c", "copy"),
            ("g", "group"),
            ("gg", "group"),
            ("qq 0 1", "pushpull"),
            ("sc x 2", "scale1d"),
            ("sc3 2", "scale"),
            ("sr 6 4", "plane"),
            ("srf 6 4", "planarsrf"),
            ("ss", "sellast"),
            ("u", "undo"),
            ("ex", "explode"),
            ("et 2", "extend"),
            ("arr 3", "arraycrv"),
            ("ro3 90", "rotate3d"),
            ("mi3 x", "mirror"),
            ("xyz 1,2,3", "setpt"),
            ("ze", "zoomextents"),
            ("zea", "zoomextentsall"),
            ("zsa", "zoomselectedall"),
            ("zt", "zoomtarget"),
            ("zz", "zoom"),
        ];
        for (raw, expected) in cases {
            let parsed = parse_command(raw).unwrap();
            assert_eq!(parsed.verb, expected, "alias for '{raw}'");
        }
        // Canonical long forms also land on the same handlers.
        for (raw, expected) in [
            ("Scale1D x 2", "scale1d"),
            ("PlanarSrf", "planarsrf"),
            ("SelLast", "sellast"),
            ("ArrayCrv 3", "arraycrv"),
            ("Rotate3D 90", "rotate3d"),
            ("SetPt 1,2,3", "setpt"),
            ("ImportGH x.ghx", "importgh"),
        ] {
            assert_eq!(parse_command(raw).unwrap().verb, expected);
        }
    }

    #[test]
    fn alias_m_moves_last_mesh() {
        let mut doc = SceneDoc::default();
        cli_message(&mut doc, "Box 10 10 10");
        let before = doc.bounding_box().unwrap().center();
        let message = cli_message(&mut doc, "m 5,0,0");
        assert!(message.contains("Moved"), "{message}");
        let after = doc.bounding_box().unwrap().center();
        assert!((after.x - before.x - 5.0).abs() < 1e-6, "{before:?} -> {after:?}");
    }

    #[test]
    fn alias_c_copies_last_mesh() {
        let mut doc = SceneDoc::default();
        cli_message(&mut doc, "Box 10 10 10");
        let message = cli_message(&mut doc, "c");
        assert!(message.contains("Duplicated"), "{message}");
        assert_eq!(doc.meshes.len(), 2);
    }

    #[test]
    fn alias_g_and_gg_group_last_object() {
        let mut doc = SceneDoc::default();
        cli_message(&mut doc, "Box 10 10 10");
        let message = cli_message(&mut doc, "g");
        assert!(message.contains("Group"), "{message}");
        assert_eq!(doc.groups.len(), 1);
        let mut doc = SceneDoc::default();
        cli_message(&mut doc, "Box 10 10 10");
        cli_message(&mut doc, "gg");
        assert_eq!(doc.groups.len(), 1);
    }

    #[test]
    fn alias_qq_pushpulls_a_face() {
        let mut doc = SceneDoc::default();
        cli_message(&mut doc, "Box 10 10 10");
        let message = cli_message(&mut doc, "qq 0 2");
        assert!(message.contains("PushPull"), "{message}");
    }

    #[test]
    fn alias_sc_scales_along_one_axis() {
        let mut doc = SceneDoc::default();
        cli_message(&mut doc, "Box 10 10 10");
        let message = cli_message(&mut doc, "sc x 2");
        assert!(message.contains("Scale1D"), "{message}");
        let size = doc.bounding_box().unwrap().size();
        assert!((size.x - 20.0).abs() < 1e-4, "size={size:?}");
        assert!((size.y - 10.0).abs() < 1e-4, "size={size:?}");
        assert!((size.z - 10.0).abs() < 1e-4, "size={size:?}");
    }

    #[test]
    fn alias_sc3_uniform_scale() {
        let mut doc = SceneDoc::default();
        cli_message(&mut doc, "Box 10 10 10");
        let message = cli_message(&mut doc, "sc3 2");
        assert!(message.contains("Scaled"), "{message}");
        let size = doc.bounding_box().unwrap().size();
        assert!((size.x - 20.0).abs() < 1e-4, "size={size:?}");
    }

    #[test]
    fn alias_sr_creates_plane() {
        let mut doc = SceneDoc::default();
        let message = cli_message(&mut doc, "sr 6 4");
        assert!(message.contains("Created Plane"), "{message}");
        assert_eq!(doc.meshes.len(), 1);
    }

    #[test]
    fn alias_srf_creates_planar_surface() {
        let mut doc = SceneDoc::default();
        let message = cli_message(&mut doc, "srf 6 4");
        assert!(message.contains("PlanarSrf"), "{message}");
        assert_eq!(doc.meshes.len(), 1);
        assert_eq!(doc.nurbs_solids.len(), 1);
    }

    #[test]
    fn alias_ss_selects_last_object() {
        let mut doc = SceneDoc::default();
        cli_message(&mut doc, "Box 10 10 10");
        let last_id = doc.meshes.last().unwrap().id.clone();
        let message = cli_message(&mut doc, "ss");
        assert!(message.contains("SelLast"), "{message}");
        assert_eq!(doc.selection, vec![last_id]);
    }

    #[test]
    fn alias_u_undoes_last_creation() {
        let mut doc = SceneDoc::default();
        cli_message(&mut doc, "Box 10 10 10");
        assert_eq!(doc.meshes.len(), 1);
        let message = cli_message(&mut doc, "u");
        assert!(message.contains("Undo"), "{message}");
        assert!(doc.meshes.is_empty());
        // Undo on an empty document is a harmless no-op.
        let message = cli_message(&mut doc, "u");
        assert!(message.contains("nothing to undo"), "{message}");
    }

    #[test]
    fn alias_ex_explodes_block_instance() {
        let mut doc = SceneDoc::default();
        cli_message(&mut doc, "Box 10 10 10");
        cli_message(&mut doc, "Block Widget");
        cli_message(&mut doc, "Insert Widget");
        assert_eq!(doc.block_instances.len(), 1);
        let message = cli_message(&mut doc, "ex");
        assert!(message.contains("Exploded"), "{message}");
        assert!(doc.block_instances.is_empty());
    }

    #[test]
    fn alias_et_extends_last_curve() {
        let mut doc = SceneDoc::default();
        cli_message(&mut doc, "Line 0,0,0 10,0,0");
        let message = cli_message(&mut doc, "et 5");
        assert!(message.contains("Extend"), "{message}");
        assert_eq!(doc.curves.len(), 1);
        let pts = &doc.curves[0].points;
        assert_eq!(pts.len(), 3);
        assert!((pts[2].x - 15.0).abs() < 1e-9, "end={:?}", pts[2]);
    }

    #[test]
    fn alias_arr_arrays_along_curve() {
        let mut doc = SceneDoc::default();
        cli_message(&mut doc, "Box 2 2 2");
        let tris_before = doc.meshes[0].triangle_count();
        cli_message(&mut doc, "Line 0,0,0 10,0,0");
        let message = cli_message(&mut doc, "arr 3");
        assert!(message.contains("ArrayCrv"), "{message}");
        assert!(message.contains("3 copies"), "{message}");
        assert_eq!(doc.meshes.len(), 1);
        assert_eq!(doc.meshes[0].triangle_count(), tris_before * 3);
    }

    #[test]
    fn alias_ro3_rotates_in_3d() {
        let mut doc = SceneDoc::default();
        cli_message(&mut doc, "Box 10 2 2");
        let message = cli_message(&mut doc, "ro3 90");
        assert!(message.contains("Rotated 90"), "{message}");
        let size = doc.bounding_box().unwrap().size();
        assert!((size.x - 2.0).abs() < 1e-3, "size={size:?}");
        assert!((size.y - 10.0).abs() < 1e-3, "size={size:?}");
    }

    #[test]
    fn alias_mi3_mirrors_last_object() {
        let mut doc = SceneDoc::default();
        cli_message(&mut doc, "Box 10 10 10");
        let message = cli_message(&mut doc, "mi3 x");
        assert!(message.contains("Mirrored"), "{message}");
    }

    #[test]
    fn alias_xyz_sets_points() {
        let mut doc = SceneDoc::default();
        cli_message(&mut doc, "Line 0,0,0 10,0,0");
        let message = cli_message(&mut doc, "xyz 5,5,5");
        assert!(message.contains("SetPt"), "{message}");
        for pt in &doc.curves[0].points {
            assert!((pt.x - 5.0).abs() < 1e-9 && (pt.y - 5.0).abs() < 1e-9 && (pt.z - 5.0).abs() < 1e-9);
        }
    }

    #[test]
    fn zoom_aliases_report_bbox() {
        for alias in ["ze", "zea", "zsa", "zt", "zz"] {
            let mut doc = SceneDoc::default();
            cli_message(&mut doc, "Box 10 10 10");
            let message = cli_message(&mut doc, alias);
            assert!(message.contains("Zoom"), "{alias}: {message}");
            assert!(message.contains("objects=1"), "{alias}: {message}");
            assert!(message.contains("bbox"), "{alias}: {message}");
        }
        // Empty document zooms are harmless.
        let mut doc = SceneDoc::default();
        assert!(cli_message(&mut doc, "ze").contains("empty"));
    }

    #[test]
    fn importgh_imports_ghx_and_evaluates_geometry() {
        let path = std::env::temp_dir().join(format!(
            "tomo_cli_importgh_test_{}.ghx",
            std::process::id()
        ));
        std::fs::write(&path, importgh_ghx_text()).unwrap();
        let mut doc = SceneDoc::default();
        let message = cli_message(&mut doc, &format!("ImportGH {}", path.display()));
        let _ = std::fs::remove_file(&path);
        assert!(message.contains("ImportGH"), "{message}");
        assert!(message.contains("format=ghx"), "{message}");
        assert!(message.contains("components=2"), "{message}");
        assert!(message.contains("sliders=1"), "{message}");
        assert!(message.contains("wires="), "{message}");
        assert!(message.contains("meshes_added=1"), "{message}");
        assert_eq!(doc.meshes.len(), 1);
    }

    #[test]
    fn importgh_imports_gzipped_gh() {
        let path = std::env::temp_dir().join(format!(
            "tomo_cli_importgh_test_{}.gh",
            std::process::id()
        ));
        std::fs::write(&path, gzip_store_cli(importgh_ghx_text().as_bytes())).unwrap();
        let mut doc = SceneDoc::default();
        let message = cli_message(&mut doc, &format!("ImportGH {}", path.display()));
        let _ = std::fs::remove_file(&path);
        assert!(message.contains("format=gh"), "{message}");
        assert_eq!(doc.meshes.len(), 1);
    }

    #[test]
    fn importgh_missing_argument_or_file_errors() {
        let mut doc = SceneDoc::default();
        assert!(doc.apply_command("ImportGH").is_err());
        assert!(doc
            .apply_command("ImportGH definitely_missing_tomo3d_importgh_test.ghx")
            .is_err());
    }

    #[test]
    fn cli_unaanalyze_reports_metrics_and_adds_streets() {
        let mut doc = SceneDoc::default();
        let message = cli_message(&mut doc, "UnaAnalyze");
        assert!(message.contains("UnaAnalyze"), "{message}");
        assert!(message.contains("nodes=64"), "{message}");
        assert!(message.contains("edges="), "{message}");
        assert!(message.contains("max_reach_node="), "{message}");
        assert!(message.contains("max_gravity="), "{message}");
        assert!(message.contains("max_betweenness="), "{message}");
        assert!(message.contains("closeness="), "{message}");
        assert!(message.contains("straightness="), "{message}");
        assert!(!doc.curves.is_empty(), "street curves should be added");
        assert!(doc.meshes.is_empty());
    }

    #[test]
    fn cli_unaanalyze_custom_and_invalid_arguments() {
        let mut doc = SceneDoc::default();
        let message = cli_message(&mut doc, "UnaAnalyze 120 90 5 4 150 1.5");
        assert!(message.contains("nodes=20"), "{message}");
        assert!(message.contains("radius=150"), "{message}");
        assert!(message.contains("beta=1.5"), "{message}");
        assert!(SceneDoc::default().apply_command("UnaAnalyze 0").is_err());
        assert!(SceneDoc::default()
            .apply_command("UnaAnalyze 100 100 8 8 100 -1")
            .is_err());
        assert!(SceneDoc::default()
            .apply_command("UnaAnalyze 100 100 8 8 -5")
            .is_err());
    }

    #[test]
    fn cli_commercialcluster_builds_mesh_and_streets() {
        let mut doc = SceneDoc::default();
        let message = cli_message(
            &mut doc,
            "CommercialCluster 240 200 9 8 4 2.5 1.0",
        );
        assert!(message.contains("Created CommercialCluster"), "{message}");
        assert!(message.contains("anchors=4"), "{message}");
        assert!(message.contains("buildings="), "{message}");
        assert!(message.contains("achieved_far="), "{message}");
        assert!(message.contains("target_far=2.5"), "{message}");
        assert_eq!(doc.meshes.len(), 1);
        assert!(doc.meshes[0].triangle_count() > 0);
        assert!(!doc.curves.is_empty());
    }

    #[test]
    fn cli_commercialcluster_invalid_far_errors() {
        assert!(SceneDoc::default()
            .apply_command("CommercialCluster 240 200 9 8 4 0")
            .is_err());
        assert!(SceneDoc::default()
            .apply_command("CommercialCluster 0")
            .is_err());
        assert!(SceneDoc::default()
            .apply_command("CommercialCluster 240 200 9 8 4 2.5 -1")
            .is_err());
    }

    #[test]
    fn cli_optimizecluster_defaults_build_best_cluster_and_heatmap() {
        let mut doc = SceneDoc::default();
        let message = cli_message(&mut doc, "OptimizeCluster");
        assert!(message.contains("OptimizeCluster"), "{message}");
        assert!(message.contains("candidates=8"), "{message}");
        assert!(message.contains("pareto="), "{message}");
        assert!(message.contains("recommended="), "{message}");
        assert!(message.contains("far="), "{message}");
        assert!(message.contains("gravity="), "{message}");
        assert!(message.contains("svf="), "{message}");
        assert_eq!(doc.meshes.len(), 2);
        assert!(doc.meshes.iter().all(|m| m.triangle_count() > 0));
        assert!(doc.meshes[1].heatmap_meta.is_some());
        assert_eq!(doc.meshes[1].vertex_colors.len(), doc.meshes[1].positions.len());
        assert!(!doc.curves.is_empty());
    }

    #[test]
    fn cli_optimizecluster_custom_arguments_and_alias() {
        let mut doc = SceneDoc::default();
        let message = cli_message(&mut doc, "OptimizeCluster 120 100 2.0 4 1.2");
        assert!(message.contains("Created OptimizeCluster"), "{message}");
        assert!(message.contains("candidates=4"), "{message}");
        assert!(message.contains("target_far=2"), "{message}");
        assert_eq!(doc.meshes.len(), 2);
        assert!(!doc.curves.is_empty());
        let mut alias_doc = SceneDoc::default();
        let alias_message = cli_message(&mut alias_doc, "optimize_cluster 120 100 2.0 3 1.0");
        assert!(alias_message.contains("candidates=3"), "{alias_message}");
        assert_eq!(alias_doc.meshes.len(), 2);
    }

    #[test]
    fn cli_optimizecluster_invalid_arguments_error() {
        assert!(SceneDoc::default()
            .apply_command("OptimizeCluster 0")
            .is_err());
        assert!(SceneDoc::default()
            .apply_command("OptimizeCluster 120 100 0")
            .is_err());
        assert!(SceneDoc::default()
            .apply_command("OptimizeCluster 120 100 2.0 4 -1")
            .is_err());
        assert!(SceneDoc::default()
            .apply_command("OptimizeCluster 120 100 2.0 0")
            .is_err());
    }

    #[test]
    fn cli_spacesyntaxvga_reports_empty_plan() {
        let mut doc = SceneDoc::default();
        let message = cli_message(&mut doc, "SpaceSyntaxVGA");
        assert!(message.contains("SpaceSyntaxVGA"), "{message}");
        assert!(message.contains("cells=432"), "{message}");
        assert!(message.contains("free_cells="), "{message}");
        assert!(message.contains("mean_connectivity="), "{message}");
        assert!(message.contains("mean_integration="), "{message}");
        assert!(message.contains("vga_mean_integration="), "{message}");
        assert!(message.contains("intelligibility_r2="), "{message}");
        assert!(doc.meshes.is_empty());
    }

    #[test]
    fn cli_spacesyntaxvga_uses_document_curves_as_walls() {
        let mut doc = SceneDoc::default();
        doc.apply_command("Rectangle 40 30").unwrap();
        let curves_before = doc.curves.len();
        let message = cli_message(&mut doc, "SpaceSyntaxVGA 80 60 20 15");
        assert!(message.contains("cells=300"), "{message}");
        assert!(message.contains("obstacles="), "{message}");
        assert_eq!(doc.curves.len(), curves_before);
        assert!(SceneDoc::default()
            .apply_command("SpaceSyntaxVGA 0")
            .is_err());
    }

    #[test]
    fn cli_commercialfloorplan_builds_walls_floor_and_curves() {
        let mut doc = SceneDoc::default();
        let message = cli_message(
            &mut doc,
            "CommercialFloorplan 100 70 3 0.18 24",
        );
        assert!(message.contains("Created CommercialFloorplan"), "{message}");
        assert!(message.contains("anchors=3"), "{message}");
        assert!(message.contains("shops=24"), "{message}");
        assert!(message.contains("vga_mean_integration="), "{message}");
        assert!(message.contains("vga_intelligibility_r2="), "{message}");
        assert!(message.contains("wall_curves="), "{message}");
        assert_eq!(doc.meshes.len(), 2);
        assert!(doc.meshes.iter().all(|m| m.triangle_count() > 0));
        assert!(!doc.curves.is_empty());
    }

    #[test]
    fn cli_commercialfloorplan_invalid_arguments_error() {
        assert!(SceneDoc::default()
            .apply_command("CommercialFloorplan 100 70 3 0.9 24")
            .is_err());
        assert!(SceneDoc::default()
            .apply_command("CommercialFloorplan 100 70 3 -0.1 24")
            .is_err());
        assert!(SceneDoc::default()
            .apply_command("CommercialFloorplan 0")
            .is_err());
    }

    #[test]
    fn cli_solarradiation_defaults_and_alias_add_heatmap() {
        let mut doc = SceneDoc::default();
        let message = cli_message(&mut doc, "SolarRadiation");
        assert!(message.contains("SolarRadiation"), "{message}");
        assert!(message.contains("mean_kwh="), "{message}");
        assert!(message.contains("max_kwh="), "{message}");
        assert!(message.contains("shaded_ratio="), "{message}");
        assert_eq!(doc.meshes.len(), 1);
        assert!(doc.meshes[0].triangle_count() > 0);
        assert!(doc.meshes[0].heatmap_meta.is_some());

        let mut alias_doc = SceneDoc::default();
        let alias_message = cli_message(&mut alias_doc, "solar_radiation 60 40 8 6 30");
        assert!(alias_message.contains("SolarRadiation"), "{alias_message}");
        assert!(alias_message.contains("cols=8"), "{alias_message}");
        assert_eq!(alias_doc.meshes.len(), 1);
    }

    #[test]
    fn cli_windcanyon_defaults_and_custom_add_heatmap_ribbons_and_curves() {
        let mut doc = SceneDoc::default();
        let message = cli_message(&mut doc, "WindCanyon");
        assert!(message.contains("WindCanyon"), "{message}");
        assert!(message.contains("mean_speed="), "{message}");
        assert!(message.contains("venturi_peak="), "{message}");
        assert!(message.contains("comfort_ratio="), "{message}");
        assert_eq!(doc.meshes.len(), 2);
        assert!(doc.meshes.iter().all(|m| m.triangle_count() > 0));
        assert!(!doc.curves.is_empty());

        let mut alias_doc = SceneDoc::default();
        let alias_message = cli_message(&mut alias_doc, "wind_canyon 60 40 8 6 3.5 90");
        assert!(alias_message.contains("WindCanyon"), "{alias_message}");
        assert!(alias_message.contains("cols=8"), "{alias_message}");
        assert_eq!(alias_doc.meshes.len(), 2);
        assert!(!alias_doc.curves.is_empty());
    }

    #[test]
    fn cli_wind_canyon_reports_no_exterior_as_unavailable() {
        let mut doc = SceneDoc::default();
        doc.meshes.push(make_box(80.0, 80.0, 20.0, Vec3::new(40.0, 40.0, 10.0)));
        let message = cli_message(&mut doc, "WindCanyon 80 80 16 16 6 90");
        for term in [
            "eligible_cells=0 ", "excluded_cells=256 ", "qualifying_cells=0 ",
            "mean_speed_ms=unavailable ", "venturi_peak_ms=unavailable ", "comfort_ratio=unavailable ",
        ] {
            assert!(message.contains(term), "missing {term}: {message}");
        }
    }

    #[test]
    fn cli_solarcourtyard_builds_mesh_and_heatmap() {
        let mut doc = SceneDoc::default();
        let message = cli_message(&mut doc, "SolarCourtyard");
        assert!(message.contains("SolarCourtyard"), "{message}");
        assert!(message.contains("far="), "{message}");
        assert!(message.contains("sun_hours="), "{message}");
        assert!(message.contains("pv_mwh="), "{message}");
        assert_eq!(doc.meshes.len(), 2);
        assert!(doc.meshes.iter().all(|m| m.triangle_count() > 0));
        assert!(doc.meshes[1].heatmap_meta.is_some());

        let mut alias_doc = SceneDoc::default();
        let alias_message = cli_message(&mut alias_doc, "solar_courtyard 80 60 2.0 39.9 0.4");
        assert!(alias_message.contains("SolarCourtyard"), "{alias_message}");
        assert!(alias_message.contains("target_far=2"), "{alias_message}");
        assert_eq!(alias_doc.meshes.len(), 2);
    }

    #[test]
    fn cli_microclimate_invalid_arguments_error() {
        assert!(SceneDoc::default()
            .apply_command("SolarRadiation 0")
            .is_err());
        assert!(SceneDoc::default()
            .apply_command("SolarRadiation 80 0")
            .is_err());
        assert!(SceneDoc::default()
            .apply_command("WindCanyon 0")
            .is_err());
        assert!(SceneDoc::default()
            .apply_command("WindCanyon 80 60 12 10 -1")
            .is_err());
        assert!(SceneDoc::default()
            .apply_command("SolarCourtyard 0")
            .is_err());
        assert!(SceneDoc::default()
            .apply_command("SolarCourtyard 100 80 0")
            .is_err());
    }

    #[test]
    fn cli_egressanalyze_builds_heatmap() {
        let mut doc = SceneDoc::default();
        let message = cli_message(&mut doc, "EgressAnalyze");
        assert!(message.contains("EgressAnalyze"), "{message}");
        assert!(message.contains("max_travel_m="), "{message}");
        assert!(message.contains("ibc_compliant="), "{message}");
        assert_eq!(doc.meshes.len(), 1);
        assert!(doc.meshes[0].triangle_count() > 0);
        assert!(doc.meshes[0].heatmap_meta.is_some());

        let mut alias_doc = SceneDoc::default();
        let alias_message = cli_message(&mut alias_doc, "egress_analyze 44 32 16 12 0");
        assert!(alias_message.contains("EgressAnalyze"), "{alias_message}");
        assert!(alias_message.contains("sprinklered=0"), "{alias_message}");
        assert_eq!(alias_doc.meshes.len(), 1);
    }

    #[test]
    fn cli_daylightdepth_builds_heatmap() {
        let mut doc = SceneDoc::default();
        let message = cli_message(&mut doc, "DaylightDepth");
        assert!(message.contains("DaylightDepth"), "{message}");
        assert!(message.contains("mean_depth_m="), "{message}");
        assert!(message.contains("daylit_ratio="), "{message}");
        assert_eq!(doc.meshes.len(), 1);
        assert!(doc.meshes[0].triangle_count() > 0);
        assert!(doc.meshes[0].heatmap_meta.is_some());

        let mut alias_doc = SceneDoc::default();
        let alias_message = cli_message(&mut alias_doc, "daylight_depth 48 36 16 12 4.0");
        assert!(alias_message.contains("DaylightDepth"), "{alias_message}");
        assert_eq!(alias_doc.meshes.len(), 1);
    }

    #[test]
    fn cli_towercoreplan_builds_mesh_heatmap_and_corridors() {
        let mut doc = SceneDoc::default();
        let message = cli_message(&mut doc, "TowerCorePlan");
        assert!(message.contains("TowerCorePlan"), "{message}");
        assert!(message.contains("efficiency="), "{message}");
        assert!(message.contains("max_egress_m="), "{message}");
        assert!(message.contains("daylit_ratio="), "{message}");
        assert!(message.contains("ibc_compliant="), "{message}");
        assert_eq!(doc.meshes.len(), 2);
        assert!(doc.meshes.iter().all(|m| m.triangle_count() > 0));
        assert!(!doc.curves.is_empty());

        let mut alias_doc = SceneDoc::default();
        let alias_message = cli_message(&mut alias_doc, "corefloorplan 60 40 30 4.5 10");
        assert!(alias_message.contains("TowerCorePlan"), "{alias_message}");
        assert!(alias_message.contains("floors=30"), "{alias_message}");
        assert_eq!(alias_doc.meshes.len(), 2);
        assert!(!alias_doc.curves.is_empty());
    }

    #[test]
    fn cli_parkinglayout_builds_mesh_and_aisles() {
        let mut doc = SceneDoc::default();
        let message = cli_message(&mut doc, "ParkingLayout");
        assert!(message.contains("ParkingLayout"), "{message}");
        assert!(message.contains("stalls="), "{message}");
        assert!(message.contains("ada="), "{message}");
        assert!(message.contains("area_per_stall="), "{message}");
        assert_eq!(doc.meshes.len(), 1);
        assert!(doc.meshes[0].triangle_count() > 0);
        assert!(!doc.curves.is_empty());

        let mut alias_doc = SceneDoc::default();
        let alias_message = cli_message(&mut alias_doc, "parking_layout 96 72 2.5 5.2 6.0");
        assert!(alias_message.contains("ParkingLayout"), "{alias_message}");
        assert_eq!(alias_doc.meshes.len(), 1);
        assert!(!alias_doc.curves.is_empty());
    }

    #[test]
    fn cli_building_code_invalid_arguments_error() {
        for command in [
            "EgressAnalyze 0",
            "EgressAnalyze 48 0",
            "DaylightDepth 0",
            "DaylightDepth 48 36 16 12 0",
            "TowerCorePlan 0",
            "TowerCorePlan 48 36 24 0",
            "ParkingLayout 0",
            "ParkingLayout 72 54 0",
            "ParkingLayout 72 54 2.5 5.2 0",
        ] {
            assert!(
                SceneDoc::default().apply_command(command).is_err(),
                "expected error for {command}"
            );
        }
    }

    #[test]
    fn cli_sabinert60_reports_rt60() {
        let mut doc = SceneDoc::default();
        let message = cli_message(&mut doc, "SabineRT60");
        assert!(message.contains("SabineRT60"), "{message}");
        assert!(message.contains("rt60_sabine_s="), "{message}");
        assert!(message.contains("rt60_eyring_s="), "{message}");
        assert!(message.contains("band_rt60_s=["), "{message}");
        assert!(message.contains("iso3382_compliant="), "{message}");
        assert!(doc.meshes.is_empty());
        assert!(doc.curves.is_empty());

        let mut alias_doc = SceneDoc::default();
        let alias_message = cli_message(&mut alias_doc, "sabine_rt60 18000 4800 0.18 1500 1");
        assert!(alias_message.contains("SabineRT60"), "{alias_message}");
        assert!(alias_message.contains("hall_type_code=1"), "{alias_message}");

        assert!(SceneDoc::default().apply_command("SabineRT60 0").is_err());
        assert!(SceneDoc::default()
            .apply_command("SabineRT60 15000 4200 1.5")
            .is_err());
        assert!(SceneDoc::default()
            .apply_command("SabineRT60 15000 4200 0.2 1200 3")
            .is_err());
    }

    #[test]
    fn cli_auditoriumraytrace_builds_heatmap_and_rays() {
        let mut doc = SceneDoc::default();
        let message = cli_message(&mut doc, "AuditoriumRaytrace");
        assert!(message.contains("AuditoriumRaytrace"), "{message}");
        assert!(message.contains("mean_c80_db="), "{message}");
        assert!(message.contains("mean_sti="), "{message}");
        assert!(message.contains("receivers="), "{message}");
        assert_eq!(doc.meshes.len(), 1);
        assert!(doc.meshes[0].triangle_count() > 0);
        assert!(doc.meshes[0].heatmap_meta.is_some());
        assert!(!doc.curves.is_empty());

        let mut alias_doc = SceneDoc::default();
        let alias_message = cli_message(&mut alias_doc, "auditorium_raytrace 48 30 18 10 8 6");
        assert!(alias_message.contains("AuditoriumRaytrace"), "{alias_message}");
        assert_eq!(alias_doc.meshes.len(), 1);
        assert!(!alias_doc.curves.is_empty());

        assert!(SceneDoc::default()
            .apply_command("AuditoriumRaytrace 0")
            .is_err());
        assert!(SceneDoc::default()
            .apply_command("AuditoriumRaytrace 42 26 16 14 10 40")
            .is_err());
    }

    #[test]
    fn cli_concerthall_builds_shell_and_seats() {
        let mut doc = SceneDoc::default();
        let message = cli_message(&mut doc, "ConcertHall");
        assert!(message.contains("ConcertHall"), "{message}");
        assert!(message.contains("seats="), "{message}");
        assert!(message.contains("rt60_eyring_s="), "{message}");
        assert_eq!(doc.meshes.len(), 2);
        assert!(doc.meshes.iter().all(|m| m.triangle_count() > 0));
        assert!(!doc.curves.is_empty());

        let mut alias_doc = SceneDoc::default();
        let alias_message = cli_message(&mut alias_doc, "concert_hall 50 30 18 12 5 8");
        assert!(alias_message.contains("ConcertHall"), "{alias_message}");
        assert_eq!(alias_doc.meshes.len(), 2);
        assert!(!alias_doc.curves.is_empty());

        assert!(SceneDoc::default().apply_command("ConcertHall 0").is_err());
        assert!(SceneDoc::default()
            .apply_command("ConcertHall 44 26 16 40")
            .is_err());
    }

    #[test]
    fn cli_acousticcanopy_builds_panels() {
        let mut doc = SceneDoc::default();
        let message = cli_message(&mut doc, "AcousticCanopy");
        assert!(message.contains("AcousticCanopy"), "{message}");
        assert!(message.contains("coverage_uniformity="), "{message}");
        assert!(message.contains("mean_gain_db="), "{message}");
        assert_eq!(doc.meshes.len(), 2);
        assert!(doc.meshes.iter().all(|m| m.triangle_count() > 0));
        assert!(!doc.curves.is_empty());

        let mut alias_doc = SceneDoc::default();
        let alias_message = cli_message(&mut alias_doc, "acoustic_canopy 24 20 12 4 3 8");
        assert!(alias_message.contains("AcousticCanopy"), "{alias_message}");
        assert_eq!(alias_doc.meshes.len(), 2);
        assert!(!alias_doc.curves.is_empty());

        assert!(SceneDoc::default().apply_command("AcousticCanopy 0").is_err());
        assert!(SceneDoc::default()
            .apply_command("AcousticCanopy 22 18 0")
            .is_err());
    }

    #[test]
    fn cli_walkshedisochrone_builds_heatmap_and_contours() {
        let mut doc = SceneDoc::default();
        let message = cli_message(&mut doc, "WalkshedIsochrone");
        assert!(message.contains("WalkshedIsochrone"), "{message}");
        assert!(message.contains("pct_within_5min="), "{message}");
        assert!(message.contains("pct_within_10min="), "{message}");
        assert!(message.contains("pct_within_15min="), "{message}");
        assert!(message.contains("mean_walk_min="), "{message}");
        assert_eq!(doc.meshes.len(), 1);
        assert!(doc.meshes[0].triangle_count() > 0);
        assert!(doc.meshes[0].heatmap_meta.is_some());
        assert!(!doc.curves.is_empty());

        let mut alias_doc = SceneDoc::default();
        let alias_message = cli_message(&mut alias_doc, "walkshed_isochrone 800 600 20 16 1.2 3");
        assert!(alias_message.contains("WalkshedIsochrone"), "{alias_message}");
        assert_eq!(alias_doc.meshes.len(), 1);
        assert!(!alias_doc.curves.is_empty());

        assert!(SceneDoc::default().apply_command("WalkshedIsochrone 0").is_err());
        assert!(SceneDoc::default()
            .apply_command("WalkshedIsochrone 600 480 16 12 0")
            .is_err());
    }

    #[test]
    fn cli_landuseentropy_reports_city15_score() {
        let mut doc = SceneDoc::default();
        let message = cli_message(&mut doc, "LandUseEntropy");
        assert!(message.contains("LandUseEntropy"), "{message}");
        assert!(message.contains("shannon_entropy="), "{message}");
        assert!(message.contains("jobs_housing_ratio="), "{message}");
        assert!(message.contains("net_far="), "{message}");
        assert!(message.contains("green_per_capita_m2="), "{message}");
        assert!(message.contains("city15_score="), "{message}");
        assert_eq!(doc.meshes.len(), 0);
        assert_eq!(doc.curves.len(), 0);

        let mut alias_doc = SceneDoc::default();
        let alias_message =
            cli_message(&mut alias_doc, "land_use_entropy 60000 20000 30000 12000 20000 150000");
        assert!(alias_message.contains("LandUseEntropy"), "{alias_message}");
        assert_eq!(alias_doc.meshes.len(), 0);

        assert!(SceneDoc::default()
            .apply_command("LandUseEntropy 45000 18000 24000 9000 16000 0")
            .is_err());
        assert!(SceneDoc::default()
            .apply_command("LandUseEntropy -100")
            .is_err());
    }

    #[test]
    fn cli_todmasterplan_builds_district_and_greenways() {
        let mut doc = SceneDoc::default();
        let message = cli_message(&mut doc, "TodMasterplan");
        assert!(message.contains("TodMasterplan"), "{message}");
        assert!(message.contains("achieved_far="), "{message}");
        assert!(message.contains("city15_score="), "{message}");
        assert!(message.contains("pct_within_10min="), "{message}");
        assert!(message.contains("total_gfa_m2="), "{message}");
        assert_eq!(doc.meshes.len(), 2);
        assert!(doc.meshes.iter().all(|m| m.triangle_count() > 0));
        assert!(!doc.curves.is_empty());

        let mut alias_doc = SceneDoc::default();
        let alias_message = cli_message(&mut alias_doc, "tod_masterplan 480 360 3.5 8 6 0.25");
        assert!(alias_message.contains("TodMasterplan"), "{alias_message}");
        assert_eq!(alias_doc.meshes.len(), 2);
        assert!(!alias_doc.curves.is_empty());

        assert!(SceneDoc::default().apply_command("TodMasterplan 0").is_err());
        assert!(SceneDoc::default()
            .apply_command("TodMasterplan 360 280 3.2 6 4 0.9")
            .is_err());
    }

