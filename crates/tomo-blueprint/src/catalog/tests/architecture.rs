use super::*;
    #[test]
    fn q19a_arch_engineering_pin_shapes() {
        let catalog = node_catalog();

        let boolean = find(&catalog, "curve.boolean_2d");
        assert!(boolean.is_pure);
        assert_eq!(boolean.category, crate::types::NodeCategory::Curve);
        assert_eq!(
            boolean
                .inputs
                .iter()
                .map(|p| (p.id.as_str(), p.pin_type))
                .collect::<Vec<_>>(),
            vec![
                ("curve_a", PinType::Curve),
                ("curve_b", PinType::Curve),
                ("operation", PinType::String),
            ]
        );
        assert_eq!(
            boolean.inputs[2].default_value,
            Some(PinValue::String("union".to_string()))
        );
        assert_eq!(boolean.outputs.len(), 1);
        assert_eq!(boolean.outputs[0].pin_type, PinType::CurveList);

        let offset = find(&catalog, "curve.offset_2d_miter");
        assert!(offset.is_pure);
        assert_eq!(offset.category, crate::types::NodeCategory::Curve);
        assert_eq!(
            offset
                .inputs
                .iter()
                .map(|p| p.default_value.clone())
                .collect::<Vec<_>>(),
            vec![
                offset.inputs[0].default_value.clone(),
                Some(PinValue::Float(0.5)),
                Some(PinValue::Float(4.0)),
            ]
        );

        let section = find(&catalog, "math.section_props_2d");
        assert!(section.is_pure);
        assert_eq!(section.category, crate::types::NodeCategory::Math);
        assert_eq!(
            section
                .outputs
                .iter()
                .map(|p| (p.id.as_str(), p.pin_type))
                .collect::<Vec<_>>(),
            vec![
                ("area", PinType::Float),
                ("perimeter", PinType::Float),
                ("centroid", PinType::Vec3),
                ("ixx", PinType::Float),
                ("iyy", PinType::Float),
                ("section_modulus_x", PinType::Float),
                ("section_modulus_y", PinType::Float),
            ]
        );

        let shadow = find(&catalog, "curve.shadow_footprint");
        assert!(shadow.is_pure);
        assert_eq!(shadow.category, crate::types::NodeCategory::Curve);
        assert_eq!(
            shadow.inputs[1].default_value,
            Some(PinValue::Vec3(Vec3::new(0.5, -0.5, 1.0)))
        );
        assert_eq!(shadow.inputs[2].default_value, Some(PinValue::Float(0.0)));
        assert_eq!(
            shadow
                .outputs
                .iter()
                .map(|p| p.pin_type)
                .collect::<Vec<_>>(),
            vec![PinType::CurveList, PinType::Float]
        );

        let stair = find(&catalog, "solid.code_stair_run");
        assert!(stair.is_pure);
        assert_eq!(stair.category, crate::types::NodeCategory::Solid);
        assert_eq!(
            stair
                .inputs
                .iter()
                .map(|p| p.default_value.clone())
                .collect::<Vec<_>>(),
            vec![
                Some(PinValue::Float(1.2)),
                Some(PinValue::Float(0.17)),
                Some(PinValue::Float(0.29)),
                Some(PinValue::Int(12)),
                Some(PinValue::Float(1.5)),
            ]
        );
        assert_eq!(
            stair
                .outputs
                .iter()
                .map(|p| (p.id.as_str(), p.pin_type))
                .collect::<Vec<_>>(),
            vec![
                ("geometry", PinType::Geometry),
                ("blondel", PinType::Float),
                ("compliant", PinType::Bool),
            ]
        );

        // ---- Q-20A solar + list operators ----
        let cull = find(&catalog, "list.cull_pattern");
        assert!(cull.is_pure);
        assert_eq!(cull.category, crate::types::NodeCategory::List);
        assert_eq!(
            cull.inputs
                .iter()
                .map(|p| (p.id.as_str(), p.pin_type))
                .collect::<Vec<_>>(),
            vec![
                ("points", PinType::Vec3List),
                ("values", PinType::FloatList),
                ("pattern", PinType::String),
            ]
        );
        assert_eq!(cull.inputs[2].default_value, Some(PinValue::String("1,0".to_string())));
        assert_eq!(
            cull.outputs
                .iter()
                .map(|p| (p.id.as_str(), p.pin_type))
                .collect::<Vec<_>>(),
            vec![
                ("points", PinType::Vec3List),
                ("values", PinType::FloatList),
                ("count", PinType::Int),
            ]
        );

        let sun = find(&catalog, "math.sun_position");
        assert!(sun.is_pure);
        assert_eq!(sun.category, crate::types::NodeCategory::Math);
        assert_eq!(
            sun.inputs
                .iter()
                .map(|p| p.default_value.clone())
                .collect::<Vec<_>>(),
            vec![
                Some(PinValue::Float(39.9)),
                Some(PinValue::Int(6)),
                Some(PinValue::Int(21)),
                Some(PinValue::Float(12.0)),
                Some(PinValue::Float(0.0)),
            ]
        );
        assert_eq!(
            sun.outputs
                .iter()
                .map(|p| (p.id.as_str(), p.pin_type))
                .collect::<Vec<_>>(),
            vec![
                ("sun_dir", PinType::Vec3),
                ("azimuth", PinType::Float),
                ("altitude", PinType::Float),
                ("daylight_hours", PinType::Float),
            ]
        );

        for (kind, title) in [
            ("list.dispatch", "Dispatch List"),
            ("list.shift", "Shift List"),
            ("list.weave", "Weave Lists"),
            ("list.jitter", "Jitter List"),
            ("list.sub_list", "SubList / Reverse"),
        ] {
            let spec = find(&catalog, kind);
            assert!(spec.is_pure, "{kind}");
            assert_eq!(spec.category, crate::types::NodeCategory::List, "{kind}");
            assert_eq!(spec.title, title, "{kind}");
        }
        let weave = find(&catalog, "list.weave");
        assert_eq!(weave.inputs[2].default_value, Some(PinValue::String("0,1".to_string())));
        let jitter = find(&catalog, "list.jitter");
        assert_eq!(jitter.inputs[2].default_value, Some(PinValue::Float(0.5)));
        assert_eq!(jitter.inputs[3].default_value, Some(PinValue::Int(42)));
        let sub = find(&catalog, "list.sub_list");
        assert_eq!(
            sub.outputs
                .iter()
                .map(|p| (p.id.as_str(), p.pin_type))
                .collect::<Vec<_>>(),
            vec![("points", PinType::Vec3List), ("count", PinType::Int)]
        );
    }

    #[test]
    fn q21a_form_finding_catalog_specs() {
        let catalog = node_catalog();
        for (kind, title, category) in [
            ("solid.minimal_surface", "TPMS Minimal Surface", NodeCategory::Solid),
            ("solid.tensile_membrane", "Tensile Membrane", NodeCategory::Solid),
            ("solid.space_frame", "Space Frame Truss", NodeCategory::Solid),
            ("solid.louvre_facade", "Kinetic Louvre Facade", NodeCategory::Solid),
            ("curve.streamlines_2d", "2D Field Streamlines", NodeCategory::Curve),
            ("curve.medial_axis_2d", "2D Medial Axis Spine", NodeCategory::Curve),
            ("math.viewshed_isovist", "2D Viewshed Isovist", NodeCategory::Math),
            ("math.daylight_factor", "Daylight Sky View Factor", NodeCategory::Math),
        ] {
            let spec = find(&catalog, kind);
            assert!(spec.is_pure, "{kind}");
            assert_eq!(spec.category, category, "{kind}");
            assert_eq!(spec.title, title, "{kind}");
        }

        let tpms = find(&catalog, "solid.minimal_surface");
        assert_eq!(
            tpms.inputs
                .iter()
                .map(|p| (p.id.as_str(), p.pin_type, p.default_value.clone()))
                .collect::<Vec<_>>(),
            vec![
                ("kind", PinType::String, Some(PinValue::String("gyroid".to_string()))),
                ("size", PinType::Float, Some(PinValue::Float(8.0))),
                ("periods", PinType::Float, Some(PinValue::Float(1.5))),
                ("resolution", PinType::Int, Some(PinValue::Int(10))),
                ("iso_level", PinType::Float, Some(PinValue::Float(0.0))),
            ]
        );
        assert_eq!(
            tpms.outputs.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(),
            vec!["geometry"]
        );

        let membrane = find(&catalog, "solid.tensile_membrane");
        assert_eq!(membrane.inputs.len(), 8);
        assert_eq!(membrane.inputs[4].default_value, Some(PinValue::Float(5.0)));
        assert_eq!(membrane.inputs[6].default_value, Some(PinValue::Float(-0.08)));
        assert_eq!(membrane.inputs[7].default_value, Some(PinValue::Int(40)));

        let louvre = find(&catalog, "solid.louvre_facade");
        assert_eq!(
            louvre.inputs[4].default_value,
            Some(PinValue::Vec3(Vec3::new(0.5, -0.5, 1.0)))
        );
        assert_eq!(louvre.inputs[5].default_value, Some(PinValue::Bool(true)));

        let iso = find(&catalog, "math.viewshed_isovist");
        assert_eq!(
            iso.outputs
                .iter()
                .map(|p| (p.id.as_str(), p.pin_type))
                .collect::<Vec<_>>(),
            vec![
                ("curve", PinType::Curve),
                ("area", PinType::Float),
                ("perimeter", PinType::Float),
                ("compactness", PinType::Float),
            ]
        );

        let daylight = find(&catalog, "math.daylight_factor");
        assert_eq!(
            daylight.outputs
                .iter()
                .map(|p| (p.id.as_str(), p.pin_type))
                .collect::<Vec<_>>(),
            vec![("values", PinType::FloatList), ("average", PinType::Float)]
        );
    }

    #[test]
    fn q24a_una_space_syntax_catalog_specs() {
        let catalog = node_catalog();
        assert_eq!(catalog.len(), 261);
        for (kind, title, category) in [
            ("math.una_reach_gravity", "UNA Reach & Gravity", NodeCategory::Math),
            ("math.una_betweenness", "UNA Pedestrian Betweenness", NodeCategory::Math),
            ("math.una_closeness_straightness", "UNA Closeness & Straightness", NodeCategory::Math),
            ("math.una_huff_patronage", "UNA Huff Retail Patronage", NodeCategory::Math),
            ("solid.commercial_cluster", "UNA Commercial Cluster", NodeCategory::Solid),
            ("math.vga_analysis", "Space Syntax VGA", NodeCategory::Math),
            ("math.axial_analysis", "Space Syntax Axial Analysis", NodeCategory::Math),
            ("curve.syntax_agents", "Space Syntax Vision Agents", NodeCategory::Curve),
            ("solid.commercial_floorplan", "Space Syntax Commercial Floorplan", NodeCategory::Solid),
            ("solid.heatmap_grid", "Spatial Heatmap Mesh", NodeCategory::Solid),
        ] {
            let spec = find(&catalog, kind);
            assert!(spec.is_pure, "{kind}");
            assert_eq!(spec.category, category, "{kind}");
            assert_eq!(spec.title, title, "{kind}");
        }
    }

    #[test]
    fn q24a_una_space_syntax_pin_shapes_and_defaults() {
        let catalog = node_catalog();
        let reach = find(&catalog, "math.una_reach_gravity");
        assert_eq!(
            reach
                .inputs
                .iter()
                .map(|p| (p.id.as_str(), p.pin_type, p.default_value.clone()))
                .collect::<Vec<_>>(),
            vec![
                ("width", PinType::Float, Some(PinValue::Float(120.0))),
                ("depth", PinType::Float, Some(PinValue::Float(100.0))),
                ("nx", PinType::Int, Some(PinValue::Int(4))),
                ("ny", PinType::Int, Some(PinValue::Int(4))),
                ("radius", PinType::Float, Some(PinValue::Float(80.0))),
                ("beta", PinType::Float, Some(PinValue::Float(0.01))),
                ("diagonals", PinType::Bool, Some(PinValue::Bool(true))),
            ]
        );
        assert_eq!(
            reach.outputs.iter().map(|p| (p.id.as_str(), p.pin_type)).collect::<Vec<_>>(),
            vec![
                ("reach", PinType::FloatList),
                ("gravity", PinType::FloatList),
                ("mean_gravity", PinType::Float),
                ("max_reach", PinType::Float),
            ]
        );

        let huff = find(&catalog, "math.una_huff_patronage");
        assert_eq!(huff.inputs[4].id, "anchor_count");
        assert_eq!(huff.inputs[4].default_value, Some(PinValue::Int(3)));
        assert_eq!(
            huff.outputs.iter().map(|p| (p.id.as_str(), p.pin_type)).collect::<Vec<_>>(),
            vec![
                ("patronage", PinType::FloatList),
                ("anchor_positions", PinType::Vec3List),
                ("total_visits", PinType::Float),
            ]
        );

        let cluster = find(&catalog, "solid.commercial_cluster");
        assert_eq!(cluster.inputs[0].default_value, Some(PinValue::Float(120.0)));
        assert_eq!(cluster.inputs[5].default_value, Some(PinValue::Float(2.2)));
        assert_eq!(
            cluster.outputs.iter().map(|p| (p.id.as_str(), p.pin_type)).collect::<Vec<_>>(),
            vec![
                ("geometry", PinType::Geometry),
                ("plazas", PinType::Geometry),
                ("streets", PinType::CurveList),
                ("mean_gravity", PinType::Float),
                ("peak_betweenness", PinType::Float),
                ("achieved_far", PinType::Float),
            ]
        );

        let vga = find(&catalog, "math.vga_analysis");
        assert_eq!(
            vga.inputs[0].default_value,
            Some(PinValue::Vec3(Vec3::new(0.0, 0.0, 0.0)))
        );
        assert_eq!(
            vga.inputs[1].default_value,
            Some(PinValue::Vec3(Vec3::new(40.0, 30.0, 0.0)))
        );
        assert_eq!(
            vga.outputs.iter().map(|p| (p.id.as_str(), p.pin_type)).collect::<Vec<_>>(),
            vec![
                ("integration", PinType::FloatList),
                ("connectivity", PinType::FloatList),
                ("mean_depth", PinType::FloatList),
                ("intelligibility_r2", PinType::Float),
                ("mean_integration", PinType::Float),
            ]
        );

        let agents = find(&catalog, "curve.syntax_agents");
        assert_eq!(agents.inputs.len(), 8);
        assert_eq!(agents.inputs[5].default_value, Some(PinValue::Int(8)));
        assert_eq!(agents.inputs[6].default_value, Some(PinValue::Int(20)));
        assert_eq!(agents.inputs[7].default_value, Some(PinValue::Int(42)));

        let floorplan = find(&catalog, "solid.commercial_floorplan");
        assert_eq!(floorplan.inputs[3].default_value, Some(PinValue::Float(0.22)));
        assert_eq!(
            floorplan.outputs.iter().map(|p| (p.id.as_str(), p.pin_type)).collect::<Vec<_>>(),
            vec![
                ("geometry", PinType::Geometry),
                ("floor", PinType::Geometry),
                ("walls", PinType::CurveList),
                ("corridors", PinType::CurveList),
                ("shop_count", PinType::Int),
                ("mean_integration", PinType::Float),
                ("intelligibility_r2", PinType::Float),
            ]
        );

        let heatmap = find(&catalog, "solid.heatmap_grid");
        assert_eq!(heatmap.inputs[5].default_value, Some(PinValue::Float(0.1)));
        assert_eq!(heatmap.inputs[6].default_value, Some(PinValue::Float(2.5)));
        assert_eq!(
            heatmap.outputs.iter().map(|p| (p.id.as_str(), p.pin_type)).collect::<Vec<_>>(),
            vec![
                ("geometry", PinType::Geometry),
                ("min_val", PinType::Float),
                ("max_val", PinType::Float),
            ]
        );
    }

    #[test]
    fn q26a_microclimate_catalog_specs() {
        let catalog = node_catalog();
        assert_eq!(catalog.len(), 261);
        for (kind, title, category) in [
            ("math.tregenza_sky_dome", "Tregenza Sky Dome", NodeCategory::Math),
            ("math.solar_radiation_grid", "Annual Solar Radiation", NodeCategory::Math),
            ("math.wind_canyon", "Urban Wind Canyon", NodeCategory::Math),
            ("math.utci_comfort", "UTCI Thermal Comfort", NodeCategory::Math),
            ("solid.solar_courtyard", "Solar-Optimized Courtyard Block", NodeCategory::Solid),
            ("solid.wind_streamlines", "Urban Wind Streamline Ribbons", NodeCategory::Solid),
        ] {
            let spec = find(&catalog, kind);
            assert!(spec.is_pure, "{kind}");
            assert_eq!(spec.category, category, "{kind}");
            assert_eq!(spec.title, title, "{kind}");
        }
    }

    #[test]
    fn q26a_microclimate_pin_shapes_and_defaults() {
        let catalog = node_catalog();

        let dome = find(&catalog, "math.tregenza_sky_dome");
        assert_eq!(
            dome.inputs.iter().map(|p| (p.id.as_str(), p.pin_type, p.default_value.clone())).collect::<Vec<_>>(),
            vec![
                ("latitude", PinType::Float, Some(PinValue::Float(39.9))),
                ("albedo", PinType::Float, Some(PinValue::Float(0.2))),
                ("cloud_cover", PinType::Float, Some(PinValue::Float(0.25))),
            ]
        );
        assert_eq!(
            dome.outputs.iter().map(|p| (p.id.as_str(), p.pin_type)).collect::<Vec<_>>(),
            vec![("patch_radiation", PinType::FloatList), ("annual_ghi", PinType::Float), ("direct_fraction", PinType::Float)]
        );

        let solar = find(&catalog, "math.solar_radiation_grid");
        assert_eq!(solar.inputs[2].default_value, Some(PinValue::Int(12)));
        assert_eq!(solar.inputs[5].pin_type, PinType::GeometryList);
        assert_eq!(
            solar.outputs.iter().map(|p| (p.id.as_str(), p.pin_type)).collect::<Vec<_>>(),
            vec![
                ("radiation_kwh", PinType::FloatList),
                ("mean_kwh", PinType::Float),
                ("max_kwh", PinType::Float),
                ("shaded_ratio", PinType::Float),
                ("heatmap", PinType::Geometry),
            ]
        );

        let wind = find(&catalog, "math.wind_canyon");
        assert_eq!(wind.inputs[4].default_value, Some(PinValue::Float(4.5)));
        assert_eq!(wind.inputs[5].default_value, Some(PinValue::Float(315.0)));
        assert_eq!(wind.inputs[6].pin_type, PinType::GeometryList);
        assert_eq!(
            wind.outputs.iter().map(|p| (p.id.as_str(), p.pin_type)).collect::<Vec<_>>(),
            vec![
                ("wind_speeds", PinType::FloatList),
                ("mean_speed", PinType::Float),
                ("venturi_peak", PinType::Float),
                ("comfort_ratio", PinType::Float),
                ("heatmap", PinType::Geometry),
                ("exterior_mask", PinType::FloatList),
                ("eligible_cells", PinType::Int),
                ("excluded_cells", PinType::Int),
                ("qualifying_cells", PinType::Int),
                ("has_exterior", PinType::Bool),
            ]
        );

        let utci = find(&catalog, "math.utci_comfort");
        assert_eq!(
            utci.inputs.iter().map(|p| (p.id.as_str(), p.pin_type, p.default_value.clone())).collect::<Vec<_>>(),
            vec![
                ("air_temp_c", PinType::Float, Some(PinValue::Float(28.0))),
                ("rel_humidity", PinType::Float, Some(PinValue::Float(55.0))),
                ("wind_speeds", PinType::FloatList, Some(PinValue::FloatList(Vec::new()))),
                ("radiation_kwh", PinType::FloatList, Some(PinValue::FloatList(Vec::new()))),
            ]
        );
        assert_eq!(
            utci.outputs.iter().map(|p| (p.id.as_str(), p.pin_type)).collect::<Vec<_>>(),
            vec![("utci_values", PinType::FloatList), ("mean_utci", PinType::Float), ("comfortable_ratio", PinType::Float)]
        );

        let courtyard = find(&catalog, "solid.solar_courtyard");
        assert_eq!(courtyard.inputs[2].default_value, Some(PinValue::Float(2.6)));
        assert_eq!(courtyard.inputs[4].default_value, Some(PinValue::Float(0.45)));
        assert_eq!(
            courtyard.outputs.iter().map(|p| (p.id.as_str(), p.pin_type)).collect::<Vec<_>>(),
            vec![
                ("geometry", PinType::Geometry),
                ("heatmap", PinType::Geometry),
                ("achieved_far", PinType::Float),
                ("courtyard_sun_hours", PinType::Float),
                ("pv_yield_mwh", PinType::Float),
            ]
        );

        let streamlines = find(&catalog, "solid.wind_streamlines");
        assert_eq!(streamlines.inputs[4].default_value, Some(PinValue::Int(9)));
        assert_eq!(streamlines.inputs[5].pin_type, PinType::GeometryList);
        assert_eq!(
            streamlines.outputs.iter().map(|p| (p.id.as_str(), p.pin_type)).collect::<Vec<_>>(),
            vec![("geometry", PinType::Geometry), ("curves", PinType::CurveList)]
        );
    }

    #[test]
    fn q27a_building_code_catalog_specs() {
        let catalog = node_catalog();
        assert_eq!(catalog.len(), 261);
        for (kind, title, category) in [
            ("math.egress_dijkstra", "Fire Egress Travel Distance", NodeCategory::Math),
            ("math.daylight_depth_check", "Perimeter Daylight Zone", NodeCategory::Math),
            ("solid.core_floorplan", "High-Rise Core & Leasing Floorplan", NodeCategory::Solid),
            ("solid.parking_layout", "Automated Underground Parking Layout", NodeCategory::Solid),
        ] {
            let spec = find(&catalog, kind);
            assert!(spec.is_pure, "{kind}");
            assert_eq!(spec.category, category, "{kind}");
            assert_eq!(spec.title, title, "{kind}");
        }
    }

    #[test]
    fn q27a_building_code_pin_shapes_and_defaults() {
        let catalog = node_catalog();

        let egress = find(&catalog, "math.egress_dijkstra");
        assert_eq!(
            egress.inputs.iter().map(|p| (p.id.as_str(), p.pin_type, p.default_value.clone())).collect::<Vec<_>>(),
            vec![
                ("width", PinType::Float, Some(PinValue::Float(48.0))),
                ("depth", PinType::Float, Some(PinValue::Float(36.0))),
                ("cols", PinType::Int, Some(PinValue::Int(16))),
                ("rows", PinType::Int, Some(PinValue::Int(12))),
                ("sprinklered", PinType::Bool, Some(PinValue::Bool(true))),
                ("obstacles", PinType::GeometryList, Some(PinValue::GeometryList(Vec::new()))),
            ]
        );
        assert_eq!(
            egress.outputs.iter().map(|p| (p.id.as_str(), p.pin_type)).collect::<Vec<_>>(),
            vec![
                ("distances_m", PinType::FloatList),
                ("max_travel_m", PinType::Float),
                ("ibc_compliant", PinType::Bool),
                ("heatmap", PinType::Geometry),
            ]
        );

        let daylight = find(&catalog, "math.daylight_depth_check");
        assert_eq!(daylight.inputs[4].default_value, Some(PinValue::Float(4.0)));
        assert_eq!(daylight.inputs[4].id, "floor_height");
        assert_eq!(daylight.inputs[5].pin_type, PinType::GeometryList);
        assert_eq!(
            daylight.outputs.iter().map(|p| (p.id.as_str(), p.pin_type)).collect::<Vec<_>>(),
            vec![
                ("depths_m", PinType::FloatList),
                ("mean_depth_m", PinType::Float),
                ("daylit_ratio", PinType::Float),
                ("heatmap", PinType::Geometry),
            ]
        );

        let core = find(&catalog, "solid.core_floorplan");
        assert_eq!(
            core.inputs.iter().map(|p| (p.id.as_str(), p.pin_type, p.default_value.clone())).collect::<Vec<_>>(),
            vec![
                ("width", PinType::Float, Some(PinValue::Float(48.0))),
                ("depth", PinType::Float, Some(PinValue::Float(36.0))),
                ("floors", PinType::Int, Some(PinValue::Int(24))),
                ("floor_height", PinType::Float, Some(PinValue::Float(4.0))),
                ("lease_bays", PinType::Int, Some(PinValue::Int(8))),
            ]
        );
        assert_eq!(
            core.outputs.iter().map(|p| (p.id.as_str(), p.pin_type)).collect::<Vec<_>>(),
            vec![
                ("geometry", PinType::Geometry),
                ("heatmap", PinType::Geometry),
                ("corridors", PinType::CurveList),
                ("core_efficiency", PinType::Float),
                ("max_egress_m", PinType::Float),
                ("daylit_ratio", PinType::Float),
            ]
        );

        let parking = find(&catalog, "solid.parking_layout");
        assert_eq!(parking.inputs[0].default_value, Some(PinValue::Float(72.0)));
        assert_eq!(parking.inputs[1].default_value, Some(PinValue::Float(54.0)));
        assert_eq!(parking.inputs[4].default_value, Some(PinValue::Float(6.0)));
        assert_eq!(
            parking.outputs.iter().map(|p| (p.id.as_str(), p.pin_type)).collect::<Vec<_>>(),
            vec![
                ("geometry", PinType::Geometry),
                ("aisles", PinType::CurveList),
                ("stall_count", PinType::Int),
                ("area_per_stall", PinType::Float),
            ]
        );
    }


