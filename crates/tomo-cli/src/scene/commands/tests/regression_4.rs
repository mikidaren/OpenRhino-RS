use super::*;
    #[test]
    fn cli_transitcorridor_builds_blocks_and_stations() {
        let mut doc = SceneDoc::default();
        let message = cli_message(&mut doc, "TransitCorridor");
        assert!(message.contains("TransitCorridor"), "{message}");
        assert!(message.contains("station_count="), "{message}");
        assert!(message.contains("mean_walk_min="), "{message}");
        assert!(message.contains("total_gfa_m2="), "{message}");
        assert_eq!(doc.meshes.len(), 2);
        assert!(doc.meshes.iter().all(|m| m.triangle_count() > 0));
        assert!(!doc.curves.is_empty());

        let mut alias_doc = SceneDoc::default();
        let alias_message = cli_message(&mut alias_doc, "transit_corridor 480 200 120 22 28");
        assert!(alias_message.contains("TransitCorridor"), "{alias_message}");
        assert_eq!(alias_doc.meshes.len(), 2);
        assert!(!alias_doc.curves.is_empty());

        assert!(SceneDoc::default().apply_command("TransitCorridor 0").is_err());
        assert!(SceneDoc::default()
            .apply_command("TransitCorridor 320 140 0")
            .is_err());
    }

    #[test]
    fn cli_adaptiveshading_builds_heatmap() {
        let mut doc = SceneDoc::default();
        let message = cli_message(&mut doc, "AdaptiveShading");
        assert!(message.contains("AdaptiveShading"), "{message}");
        assert!(message.contains("louvers="), "{message}");
        assert!(message.contains("unshaded_shgc_kw="), "{message}");
        assert!(message.contains("shaded_shgc_kw="), "{message}");
        assert!(message.contains("cooling_savings_pct="), "{message}");
        assert!(message.contains("daylight_autonomy_pct="), "{message}");
        assert_eq!(doc.meshes.len(), 1);
        assert!(doc.meshes[0].triangle_count() > 0);
        assert!(doc.meshes[0].heatmap_meta.is_some());
        assert_eq!(doc.curves.len(), 0);

        let mut alias_doc = SceneDoc::default();
        let alias_message = cli_message(&mut alias_doc, "adaptive_shading 60 40 14 10 45 160 600");
        assert!(alias_message.contains("AdaptiveShading"), "{alias_message}");
        assert_eq!(alias_doc.meshes.len(), 1);

        assert!(SceneDoc::default().apply_command("AdaptiveShading 0").is_err());
        assert!(SceneDoc::default()
            .apply_command("AdaptiveShading 48 36 12 9 0")
            .is_err());
    }

    #[test]
    fn cli_robotictoolpath_builds_toolpaths() {
        let mut doc = SceneDoc::default();
        let message = cli_message(&mut doc, "RoboticToolpath");
        assert!(message.contains("RoboticToolpath"), "{message}");
        assert!(message.contains("joint_count="), "{message}");
        assert!(message.contains("total_cut_length_m="), "{message}");
        assert!(message.contains("cycle_time_min="), "{message}");
        assert!(message.contains("waste_ratio_pct="), "{message}");
        assert!(message.contains("toolpaths="), "{message}");
        assert_eq!(doc.meshes.len(), 0);
        assert_eq!(doc.curves.len(), 16);
        assert!(doc.curves.iter().all(|c| c.points.len() >= 2));

        let mut alias_doc = SceneDoc::default();
        let alias_message = cli_message(&mut alias_doc, "robotic_toolpath 24 10 0.4 5 80");
        assert!(alias_message.contains("RoboticToolpath"), "{alias_message}");
        assert_eq!(alias_doc.curves.len(), 20);

        assert!(SceneDoc::default().apply_command("RoboticToolpath 0").is_err());
        assert!(SceneDoc::default()
            .apply_command("RoboticToolpath 18 8 0.32 4.5 0")
            .is_err());
    }

    #[test]
    fn cli_kineticorigamifacade_builds_facade_and_rays() {
        let mut doc = SceneDoc::default();
        let message = cli_message(&mut doc, "KineticOrigamiFacade");
        assert!(message.contains("KineticOrigamiFacade"), "{message}");
        assert!(message.contains("panel_count="), "{message}");
        assert!(message.contains("cooling_savings_pct="), "{message}");
        assert!(message.contains("mean_aperture_ratio="), "{message}");
        assert!(message.contains("sun_rays="), "{message}");
        assert_eq!(doc.meshes.len(), 2);
        assert!(doc.meshes.iter().all(|m| m.triangle_count() > 0));
        assert!(!doc.curves.is_empty());

        let mut alias_doc = SceneDoc::default();
        let alias_message =
            cli_message(&mut alias_doc, "kinetic_origami_facade 50 32 12 8 40 160");
        assert!(alias_message.contains("KineticOrigamiFacade"), "{alias_message}");
        assert_eq!(alias_doc.meshes.len(), 2);
        assert!(!alias_doc.curves.is_empty());

        assert!(SceneDoc::default().apply_command("KineticOrigamiFacade 0").is_err());
        assert!(SceneDoc::default()
            .apply_command("KineticOrigamiFacade 42 28 10 7 0")
            .is_err());
    }

    #[test]
    fn cli_robotictimberpavilion_builds_shell_and_toolpaths() {
        let mut doc = SceneDoc::default();
        let message = cli_message(&mut doc, "RoboticTimberPavilion");
        assert!(message.contains("RoboticTimberPavilion"), "{message}");
        assert!(message.contains("cassette_count="), "{message}");
        assert!(message.contains("total_cut_length_m="), "{message}");
        assert!(message.contains("timber_volume_m3="), "{message}");
        assert!(message.contains("toolpaths="), "{message}");
        assert_eq!(doc.meshes.len(), 2);
        assert!(doc.meshes.iter().all(|m| m.triangle_count() > 0));
        assert_eq!(doc.curves.len(), 48);

        let mut alias_doc = SceneDoc::default();
        let alias_message =
            cli_message(&mut alias_doc, "robotic_timber_pavilion 26 18 6.5 5 14");
        assert!(alias_message.contains("RoboticTimberPavilion"), "{alias_message}");
        assert_eq!(alias_doc.meshes.len(), 2);
        assert_eq!(alias_doc.curves.len(), 70);

        assert!(SceneDoc::default().apply_command("RoboticTimberPavilion 0").is_err());
        assert!(SceneDoc::default()
            .apply_command("RoboticTimberPavilion 22 16 0")
            .is_err());
    }

    #[test]
    fn cli_unknown_command_lists_research_commands() {
        let err = SceneDoc::default()
            .apply_command("BogusResearchCommand")
            .unwrap_err();
        assert!(err.contains("UnaAnalyze"), "{err}");
        assert!(err.contains("CommercialCluster"), "{err}");
        assert!(err.contains("OptimizeCluster"), "{err}");
        assert!(err.contains("SpaceSyntaxVGA"), "{err}");
        assert!(err.contains("CommercialFloorplan"), "{err}");
        assert!(err.contains("SolarRadiation"), "{err}");
        assert!(err.contains("WindCanyon"), "{err}");
        assert!(err.contains("SolarCourtyard"), "{err}");
        assert!(err.contains("EgressAnalyze"), "{err}");
        assert!(err.contains("DaylightDepth"), "{err}");
        assert!(err.contains("TowerCorePlan"), "{err}");
        assert!(err.contains("ParkingLayout"), "{err}");
        assert!(err.contains("AdaptiveShading"), "{err}");
        assert!(err.contains("RoboticToolpath"), "{err}");
        assert!(err.contains("KineticOrigamiFacade"), "{err}");
        assert!(err.contains("RoboticTimberPavilion"), "{err}");
        assert!(err.contains("SocialForceCrowd"), "{err}");
        assert!(err.contains("FruinLosAudit"), "{err}");
        assert!(err.contains("TransitConcourse"), "{err}");
        assert!(err.contains("StadiumVomitory"), "{err}");
    }

    #[test]
    fn cli_socialforcecrowd_builds_heatmap_and_trajectories() {
        let mut doc = SceneDoc::default();
        let message = cli_message(&mut doc, "SocialForceCrowd");
        assert!(message.contains("SocialForceCrowd"), "{message}");
        assert!(message.contains("peak_density_p_m2="), "{message}");
        assert!(message.contains("mean_speed_mps="), "{message}");
        assert!(message.contains("evacuation_time_s="), "{message}");
        assert!(message.contains("fruin_los_grade="), "{message}");
        assert!(message.contains("trajectories="), "{message}");
        assert_eq!(doc.meshes.len(), 1);
        assert!(doc.meshes.iter().all(|m| m.triangle_count() > 0));
        assert_eq!(doc.curves.len(), 12);

        let mut alias_doc = SceneDoc::default();
        let alias_message =
            cli_message(&mut alias_doc, "social_force_crowd 48 30 80 5 60");
        assert!(alias_message.contains("SocialForceCrowd"), "{alias_message}");
        assert_eq!(alias_doc.meshes.len(), 1);
        assert_eq!(alias_doc.curves.len(), 12);

        assert!(SceneDoc::default().apply_command("SocialForceCrowd 0").is_err());
        assert!(SceneDoc::default()
            .apply_command("SocialForceCrowd 40 24 60 4 0")
            .is_err());
    }

    #[test]
    fn cli_fruinlosaudit_reports_density_and_clearance() {
        let mut doc = SceneDoc::default();
        let message = cli_message(&mut doc, "FruinLosAudit");
        assert!(message.contains("FruinLosAudit"), "{message}");
        assert!(message.contains("density_p_m2="), "{message}");
        assert!(message.contains("specific_flow_p_m_min="), "{message}");
        assert!(message.contains("clearance_time_min="), "{message}");
        assert!(message.contains("fruin_los_code="), "{message}");
        assert!(message.contains("nfpa130_compliant="), "{message}");
        assert_eq!(doc.meshes.len(), 0);
        assert_eq!(doc.curves.len(), 0);

        let mut alias_doc = SceneDoc::default();
        let alias_message =
            cli_message(&mut alias_doc, "fruin_los_audit 2000 8 5 2.4 3000");
        assert!(alias_message.contains("FruinLosAudit"), "{alias_message}");
        assert!(alias_message.contains("occupants=2000"), "{alias_message}");

        assert!(SceneDoc::default().apply_command("FruinLosAudit 0").is_err());
        assert!(SceneDoc::default()
            .apply_command("FruinLosAudit 1800 0")
            .is_err());
    }

    #[test]
    fn cli_transitconcourse_builds_hub_and_trajectories() {
        let mut doc = SceneDoc::default();
        let message = cli_message(&mut doc, "TransitConcourse");
        assert!(message.contains("TransitConcourse"), "{message}");
        assert!(message.contains("peak_density_p_m2="), "{message}");
        assert!(message.contains("evacuation_time_s="), "{message}");
        assert!(message.contains("fruin_los_grade="), "{message}");
        assert!(message.contains("trajectories="), "{message}");
        assert_eq!(doc.meshes.len(), 2);
        assert!(doc.meshes.iter().all(|m| m.triangle_count() > 0));
        assert_eq!(doc.curves.len(), 12);

        let mut alias_doc = SceneDoc::default();
        let alias_message =
            cli_message(&mut alias_doc, "transit_concourse 80 40 14 8 90");
        assert!(alias_message.contains("TransitConcourse"), "{alias_message}");
        assert_eq!(alias_doc.meshes.len(), 2);
        assert_eq!(alias_doc.curves.len(), 12);

        assert!(SceneDoc::default().apply_command("TransitConcourse 0").is_err());
        assert!(SceneDoc::default()
            .apply_command("TransitConcourse 64 32 0")
            .is_err());
    }

    #[test]
    fn cli_stadiumvomitory_builds_bowl_and_flow_paths() {
        let mut doc = SceneDoc::default();
        let message = cli_message(&mut doc, "StadiumVomitory");
        assert!(message.contains("StadiumVomitory"), "{message}");
        assert!(message.contains("clearance_time_min="), "{message}");
        assert!(message.contains("peak_density_p_m2="), "{message}");
        assert!(message.contains("seat_count="), "{message}");
        assert!(message.contains("flow_paths="), "{message}");
        assert_eq!(doc.meshes.len(), 2);
        assert!(doc.meshes.iter().all(|m| m.triangle_count() > 0));
        assert_eq!(doc.curves.len(), 8);

        let mut alias_doc = SceneDoc::default();
        let alias_message =
            cli_message(&mut alias_doc, "stadium_vomitory 60 30 6 10 8000");
        assert!(alias_message.contains("StadiumVomitory"), "{alias_message}");
        assert_eq!(alias_doc.meshes.len(), 2);
        assert_eq!(alias_doc.curves.len(), 10);

        assert!(SceneDoc::default().apply_command("StadiumVomitory 0").is_err());
        assert!(SceneDoc::default()
            .apply_command("StadiumVomitory 48 24 10 8 0")
            .is_err());
    }

