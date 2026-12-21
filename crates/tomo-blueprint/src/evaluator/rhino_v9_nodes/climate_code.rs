use super::*;
impl<'a> Evaluator<'a> {
    pub(super) fn v9_math_tregenza_sky_dome(&mut self, node: &NodeInstance) -> Vec<(String, PinValue)> {
                let latitude = finite_or(self.in_f64(node, "latitude"), 39.9);
                let albedo = finite_or(self.in_f64(node, "albedo"), 0.2);
                let cloud_cover = finite_or(self.in_f64(node, "cloud_cover"), 0.25);
                let report = tregenza_sky_dome(latitude, albedo, cloud_cover);
                vec![
                    out(
                        "patch_radiation",
                        PinValue::FloatList(
                            report.patches.iter().map(|p| p.annual_kwh_m2).collect(),
                        ),
                    ),
                    out("annual_ghi", PinValue::Float(report.annual_ghi_kwh_m2)),
                    out("direct_fraction", PinValue::Float(report.direct_fraction)),
                ]
    }
    pub(super) fn v9_math_solar_radiation_grid(&mut self, node: &NodeInstance) -> Vec<(String, PinValue)> {
                let width = positive_or(self.in_f64(node, "width"), 80.0);
                let depth = positive_or(self.in_f64(node, "depth"), 60.0);
                let cols = clamp_usize(self.in_i64(node, "cols"), 1, 256);
                let rows = clamp_usize(self.in_i64(node, "rows"), 1, 256);
                let latitude = finite_or(self.in_f64(node, "latitude"), 39.9);
                let obstacles = self.in_geometry_list_v9(node, "obstacles");
                let report =
                    compute_solar_radiation_grid(width, depth, cols, rows, latitude, &obstacles);
                vec![
                    out("radiation_kwh", PinValue::FloatList(report.cell_kwh_m2)),
                    out("mean_kwh", PinValue::Float(report.mean_kwh_m2)),
                    out("max_kwh", PinValue::Float(report.max_kwh_m2)),
                    out("shaded_ratio", PinValue::Float(report.shaded_ratio)),
                    out("heatmap", PinValue::Geometry(report.heatmap_mesh)),
                ]
    }
    pub(super) fn v9_math_wind_canyon(&mut self, node: &NodeInstance) -> Vec<(String, PinValue)> {
                let width = positive_or(self.in_f64(node, "width"), 80.0);
                let depth = positive_or(self.in_f64(node, "depth"), 60.0);
                let cols = clamp_usize(self.in_i64(node, "cols"), 1, 256);
                let rows = clamp_usize(self.in_i64(node, "rows"), 1, 256);
                let wind_speed = finite_or(self.in_f64(node, "wind_speed"), 4.5).max(0.0);
                let wind_dir_deg = finite_or(self.in_f64(node, "wind_dir_deg"), 315.0);
                let obstacles = self.in_geometry_list_v9(node, "obstacles");
                let report = compute_wind_canyon(
                    width,
                    depth,
                    cols,
                    rows,
                    wind_speed,
                    wind_dir_deg,
                    &obstacles,
                );
                // Keep legacy Float pins connectable. These three values are
                // placeholders only when has_exterior is false.
                vec![
                    out("wind_speeds", PinValue::FloatList(report.wind_speeds_ms)),
                    out("mean_speed", PinValue::Float(report.mean_speed_ms.unwrap_or(0.0))),
                    out("venturi_peak", PinValue::Float(report.venturi_peak_ms.unwrap_or(0.0))),
                    out("comfort_ratio", PinValue::Float(report.comfort_ratio.unwrap_or(0.0))),
                    out("heatmap", PinValue::Geometry(report.heatmap_mesh)),
                    out("exterior_mask", PinValue::FloatList(report.exterior_mask.into_iter()
                        .map(|sample| if sample { 1.0 } else { 0.0 }).collect())),
                    out("eligible_cells", PinValue::Int(report.eligible_cells as i64)),
                    out("excluded_cells", PinValue::Int(report.excluded_cells as i64)),
                    out("qualifying_cells", PinValue::Int(report.qualifying_cells as i64)),
                    out("has_exterior", PinValue::Bool(report.eligible_cells != 0)),
                ]
    }
    pub(super) fn v9_math_utci_comfort(&mut self, node: &NodeInstance) -> Vec<(String, PinValue)> {
                let air_temp_c = finite_or(self.in_f64(node, "air_temp_c"), 28.0);
                let rel_humidity = finite_or(self.in_f64(node, "rel_humidity"), 55.0);
                let mut wind_speeds = self.in_float_list_v9(node, "wind_speeds");
                let radiation_kwh = self.in_float_list_v9(node, "radiation_kwh");
                // Chain-friendly padding: a radiation list wired without a
                // wind list evaluates at a mild pedestrian reference wind.
                if wind_speeds.len() < radiation_kwh.len() {
                    let pad = wind_speeds.last().copied().unwrap_or(1.5);
                    wind_speeds.resize(radiation_kwh.len(), pad);
                }
                let report =
                    compute_utci_comfort(air_temp_c, rel_humidity, &wind_speeds, &radiation_kwh);
                vec![
                    out("utci_values", PinValue::FloatList(report.utci_c)),
                    out("mean_utci", PinValue::Float(report.mean_utci_c)),
                    out("comfortable_ratio", PinValue::Float(report.comfortable_ratio)),
                ]
    }
    pub(super) fn v9_solid_solar_courtyard(&mut self, node: &NodeInstance) -> Vec<(String, PinValue)> {
                let site_w = positive_or(self.in_f64(node, "site_w"), 100.0);
                let site_d = positive_or(self.in_f64(node, "site_d"), 80.0);
                let target_far = finite_or(self.in_f64(node, "target_far"), 2.6);
                let latitude = finite_or(self.in_f64(node, "latitude"), 39.9);
                let south_step_ratio = finite_or(self.in_f64(node, "south_step_ratio"), 0.45);
                let result = generate_solar_courtyard(
                    site_w,
                    site_d,
                    target_far,
                    latitude,
                    south_step_ratio,
                );
                vec![
                    out("geometry", PinValue::Geometry(result.mesh)),
                    out("heatmap", PinValue::Geometry(result.heatmap_mesh)),
                    out("achieved_far", PinValue::Float(result.achieved_far)),
                    out("courtyard_sun_hours", PinValue::Float(result.courtyard_sun_hours)),
                    out("pv_yield_mwh", PinValue::Float(result.annual_pv_yield_mwh)),
                ]
    }
    pub(super) fn v9_solid_wind_streamlines(&mut self, node: &NodeInstance) -> Vec<(String, PinValue)> {
                let width = positive_or(self.in_f64(node, "width"), 80.0);
                let depth = positive_or(self.in_f64(node, "depth"), 60.0);
                let wind_dir_deg = finite_or(self.in_f64(node, "wind_dir_deg"), 315.0);
                let wind_speed = finite_or(self.in_f64(node, "wind_speed"), 4.5).max(0.0);
                let ribbon_count = clamp_usize(self.in_i64(node, "ribbon_count"), 3, 24);
                let obstacles = self.in_geometry_list_v9(node, "obstacles");
                let (mesh, curves) = generate_wind_streamlines(
                    width,
                    depth,
                    wind_dir_deg,
                    wind_speed,
                    ribbon_count,
                    &obstacles,
                );
                vec![
                    out("geometry", PinValue::Geometry(mesh)),
                    out("curves", PinValue::CurveList(curves)),
                ]
    }
    pub(super) fn v9_math_egress_dijkstra(&mut self, node: &NodeInstance) -> Vec<(String, PinValue)> {
                let width = positive_or(self.in_f64(node, "width"), 48.0);
                let depth = positive_or(self.in_f64(node, "depth"), 36.0);
                let cols = clamp_usize(self.in_i64(node, "cols"), 1, 256);
                let rows = clamp_usize(self.in_i64(node, "rows"), 1, 256);
                let sprinklered = self.in_bool(node, "sprinklered");
                let obstacles = self.in_geometry_list_v9(node, "obstacles");
                let report =
                    compute_egress_dijkstra(width, depth, cols, rows, &[], &obstacles, sprinklered);
                vec![
                    out("distances_m", PinValue::FloatList(report.travel_distances_m)),
                    out("max_travel_m", PinValue::Float(report.max_travel_m)),
                    out("ibc_compliant", PinValue::Bool(report.ibc_compliant)),
                    out("heatmap", PinValue::Geometry(report.heatmap_mesh)),
                ]
    }
    pub(super) fn v9_math_daylight_depth_check(&mut self, node: &NodeInstance) -> Vec<(String, PinValue)> {
                let width = positive_or(self.in_f64(node, "width"), 48.0);
                let depth = positive_or(self.in_f64(node, "depth"), 36.0);
                let cols = clamp_usize(self.in_i64(node, "cols"), 1, 256);
                let rows = clamp_usize(self.in_i64(node, "rows"), 1, 256);
                let floor_height = finite_or(self.in_f64(node, "floor_height"), 4.0);
                let obstacles = self.in_geometry_list_v9(node, "obstacles");
                let report =
                    compute_daylight_depth(width, depth, cols, rows, floor_height, &obstacles);
                vec![
                    out("depths_m", PinValue::FloatList(report.depths_m)),
                    out("mean_depth_m", PinValue::Float(report.mean_depth_m)),
                    out("daylit_ratio", PinValue::Float(report.daylit_ratio)),
                    out("heatmap", PinValue::Geometry(report.heatmap_mesh)),
                ]
    }
    pub(super) fn v9_solid_core_floorplan(&mut self, node: &NodeInstance) -> Vec<(String, PinValue)> {
                let width = positive_or(self.in_f64(node, "width"), 48.0);
                let depth = positive_or(self.in_f64(node, "depth"), 36.0);
                let floors = clamp_usize(self.in_i64(node, "floors"), 4, 80);
                let floor_height = finite_or(self.in_f64(node, "floor_height"), 4.0);
                let lease_bays = clamp_usize(self.in_i64(node, "lease_bays"), 4, 16);
                let result = generate_core_floorplan(width, depth, floors, floor_height, lease_bays);
                vec![
                    out("geometry", PinValue::Geometry(result.mesh)),
                    out("heatmap", PinValue::Geometry(result.heatmap_mesh)),
                    out("corridors", PinValue::CurveList(result.corridor_curves)),
                    out("core_efficiency", PinValue::Float(result.core_efficiency)),
                    out("max_egress_m", PinValue::Float(result.max_egress_m)),
                    out("daylit_ratio", PinValue::Float(result.daylit_ratio)),
                ]
    }
    pub(super) fn v9_solid_parking_layout(&mut self, node: &NodeInstance) -> Vec<(String, PinValue)> {
                let width = positive_or(self.in_f64(node, "width"), 72.0);
                let depth = positive_or(self.in_f64(node, "depth"), 54.0);
                let stall_w = finite_or(self.in_f64(node, "stall_w"), 2.5);
                let stall_d = finite_or(self.in_f64(node, "stall_d"), 5.2);
                let aisle_w = finite_or(self.in_f64(node, "aisle_w"), 6.0);
                let result = generate_parking_layout(width, depth, stall_w, stall_d, aisle_w);
                vec![
                    out("geometry", PinValue::Geometry(result.mesh)),
                    out("aisles", PinValue::CurveList(result.aisle_curves)),
                    out("stall_count", PinValue::Int(result.stall_count as i64)),
                    out("area_per_stall", PinValue::Float(result.area_per_stall_m2)),
                ]
    }
}
