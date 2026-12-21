    #[test]
    fn q30a_isochrone_walkshed_evaluates() {
        let params = vec![
            ("width", PinValue::Float(600.0)),
            ("depth", PinValue::Float(480.0)),
            ("cols", PinValue::Int(16)),
            ("rows", PinValue::Int(12)),
            ("walk_speed_mps", PinValue::Float(1.35)),
            ("transit_stops", PinValue::Int(2)),
        ];
        match eval_pin("math.isochrone_walkshed", params.clone(), "walk_time_min") {
            PinValue::FloatList(values) => {
                assert_eq!(values.len(), 16 * 12);
                assert!(values.iter().all(|v| v.is_finite() && *v >= 0.0));
            }
            other => panic!("walk_time_min gave {other:?}"),
        }
        let pct5 = float_pin("math.isochrone_walkshed", params.clone(), "pct_within_5min");
        let pct10 = float_pin("math.isochrone_walkshed", params.clone(), "pct_within_10min");
        let pct15 = float_pin("math.isochrone_walkshed", params.clone(), "pct_within_15min");
        assert!((0.0..=100.0).contains(&pct5), "pct5 {pct5}");
        assert!(pct5 <= pct10 && pct10 <= pct15, "{pct5} {pct10} {pct15}");
        assert!(float_pin("math.isochrone_walkshed", params.clone(), "mean_walk_min") > 0.0);
        match eval_pin("math.isochrone_walkshed", params.clone(), "heatmap") {
            PinValue::Geometry(mesh) => assert_mesh_valid(&mesh),
            other => panic!("heatmap gave {other:?}"),
        }
        match eval_pin("math.isochrone_walkshed", params, "contours") {
            PinValue::CurveList(curves) => {
                assert_eq!(curves.len(), 6);
                assert!(curves.iter().all(|c| c.points.len() >= 2));
            }
            other => panic!("contours gave {other:?}"),
        }
    }

    #[test]
    fn q30a_land_use_entropy_evaluates() {
        let params = vec![
            ("residential_gfa", PinValue::Float(45000.0)),
            ("commercial_gfa", PinValue::Float(18000.0)),
            ("office_gfa", PinValue::Float(24000.0)),
            ("civic_gfa", PinValue::Float(9000.0)),
            ("park_area_m2", PinValue::Float(16000.0)),
            ("site_area_m2", PinValue::Float(120000.0)),
        ];
        let entropy = float_pin("math.land_use_entropy", params.clone(), "shannon_entropy");
        assert!((0.0..=1.0).contains(&entropy), "entropy {entropy}");
        assert!(
            float_pin("math.land_use_entropy", params.clone(), "jobs_housing_ratio") > 0.0
        );
        assert!(float_pin("math.land_use_entropy", params.clone(), "net_far") > 0.0);
        assert!(float_pin("math.land_use_entropy", params.clone(), "green_per_capita_m2") > 0.0);
        let score = float_pin("math.land_use_entropy", params, "city15_score");
        assert!((0.0..=100.0).contains(&score), "score {score}");
    }

    #[test]
    fn q30a_tod_district_masterplan_evaluates() {
        let params = vec![
            ("site_w", PinValue::Float(360.0)),
            ("site_d", PinValue::Float(280.0)),
            ("target_far", PinValue::Float(3.2)),
            ("grid_cols", PinValue::Int(6)),
            ("grid_rows", PinValue::Int(4)),
            ("park_ratio", PinValue::Float(0.22)),
        ];
        let geometry = eval_mesh("solid.tod_district_masterplan", params.clone());
        assert!(geometry.triangle_count() > 0);
        match eval_pin("solid.tod_district_masterplan", params.clone(), "heatmap") {
            PinValue::Geometry(mesh) => assert_mesh_valid(&mesh),
            other => panic!("heatmap gave {other:?}"),
        }
        match eval_pin("solid.tod_district_masterplan", params.clone(), "greenways") {
            PinValue::CurveList(curves) => assert!(!curves.is_empty()),
            other => panic!("greenways gave {other:?}"),
        }
        assert!(float_pin("solid.tod_district_masterplan", params.clone(), "achieved_far") > 0.0);
        let score = float_pin("solid.tod_district_masterplan", params.clone(), "city15_score");
        assert!((0.0..=100.0).contains(&score), "score {score}");
        let pct =
            float_pin("solid.tod_district_masterplan", params.clone(), "pct_within_10min");
        assert!((0.0..=100.0).contains(&pct), "pct {pct}");
        assert!(float_pin("solid.tod_district_masterplan", params, "total_gfa_m2") > 0.0);
    }

    #[test]
    fn q30a_transit_corridor_blocks_evaluates() {
        let params = vec![
            ("corridor_length", PinValue::Float(320.0)),
            ("corridor_width", PinValue::Float(140.0)),
            ("station_spacing", PinValue::Float(160.0)),
            ("max_floors", PinValue::Int(18)),
            ("street_width", PinValue::Float(24.0)),
        ];
        let geometry = eval_mesh("solid.transit_corridor_blocks", params.clone());
        assert!(geometry.triangle_count() > 0);
        match eval_pin("solid.transit_corridor_blocks", params.clone(), "heatmap") {
            PinValue::Geometry(mesh) => assert_mesh_valid(&mesh),
            other => panic!("heatmap gave {other:?}"),
        }
        match eval_pin("solid.transit_corridor_blocks", params.clone(), "corridor_axis") {
            PinValue::CurveList(curves) => assert!(!curves.is_empty()),
            other => panic!("corridor_axis gave {other:?}"),
        }
        assert!(
            float_pin("solid.transit_corridor_blocks", params.clone(), "mean_walk_min") >= 0.0
        );
        assert!(float_pin("solid.transit_corridor_blocks", params.clone(), "total_gfa_m2") > 0.0);
        match eval_pin("solid.transit_corridor_blocks", params, "station_count") {
            PinValue::Int(count) => assert!(count > 0, "count {count}"),
            other => panic!("station_count gave {other:?}"),
        }
    }

    #[test]
    fn q31a_adaptive_shading_solar_evaluates() {
        let params = vec![
            ("facade_w", PinValue::Float(48.0)),
            ("facade_h", PinValue::Float(36.0)),
            ("cols", PinValue::Int(12)),
            ("rows", PinValue::Int(9)),
            ("sun_alt_deg", PinValue::Float(42.0)),
            ("sun_az_deg", PinValue::Float(150.0)),
            ("target_lux", PinValue::Float(500.0)),
        ];
        match eval_pin("math.adaptive_shading_solar", params.clone(), "louver_angles_deg") {
            PinValue::FloatList(values) => {
                assert_eq!(values.len(), 12 * 9);
                assert!(values.iter().all(|v| v.is_finite() && (10.0..=82.0).contains(v)));
            }
            other => panic!("louver_angles_deg gave {other:?}"),
        }
        let unshaded = float_pin("math.adaptive_shading_solar", params.clone(), "unshaded_shgc_kw");
        let shaded = float_pin("math.adaptive_shading_solar", params.clone(), "shaded_shgc_kw");
        assert!(unshaded > shaded && shaded > 0.0, "{unshaded} {shaded}");
        let cooling =
            float_pin("math.adaptive_shading_solar", params.clone(), "cooling_savings_pct");
        assert!((0.0..=85.0).contains(&cooling), "cooling {cooling}");
        let daylight =
            float_pin("math.adaptive_shading_solar", params.clone(), "daylight_autonomy_pct");
        assert!((0.0..=100.0).contains(&daylight), "daylight {daylight}");
        match eval_pin("math.adaptive_shading_solar", params, "heatmap") {
            PinValue::Geometry(mesh) => assert_mesh_valid(&mesh),
            other => panic!("heatmap gave {other:?}"),
        }
    }

    #[test]
    fn q31a_robotic_timber_toolpath_evaluates() {
        let params = vec![
            ("span_m", PinValue::Float(18.0)),
            ("bay_count", PinValue::Int(8)),
            ("beam_depth", PinValue::Float(0.32)),
            ("kerf_mm", PinValue::Float(4.5)),
            ("feed_rate_mm_s", PinValue::Float(65.0)),
        ];
        match eval_pin("math.robotic_timber_toolpath", params.clone(), "joint_count") {
            PinValue::Int(count) => assert_eq!(count, 8 * 12),
            other => panic!("joint_count gave {other:?}"),
        }
        assert!(float_pin("math.robotic_timber_toolpath", params.clone(), "total_cut_length_m") > 0.0);
        assert!(float_pin("math.robotic_timber_toolpath", params.clone(), "cycle_time_min") > 0.0);
        let waste = float_pin("math.robotic_timber_toolpath", params.clone(), "waste_ratio_pct");
        assert!((0.0..=45.0).contains(&waste), "waste {waste}");
        match eval_pin("math.robotic_timber_toolpath", params, "toolpaths") {
            PinValue::CurveList(curves) => {
                assert_eq!(curves.len(), 16);
                assert!(curves.iter().all(|c| c.points.len() >= 2));
            }
            other => panic!("toolpaths gave {other:?}"),
        }
    }

    #[test]
    fn q31a_kinetic_origami_facade_evaluates() {
        let params = vec![
            ("facade_w", PinValue::Float(42.0)),
            ("facade_h", PinValue::Float(28.0)),
            ("cols", PinValue::Int(10)),
            ("rows", PinValue::Int(7)),
            ("sun_alt_deg", PinValue::Float(38.0)),
            ("sun_az_deg", PinValue::Float(145.0)),
        ];
        let geometry = eval_mesh("solid.kinetic_origami_facade", params.clone());
        assert!(geometry.triangle_count() > 0);
        match eval_pin("solid.kinetic_origami_facade", params.clone(), "heatmap") {
            PinValue::Geometry(mesh) => assert_mesh_valid(&mesh),
            other => panic!("heatmap gave {other:?}"),
        }
        match eval_pin("solid.kinetic_origami_facade", params.clone(), "sun_rays") {
            PinValue::CurveList(curves) => assert!(!curves.is_empty()),
            other => panic!("sun_rays gave {other:?}"),
        }
        let cooling = float_pin("solid.kinetic_origami_facade", params.clone(), "cooling_savings_pct");
        assert!((0.0..=85.0).contains(&cooling), "cooling {cooling}");
        let aperture =
            float_pin("solid.kinetic_origami_facade", params.clone(), "mean_aperture_ratio");
        assert!((0.0..=1.0).contains(&aperture), "aperture {aperture}");
        match eval_pin("solid.kinetic_origami_facade", params, "panel_count") {
            PinValue::Int(count) => assert_eq!(count, 70),
            other => panic!("panel_count gave {other:?}"),
        }
    }

    #[test]
    fn q31a_robotic_timber_pavilion_evaluates() {
        let params = vec![
            ("span_x", PinValue::Float(22.0)),
            ("span_y", PinValue::Float(16.0)),
            ("rise", PinValue::Float(5.8)),
            ("rings", PinValue::Int(4)),
            ("sectors", PinValue::Int(12)),
        ];
        let geometry = eval_mesh("solid.robotic_timber_pavilion", params.clone());
        assert!(geometry.triangle_count() > 0);
        match eval_pin("solid.robotic_timber_pavilion", params.clone(), "heatmap") {
            PinValue::Geometry(mesh) => assert_mesh_valid(&mesh),
            other => panic!("heatmap gave {other:?}"),
        }
        match eval_pin("solid.robotic_timber_pavilion", params.clone(), "toolpaths") {
            PinValue::CurveList(curves) => assert_eq!(curves.len(), 48),
            other => panic!("toolpaths gave {other:?}"),
        }
        match eval_pin("solid.robotic_timber_pavilion", params.clone(), "cassette_count") {
            PinValue::Int(count) => assert_eq!(count, 48),
            other => panic!("cassette_count gave {other:?}"),
        }
        assert!(float_pin("solid.robotic_timber_pavilion", params.clone(), "total_cut_length_m") > 0.0);
        assert!(float_pin("solid.robotic_timber_pavilion", params, "timber_volume_m3") > 0.0);
    }

    #[test]
    fn q32a_social_force_crowd_evaluates() {
        let params = vec![
            ("hall_w", PinValue::Float(40.0)),
            ("hall_d", PinValue::Float(24.0)),
            ("agent_count", PinValue::Int(60)),
            ("exit_width", PinValue::Float(4.0)),
            ("steps", PinValue::Int(50)),
        ];
        assert!(float_pin("math.social_force_crowd", params.clone(), "peak_density_p_m2") > 0.0);
        let mean_speed = float_pin("math.social_force_crowd", params.clone(), "mean_speed_mps");
        assert!(mean_speed > 0.0 && mean_speed <= 2.2, "mean_speed {mean_speed}");
        assert!(float_pin("math.social_force_crowd", params.clone(), "evacuation_time_s") > 0.0);
        match eval_pin("math.social_force_crowd", params.clone(), "fruin_los_grade") {
            PinValue::Int(grade) => assert!((1..=6).contains(&grade), "grade {grade}"),
            other => panic!("fruin_los_grade gave {other:?}"),
        }
        match eval_pin("math.social_force_crowd", params.clone(), "heatmap") {
            PinValue::Geometry(mesh) => assert_mesh_valid(&mesh),
            other => panic!("heatmap gave {other:?}"),
        }
        match eval_pin("math.social_force_crowd", params, "trajectories") {
            PinValue::CurveList(curves) => {
                assert_eq!(curves.len(), 12);
                assert!(curves.iter().all(|c| c.points.len() >= 2));
            }
            other => panic!("trajectories gave {other:?}"),
        }
    }

    #[test]
    fn q32a_fruin_los_audit_evaluates() {
        let params = vec![
            ("occupants", PinValue::Int(1800)),
            ("corridor_width_m", PinValue::Float(6.0)),
            ("exit_count", PinValue::Int(4)),
            ("exit_width_m", PinValue::Float(2.2)),
            ("concourse_area_m2", PinValue::Float(2400.0)),
        ];
        let density = float_pin("math.fruin_los_audit", params.clone(), "density_p_m2");
        assert!((density - 0.75).abs() < 1e-9, "density {density}");
        let specific_flow =
            float_pin("math.fruin_los_audit", params.clone(), "specific_flow_p_m_min");
        assert!(specific_flow > 0.0 && specific_flow <= 82.0, "specific_flow {specific_flow}");
        assert!(float_pin("math.fruin_los_audit", params.clone(), "clearance_time_min") > 0.0);
        match eval_pin("math.fruin_los_audit", params.clone(), "fruin_los_code") {
            PinValue::Int(code) => assert!((1..=6).contains(&code), "code {code}"),
            other => panic!("fruin_los_code gave {other:?}"),
        }
        let compliant = float_pin("math.fruin_los_audit", params, "nfpa130_compliant");
        assert!(compliant == 0.0 || compliant == 1.0, "nfpa130_compliant {compliant}");
    }

    #[test]
    fn q32a_transit_concourse_hub_evaluates() {
        let params = vec![
            ("length", PinValue::Float(64.0)),
            ("width", PinValue::Float(32.0)),
            ("height", PinValue::Float(12.0)),
            ("gate_count", PinValue::Int(6)),
            ("agent_count", PinValue::Int(72)),
        ];
        let geometry = eval_mesh("solid.transit_concourse_hub", params.clone());
        assert!(geometry.triangle_count() > 0);
        match eval_pin("solid.transit_concourse_hub", params.clone(), "heatmap") {
            PinValue::Geometry(mesh) => assert_mesh_valid(&mesh),
            other => panic!("heatmap gave {other:?}"),
        }
        match eval_pin("solid.transit_concourse_hub", params.clone(), "trajectories") {
            PinValue::CurveList(curves) => {
                assert_eq!(curves.len(), 12);
                assert!(curves.iter().all(|c| c.points.len() >= 2));
            }
            other => panic!("trajectories gave {other:?}"),
        }
        assert!(float_pin("solid.transit_concourse_hub", params.clone(), "peak_density_p_m2") > 0.0);
        assert!(float_pin("solid.transit_concourse_hub", params.clone(), "evacuation_time_s") > 0.0);
        match eval_pin("solid.transit_concourse_hub", params, "fruin_los_grade") {
            PinValue::Int(grade) => assert!((1..=6).contains(&grade), "grade {grade}"),
            other => panic!("fruin_los_grade gave {other:?}"),
        }
    }

    #[test]
    fn q32a_stadium_vomitory_bowl_evaluates() {
        let params = vec![
            ("outer_radius", PinValue::Float(48.0)),
            ("inner_radius", PinValue::Float(24.0)),
            ("tiers", PinValue::Int(10)),
            ("vomitories", PinValue::Int(8)),
            ("occupants", PinValue::Int(6000)),
        ];
        let geometry = eval_mesh("solid.stadium_vomitory_bowl", params.clone());
        assert!(geometry.triangle_count() > 0);
        match eval_pin("solid.stadium_vomitory_bowl", params.clone(), "heatmap") {
            PinValue::Geometry(mesh) => assert_mesh_valid(&mesh),
            other => panic!("heatmap gave {other:?}"),
        }
        match eval_pin("solid.stadium_vomitory_bowl", params.clone(), "flow_paths") {
            PinValue::CurveList(curves) => {
                assert_eq!(curves.len(), 8);
                assert!(curves.iter().all(|c| c.points.len() >= 2));
            }
            other => panic!("flow_paths gave {other:?}"),
        }
        assert!(float_pin("solid.stadium_vomitory_bowl", params.clone(), "clearance_time_min") > 0.0);
        assert!(float_pin("solid.stadium_vomitory_bowl", params.clone(), "peak_density_p_m2") > 0.0);
        match eval_pin("solid.stadium_vomitory_bowl", params, "seat_count") {
            PinValue::Int(count) => assert!(count > 0, "seat_count {count}"),
            other => panic!("seat_count gave {other:?}"),
        }
    }
