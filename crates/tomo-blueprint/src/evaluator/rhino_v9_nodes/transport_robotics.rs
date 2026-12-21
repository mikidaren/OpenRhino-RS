use super::*;
impl<'a> Evaluator<'a> {
    pub(super) fn v9_math_isochrone_walkshed(&mut self, node: &NodeInstance) -> Vec<(String, PinValue)> {
                let width = positive_or(self.in_f64(node, "width"), 600.0);
                let depth = positive_or(self.in_f64(node, "depth"), 480.0);
                let cols = clamp_usize(self.in_i64(node, "cols"), 4, 32);
                let rows = clamp_usize(self.in_i64(node, "rows"), 4, 24);
                let walk_speed_mps = finite_or(self.in_f64(node, "walk_speed_mps"), 1.35);
                let transit_stops = clamp_usize(self.in_i64(node, "transit_stops"), 1, 6);
                let report = compute_isochrone_walkshed(
                    width,
                    depth,
                    cols,
                    rows,
                    walk_speed_mps,
                    transit_stops,
                );
                vec![
                    out("walk_time_min", PinValue::FloatList(report.walk_time_min)),
                    out("pct_within_5min", PinValue::Float(report.pct_within_5min)),
                    out("pct_within_10min", PinValue::Float(report.pct_within_10min)),
                    out("pct_within_15min", PinValue::Float(report.pct_within_15min)),
                    out("mean_walk_min", PinValue::Float(report.mean_walk_min)),
                    out("heatmap", PinValue::Geometry(report.heatmap_mesh)),
                    out("contours", PinValue::CurveList(report.contours)),
                ]
    }
    pub(super) fn v9_math_land_use_entropy(&mut self, node: &NodeInstance) -> Vec<(String, PinValue)> {
                let residential_gfa = finite_or(self.in_f64(node, "residential_gfa"), 45000.0);
                let commercial_gfa = finite_or(self.in_f64(node, "commercial_gfa"), 18000.0);
                let office_gfa = finite_or(self.in_f64(node, "office_gfa"), 24000.0);
                let civic_gfa = finite_or(self.in_f64(node, "civic_gfa"), 9000.0);
                let park_area_m2 = finite_or(self.in_f64(node, "park_area_m2"), 16000.0);
                let site_area_m2 = positive_or(self.in_f64(node, "site_area_m2"), 120000.0);
                let report = compute_land_use_entropy(
                    residential_gfa,
                    commercial_gfa,
                    office_gfa,
                    civic_gfa,
                    park_area_m2,
                    site_area_m2,
                );
                vec![
                    out("shannon_entropy", PinValue::Float(report.shannon_entropy)),
                    out(
                        "jobs_housing_ratio",
                        PinValue::Float(report.jobs_housing_ratio),
                    ),
                    out("net_far", PinValue::Float(report.net_far)),
                    out(
                        "green_per_capita_m2",
                        PinValue::Float(report.green_per_capita_m2),
                    ),
                    out("city15_score", PinValue::Float(report.city15_score)),
                ]
    }
    pub(super) fn v9_solid_tod_district_masterplan(&mut self, node: &NodeInstance) -> Vec<(String, PinValue)> {
                let site_w = positive_or(self.in_f64(node, "site_w"), 360.0);
                let site_d = positive_or(self.in_f64(node, "site_d"), 280.0);
                let target_far = positive_or(self.in_f64(node, "target_far"), 3.2);
                let grid_cols = clamp_usize(self.in_i64(node, "grid_cols"), 4, 32);
                let grid_rows = clamp_usize(self.in_i64(node, "grid_rows"), 4, 24);
                let park_ratio = finite_or(self.in_f64(node, "park_ratio"), 0.22);
                let result = generate_tod_district_masterplan(
                    site_w,
                    site_d,
                    target_far,
                    grid_cols,
                    grid_rows,
                    park_ratio,
                );
                vec![
                    out("geometry", PinValue::Geometry(result.mesh)),
                    out("heatmap", PinValue::Geometry(result.heatmap_mesh)),
                    out("greenways", PinValue::CurveList(result.greenways)),
                    out("achieved_far", PinValue::Float(result.achieved_far)),
                    out("city15_score", PinValue::Float(result.city15_score)),
                    out(
                        "pct_within_10min",
                        PinValue::Float(result.pct_within_10min),
                    ),
                    out("total_gfa_m2", PinValue::Float(result.total_gfa_m2)),
                ]
    }
    pub(super) fn v9_solid_transit_corridor_blocks(&mut self, node: &NodeInstance) -> Vec<(String, PinValue)> {
                let corridor_length = positive_or(self.in_f64(node, "corridor_length"), 320.0);
                let corridor_width = positive_or(self.in_f64(node, "corridor_width"), 140.0);
                let station_spacing = positive_or(self.in_f64(node, "station_spacing"), 160.0);
                let max_floors = clamp_usize(self.in_i64(node, "max_floors"), 1, 40);
                let street_width = positive_or(self.in_f64(node, "street_width"), 24.0);
                let result = generate_transit_corridor_blocks(
                    corridor_length,
                    corridor_width,
                    station_spacing,
                    max_floors,
                    street_width,
                );
                vec![
                    out("geometry", PinValue::Geometry(result.mesh)),
                    out("heatmap", PinValue::Geometry(result.heatmap_mesh)),
                    out(
                        "corridor_axis",
                        PinValue::CurveList(result.corridor_axis),
                    ),
                    out("mean_walk_min", PinValue::Float(result.mean_walk_min)),
                    out("total_gfa_m2", PinValue::Float(result.total_gfa_m2)),
                    out("station_count", PinValue::Int(result.station_count)),
                ]
    }
    pub(super) fn v9_math_adaptive_shading_solar(&mut self, node: &NodeInstance) -> Vec<(String, PinValue)> {
                let facade_w = positive_or(self.in_f64(node, "facade_w"), 48.0);
                let facade_h = positive_or(self.in_f64(node, "facade_h"), 36.0);
                let cols = clamp_usize(self.in_i64(node, "cols"), 3, 24);
                let rows = clamp_usize(self.in_i64(node, "rows"), 2, 18);
                let sun_alt_deg = finite_or(self.in_f64(node, "sun_alt_deg"), 42.0);
                let sun_az_deg = finite_or(self.in_f64(node, "sun_az_deg"), 150.0);
                let target_lux = finite_or(self.in_f64(node, "target_lux"), 500.0);
                let report = compute_adaptive_shading_solar(
                    facade_w,
                    facade_h,
                    cols,
                    rows,
                    sun_alt_deg,
                    sun_az_deg,
                    target_lux,
                );
                vec![
                    out(
                        "louver_angles_deg",
                        PinValue::FloatList(report.louver_angles_deg),
                    ),
                    out("unshaded_shgc_kw", PinValue::Float(report.unshaded_shgc_kw)),
                    out("shaded_shgc_kw", PinValue::Float(report.shaded_shgc_kw)),
                    out(
                        "cooling_savings_pct",
                        PinValue::Float(report.cooling_savings_pct),
                    ),
                    out(
                        "daylight_autonomy_pct",
                        PinValue::Float(report.daylight_autonomy_pct),
                    ),
                    out("heatmap", PinValue::Geometry(report.heatmap_mesh)),
                ]
    }
    pub(super) fn v9_math_robotic_timber_toolpath(&mut self, node: &NodeInstance) -> Vec<(String, PinValue)> {
                let span_m = positive_or(self.in_f64(node, "span_m"), 18.0);
                let bay_count = clamp_usize(self.in_i64(node, "bay_count"), 2, 24);
                let beam_depth = positive_or(self.in_f64(node, "beam_depth"), 0.32);
                let kerf_mm = finite_or(self.in_f64(node, "kerf_mm"), 4.5);
                let feed_rate_mm_s = positive_or(self.in_f64(node, "feed_rate_mm_s"), 65.0);
                let report = compute_robotic_timber_toolpath(
                    span_m,
                    bay_count,
                    beam_depth,
                    kerf_mm,
                    feed_rate_mm_s,
                );
                vec![
                    out("joint_count", PinValue::Int(report.joint_count)),
                    out(
                        "total_cut_length_m",
                        PinValue::Float(report.total_cut_length_m),
                    ),
                    out("cycle_time_min", PinValue::Float(report.cycle_time_min)),
                    out("waste_ratio_pct", PinValue::Float(report.waste_ratio_pct)),
                    out("toolpaths", PinValue::CurveList(report.toolpaths)),
                ]
    }
    pub(super) fn v9_solid_kinetic_origami_facade(&mut self, node: &NodeInstance) -> Vec<(String, PinValue)> {
                let facade_w = positive_or(self.in_f64(node, "facade_w"), 42.0);
                let facade_h = positive_or(self.in_f64(node, "facade_h"), 28.0);
                let cols = clamp_usize(self.in_i64(node, "cols"), 3, 24);
                let rows = clamp_usize(self.in_i64(node, "rows"), 2, 18);
                let sun_alt_deg = finite_or(self.in_f64(node, "sun_alt_deg"), 38.0);
                let sun_az_deg = finite_or(self.in_f64(node, "sun_az_deg"), 145.0);
                let result = generate_kinetic_origami_facade(
                    facade_w,
                    facade_h,
                    cols,
                    rows,
                    sun_alt_deg,
                    sun_az_deg,
                );
                vec![
                    out("geometry", PinValue::Geometry(result.mesh)),
                    out("heatmap", PinValue::Geometry(result.heatmap_mesh)),
                    out("sun_rays", PinValue::CurveList(result.sun_rays)),
                    out(
                        "cooling_savings_pct",
                        PinValue::Float(result.cooling_savings_pct),
                    ),
                    out(
                        "mean_aperture_ratio",
                        PinValue::Float(result.mean_aperture_ratio),
                    ),
                    out("panel_count", PinValue::Int(result.panel_count)),
                ]
    }
    pub(super) fn v9_solid_robotic_timber_pavilion(&mut self, node: &NodeInstance) -> Vec<(String, PinValue)> {
                let span_x = positive_or(self.in_f64(node, "span_x"), 22.0);
                let span_y = positive_or(self.in_f64(node, "span_y"), 16.0);
                let rise = positive_or(self.in_f64(node, "rise"), 5.8);
                let rings = clamp_usize(self.in_i64(node, "rings"), 2, 8);
                let sectors = clamp_usize(self.in_i64(node, "sectors"), 6, 24);
                let result = generate_robotic_timber_pavilion(span_x, span_y, rise, rings, sectors);
                vec![
                    out("geometry", PinValue::Geometry(result.mesh)),
                    out("heatmap", PinValue::Geometry(result.heatmap_mesh)),
                    out("toolpaths", PinValue::CurveList(result.toolpaths)),
                    out("cassette_count", PinValue::Int(result.cassette_count)),
                    out(
                        "total_cut_length_m",
                        PinValue::Float(result.total_cut_length_m),
                    ),
                    out(
                        "timber_volume_m3",
                        PinValue::Float(result.timber_volume_m3),
                    ),
                ]
    }
    pub(super) fn v9_math_social_force_crowd(&mut self, node: &NodeInstance) -> Vec<(String, PinValue)> {
                let hall_w = positive_or(self.in_f64(node, "hall_w"), 40.0);
                let hall_d = positive_or(self.in_f64(node, "hall_d"), 24.0);
                let agent_count = clamp_usize(self.in_i64(node, "agent_count"), 8, 200);
                let exit_width = positive_or(self.in_f64(node, "exit_width"), 4.0);
                let steps = clamp_usize(self.in_i64(node, "steps"), 10, 120);
                let report =
                    compute_social_force_crowd(hall_w, hall_d, agent_count, exit_width, steps);
                vec![
                    out(
                        "peak_density_p_m2",
                        PinValue::Float(report.peak_density_p_m2),
                    ),
                    out("mean_speed_mps", PinValue::Float(report.mean_speed_mps)),
                    out(
                        "evacuation_time_s",
                        PinValue::Float(report.evacuation_time_s),
                    ),
                    out("fruin_los_grade", PinValue::Int(report.fruin_los_grade)),
                    out("heatmap", PinValue::Geometry(report.heatmap_mesh)),
                    out("trajectories", PinValue::CurveList(report.trajectories)),
                ]
    }
    pub(super) fn v9_math_fruin_los_audit(&mut self, node: &NodeInstance) -> Vec<(String, PinValue)> {
                let occupants = clamp_usize(self.in_i64(node, "occupants"), 0, 1_000_000);
                let corridor_width_m = positive_or(self.in_f64(node, "corridor_width_m"), 6.0);
                let exit_count = clamp_usize(self.in_i64(node, "exit_count"), 1, 64);
                let exit_width_m = positive_or(self.in_f64(node, "exit_width_m"), 2.2);
                let concourse_area_m2 =
                    positive_or(self.in_f64(node, "concourse_area_m2"), 2400.0);
                let report = compute_fruin_los_audit(
                    occupants,
                    corridor_width_m,
                    exit_count,
                    exit_width_m,
                    concourse_area_m2,
                );
                vec![
                    out("density_p_m2", PinValue::Float(report.density_p_m2)),
                    out(
                        "specific_flow_p_m_min",
                        PinValue::Float(report.specific_flow_p_m_min),
                    ),
                    out(
                        "clearance_time_min",
                        PinValue::Float(report.clearance_time_min),
                    ),
                    out("fruin_los_code", PinValue::Int(report.fruin_los_code)),
                    out(
                        "nfpa130_compliant",
                        PinValue::Float(report.nfpa130_compliant),
                    ),
                ]
    }
    pub(super) fn v9_solid_transit_concourse_hub(&mut self, node: &NodeInstance) -> Vec<(String, PinValue)> {
                let length = positive_or(self.in_f64(node, "length"), 64.0);
                let width = positive_or(self.in_f64(node, "width"), 32.0);
                let height = positive_or(self.in_f64(node, "height"), 12.0);
                let gate_count = clamp_usize(self.in_i64(node, "gate_count"), 1, 12);
                let agent_count = clamp_usize(self.in_i64(node, "agent_count"), 8, 200);
                let result =
                    generate_transit_concourse_hub(length, width, height, gate_count, agent_count);
                vec![
                    out("geometry", PinValue::Geometry(result.mesh)),
                    out("heatmap", PinValue::Geometry(result.heatmap_mesh)),
                    out("trajectories", PinValue::CurveList(result.trajectories)),
                    out(
                        "peak_density_p_m2",
                        PinValue::Float(result.peak_density_p_m2),
                    ),
                    out(
                        "evacuation_time_s",
                        PinValue::Float(result.evacuation_time_s),
                    ),
                    out("fruin_los_grade", PinValue::Int(result.fruin_los_grade)),
                ]
    }
    pub(super) fn v9_solid_stadium_vomitory_bowl(&mut self, node: &NodeInstance) -> Vec<(String, PinValue)> {
                let outer_radius = positive_or(self.in_f64(node, "outer_radius"), 48.0);
                let inner_radius = positive_or(self.in_f64(node, "inner_radius"), 24.0);
                let tiers = clamp_usize(self.in_i64(node, "tiers"), 1, 16);
                let vomitories = clamp_usize(self.in_i64(node, "vomitories"), 1, 16);
                let occupants = clamp_usize(self.in_i64(node, "occupants"), 0, 1_000_000);
                let result = generate_stadium_vomitory_bowl(
                    outer_radius,
                    inner_radius,
                    tiers,
                    vomitories,
                    occupants,
                );
                vec![
                    out("geometry", PinValue::Geometry(result.mesh)),
                    out("heatmap", PinValue::Geometry(result.heatmap_mesh)),
                    out("flow_paths", PinValue::CurveList(result.flow_paths)),
                    out(
                        "clearance_time_min",
                        PinValue::Float(result.clearance_time_min),
                    ),
                    out(
                        "peak_density_p_m2",
                        PinValue::Float(result.peak_density_p_m2),
                    ),
                    out("seat_count", PinValue::Int(result.seat_count)),
                ]
    }
}
