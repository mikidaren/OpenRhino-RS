use super::*;
#[inline(never)]
pub(super) fn nodes() -> Vec<NodeSpec> {
    use NodeCategory::*;
    #[allow(unused_imports)]
    use PinType::Curve;
    use PinType::*;
    vec![
        // ---- 15-Minute City & TOD Q-30A2 (pure) ---------------------------
        spec("math.isochrone_walkshed", "15-Min Walkshed Isochrone", NodeCategory::Math, true,
            "Pure node computing a street-network 15-minute walkshed isochrone (tomo_geom::urban_15min_v9::compute_isochrone_walkshed) by Dijkstra over a width x depth grid at cols x rows around evenly spaced transit stops at a walking speed, emitting per-cell walk times, percentages within 5/10/15 minutes, mean walk time, a Viridis heatmap and octagonal 5/10/15-minute contours per stop.",
            vec![input("width", Float, f(600.0)), input("depth", Float, f(480.0)), input("cols", Int, i(16)), input("rows", Int, i(12)), input("walk_speed_mps", Float, f(1.35)), input("transit_stops", Int, i(2))],
            vec![output("walk_time_min", FloatList, empty_float_list()), output("pct_within_5min", Float, f(0.0)), output("pct_within_10min", Float, f(0.0)), output("pct_within_15min", Float, f(0.0)), output("mean_walk_min", Float, f(0.0)), output("heatmap", Geometry, empty_geometry()), output("contours", CurveList, empty_curve_list())]),
        spec("math.land_use_entropy", "Shannon Land-Use Diversity & 15-Min Score", NodeCategory::Math, true,
            "Pure node computing normalised Shannon land-use entropy and the weighted 15-minute-city score (tomo_geom::urban_15min_v9::compute_land_use_entropy) from residential, commercial, office, civic GFA, park area and site area, emitting entropy, jobs-housing ratio, net FAR, green space per capita and the city15 score.",
            vec![input("residential_gfa", Float, f(45000.0)), input("commercial_gfa", Float, f(18000.0)), input("office_gfa", Float, f(24000.0)), input("civic_gfa", Float, f(9000.0)), input("park_area_m2", Float, f(16000.0)), input("site_area_m2", Float, f(120000.0))],
            vec![output("shannon_entropy", Float, f(0.0)), output("jobs_housing_ratio", Float, f(0.0)), output("net_far", Float, f(0.0)), output("green_per_capita_m2", Float, f(0.0)), output("city15_score", Float, f(0.0))]),
        spec("solid.tod_district_masterplan", "TOD 15-Minute District Masterplan", Solid, true,
            "Pure node generating a transit-oriented 15-minute district masterplan (tomo_geom::urban_15min_v9::generate_tod_district_masterplan): a central station canopy plus a grid_cols x grid_rows field of mixed-use blocks with a TOD concentric density gradient and pocket-park parcels carved by park_ratio, emitting geometry, a walk-time heatmap, greenway curves, achieved FAR, city15 score, percentage within 10 minutes and total GFA.",
            vec![input("site_w", Float, f(360.0)), input("site_d", Float, f(280.0)), input("target_far", Float, f(3.2)), input("grid_cols", Int, i(6)), input("grid_rows", Int, i(4)), input("park_ratio", Float, f(0.22))],
            vec![output("geometry", Geometry, empty_geometry()), output("heatmap", Geometry, empty_geometry()), output("greenways", CurveList, empty_curve_list()), output("achieved_far", Float, f(0.0)), output("city15_score", Float, f(0.0)), output("pct_within_10min", Float, f(0.0)), output("total_gfa_m2", Float, f(0.0))]),
        spec("solid.transit_corridor_blocks", "Transit Corridor Urban Blocks", Solid, true,
            "Pure node generating linear transit-corridor urban blocks (tomo_geom::urban_15min_v9::generate_transit_corridor_blocks) along a corridor with station pavilions spaced by station_spacing and stepped mixed-use streetwall blocks peaking near stations, emitting geometry, a Turbo catchment walk-time heatmap, corridor-axis curves, mean walk time, total GFA and station count.",
            vec![input("corridor_length", Float, f(320.0)), input("corridor_width", Float, f(140.0)), input("station_spacing", Float, f(160.0)), input("max_floors", Int, i(18)), input("street_width", Float, f(24.0))],
            vec![output("geometry", Geometry, empty_geometry()), output("heatmap", Geometry, empty_geometry()), output("corridor_axis", CurveList, empty_curve_list()), output("mean_walk_min", Float, f(0.0)), output("total_gfa_m2", Float, f(0.0)), output("station_count", Int, i(0))]),
        // ---- Adaptive Facade & Robotic Timber Q-31A2 (pure) ----------------
        spec("math.adaptive_shading_solar", "Adaptive Facade Solar Shading", NodeCategory::Math, true,
            "Pure node computing adaptive solar shading (tomo_geom::adaptive_facade_v9::compute_adaptive_shading_solar) over a cols x rows facade grid at a given sun altitude/azimuth and target lux, emitting per-panel louver angles, unshaded and shaded SHGC kilowatts, cooling savings and daylight autonomy percentages, and a Turbo solar-load heatmap.",
            vec![input("facade_w", Float, f(48.0)), input("facade_h", Float, f(36.0)), input("cols", Int, i(12)), input("rows", Int, i(9)), input("sun_alt_deg", Float, f(42.0)), input("sun_az_deg", Float, f(150.0)), input("target_lux", Float, f(500.0))],
            vec![output("louver_angles_deg", FloatList, empty_float_list()), output("unshaded_shgc_kw", Float, f(0.0)), output("shaded_shgc_kw", Float, f(0.0)), output("cooling_savings_pct", Float, f(0.0)), output("daylight_autonomy_pct", Float, f(0.0)), output("heatmap", Geometry, empty_geometry())]),
        spec("math.robotic_timber_toolpath", "6-Axis Robotic Timber CNC Toolpath", NodeCategory::Math, true,
            "Pure node computing a 6-axis robotic timber CNC toolpath (tomo_geom::adaptive_facade_v9::compute_robotic_timber_toolpath) of finger-joint/dovetail beam profiles across bay_count bays of span_m with beam depth, kerf and feed rate, emitting joint count, total cut length, cycle time, waste ratio and closed toolpath curves.",
            vec![input("span_m", Float, f(18.0)), input("bay_count", Int, i(8)), input("beam_depth", Float, f(0.32)), input("kerf_mm", Float, f(4.5)), input("feed_rate_mm_s", Float, f(65.0))],
            vec![output("joint_count", Int, i(0)), output("total_cut_length_m", Float, f(0.0)), output("cycle_time_min", Float, f(0.0)), output("waste_ratio_pct", Float, f(0.0)), output("toolpaths", CurveList, empty_curve_list())]),
        spec("solid.kinetic_origami_facade", "Responsive Kinetic Origami Facade", Solid, true,
            "Pure node generating a responsive kinetic origami facade (tomo_geom::adaptive_facade_v9::generate_kinetic_origami_facade): a glazed curtain wall with folded origami blades and mullions driven by the adaptive shading solver at a given sun position, emitting geometry, a Turbo solar-load heatmap, sun rays, cooling savings, mean aperture ratio and panel count.",
            vec![input("facade_w", Float, f(42.0)), input("facade_h", Float, f(28.0)), input("cols", Int, i(10)), input("rows", Int, i(7)), input("sun_alt_deg", Float, f(38.0)), input("sun_az_deg", Float, f(145.0))],
            vec![output("geometry", Geometry, empty_geometry()), output("heatmap", Geometry, empty_geometry()), output("sun_rays", CurveList, empty_curve_list()), output("cooling_savings_pct", Float, f(0.0)), output("mean_aperture_ratio", Float, f(0.0)), output("panel_count", Int, i(0))]),
        spec("solid.robotic_timber_pavilion", "Robotic Segmented Timber Pavilion", Solid, true,
            "Pure node generating a robotic segmented timber pavilion (tomo_geom::adaptive_facade_v9::generate_robotic_timber_pavilion): a double-curved cassette shell of rings x sectors timber cassettes with perimeter ribs and base pedestals, emitting geometry, a Viridis mitre-complexity heatmap, inset CNC kerf toolpaths, cassette count, total cut length and timber volume.",
            vec![input("span_x", Float, f(22.0)), input("span_y", Float, f(16.0)), input("rise", Float, f(5.8)), input("rings", Int, i(4)), input("sectors", Int, i(12))],
            vec![output("geometry", Geometry, empty_geometry()), output("heatmap", Geometry, empty_geometry()), output("toolpaths", CurveList, empty_curve_list()), output("cassette_count", Int, i(0)), output("total_cut_length_m", Float, f(0.0)), output("timber_volume_m3", Float, f(0.0))]),
        // ---- Crowd Dynamics & Evacuation Q-32A2 (pure) ----------------------
        spec("math.social_force_crowd", "Helbing Social Force Crowd", NodeCategory::Math, true,
            "Pure node computing a deterministic Helbing & Molnar 1995 social-force crowd simulation (tomo_geom::crowd_pedsim_v9::compute_social_force_crowd) of agent_count pedestrians evacuating a hall_w x hall_d hall through an exit_width exit over steps timesteps, emitting peak density, mean speed, evacuation time, the Fruin LOS grade, a Turbo density heatmap and representative trajectories.",
            vec![input("hall_w", Float, f(40.0)), input("hall_d", Float, f(24.0)), input("agent_count", Int, i(60)), input("exit_width", Float, f(4.0)), input("steps", Int, i(50))],
            vec![output("peak_density_p_m2", Float, f(0.0)), output("mean_speed_mps", Float, f(0.0)), output("evacuation_time_s", Float, f(0.0)), output("fruin_los_grade", Int, i(0)), output("heatmap", Geometry, empty_geometry()), output("trajectories", CurveList, empty_curve_list())]),
        spec("math.fruin_los_audit", "Fruin LOS & NFPA 130 Audit", NodeCategory::Math, true,
            "Pure node computing a Fruin 1971 pedestrian LOS and NFPA 130 egress audit (tomo_geom::crowd_pedsim_v9::compute_fruin_los_audit) for occupants in a concourse_area_m2 concourse served by exit_count exits of exit_width_m along a corridor_width_m corridor, emitting density, specific flow, clearance time, the Fruin LOS code and NFPA 130 compliance (1 = compliant within 4 min).",
            vec![input("occupants", Int, i(1800)), input("corridor_width_m", Float, f(6.0)), input("exit_count", Int, i(4)), input("exit_width_m", Float, f(2.2)), input("concourse_area_m2", Float, f(2400.0))],
            vec![output("density_p_m2", Float, f(0.0)), output("specific_flow_p_m_min", Float, f(0.0)), output("clearance_time_min", Float, f(0.0)), output("fruin_los_code", Int, i(0)), output("nfpa130_compliant", Float, f(0.0))]),
        spec("solid.transit_concourse_hub", "Transit Concourse Crowd Hub", Solid, true,
            "Pure node generating a transit concourse crowd hub (tomo_geom::crowd_pedsim_v9::generate_transit_concourse_hub): a vaulted concourse hall with kiosks, escalator piers and gate portals dressed with the Helbing social-force crowd simulation, emitting geometry, a Turbo density heatmap, trajectories, peak density, evacuation time and the Fruin LOS grade.",
            vec![input("length", Float, f(64.0)), input("width", Float, f(32.0)), input("height", Float, f(12.0)), input("gate_count", Int, i(6)), input("agent_count", Int, i(72))],
            vec![output("geometry", Geometry, empty_geometry()), output("heatmap", Geometry, empty_geometry()), output("trajectories", CurveList, empty_curve_list()), output("peak_density_p_m2", Float, f(0.0)), output("evacuation_time_s", Float, f(0.0)), output("fruin_los_grade", Int, i(0))]),
        spec("solid.stadium_vomitory_bowl", "Stadium Vomitory Egress Bowl", Solid, true,
            "Pure node generating a stadium vomitory egress bowl (tomo_geom::crowd_pedsim_v9::generate_stadium_vomitory_bowl): a tiered radial seating bowl between inner_radius and outer_radius with vomitory portals, driven by the Fruin/NFPA audit for occupants, emitting geometry, a Viridis clearance heatmap, radial flow paths, clearance time, peak density and seat count.",
            vec![input("outer_radius", Float, f(48.0)), input("inner_radius", Float, f(24.0)), input("tiers", Int, i(10)), input("vomitories", Int, i(8)), input("occupants", Int, i(6000))],
            vec![output("geometry", Geometry, empty_geometry()), output("heatmap", Geometry, empty_geometry()), output("flow_paths", CurveList, empty_curve_list()), output("clearance_time_min", Float, f(0.0)), output("peak_density_p_m2", Float, f(0.0)), output("seat_count", Int, i(0))]),
    ]
}
