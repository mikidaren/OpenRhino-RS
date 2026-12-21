use super::*;
impl<'a> Evaluator<'a> {
    pub(super) fn v9_math_truss_fea_3d(&mut self, node: &NodeInstance) -> Vec<(String, PinValue)> {
                let span = positive_or(self.in_f64(node, "span"), 24.0);
                let width = positive_or(self.in_f64(node, "width"), 4.0);
                let depth = positive_or(self.in_f64(node, "depth"), 2.4);
                let bays = clamp_usize(self.in_i64(node, "bays"), 2, 24);
                let load_kn = positive_or(self.in_f64(node, "load_kn"), 120.0);
                let material_code = self.in_i64(node, "material_code").clamp(0, 2);
                let report =
                    compute_truss_fea_3d(span, width, depth, bays, load_kn, material_code);
                vec![
                    out(
                        "member_forces_kn",
                        PinValue::FloatList(report.member_forces_kn),
                    ),
                    out("max_deflection_mm", PinValue::Float(report.max_deflection_mm)),
                    out("deflection_ratio", PinValue::Float(report.deflection_ratio)),
                    out("max_utilization", PinValue::Float(report.max_utilization)),
                    out("total_mass_kg", PinValue::Float(report.total_mass_kg)),
                    out(
                        "embodied_carbon_kg",
                        PinValue::Float(report.embodied_carbon_kg),
                    ),
                    out("heatmap", PinValue::Geometry(report.heatmap_mesh)),
                ]
    }
    pub(super) fn v9_math_thrust_network_vault(&mut self, node: &NodeInstance) -> Vec<(String, PinValue)> {
                let span_x = positive_or(self.in_f64(node, "span_x"), 24.0);
                let span_y = positive_or(self.in_f64(node, "span_y"), 24.0);
                let nx = clamp_usize(self.in_i64(node, "nx"), 4, 28);
                let ny = clamp_usize(self.in_i64(node, "ny"), 4, 28);
                let load_kn_m2 = positive_or(self.in_f64(node, "load_kn_m2"), 6.0);
                let force_density = positive_or(self.in_f64(node, "force_density"), 18.0);
                let report = compute_thrust_network_vault(
                    span_x,
                    span_y,
                    nx,
                    ny,
                    load_kn_m2,
                    force_density,
                );
                vec![
                    out("heights_m", PinValue::FloatList(report.heights_m)),
                    out("crown_height_m", PinValue::Float(report.crown_height_m)),
                    out(
                        "horizontal_thrust_kn",
                        PinValue::Float(report.horizontal_thrust_kn),
                    ),
                    out(
                        "max_compression_mpa",
                        PinValue::Float(report.max_compression_mpa),
                    ),
                    out("shell_volume_m3", PinValue::Float(report.shell_volume_m3)),
                    out("heatmap", PinValue::Geometry(report.heatmap_mesh)),
                ]
    }
    pub(super) fn v9_math_embodied_carbon_lca(&mut self, node: &NodeInstance) -> Vec<(String, PinValue)> {
                let gfa_m2 = positive_or(self.in_f64(node, "gfa_m2"), 4800.0);
                let floors = clamp_usize(self.in_i64(node, "floors"), 1, 100);
                let span_m = positive_or(self.in_f64(node, "span_m"), 9.0);
                let system_code = self.in_i64(node, "system_code").clamp(0, 3);
                let report = compute_embodied_carbon_lca(gfa_m2, floors, span_m, system_code);
                vec![
                    out(
                        "carbon_intensity_kg_m2",
                        PinValue::Float(report.carbon_intensity_kg_m2),
                    ),
                    out(
                        "total_co2e_tonnes",
                        PinValue::Float(report.total_co2e_tonnes),
                    ),
                    out(
                        "timber_vs_rc_savings_pct",
                        PinValue::Float(report.timber_vs_rc_savings_pct),
                    ),
                    out(
                        "riba_2030_compliant",
                        PinValue::Float(if report.riba_2030_compliant { 1.0 } else { 0.0 }),
                    ),
                    out(
                        "comparison_kg_m2",
                        PinValue::FloatList(report.comparison_kg_m2),
                    ),
                ]
    }
    pub(super) fn v9_solid_funicular_vault_shell(&mut self, node: &NodeInstance) -> Vec<(String, PinValue)> {
                let span_x = positive_or(self.in_f64(node, "span_x"), 28.0);
                let span_y = positive_or(self.in_f64(node, "span_y"), 24.0);
                let nx = clamp_usize(self.in_i64(node, "nx"), 4, 28);
                let ny = clamp_usize(self.in_i64(node, "ny"), 4, 28);
                let load_kn_m2 = positive_or(self.in_f64(node, "load_kn_m2"), 6.5);
                let force_density = positive_or(self.in_f64(node, "force_density"), 16.0);
                let oculus_ratio = finite_or(self.in_f64(node, "oculus_ratio"), 0.18);
                let result = generate_funicular_vault_shell(
                    span_x,
                    span_y,
                    nx,
                    ny,
                    load_kn_m2,
                    force_density,
                    oculus_ratio,
                );
                vec![
                    out("geometry", PinValue::Geometry(result.mesh)),
                    out("heatmap", PinValue::Geometry(result.heatmap_mesh)),
                    out("ribs", PinValue::CurveList(result.rib_curves)),
                    out("crown_height_m", PinValue::Float(result.crown_height_m)),
                    out(
                        "horizontal_thrust_kn",
                        PinValue::Float(result.horizontal_thrust_kn),
                    ),
                    out(
                        "embodied_carbon_kg",
                        PinValue::Float(result.embodied_carbon_kg),
                    ),
                ]
    }
    pub(super) fn v9_solid_timber_gridshell(&mut self, node: &NodeInstance) -> Vec<(String, PinValue)> {
                let span_x = positive_or(self.in_f64(node, "span_x"), 32.0);
                let span_y = positive_or(self.in_f64(node, "span_y"), 22.0);
                let rise = positive_or(self.in_f64(node, "rise"), 6.5);
                let grid_u = clamp_usize(self.in_i64(node, "grid_u"), 3, 28);
                let grid_v = clamp_usize(self.in_i64(node, "grid_v"), 3, 28);
                let section_m = positive_or(self.in_f64(node, "section_m"), 0.24);
                let result =
                    generate_timber_gridshell(span_x, span_y, rise, grid_u, grid_v, section_m);
                vec![
                    out("geometry", PinValue::Geometry(result.mesh)),
                    out("heatmap", PinValue::Geometry(result.heatmap_mesh)),
                    out("lamellas", PinValue::CurveList(result.lamella_curves)),
                    out(
                        "max_deflection_mm",
                        PinValue::Float(result.max_deflection_mm),
                    ),
                    out("timber_volume_m3", PinValue::Float(result.timber_volume_m3)),
                    out(
                        "embodied_carbon_kg",
                        PinValue::Float(result.embodied_carbon_kg),
                    ),
                ]
    }
    pub(super) fn v9_solid_topo_opt_cantilever(&mut self, node: &NodeInstance) -> Vec<(String, PinValue)> {
                let length = positive_or(self.in_f64(node, "length"), 18.0);
                let height = positive_or(self.in_f64(node, "height"), 6.0);
                let thickness = positive_or(self.in_f64(node, "thickness"), 1.2);
                let nx = clamp_usize(self.in_i64(node, "nx"), 6, 28);
                let ny = clamp_usize(self.in_i64(node, "ny"), 4, 14);
                let volume_fraction =
                    positive_or(self.in_f64(node, "volume_fraction"), 0.45);
                let result = generate_topo_opt_cantilever(
                    length,
                    height,
                    thickness,
                    nx,
                    ny,
                    volume_fraction,
                );
                vec![
                    out("geometry", PinValue::Geometry(result.mesh)),
                    out("heatmap", PinValue::Geometry(result.heatmap_mesh)),
                    out("compliance_ratio", PinValue::Float(result.compliance_ratio)),
                    out(
                        "achieved_volume_fraction",
                        PinValue::Float(result.achieved_volume_fraction),
                    ),
                    out("mass_reduction_pct", PinValue::Float(result.mass_reduction_pct)),
                ]
    }
    pub(super) fn v9_math_sabine_eyring_rt60(&mut self, node: &NodeInstance) -> Vec<(String, PinValue)> {
                let volume_m3 = positive_or(self.in_f64(node, "volume_m3"), 15000.0);
                let surface_area_m2 = positive_or(self.in_f64(node, "surface_area_m2"), 4200.0);
                let mean_absorption = finite_or(self.in_f64(node, "mean_absorption"), 0.22);
                let audience_count = clamp_usize(self.in_i64(node, "audience_count"), 0, 10_000);
                let hall_type_code = self.in_i64(node, "hall_type_code").clamp(0, 2) as i32;
                let report = compute_sabine_eyring_rt60(
                    volume_m3,
                    surface_area_m2,
                    mean_absorption,
                    audience_count,
                    hall_type_code,
                );
                vec![
                    out("rt60_sabine_s", PinValue::Float(report.rt60_sabine_s)),
                    out("rt60_eyring_s", PinValue::Float(report.rt60_eyring_s)),
                    out("band_rt60_s", PinValue::FloatList(report.band_rt60_s)),
                    out(
                        "optimal_deviation_s",
                        PinValue::Float(report.optimal_deviation_s),
                    ),
                    out(
                        "iso3382_compliant",
                        PinValue::Float(report.iso3382_compliant),
                    ),
                ]
    }
    pub(super) fn v9_math_auditorium_raytrace(&mut self, node: &NodeInstance) -> Vec<(String, PinValue)> {
                let length = positive_or(self.in_f64(node, "length"), 42.0);
                let width = positive_or(self.in_f64(node, "width"), 26.0);
                let height = positive_or(self.in_f64(node, "height"), 16.0);
                let cols = clamp_usize(self.in_i64(node, "cols"), 4, 28);
                let rows = clamp_usize(self.in_i64(node, "rows"), 4, 20);
                let canopy_tilt_deg = finite_or(self.in_f64(node, "canopy_tilt_deg"), 12.0);
                let report = compute_auditorium_raytrace(
                    length,
                    width,
                    height,
                    cols,
                    rows,
                    canopy_tilt_deg,
                );
                vec![
                    out(
                        "clarity_c80_db",
                        PinValue::FloatList(report.clarity_c80_db),
                    ),
                    out("mean_c80_db", PinValue::Float(report.mean_c80_db)),
                    out("mean_sti", PinValue::Float(report.mean_sti)),
                    out(
                        "early_energy_ratio",
                        PinValue::Float(report.early_energy_ratio),
                    ),
                    out("heatmap", PinValue::Geometry(report.heatmap_mesh)),
                    out("rays", PinValue::CurveList(report.rays)),
                ]
    }
    pub(super) fn v9_solid_concert_hall_shell(&mut self, node: &NodeInstance) -> Vec<(String, PinValue)> {
                let length = positive_or(self.in_f64(node, "length"), 44.0);
                let width = positive_or(self.in_f64(node, "width"), 26.0);
                let height = positive_or(self.in_f64(node, "height"), 16.0);
                let rake_deg = finite_or(self.in_f64(node, "rake_deg"), 10.0);
                let canopy_panels = clamp_usize(self.in_i64(node, "canopy_panels"), 1, 12);
                let canopy_tilt_deg = finite_or(self.in_f64(node, "canopy_tilt_deg"), 12.0);
                let result = generate_concert_hall_shell(
                    length,
                    width,
                    height,
                    rake_deg,
                    canopy_panels,
                    canopy_tilt_deg,
                );
                vec![
                    out("geometry", PinValue::Geometry(result.mesh)),
                    out("heatmap", PinValue::Geometry(result.heatmap_mesh)),
                    out("rays", PinValue::CurveList(result.rays)),
                    out("rt60_eyring_s", PinValue::Float(result.rt60_eyring_s)),
                    out("mean_c80_db", PinValue::Float(result.mean_c80_db)),
                    out("mean_sti", PinValue::Float(result.mean_sti)),
                    out("seat_count", PinValue::Int(result.seat_count)),
                ]
    }
    pub(super) fn v9_solid_acoustic_canopy_array(&mut self, node: &NodeInstance) -> Vec<(String, PinValue)> {
                let span_x = positive_or(self.in_f64(node, "span_x"), 22.0);
                let span_y = positive_or(self.in_f64(node, "span_y"), 18.0);
                let mount_height = positive_or(self.in_f64(node, "mount_height"), 11.5);
                let panel_rows = clamp_usize(self.in_i64(node, "panel_rows"), 1, 8);
                let panel_cols = clamp_usize(self.in_i64(node, "panel_cols"), 1, 8);
                let target_focus_y = finite_or(self.in_f64(node, "target_focus_y"), 26.0);
                let result = generate_acoustic_canopy_array(
                    span_x,
                    span_y,
                    mount_height,
                    panel_rows,
                    panel_cols,
                    target_focus_y,
                );
                vec![
                    out("geometry", PinValue::Geometry(result.mesh)),
                    out("heatmap", PinValue::Geometry(result.heatmap_mesh)),
                    out("rays", PinValue::CurveList(result.rays)),
                    out(
                        "coverage_uniformity",
                        PinValue::Float(result.coverage_uniformity),
                    ),
                    out("mean_gain_db", PinValue::Float(result.mean_gain_db)),
                ]
    }
}
