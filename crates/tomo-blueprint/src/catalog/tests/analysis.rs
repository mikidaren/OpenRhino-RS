use super::*;
    #[test]
    fn q28a_structural_catalog_specs() {
        let catalog = node_catalog();
        assert_eq!(catalog.len(), 261);
        for (kind, title, category) in [
            ("math.truss_fea_3d", "3D Truss Linear FEA", NodeCategory::Math),
            ("math.thrust_network_vault", "ETH Thrust Network Vault", NodeCategory::Math),
            ("math.embodied_carbon_lca", "Embodied Carbon LCA (A1-A3)", NodeCategory::Math),
            ("solid.funicular_vault_shell", "Funicular Compression Vault", NodeCategory::Solid),
            ("solid.timber_gridshell", "Parametric Timber Gridshell", NodeCategory::Solid),
            ("solid.topo_opt_cantilever", "SIMP Topology Optimization", NodeCategory::Solid),
        ] {
            let spec = find(&catalog, kind);
            assert!(spec.is_pure, "{kind}");
            assert_eq!(spec.category, category, "{kind}");
            assert_eq!(spec.title, title, "{kind}");
        }
    }

    #[test]
    fn q28a_structural_pin_shapes_and_defaults() {
        let catalog = node_catalog();

        let truss = find(&catalog, "math.truss_fea_3d");
        assert_eq!(
            truss.inputs.iter().map(|p| (p.id.as_str(), p.pin_type, p.default_value.clone())).collect::<Vec<_>>(),
            vec![
                ("span", PinType::Float, Some(PinValue::Float(24.0))),
                ("width", PinType::Float, Some(PinValue::Float(4.0))),
                ("depth", PinType::Float, Some(PinValue::Float(2.4))),
                ("bays", PinType::Int, Some(PinValue::Int(8))),
                ("load_kn", PinType::Float, Some(PinValue::Float(120.0))),
                ("material_code", PinType::Int, Some(PinValue::Int(0))),
            ]
        );
        assert_eq!(
            truss.outputs.iter().map(|p| (p.id.as_str(), p.pin_type)).collect::<Vec<_>>(),
            vec![
                ("member_forces_kn", PinType::FloatList),
                ("max_deflection_mm", PinType::Float),
                ("deflection_ratio", PinType::Float),
                ("max_utilization", PinType::Float),
                ("total_mass_kg", PinType::Float),
                ("embodied_carbon_kg", PinType::Float),
                ("heatmap", PinType::Geometry),
            ]
        );

        let thrust = find(&catalog, "math.thrust_network_vault");
        assert_eq!(thrust.inputs[2].default_value, Some(PinValue::Int(12)));
        assert_eq!(thrust.inputs[4].default_value, Some(PinValue::Float(6.0)));
        assert_eq!(thrust.inputs[5].default_value, Some(PinValue::Float(18.0)));
        assert_eq!(
            thrust.outputs.iter().map(|p| (p.id.as_str(), p.pin_type)).collect::<Vec<_>>(),
            vec![
                ("heights_m", PinType::FloatList),
                ("crown_height_m", PinType::Float),
                ("horizontal_thrust_kn", PinType::Float),
                ("max_compression_mpa", PinType::Float),
                ("shell_volume_m3", PinType::Float),
                ("heatmap", PinType::Geometry),
            ]
        );

        let carbon = find(&catalog, "math.embodied_carbon_lca");
        assert_eq!(carbon.inputs[0].default_value, Some(PinValue::Float(4800.0)));
        assert_eq!(carbon.inputs[1].default_value, Some(PinValue::Int(6)));
        assert_eq!(carbon.inputs[2].default_value, Some(PinValue::Float(9.0)));
        assert_eq!(carbon.inputs[3].default_value, Some(PinValue::Int(0)));
        assert_eq!(
            carbon.outputs.iter().map(|p| (p.id.as_str(), p.pin_type)).collect::<Vec<_>>(),
            vec![
                ("carbon_intensity_kg_m2", PinType::Float),
                ("total_co2e_tonnes", PinType::Float),
                ("timber_vs_rc_savings_pct", PinType::Float),
                ("riba_2030_compliant", PinType::Float),
                ("comparison_kg_m2", PinType::FloatList),
            ]
        );

        let vault = find(&catalog, "solid.funicular_vault_shell");
        assert_eq!(
            vault.inputs.iter().map(|p| (p.id.as_str(), p.pin_type, p.default_value.clone())).collect::<Vec<_>>(),
            vec![
                ("span_x", PinType::Float, Some(PinValue::Float(28.0))),
                ("span_y", PinType::Float, Some(PinValue::Float(24.0))),
                ("nx", PinType::Int, Some(PinValue::Int(14))),
                ("ny", PinType::Int, Some(PinValue::Int(12))),
                ("load_kn_m2", PinType::Float, Some(PinValue::Float(6.5))),
                ("force_density", PinType::Float, Some(PinValue::Float(16.0))),
                ("oculus_ratio", PinType::Float, Some(PinValue::Float(0.18))),
            ]
        );
        assert_eq!(
            vault.outputs.iter().map(|p| (p.id.as_str(), p.pin_type)).collect::<Vec<_>>(),
            vec![
                ("geometry", PinType::Geometry),
                ("heatmap", PinType::Geometry),
                ("ribs", PinType::CurveList),
                ("crown_height_m", PinType::Float),
                ("horizontal_thrust_kn", PinType::Float),
                ("embodied_carbon_kg", PinType::Float),
            ]
        );

        let gridshell = find(&catalog, "solid.timber_gridshell");
        assert_eq!(gridshell.inputs[2].default_value, Some(PinValue::Float(6.5)));
        assert_eq!(gridshell.inputs[3].default_value, Some(PinValue::Int(10)));
        assert_eq!(gridshell.inputs[4].default_value, Some(PinValue::Int(8)));
        assert_eq!(gridshell.inputs[5].default_value, Some(PinValue::Float(0.24)));
        assert_eq!(
            gridshell.outputs.iter().map(|p| (p.id.as_str(), p.pin_type)).collect::<Vec<_>>(),
            vec![
                ("geometry", PinType::Geometry),
                ("heatmap", PinType::Geometry),
                ("lamellas", PinType::CurveList),
                ("max_deflection_mm", PinType::Float),
                ("timber_volume_m3", PinType::Float),
                ("embodied_carbon_kg", PinType::Float),
            ]
        );

        let topo = find(&catalog, "solid.topo_opt_cantilever");
        assert_eq!(
            topo.inputs.iter().map(|p| (p.id.as_str(), p.pin_type, p.default_value.clone())).collect::<Vec<_>>(),
            vec![
                ("length", PinType::Float, Some(PinValue::Float(18.0))),
                ("height", PinType::Float, Some(PinValue::Float(6.0))),
                ("thickness", PinType::Float, Some(PinValue::Float(1.2))),
                ("nx", PinType::Int, Some(PinValue::Int(18))),
                ("ny", PinType::Int, Some(PinValue::Int(6))),
                ("volume_fraction", PinType::Float, Some(PinValue::Float(0.45))),
            ]
        );
        assert_eq!(
            topo.outputs.iter().map(|p| (p.id.as_str(), p.pin_type)).collect::<Vec<_>>(),
            vec![
                ("geometry", PinType::Geometry),
                ("heatmap", PinType::Geometry),
                ("compliance_ratio", PinType::Float),
                ("achieved_volume_fraction", PinType::Float),
                ("mass_reduction_pct", PinType::Float),
            ]
        );
    }

    #[test]
    fn q29a_acoustics_catalog_specs() {
        let catalog = node_catalog();
        assert_eq!(catalog.len(), 261);
        for (kind, title, category) in [
            ("math.sabine_eyring_rt60", "Sabine & Eyring RT60", NodeCategory::Math),
            ("math.auditorium_raytrace", "Auditorium Image-Source Raytrace", NodeCategory::Math),
            ("solid.concert_hall_shell", "Parametric Concert Hall Shell", NodeCategory::Solid),
            ("solid.acoustic_canopy_array", "Acoustic Reflector Canopy Array", NodeCategory::Solid),
        ] {
            let spec = find(&catalog, kind);
            assert!(spec.is_pure, "{kind}");
            assert_eq!(spec.category, category, "{kind}");
            assert_eq!(spec.title, title, "{kind}");
        }
    }

    #[test]
    fn q29a_acoustics_pin_shapes_and_defaults() {
        let catalog = node_catalog();

        let rt60 = find(&catalog, "math.sabine_eyring_rt60");
        assert_eq!(
            rt60.inputs.iter().map(|p| (p.id.as_str(), p.pin_type, p.default_value.clone())).collect::<Vec<_>>(),
            vec![
                ("volume_m3", PinType::Float, Some(PinValue::Float(15000.0))),
                ("surface_area_m2", PinType::Float, Some(PinValue::Float(4200.0))),
                ("mean_absorption", PinType::Float, Some(PinValue::Float(0.22))),
                ("audience_count", PinType::Int, Some(PinValue::Int(1200))),
                ("hall_type_code", PinType::Int, Some(PinValue::Int(0))),
            ]
        );
        assert_eq!(
            rt60.outputs.iter().map(|p| (p.id.as_str(), p.pin_type)).collect::<Vec<_>>(),
            vec![
                ("rt60_sabine_s", PinType::Float),
                ("rt60_eyring_s", PinType::Float),
                ("band_rt60_s", PinType::FloatList),
                ("optimal_deviation_s", PinType::Float),
                ("iso3382_compliant", PinType::Float),
            ]
        );

        let raytrace = find(&catalog, "math.auditorium_raytrace");
        assert_eq!(
            raytrace.inputs.iter().map(|p| (p.id.as_str(), p.pin_type, p.default_value.clone())).collect::<Vec<_>>(),
            vec![
                ("length", PinType::Float, Some(PinValue::Float(42.0))),
                ("width", PinType::Float, Some(PinValue::Float(26.0))),
                ("height", PinType::Float, Some(PinValue::Float(16.0))),
                ("cols", PinType::Int, Some(PinValue::Int(14))),
                ("rows", PinType::Int, Some(PinValue::Int(10))),
                ("canopy_tilt_deg", PinType::Float, Some(PinValue::Float(12.0))),
            ]
        );
        assert_eq!(
            raytrace.outputs.iter().map(|p| (p.id.as_str(), p.pin_type)).collect::<Vec<_>>(),
            vec![
                ("clarity_c80_db", PinType::FloatList),
                ("mean_c80_db", PinType::Float),
                ("mean_sti", PinType::Float),
                ("early_energy_ratio", PinType::Float),
                ("heatmap", PinType::Geometry),
                ("rays", PinType::CurveList),
            ]
        );

        let hall = find(&catalog, "solid.concert_hall_shell");
        assert_eq!(
            hall.inputs.iter().map(|p| (p.id.as_str(), p.pin_type, p.default_value.clone())).collect::<Vec<_>>(),
            vec![
                ("length", PinType::Float, Some(PinValue::Float(44.0))),
                ("width", PinType::Float, Some(PinValue::Float(26.0))),
                ("height", PinType::Float, Some(PinValue::Float(16.0))),
                ("rake_deg", PinType::Float, Some(PinValue::Float(10.0))),
                ("canopy_panels", PinType::Int, Some(PinValue::Int(7))),
                ("canopy_tilt_deg", PinType::Float, Some(PinValue::Float(12.0))),
            ]
        );
        assert_eq!(
            hall.outputs.iter().map(|p| (p.id.as_str(), p.pin_type)).collect::<Vec<_>>(),
            vec![
                ("geometry", PinType::Geometry),
                ("heatmap", PinType::Geometry),
                ("rays", PinType::CurveList),
                ("rt60_eyring_s", PinType::Float),
                ("mean_c80_db", PinType::Float),
                ("mean_sti", PinType::Float),
                ("seat_count", PinType::Int),
            ]
        );

        let canopy = find(&catalog, "solid.acoustic_canopy_array");
        assert_eq!(
            canopy.inputs.iter().map(|p| (p.id.as_str(), p.pin_type, p.default_value.clone())).collect::<Vec<_>>(),
            vec![
                ("span_x", PinType::Float, Some(PinValue::Float(22.0))),
                ("span_y", PinType::Float, Some(PinValue::Float(18.0))),
                ("mount_height", PinType::Float, Some(PinValue::Float(11.5))),
                ("panel_rows", PinType::Int, Some(PinValue::Int(5))),
                ("panel_cols", PinType::Int, Some(PinValue::Int(4))),
                ("target_focus_y", PinType::Float, Some(PinValue::Float(26.0))),
            ]
        );
        assert_eq!(
            canopy.outputs.iter().map(|p| (p.id.as_str(), p.pin_type)).collect::<Vec<_>>(),
            vec![
                ("geometry", PinType::Geometry),
                ("heatmap", PinType::Geometry),
                ("rays", PinType::CurveList),
                ("coverage_uniformity", PinType::Float),
                ("mean_gain_db", PinType::Float),
            ]
        );
    }

    #[test]
    fn q30a_urban15_catalog_specs() {
        let catalog = node_catalog();
        assert_eq!(catalog.len(), 261);
        for (kind, title, category) in [
            ("math.isochrone_walkshed", "15-Min Walkshed Isochrone", NodeCategory::Math),
            ("math.land_use_entropy", "Shannon Land-Use Diversity & 15-Min Score", NodeCategory::Math),
            ("solid.tod_district_masterplan", "TOD 15-Minute District Masterplan", NodeCategory::Solid),
            ("solid.transit_corridor_blocks", "Transit Corridor Urban Blocks", NodeCategory::Solid),
        ] {
            let spec = find(&catalog, kind);
            assert!(spec.is_pure, "{kind}");
            assert_eq!(spec.category, category, "{kind}");
            assert_eq!(spec.title, title, "{kind}");
        }
    }

    #[test]
    fn q30a_urban15_pin_shapes_and_defaults() {
        let catalog = node_catalog();

        let walkshed = find(&catalog, "math.isochrone_walkshed");
        assert_eq!(
            walkshed.inputs.iter().map(|p| (p.id.as_str(), p.pin_type, p.default_value.clone())).collect::<Vec<_>>(),
            vec![
                ("width", PinType::Float, Some(PinValue::Float(600.0))),
                ("depth", PinType::Float, Some(PinValue::Float(480.0))),
                ("cols", PinType::Int, Some(PinValue::Int(16))),
                ("rows", PinType::Int, Some(PinValue::Int(12))),
                ("walk_speed_mps", PinType::Float, Some(PinValue::Float(1.35))),
                ("transit_stops", PinType::Int, Some(PinValue::Int(2))),
            ]
        );
        assert_eq!(
            walkshed.outputs.iter().map(|p| (p.id.as_str(), p.pin_type)).collect::<Vec<_>>(),
            vec![
                ("walk_time_min", PinType::FloatList),
                ("pct_within_5min", PinType::Float),
                ("pct_within_10min", PinType::Float),
                ("pct_within_15min", PinType::Float),
                ("mean_walk_min", PinType::Float),
                ("heatmap", PinType::Geometry),
                ("contours", PinType::CurveList),
            ]
        );

        let entropy = find(&catalog, "math.land_use_entropy");
        assert_eq!(
            entropy.inputs.iter().map(|p| (p.id.as_str(), p.pin_type, p.default_value.clone())).collect::<Vec<_>>(),
            vec![
                ("residential_gfa", PinType::Float, Some(PinValue::Float(45000.0))),
                ("commercial_gfa", PinType::Float, Some(PinValue::Float(18000.0))),
                ("office_gfa", PinType::Float, Some(PinValue::Float(24000.0))),
                ("civic_gfa", PinType::Float, Some(PinValue::Float(9000.0))),
                ("park_area_m2", PinType::Float, Some(PinValue::Float(16000.0))),
                ("site_area_m2", PinType::Float, Some(PinValue::Float(120000.0))),
            ]
        );
        assert_eq!(
            entropy.outputs.iter().map(|p| (p.id.as_str(), p.pin_type)).collect::<Vec<_>>(),
            vec![
                ("shannon_entropy", PinType::Float),
                ("jobs_housing_ratio", PinType::Float),
                ("net_far", PinType::Float),
                ("green_per_capita_m2", PinType::Float),
                ("city15_score", PinType::Float),
            ]
        );

        let tod = find(&catalog, "solid.tod_district_masterplan");
        assert_eq!(
            tod.inputs.iter().map(|p| (p.id.as_str(), p.pin_type, p.default_value.clone())).collect::<Vec<_>>(),
            vec![
                ("site_w", PinType::Float, Some(PinValue::Float(360.0))),
                ("site_d", PinType::Float, Some(PinValue::Float(280.0))),
                ("target_far", PinType::Float, Some(PinValue::Float(3.2))),
                ("grid_cols", PinType::Int, Some(PinValue::Int(6))),
                ("grid_rows", PinType::Int, Some(PinValue::Int(4))),
                ("park_ratio", PinType::Float, Some(PinValue::Float(0.22))),
            ]
        );
        assert_eq!(
            tod.outputs.iter().map(|p| (p.id.as_str(), p.pin_type)).collect::<Vec<_>>(),
            vec![
                ("geometry", PinType::Geometry),
                ("heatmap", PinType::Geometry),
                ("greenways", PinType::CurveList),
                ("achieved_far", PinType::Float),
                ("city15_score", PinType::Float),
                ("pct_within_10min", PinType::Float),
                ("total_gfa_m2", PinType::Float),
            ]
        );

        let corridor = find(&catalog, "solid.transit_corridor_blocks");
        assert_eq!(
            corridor.inputs.iter().map(|p| (p.id.as_str(), p.pin_type, p.default_value.clone())).collect::<Vec<_>>(),
            vec![
                ("corridor_length", PinType::Float, Some(PinValue::Float(320.0))),
                ("corridor_width", PinType::Float, Some(PinValue::Float(140.0))),
                ("station_spacing", PinType::Float, Some(PinValue::Float(160.0))),
                ("max_floors", PinType::Int, Some(PinValue::Int(18))),
                ("street_width", PinType::Float, Some(PinValue::Float(24.0))),
            ]
        );
        assert_eq!(
            corridor.outputs.iter().map(|p| (p.id.as_str(), p.pin_type)).collect::<Vec<_>>(),
            vec![
                ("geometry", PinType::Geometry),
                ("heatmap", PinType::Geometry),
                ("corridor_axis", PinType::CurveList),
                ("mean_walk_min", PinType::Float),
                ("total_gfa_m2", PinType::Float),
                ("station_count", PinType::Int),
            ]
        );
    }

    #[test]
    fn q31a_adaptive_facade_catalog_specs() {
        let catalog = node_catalog();
        assert_eq!(catalog.len(), 261);
        for (kind, title, category) in [
            ("math.adaptive_shading_solar", "Adaptive Facade Solar Shading", NodeCategory::Math),
            ("math.robotic_timber_toolpath", "6-Axis Robotic Timber CNC Toolpath", NodeCategory::Math),
            ("solid.kinetic_origami_facade", "Responsive Kinetic Origami Facade", NodeCategory::Solid),
            ("solid.robotic_timber_pavilion", "Robotic Segmented Timber Pavilion", NodeCategory::Solid),
        ] {
            let spec = find(&catalog, kind);
            assert!(spec.is_pure, "{kind}");
            assert_eq!(spec.category, category, "{kind}");
            assert_eq!(spec.title, title, "{kind}");
        }
    }

    #[test]
    fn q31a_adaptive_facade_pin_shapes_and_defaults() {
        let catalog = node_catalog();

        let shading = find(&catalog, "math.adaptive_shading_solar");
        assert_eq!(
            shading.inputs.iter().map(|p| (p.id.as_str(), p.pin_type, p.default_value.clone())).collect::<Vec<_>>(),
            vec![
                ("facade_w", PinType::Float, Some(PinValue::Float(48.0))),
                ("facade_h", PinType::Float, Some(PinValue::Float(36.0))),
                ("cols", PinType::Int, Some(PinValue::Int(12))),
                ("rows", PinType::Int, Some(PinValue::Int(9))),
                ("sun_alt_deg", PinType::Float, Some(PinValue::Float(42.0))),
                ("sun_az_deg", PinType::Float, Some(PinValue::Float(150.0))),
                ("target_lux", PinType::Float, Some(PinValue::Float(500.0))),
            ]
        );
        assert_eq!(
            shading.outputs.iter().map(|p| (p.id.as_str(), p.pin_type)).collect::<Vec<_>>(),
            vec![
                ("louver_angles_deg", PinType::FloatList),
                ("unshaded_shgc_kw", PinType::Float),
                ("shaded_shgc_kw", PinType::Float),
                ("cooling_savings_pct", PinType::Float),
                ("daylight_autonomy_pct", PinType::Float),
                ("heatmap", PinType::Geometry),
            ]
        );

        let toolpath = find(&catalog, "math.robotic_timber_toolpath");
        assert_eq!(
            toolpath.inputs.iter().map(|p| (p.id.as_str(), p.pin_type, p.default_value.clone())).collect::<Vec<_>>(),
            vec![
                ("span_m", PinType::Float, Some(PinValue::Float(18.0))),
                ("bay_count", PinType::Int, Some(PinValue::Int(8))),
                ("beam_depth", PinType::Float, Some(PinValue::Float(0.32))),
                ("kerf_mm", PinType::Float, Some(PinValue::Float(4.5))),
                ("feed_rate_mm_s", PinType::Float, Some(PinValue::Float(65.0))),
            ]
        );
        assert_eq!(
            toolpath.outputs.iter().map(|p| (p.id.as_str(), p.pin_type)).collect::<Vec<_>>(),
            vec![
                ("joint_count", PinType::Int),
                ("total_cut_length_m", PinType::Float),
                ("cycle_time_min", PinType::Float),
                ("waste_ratio_pct", PinType::Float),
                ("toolpaths", PinType::CurveList),
            ]
        );

        let kinetic = find(&catalog, "solid.kinetic_origami_facade");
        assert_eq!(
            kinetic.inputs.iter().map(|p| (p.id.as_str(), p.pin_type, p.default_value.clone())).collect::<Vec<_>>(),
            vec![
                ("facade_w", PinType::Float, Some(PinValue::Float(42.0))),
                ("facade_h", PinType::Float, Some(PinValue::Float(28.0))),
                ("cols", PinType::Int, Some(PinValue::Int(10))),
                ("rows", PinType::Int, Some(PinValue::Int(7))),
                ("sun_alt_deg", PinType::Float, Some(PinValue::Float(38.0))),
                ("sun_az_deg", PinType::Float, Some(PinValue::Float(145.0))),
            ]
        );
        assert_eq!(
            kinetic.outputs.iter().map(|p| (p.id.as_str(), p.pin_type)).collect::<Vec<_>>(),
            vec![
                ("geometry", PinType::Geometry),
                ("heatmap", PinType::Geometry),
                ("sun_rays", PinType::CurveList),
                ("cooling_savings_pct", PinType::Float),
                ("mean_aperture_ratio", PinType::Float),
                ("panel_count", PinType::Int),
            ]
        );

        let pavilion = find(&catalog, "solid.robotic_timber_pavilion");
        assert_eq!(
            pavilion.inputs.iter().map(|p| (p.id.as_str(), p.pin_type, p.default_value.clone())).collect::<Vec<_>>(),
            vec![
                ("span_x", PinType::Float, Some(PinValue::Float(22.0))),
                ("span_y", PinType::Float, Some(PinValue::Float(16.0))),
                ("rise", PinType::Float, Some(PinValue::Float(5.8))),
                ("rings", PinType::Int, Some(PinValue::Int(4))),
                ("sectors", PinType::Int, Some(PinValue::Int(12))),
            ]
        );
        assert_eq!(
            pavilion.outputs.iter().map(|p| (p.id.as_str(), p.pin_type)).collect::<Vec<_>>(),
            vec![
                ("geometry", PinType::Geometry),
                ("heatmap", PinType::Geometry),
                ("toolpaths", PinType::CurveList),
                ("cassette_count", PinType::Int),
                ("total_cut_length_m", PinType::Float),
                ("timber_volume_m3", PinType::Float),
            ]
        );
    }

    #[test]
    fn q32a_crowd_pedsim_catalog_specs() {
        let catalog = node_catalog();
        assert_eq!(catalog.len(), 261);
        for (kind, title, category) in [
            ("math.social_force_crowd", "Helbing Social Force Crowd", NodeCategory::Math),
            ("math.fruin_los_audit", "Fruin LOS & NFPA 130 Audit", NodeCategory::Math),
            ("solid.transit_concourse_hub", "Transit Concourse Crowd Hub", NodeCategory::Solid),
            ("solid.stadium_vomitory_bowl", "Stadium Vomitory Egress Bowl", NodeCategory::Solid),
        ] {
            let spec = find(&catalog, kind);
            assert!(spec.is_pure, "{kind}");
            assert_eq!(spec.category, category, "{kind}");
            assert_eq!(spec.title, title, "{kind}");
        }
    }

    #[test]
    fn q32a_crowd_pedsim_pin_shapes_and_defaults() {
        let catalog = node_catalog();

        let crowd = find(&catalog, "math.social_force_crowd");
        assert_eq!(
            crowd.inputs.iter().map(|p| (p.id.as_str(), p.pin_type, p.default_value.clone())).collect::<Vec<_>>(),
            vec![
                ("hall_w", PinType::Float, Some(PinValue::Float(40.0))),
                ("hall_d", PinType::Float, Some(PinValue::Float(24.0))),
                ("agent_count", PinType::Int, Some(PinValue::Int(60))),
                ("exit_width", PinType::Float, Some(PinValue::Float(4.0))),
                ("steps", PinType::Int, Some(PinValue::Int(50))),
            ]
        );
        assert_eq!(
            crowd.outputs.iter().map(|p| (p.id.as_str(), p.pin_type)).collect::<Vec<_>>(),
            vec![
                ("peak_density_p_m2", PinType::Float),
                ("mean_speed_mps", PinType::Float),
                ("evacuation_time_s", PinType::Float),
                ("fruin_los_grade", PinType::Int),
                ("heatmap", PinType::Geometry),
                ("trajectories", PinType::CurveList),
            ]
        );

        let fruin = find(&catalog, "math.fruin_los_audit");
        assert_eq!(
            fruin.inputs.iter().map(|p| (p.id.as_str(), p.pin_type, p.default_value.clone())).collect::<Vec<_>>(),
            vec![
                ("occupants", PinType::Int, Some(PinValue::Int(1800))),
                ("corridor_width_m", PinType::Float, Some(PinValue::Float(6.0))),
                ("exit_count", PinType::Int, Some(PinValue::Int(4))),
                ("exit_width_m", PinType::Float, Some(PinValue::Float(2.2))),
                ("concourse_area_m2", PinType::Float, Some(PinValue::Float(2400.0))),
            ]
        );
        assert_eq!(
            fruin.outputs.iter().map(|p| (p.id.as_str(), p.pin_type)).collect::<Vec<_>>(),
            vec![
                ("density_p_m2", PinType::Float),
                ("specific_flow_p_m_min", PinType::Float),
                ("clearance_time_min", PinType::Float),
                ("fruin_los_code", PinType::Int),
                ("nfpa130_compliant", PinType::Float),
            ]
        );

        let concourse = find(&catalog, "solid.transit_concourse_hub");
        assert_eq!(
            concourse.inputs.iter().map(|p| (p.id.as_str(), p.pin_type, p.default_value.clone())).collect::<Vec<_>>(),
            vec![
                ("length", PinType::Float, Some(PinValue::Float(64.0))),
                ("width", PinType::Float, Some(PinValue::Float(32.0))),
                ("height", PinType::Float, Some(PinValue::Float(12.0))),
                ("gate_count", PinType::Int, Some(PinValue::Int(6))),
                ("agent_count", PinType::Int, Some(PinValue::Int(72))),
            ]
        );
        assert_eq!(
            concourse.outputs.iter().map(|p| (p.id.as_str(), p.pin_type)).collect::<Vec<_>>(),
            vec![
                ("geometry", PinType::Geometry),
                ("heatmap", PinType::Geometry),
                ("trajectories", PinType::CurveList),
                ("peak_density_p_m2", PinType::Float),
                ("evacuation_time_s", PinType::Float),
                ("fruin_los_grade", PinType::Int),
            ]
        );

        let stadium = find(&catalog, "solid.stadium_vomitory_bowl");
        assert_eq!(
            stadium.inputs.iter().map(|p| (p.id.as_str(), p.pin_type, p.default_value.clone())).collect::<Vec<_>>(),
            vec![
                ("outer_radius", PinType::Float, Some(PinValue::Float(48.0))),
                ("inner_radius", PinType::Float, Some(PinValue::Float(24.0))),
                ("tiers", PinType::Int, Some(PinValue::Int(10))),
                ("vomitories", PinType::Int, Some(PinValue::Int(8))),
                ("occupants", PinType::Int, Some(PinValue::Int(6000))),
            ]
        );
        assert_eq!(
            stadium.outputs.iter().map(|p| (p.id.as_str(), p.pin_type)).collect::<Vec<_>>(),
            vec![
                ("geometry", PinType::Geometry),
                ("heatmap", PinType::Geometry),
                ("flow_paths", PinType::CurveList),
                ("clearance_time_min", PinType::Float),
                ("peak_density_p_m2", PinType::Float),
                ("seat_count", PinType::Int),
            ]
        );
    }
