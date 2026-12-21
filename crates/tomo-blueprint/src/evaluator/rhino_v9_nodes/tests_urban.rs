    #[test]
    fn q26a_tregenza_sky_dome_evaluates() {
        let params = vec![
            ("latitude", PinValue::Float(39.9)),
            ("albedo", PinValue::Float(0.2)),
            ("cloud_cover", PinValue::Float(0.25)),
        ];
        match eval_pin("math.tregenza_sky_dome", params.clone(), "patch_radiation") {
            PinValue::FloatList(values) => {
                assert_eq!(values.len(), 145);
                assert!(values.iter().all(|v| v.is_finite() && *v >= 0.0));
            }
            other => panic!("patch_radiation gave {other:?}"),
        }
        let ghi = float_pin("math.tregenza_sky_dome", params.clone(), "annual_ghi");
        assert!(ghi.is_finite() && ghi > 0.0, "annual_ghi {ghi}");
        let direct = float_pin("math.tregenza_sky_dome", params, "direct_fraction");
        assert!(direct.is_finite() && (0.0..=1.0).contains(&direct));
    }

    #[test]
    fn q26a_solar_radiation_grid_evaluates() {
        let obstacle = PinValue::Geometry(make_box(
            20.0,
            16.0,
            18.0,
            Vec3::new(40.0, 30.0, 9.0),
        ));
        let params = vec![
            ("width", PinValue::Float(80.0)),
            ("depth", PinValue::Float(60.0)),
            ("cols", PinValue::Int(8)),
            ("rows", PinValue::Int(6)),
            ("latitude", PinValue::Float(39.9)),
            ("obstacles", PinValue::GeometryList(vec![match obstacle {
                PinValue::Geometry(m) => m,
                other => panic!("obstacle gave {other:?}"),
            }])),
        ];
        match eval_pin("math.solar_radiation_grid", params.clone(), "radiation_kwh") {
            PinValue::FloatList(values) => {
                assert_eq!(values.len(), 48);
                assert!(values.iter().all(|v| v.is_finite() && *v >= 0.0));
            }
            other => panic!("radiation_kwh gave {other:?}"),
        }
        assert!(float_pin("math.solar_radiation_grid", params.clone(), "mean_kwh") > 0.0);
        assert!(float_pin("math.solar_radiation_grid", params.clone(), "max_kwh") > 0.0);
        let shaded = float_pin("math.solar_radiation_grid", params.clone(), "shaded_ratio");
        assert!((0.0..=1.0).contains(&shaded));
        match eval_pin("math.solar_radiation_grid", params, "heatmap") {
            PinValue::Geometry(mesh) => assert_mesh_valid(&mesh),
            other => panic!("heatmap gave {other:?}"),
        }
    }

    #[test]
    fn wind_canyon_covered_grid_exposes_no_valid_pedestrian_statistic() {
        let kind = "math.wind_canyon";
        let parameters = vec![
            ("width", PinValue::Float(80.0)),
            ("depth", PinValue::Float(80.0)),
            ("cols", PinValue::Int(16)),
            ("rows", PinValue::Int(16)),
            ("obstacles", PinValue::GeometryList(vec![
                make_box(80.0, 80.0, 20.0, Vec3::new(40.0, 40.0, 10.0)),
            ])),
        ];
        assert!(matches!(eval_pin(kind, parameters.clone(), "has_exterior"), PinValue::Bool(false)));
        assert!(matches!(eval_pin(kind, parameters.clone(), "eligible_cells"), PinValue::Int(0)));
        assert!(matches!(eval_pin(kind, parameters.clone(), "excluded_cells"), PinValue::Int(256)));
        assert!(matches!(eval_pin(kind, parameters.clone(), "qualifying_cells"), PinValue::Int(0)));
        assert!(matches!(eval_pin(kind, parameters.clone(), "exterior_mask"),
            PinValue::FloatList(mask) if mask == vec![0.0; 256]));
        assert_eq!(float_pin(kind, parameters, "comfort_ratio"), 0.0);
    }

    #[test]
    fn q26a_wind_canyon_and_utci_comfort_evaluate() {
        let params = vec![
            ("width", PinValue::Float(80.0)),
            ("depth", PinValue::Float(60.0)),
            ("cols", PinValue::Int(8)),
            ("rows", PinValue::Int(6)),
            ("wind_speed", PinValue::Float(4.5)),
            ("wind_dir_deg", PinValue::Float(315.0)),
        ];
        match eval_pin("math.wind_canyon", params.clone(), "wind_speeds") {
            PinValue::FloatList(values) => {
                assert_eq!(values.len(), 48);
                assert!(values.iter().all(|v| v.is_finite() && *v >= 0.0));
            }
            other => panic!("wind_speeds gave {other:?}"),
        }
        assert!(float_pin("math.wind_canyon", params.clone(), "mean_speed").is_finite());
        assert!(float_pin("math.wind_canyon", params.clone(), "venturi_peak").is_finite());
        let comfort = float_pin("math.wind_canyon", params, "comfort_ratio");
        assert!((0.0..=1.0).contains(&comfort));

        let utci_params = vec![
            ("air_temp_c", PinValue::Float(28.0)),
            ("rel_humidity", PinValue::Float(55.0)),
            ("wind_speeds", PinValue::FloatList(vec![1.0, 2.0, 4.0, 6.0])),
            (
                "radiation_kwh",
                PinValue::FloatList(vec![1200.0, 900.0, 1400.0, 600.0]),
            ),
        ];
        match eval_pin("math.utci_comfort", utci_params.clone(), "utci_values") {
            PinValue::FloatList(values) => {
                assert_eq!(values.len(), 4);
                assert!(values.iter().all(|v| v.is_finite()));
            }
            other => panic!("utci_values gave {other:?}"),
        }
        assert!(float_pin("math.utci_comfort", utci_params.clone(), "mean_utci").is_finite());
        let ratio = float_pin("math.utci_comfort", utci_params, "comfortable_ratio");
        assert!((0.0..=1.0).contains(&ratio));
    }

    #[test]
    fn q26a_solar_courtyard_evaluates() {
        let params = vec![
            ("site_w", PinValue::Float(100.0)),
            ("site_d", PinValue::Float(80.0)),
            ("target_far", PinValue::Float(2.6)),
            ("latitude", PinValue::Float(39.9)),
            ("south_step_ratio", PinValue::Float(0.45)),
        ];
        let geometry = eval_mesh("solid.solar_courtyard", params.clone());
        assert!(geometry.triangle_count() > 0);
        match eval_pin("solid.solar_courtyard", params.clone(), "heatmap") {
            PinValue::Geometry(mesh) => assert_mesh_valid(&mesh),
            other => panic!("heatmap gave {other:?}"),
        }
        let far = float_pin("solid.solar_courtyard", params.clone(), "achieved_far");
        assert!(far.is_finite() && far > 0.0, "achieved_far {far}");
        let sun_hours =
            float_pin("solid.solar_courtyard", params.clone(), "courtyard_sun_hours");
        assert!(sun_hours.is_finite() && sun_hours >= 0.0);
        let pv = float_pin("solid.solar_courtyard", params, "pv_yield_mwh");
        assert!(pv.is_finite() && pv >= 0.0);
    }

    #[test]
    fn q26a_wind_streamlines_evaluate() {
        let params = vec![
            ("width", PinValue::Float(80.0)),
            ("depth", PinValue::Float(60.0)),
            ("wind_dir_deg", PinValue::Float(315.0)),
            ("wind_speed", PinValue::Float(4.5)),
            ("ribbon_count", PinValue::Int(5)),
        ];
        let mesh = eval_mesh("solid.wind_streamlines", params.clone());
        assert!(mesh.triangle_count() > 0);
        let curves = eval_curves("solid.wind_streamlines", params);
        assert!(curves.len() >= 3);
        assert!(curves
            .iter()
            .all(|c| c.points.iter().all(|p| p.x.is_finite() && p.y.is_finite() && p.z.is_finite())));
    }

    // ---- Q-27A building code nodes ------------------------------------

    #[test]
    fn q27a_egress_dijkstra_evaluates() {
        let params = vec![
            ("width", PinValue::Float(48.0)),
            ("depth", PinValue::Float(36.0)),
            ("cols", PinValue::Int(16)),
            ("rows", PinValue::Int(12)),
            ("sprinklered", PinValue::Bool(true)),
        ];
        match eval_pin("math.egress_dijkstra", params.clone(), "distances_m") {
            PinValue::FloatList(values) => {
                assert_eq!(values.len(), 192);
                assert!(values.iter().all(|v| v.is_finite() && *v >= 0.0));
            }
            other => panic!("distances_m gave {other:?}"),
        }
        let max_travel = float_pin("math.egress_dijkstra", params.clone(), "max_travel_m");
        assert!(max_travel.is_finite() && max_travel > 0.0, "max_travel {max_travel}");
        match eval_pin("math.egress_dijkstra", params.clone(), "ibc_compliant") {
            PinValue::Bool(compliant) => assert!(compliant),
            other => panic!("ibc_compliant gave {other:?}"),
        }
        match eval_pin("math.egress_dijkstra", params, "heatmap") {
            PinValue::Geometry(mesh) => assert_mesh_valid(&mesh),
            other => panic!("heatmap gave {other:?}"),
        }
    }

    #[test]
    fn q27a_daylight_depth_check_evaluates() {
        let params = vec![
            ("width", PinValue::Float(48.0)),
            ("depth", PinValue::Float(36.0)),
            ("cols", PinValue::Int(16)),
            ("rows", PinValue::Int(12)),
            ("floor_height", PinValue::Float(4.0)),
        ];
        match eval_pin("math.daylight_depth_check", params.clone(), "depths_m") {
            PinValue::FloatList(values) => {
                assert_eq!(values.len(), 192);
                assert!(values.iter().all(|v| v.is_finite() && *v >= 0.0));
            }
            other => panic!("depths_m gave {other:?}"),
        }
        assert!(float_pin("math.daylight_depth_check", params.clone(), "mean_depth_m") > 0.0);
        let ratio = float_pin("math.daylight_depth_check", params.clone(), "daylit_ratio");
        assert!(ratio > 0.0 && ratio <= 1.0, "daylit_ratio {ratio}");
        match eval_pin("math.daylight_depth_check", params, "heatmap") {
            PinValue::Geometry(mesh) => assert_mesh_valid(&mesh),
            other => panic!("heatmap gave {other:?}"),
        }
    }

    #[test]
    fn q27a_core_floorplan_evaluates() {
        let params = vec![
            ("width", PinValue::Float(48.0)),
            ("depth", PinValue::Float(36.0)),
            ("floors", PinValue::Int(24)),
            ("floor_height", PinValue::Float(4.0)),
            ("lease_bays", PinValue::Int(8)),
        ];
        let geometry = eval_mesh("solid.core_floorplan", params.clone());
        assert!(geometry.triangle_count() > 0);
        match eval_pin("solid.core_floorplan", params.clone(), "heatmap") {
            PinValue::Geometry(mesh) => assert_mesh_valid(&mesh),
            other => panic!("heatmap gave {other:?}"),
        }
        match eval_pin("solid.core_floorplan", params.clone(), "corridors") {
            PinValue::CurveList(curves) => {
                assert!(!curves.is_empty());
                assert!(curves.iter().all(|c| c.points.len() >= 2));
            }
            other => panic!("corridors gave {other:?}"),
        }
        let efficiency = float_pin("solid.core_floorplan", params.clone(), "core_efficiency");
        assert!(efficiency >= 0.72 && efficiency <= 0.88, "efficiency {efficiency}");
        assert!(float_pin("solid.core_floorplan", params.clone(), "max_egress_m") > 0.0);
        let daylit = float_pin("solid.core_floorplan", params, "daylit_ratio");
        assert!(daylit > 0.0 && daylit <= 1.0);
    }

    #[test]
    fn q27a_parking_layout_evaluates() {
        let params = vec![
            ("width", PinValue::Float(72.0)),
            ("depth", PinValue::Float(54.0)),
            ("stall_w", PinValue::Float(2.5)),
            ("stall_d", PinValue::Float(5.2)),
            ("aisle_w", PinValue::Float(6.0)),
        ];
        let geometry = eval_mesh("solid.parking_layout", params.clone());
        assert!(geometry.triangle_count() > 0);
        match eval_pin("solid.parking_layout", params.clone(), "aisles") {
            PinValue::CurveList(curves) => {
                assert!(curves.len() >= 3);
                assert!(curves
                    .iter()
                    .all(|c| c.points.iter().all(|p| p.x.is_finite() && p.y.is_finite() && p.z.is_finite())));
            }
            other => panic!("aisles gave {other:?}"),
        }
        match eval_pin("solid.parking_layout", params.clone(), "stall_count") {
            PinValue::Int(count) => assert!(count > 50, "stall_count {count}"),
            other => panic!("stall_count gave {other:?}"),
        }
        let area = float_pin("solid.parking_layout", params, "area_per_stall");
        assert!(area.is_finite() && area > 0.0, "area_per_stall {area}");
    }

    #[test]
    fn q27a_building_code_nodes_in_catalog() {
        let catalog = node_catalog();
        for kind in [
            "math.egress_dijkstra",
            "math.daylight_depth_check",
            "solid.core_floorplan",
            "solid.parking_layout",
        ] {
            assert!(
                catalog.iter().any(|s| s.kind == kind),
                "missing catalog node {kind}"
            );
        }
    }

    #[test]
    fn q26a_microclimate_nodes_in_catalog() {
        let catalog = node_catalog();
        for kind in [
            "math.tregenza_sky_dome",
            "math.solar_radiation_grid",
            "math.wind_canyon",
            "math.utci_comfort",
            "solid.solar_courtyard",
            "solid.wind_streamlines",
        ] {
            assert!(
                catalog.iter().any(|s| s.kind == kind),
                "missing catalog node {kind}"
            );
        }
    }

    // ---- Q-28A structural nodes ---------------------------------------

    #[test]
    fn q28a_truss_fea_3d_evaluates() {
        let params = vec![
            ("span", PinValue::Float(24.0)),
            ("width", PinValue::Float(4.0)),
            ("depth", PinValue::Float(2.4)),
            ("bays", PinValue::Int(8)),
            ("load_kn", PinValue::Float(120.0)),
            ("material_code", PinValue::Int(0)),
        ];
        match eval_pin("math.truss_fea_3d", params.clone(), "member_forces_kn") {
            PinValue::FloatList(values) => {
                assert!(!values.is_empty());
                assert!(values.iter().all(|v| v.is_finite()));
            }
            other => panic!("member_forces_kn gave {other:?}"),
        }
        let deflection = float_pin("math.truss_fea_3d", params.clone(), "max_deflection_mm");
        assert!(deflection.is_finite() && deflection > 0.0, "deflection {deflection}");
        let ratio = float_pin("math.truss_fea_3d", params.clone(), "deflection_ratio");
        assert!(ratio.is_finite() && ratio > 0.0, "ratio {ratio}");
        assert!(float_pin("math.truss_fea_3d", params.clone(), "max_utilization") > 0.0);
        assert!(float_pin("math.truss_fea_3d", params.clone(), "total_mass_kg") > 0.0);
        assert!(float_pin("math.truss_fea_3d", params.clone(), "embodied_carbon_kg") > 0.0);
        match eval_pin("math.truss_fea_3d", params, "heatmap") {
            PinValue::Geometry(mesh) => assert_mesh_valid(&mesh),
            other => panic!("heatmap gave {other:?}"),
        }
    }

    #[test]
    fn q28a_thrust_network_vault_evaluates() {
        let params = vec![
            ("span_x", PinValue::Float(24.0)),
            ("span_y", PinValue::Float(24.0)),
            ("nx", PinValue::Int(12)),
            ("ny", PinValue::Int(12)),
            ("load_kn_m2", PinValue::Float(6.0)),
            ("force_density", PinValue::Float(18.0)),
        ];
        match eval_pin("math.thrust_network_vault", params.clone(), "heights_m") {
            PinValue::FloatList(values) => {
                assert_eq!(values.len(), 13 * 13);
                assert!(values.iter().all(|v| v.is_finite() && *v >= 0.0));
            }
            other => panic!("heights_m gave {other:?}"),
        }
        assert!(float_pin("math.thrust_network_vault", params.clone(), "crown_height_m") > 0.0);
        assert!(
            float_pin("math.thrust_network_vault", params.clone(), "horizontal_thrust_kn") > 0.0
        );
        assert!(
            float_pin("math.thrust_network_vault", params.clone(), "max_compression_mpa") > 0.0
        );
        assert!(float_pin("math.thrust_network_vault", params.clone(), "shell_volume_m3") > 0.0);
        match eval_pin("math.thrust_network_vault", params, "heatmap") {
            PinValue::Geometry(mesh) => assert_mesh_valid(&mesh),
            other => panic!("heatmap gave {other:?}"),
        }
    }

    #[test]
    fn q28a_embodied_carbon_lca_evaluates() {
        let params = vec![
            ("gfa_m2", PinValue::Float(4800.0)),
            ("floors", PinValue::Int(6)),
            ("span_m", PinValue::Float(9.0)),
            ("system_code", PinValue::Int(0)),
        ];
        let intensity = float_pin(
            "math.embodied_carbon_lca",
            params.clone(),
            "carbon_intensity_kg_m2",
        );
        assert!(intensity > 0.0, "intensity {intensity}");
        assert!(
            float_pin("math.embodied_carbon_lca", params.clone(), "total_co2e_tonnes") > 0.0
        );
        let savings = float_pin(
            "math.embodied_carbon_lca",
            params.clone(),
            "timber_vs_rc_savings_pct",
        );
        assert!((0.0..=100.0).contains(&savings), "savings {savings}");
        assert_eq!(
            float_pin("math.embodied_carbon_lca", params.clone(), "riba_2030_compliant"),
            1.0
        );
        match eval_pin("math.embodied_carbon_lca", params, "comparison_kg_m2") {
            PinValue::FloatList(values) => {
                assert_eq!(values.len(), 4);
                assert!(values.windows(2).all(|w| w[0] < w[1]));
            }
            other => panic!("comparison gave {other:?}"),
        }
    }

    #[test]
    fn q28a_funicular_vault_shell_evaluates() {
        let params = vec![
            ("span_x", PinValue::Float(28.0)),
            ("span_y", PinValue::Float(24.0)),
            ("nx", PinValue::Int(14)),
            ("ny", PinValue::Int(12)),
            ("load_kn_m2", PinValue::Float(6.5)),
            ("force_density", PinValue::Float(16.0)),
            ("oculus_ratio", PinValue::Float(0.18)),
        ];
        let geometry = eval_mesh("solid.funicular_vault_shell", params.clone());
        assert!(geometry.triangle_count() > 0);
        match eval_pin("solid.funicular_vault_shell", params.clone(), "heatmap") {
            PinValue::Geometry(mesh) => assert_mesh_valid(&mesh),
            other => panic!("heatmap gave {other:?}"),
        }
        match eval_pin("solid.funicular_vault_shell", params.clone(), "ribs") {
            PinValue::CurveList(curves) => {
                assert!(!curves.is_empty());
                assert!(curves.iter().all(|c| c.points.len() >= 2));
            }
            other => panic!("ribs gave {other:?}"),
        }
        assert!(
            float_pin("solid.funicular_vault_shell", params.clone(), "crown_height_m") > 0.0
        );
        assert!(
            float_pin("solid.funicular_vault_shell", params.clone(), "horizontal_thrust_kn") > 0.0
        );
        assert!(
            float_pin("solid.funicular_vault_shell", params, "embodied_carbon_kg") > 0.0
        );
    }

    #[test]
    fn q28a_timber_gridshell_evaluates() {
        let params = vec![
            ("span_x", PinValue::Float(32.0)),
            ("span_y", PinValue::Float(22.0)),
            ("rise", PinValue::Float(6.5)),
            ("grid_u", PinValue::Int(10)),
            ("grid_v", PinValue::Int(8)),
            ("section_m", PinValue::Float(0.24)),
        ];
        let geometry = eval_mesh("solid.timber_gridshell", params.clone());
        assert!(geometry.triangle_count() > 0);
        match eval_pin("solid.timber_gridshell", params.clone(), "heatmap") {
            PinValue::Geometry(mesh) => assert_mesh_valid(&mesh),
            other => panic!("heatmap gave {other:?}"),
        }
        match eval_pin("solid.timber_gridshell", params.clone(), "lamellas") {
            PinValue::CurveList(curves) => {
                assert!(!curves.is_empty());
                assert!(curves.iter().all(|c| c.points.len() >= 2));
            }
            other => panic!("lamellas gave {other:?}"),
        }
        assert!(float_pin("solid.timber_gridshell", params.clone(), "max_deflection_mm") > 0.0);
        assert!(float_pin("solid.timber_gridshell", params.clone(), "timber_volume_m3") > 0.0);
        assert!(float_pin("solid.timber_gridshell", params, "embodied_carbon_kg") > 0.0);
    }

    #[test]
    fn q28a_topo_opt_cantilever_evaluates() {
        let params = vec![
            ("length", PinValue::Float(18.0)),
            ("height", PinValue::Float(6.0)),
            ("thickness", PinValue::Float(1.2)),
            ("nx", PinValue::Int(18)),
            ("ny", PinValue::Int(6)),
            ("volume_fraction", PinValue::Float(0.45)),
        ];
        let geometry = eval_mesh("solid.topo_opt_cantilever", params.clone());
        assert!(geometry.triangle_count() > 0);
        match eval_pin("solid.topo_opt_cantilever", params.clone(), "heatmap") {
            PinValue::Geometry(mesh) => assert_mesh_valid(&mesh),
            other => panic!("heatmap gave {other:?}"),
        }
        let compliance = float_pin("solid.topo_opt_cantilever", params.clone(), "compliance_ratio");
        assert!(compliance > 0.0 && compliance < 1.0, "compliance {compliance}");
        let achieved = float_pin(
            "solid.topo_opt_cantilever",
            params.clone(),
            "achieved_volume_fraction",
        );
        assert!(achieved > 0.0 && achieved <= 1.0, "achieved {achieved}");
        let reduction = float_pin("solid.topo_opt_cantilever", params, "mass_reduction_pct");
        assert!((0.0..100.0).contains(&reduction), "reduction {reduction}");
    }

    #[test]
    fn q28a_structural_nodes_in_catalog() {
        let catalog = node_catalog();
        for kind in [
            "math.truss_fea_3d",
            "math.thrust_network_vault",
            "math.embodied_carbon_lca",
            "solid.funicular_vault_shell",
            "solid.timber_gridshell",
            "solid.topo_opt_cantilever",
        ] {
            assert!(
                catalog.iter().any(|s| s.kind == kind),
                "missing catalog node {kind}"
            );
        }
    }

    // ---- Q-29A acoustics nodes -----------------------------------------

    #[test]
    fn q29a_sabine_eyring_rt60_evaluates() {
        let params = vec![
            ("volume_m3", PinValue::Float(15000.0)),
            ("surface_area_m2", PinValue::Float(4200.0)),
            ("mean_absorption", PinValue::Float(0.22)),
            ("audience_count", PinValue::Int(1200)),
            ("hall_type_code", PinValue::Int(0)),
        ];
        let sabine = float_pin("math.sabine_eyring_rt60", params.clone(), "rt60_sabine_s");
        let eyring = float_pin("math.sabine_eyring_rt60", params.clone(), "rt60_eyring_s");
        assert!(sabine.is_finite() && sabine > 0.0, "sabine {sabine}");
        assert!(eyring.is_finite() && eyring > 0.0, "eyring {eyring}");
        match eval_pin("math.sabine_eyring_rt60", params.clone(), "band_rt60_s") {
            PinValue::FloatList(bands) => {
                assert_eq!(bands.len(), 6);
                assert!(bands.iter().all(|b| b.is_finite() && *b > 0.0));
            }
            other => panic!("band_rt60_s gave {other:?}"),
        }
        assert!(
            float_pin("math.sabine_eyring_rt60", params.clone(), "optimal_deviation_s") >= 0.0
        );
        let compliant = float_pin("math.sabine_eyring_rt60", params, "iso3382_compliant");
        assert!(compliant == 0.0 || compliant == 1.0, "compliant {compliant}");
    }

    #[test]
    fn q29a_auditorium_raytrace_evaluates() {
        let params = vec![
            ("length", PinValue::Float(42.0)),
            ("width", PinValue::Float(26.0)),
            ("height", PinValue::Float(16.0)),
            ("cols", PinValue::Int(14)),
            ("rows", PinValue::Int(10)),
            ("canopy_tilt_deg", PinValue::Float(12.0)),
        ];
        match eval_pin("math.auditorium_raytrace", params.clone(), "clarity_c80_db") {
            PinValue::FloatList(values) => {
                assert_eq!(values.len(), 14 * 10);
                assert!(values.iter().all(|v| v.is_finite()));
            }
            other => panic!("clarity_c80_db gave {other:?}"),
        }
        assert!(float_pin("math.auditorium_raytrace", params.clone(), "mean_c80_db").is_finite());
        assert!(float_pin("math.auditorium_raytrace", params.clone(), "mean_sti") > 0.0);
        assert!(
            float_pin("math.auditorium_raytrace", params.clone(), "early_energy_ratio") > 0.0
        );
        match eval_pin("math.auditorium_raytrace", params.clone(), "heatmap") {
            PinValue::Geometry(mesh) => assert_mesh_valid(&mesh),
            other => panic!("heatmap gave {other:?}"),
        }
        match eval_pin("math.auditorium_raytrace", params, "rays") {
            PinValue::CurveList(curves) => {
                assert!(!curves.is_empty());
                assert!(curves.iter().all(|c| c.points.len() >= 2));
            }
            other => panic!("rays gave {other:?}"),
        }
    }

    #[test]
    fn q29a_concert_hall_shell_evaluates() {
        let params = vec![
            ("length", PinValue::Float(44.0)),
            ("width", PinValue::Float(26.0)),
            ("height", PinValue::Float(16.0)),
            ("rake_deg", PinValue::Float(10.0)),
            ("canopy_panels", PinValue::Int(7)),
            ("canopy_tilt_deg", PinValue::Float(12.0)),
        ];
        let geometry = eval_mesh("solid.concert_hall_shell", params.clone());
        assert!(geometry.triangle_count() > 0);
        match eval_pin("solid.concert_hall_shell", params.clone(), "heatmap") {
            PinValue::Geometry(mesh) => assert_mesh_valid(&mesh),
            other => panic!("heatmap gave {other:?}"),
        }
        match eval_pin("solid.concert_hall_shell", params.clone(), "rays") {
            PinValue::CurveList(curves) => assert!(!curves.is_empty()),
            other => panic!("rays gave {other:?}"),
        }
        assert!(float_pin("solid.concert_hall_shell", params.clone(), "rt60_eyring_s") > 0.0);
        assert!(float_pin("solid.concert_hall_shell", params.clone(), "mean_c80_db").is_finite());
        assert!(float_pin("solid.concert_hall_shell", params.clone(), "mean_sti") > 0.0);
        match eval_pin("solid.concert_hall_shell", params, "seat_count") {
            PinValue::Int(seats) => assert!(seats > 0, "seats {seats}"),
            other => panic!("seat_count gave {other:?}"),
        }
    }

    #[test]
    fn q29a_acoustic_canopy_array_evaluates() {
        let params = vec![
            ("span_x", PinValue::Float(22.0)),
            ("span_y", PinValue::Float(18.0)),
            ("mount_height", PinValue::Float(11.5)),
            ("panel_rows", PinValue::Int(5)),
            ("panel_cols", PinValue::Int(4)),
            ("target_focus_y", PinValue::Float(26.0)),
        ];
        let geometry = eval_mesh("solid.acoustic_canopy_array", params.clone());
        assert!(geometry.triangle_count() > 0);
        match eval_pin("solid.acoustic_canopy_array", params.clone(), "heatmap") {
            PinValue::Geometry(mesh) => assert_mesh_valid(&mesh),
            other => panic!("heatmap gave {other:?}"),
        }
        match eval_pin("solid.acoustic_canopy_array", params.clone(), "rays") {
            PinValue::CurveList(curves) => assert!(!curves.is_empty()),
            other => panic!("rays gave {other:?}"),
        }
        let uniformity =
            float_pin("solid.acoustic_canopy_array", params.clone(), "coverage_uniformity");
        assert!(
            (0.0..=1.0).contains(&uniformity),
            "uniformity {uniformity}"
        );
        assert!(float_pin("solid.acoustic_canopy_array", params, "mean_gain_db").is_finite());
    }

    // ---- Q-30A2 urban 15-minute city nodes --------------------------------

