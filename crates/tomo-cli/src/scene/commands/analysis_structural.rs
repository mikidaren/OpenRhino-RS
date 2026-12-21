//! Analysis structural command execution.
use super::*;

impl SceneDoc {
    pub(super) fn apply_analysis_structural(&mut self, parsed: Parsed) -> CliResult<String> {
        match parsed.verb.as_str() {
            "trussfea" | "truss_fea" => {
                // `TrussFEA [span] [width] [depth] [bays] [load_kn] [material_code]`
                // — 3D Warren-Pratt space truss FEA with conjugate-gradient
                // direct stiffness, emitted as a Turbo utilization heatmap.
                let span = parsed.num(0, &["span"], 24.0)?;
                let width = parsed.num(1, &["width", "w"], 4.0)?;
                let depth = parsed.num(2, &["depth", "d"], 2.4)?;
                let bays = arch_count(&parsed, 3, &["bays"], 8)?.min(24);
                let load_kn = parsed.num(4, &["load_kn", "load"], 120.0)?;
                let material_code = parsed.num(5, &["material_code", "material"], 0.0)?;
                require_positive("TrussFEA span", span)?;
                require_positive("TrussFEA width", width)?;
                require_positive("TrussFEA depth", depth)?;
                require_positive("TrussFEA load_kn", load_kn)?;
                if !material_code.is_finite() || material_code < 0.0 {
                    return Err(format!(
                        "TrussFEA material_code must be a non-negative integer, got {material_code}"
                    ));
                }
                let material_code = material_code as i64;
                let report =
                    compute_truss_fea_3d(span, width, depth, bays, load_kn, material_code);
                let members = report.member_forces_kn.len();
                let max_deflection_mm = report.max_deflection_mm;
                let deflection_ratio = report.deflection_ratio;
                let max_utilization = report.max_utilization;
                let total_mass_kg = report.total_mass_kg;
                let embodied_carbon_kg = report.embodied_carbon_kg;
                let heatmap_tris = report.heatmap_mesh.triangle_count();
                self.meshes.push(report.heatmap_mesh);
                Ok(format!(
                    "Created TrussFEA span={span} width={width} depth={depth} bays={bays} load_kn={load_kn} material_code={material_code} members={members} max_deflection_mm={max_deflection_mm:.4} deflection_ratio={deflection_ratio:.4} max_utilization={max_utilization:.4} total_mass_kg={total_mass_kg:.4} embodied_carbon_kg={embodied_carbon_kg:.4} heatmap_triangles={heatmap_tris}"
                ))
            }
            "funicularvault" | "funicular_vault" => {
                // `FunicularVault [span_x] [span_y] [nx] [ny] [load_kn_m2]
                // [force_density] [oculus_ratio]` — funicular compression
                // vault shell, Turbo heatmap and thrust rib curves.
                let span_x = parsed.num(0, &["span_x"], 28.0)?;
                let span_y = parsed.num(1, &["span_y"], 24.0)?;
                let nx = arch_count(&parsed, 2, &["nx"], 14)?.min(28);
                let ny = arch_count(&parsed, 3, &["ny"], 12)?.min(28);
                let load_kn_m2 = parsed.num(4, &["load_kn_m2", "load"], 6.5)?;
                let force_density = parsed.num(5, &["force_density", "q"], 16.0)?;
                let oculus_ratio = parsed.num(6, &["oculus_ratio", "oculus"], 0.18)?;
                require_positive("FunicularVault span_x", span_x)?;
                require_positive("FunicularVault span_y", span_y)?;
                require_positive("FunicularVault load_kn_m2", load_kn_m2)?;
                require_positive("FunicularVault force_density", force_density)?;
                if !oculus_ratio.is_finite() || !(0.0..=0.35).contains(&oculus_ratio) {
                    return Err(format!(
                        "FunicularVault oculus_ratio must be within 0..=0.35, got {oculus_ratio}"
                    ));
                }
                let result = generate_funicular_vault_shell(
                    span_x,
                    span_y,
                    nx,
                    ny,
                    load_kn_m2,
                    force_density,
                    oculus_ratio,
                );
                let crown_height_m = result.crown_height_m;
                let horizontal_thrust_kn = result.horizontal_thrust_kn;
                let embodied_carbon_kg = result.embodied_carbon_kg;
                let shell_volume_m3 = result.shell_volume_m3;
                let mesh_tris = result.mesh.triangle_count();
                let heatmap_tris = result.heatmap_mesh.triangle_count();
                let rib_count = result.rib_curves.len();
                self.meshes.push(result.mesh);
                self.meshes.push(result.heatmap_mesh);
                self.curves.extend(result.rib_curves);
                Ok(format!(
                    "Created FunicularVault span_x={span_x} span_y={span_y} nx={nx} ny={ny} load_kn_m2={load_kn_m2} force_density={force_density} oculus_ratio={oculus_ratio} crown_height_m={crown_height_m:.4} horizontal_thrust_kn={horizontal_thrust_kn:.4} embodied_carbon_kg={embodied_carbon_kg:.4} shell_volume_m3={shell_volume_m3:.4} ribs={rib_count} triangles={mesh_tris} heatmap_triangles={heatmap_tris}"
                ))
            }
            "timbergridshell" | "timber_gridshell" => {
                // `TimberGridshell [span_x] [span_y] [rise] [grid_u]
                // [grid_v] [section_m]` — glulam diagrid gridshell with a
                // viridis utilization heatmap and lamella curves.
                let span_x = parsed.num(0, &["span_x"], 32.0)?;
                let span_y = parsed.num(1, &["span_y"], 22.0)?;
                let rise = parsed.num(2, &["rise"], 6.5)?;
                let grid_u = arch_count(&parsed, 3, &["grid_u", "u"], 10)?.min(28);
                let grid_v = arch_count(&parsed, 4, &["grid_v", "v"], 8)?.min(28);
                let section_m = parsed.num(5, &["section_m", "section"], 0.24)?;
                require_positive("TimberGridshell span_x", span_x)?;
                require_positive("TimberGridshell span_y", span_y)?;
                require_positive("TimberGridshell rise", rise)?;
                require_positive("TimberGridshell section_m", section_m)?;
                let result = generate_timber_gridshell(
                    span_x, span_y, rise, grid_u, grid_v, section_m,
                );
                let max_deflection_mm = result.max_deflection_mm;
                let timber_volume_m3 = result.timber_volume_m3;
                let embodied_carbon_kg = result.embodied_carbon_kg;
                let mesh_tris = result.mesh.triangle_count();
                let heatmap_tris = result.heatmap_mesh.triangle_count();
                let lamella_count = result.lamella_curves.len();
                self.meshes.push(result.mesh);
                self.meshes.push(result.heatmap_mesh);
                self.curves.extend(result.lamella_curves);
                Ok(format!(
                    "Created TimberGridshell span_x={span_x} span_y={span_y} rise={rise} grid_u={grid_u} grid_v={grid_v} section_m={section_m} max_deflection_mm={max_deflection_mm:.4} timber_volume_m3={timber_volume_m3:.4} embodied_carbon_kg={embodied_carbon_kg:.4} lamellas={lamella_count} triangles={mesh_tris} heatmap_triangles={heatmap_tris}"
                ))
            }
            "topooptcantilever" | "topo_opt_cantilever" => {
                // `TopoOptCantilever [length] [height] [thickness] [nx]
                // [ny] [volume_fraction]` — SIMP topology optimization with
                // a Turbo density heatmap.
                let length = parsed.num(0, &["length", "l"], 18.0)?;
                let height = parsed.num(1, &["height", "h"], 6.0)?;
                let thickness = parsed.num(2, &["thickness", "t"], 1.2)?;
                let nx = arch_count(&parsed, 3, &["nx"], 18)?.clamp(6, 28);
                let ny = arch_count(&parsed, 4, &["ny"], 6)?.clamp(4, 14);
                let volume_fraction =
                    parsed.num(5, &["volume_fraction", "vf", "fraction"], 0.45)?;
                require_positive("TopoOptCantilever length", length)?;
                require_positive("TopoOptCantilever height", height)?;
                require_positive("TopoOptCantilever thickness", thickness)?;
                if !volume_fraction.is_finite() || !(0.20..=0.85).contains(&volume_fraction) {
                    return Err(format!(
                        "TopoOptCantilever volume_fraction must be within 0.20..=0.85, got {volume_fraction}"
                    ));
                }
                let result = generate_topo_opt_cantilever(
                    length,
                    height,
                    thickness,
                    nx,
                    ny,
                    volume_fraction,
                );
                let compliance_ratio = result.compliance_ratio;
                let achieved_volume_fraction = result.achieved_volume_fraction;
                let mass_reduction_pct = result.mass_reduction_pct;
                let mesh_tris = result.mesh.triangle_count();
                let heatmap_tris = result.heatmap_mesh.triangle_count();
                self.meshes.push(result.mesh);
                self.meshes.push(result.heatmap_mesh);
                Ok(format!(
                    "Created TopoOptCantilever length={length} height={height} thickness={thickness} nx={nx} ny={ny} volume_fraction={volume_fraction} compliance_ratio={compliance_ratio:.4} achieved_volume_fraction={achieved_volume_fraction:.4} mass_reduction_pct={mass_reduction_pct:.4} triangles={mesh_tris} heatmap_triangles={heatmap_tris}"
                ))
            }
            "embodiedcarbon" | "embodied_carbon" => {
                // `EmbodiedCarbon [gfa_m2] [floors] [span_m] [system_code]`
                // — EN 15978 A1-A3 structural carbon against RIBA 2030.
                let gfa_m2 = parsed.num(0, &["gfa_m2", "gfa", "area"], 4800.0)?;
                let floors = arch_count(&parsed, 1, &["floors"], 6)?.min(100);
                let span_m = parsed.num(2, &["span_m", "span"], 9.0)?;
                let system_code = parsed.num(3, &["system_code", "system"], 0.0)?;
                require_positive("EmbodiedCarbon gfa_m2", gfa_m2)?;
                require_positive("EmbodiedCarbon span_m", span_m)?;
                if !system_code.is_finite() || !(0.0..=3.0).contains(&system_code) {
                    return Err(format!(
                        "EmbodiedCarbon system_code must be within 0..=3, got {system_code}"
                    ));
                }
                let report =
                    compute_embodied_carbon_lca(gfa_m2, floors, span_m, system_code as i64);
                let carbon_intensity_kg_m2 = report.carbon_intensity_kg_m2;
                let total_co2e_tonnes = report.total_co2e_tonnes;
                let timber_vs_rc_savings_pct = report.timber_vs_rc_savings_pct;
                let riba_2030_compliant = report.riba_2030_compliant;
                let comparison = report
                    .comparison_kg_m2
                    .iter()
                    .map(|value| format!("{value:.1}"))
                    .collect::<Vec<_>>()
                    .join(",");
                Ok(format!(
                    "Created EmbodiedCarbon gfa_m2={gfa_m2} floors={floors} span_m={span_m} system_code={} carbon_intensity_kg_m2={carbon_intensity_kg_m2:.4} total_co2e_tonnes={total_co2e_tonnes:.4} timber_vs_rc_savings_pct={timber_vs_rc_savings_pct:.4} riba_2030_compliant={riba_2030_compliant} comparison_kg_m2=[{comparison}]",
                    system_code as i64
                ))
            }
            "sabinert60" | "sabine_rt60" => {
                // `SabineRT60 [volume_m3] [surface_area_m2] [mean_absorption]
                // [audience_count] [hall_type_code]` — Sabine and Eyring
                // RT60 with six octave bands and the ISO 3382 target.
                let volume_m3 = parsed.num(0, &["volume_m3", "volume"], 15000.0)?;
                let surface_area_m2 = parsed.num(1, &["surface_area_m2", "surface"], 4200.0)?;
                let mean_absorption =
                    parsed.num(2, &["mean_absorption", "absorption", "alpha"], 0.22)?;
                let audience_count =
                    arch_count(&parsed, 3, &["audience_count", "audience"], 1200)?.min(10_000);
                let hall_type_code =
                    parsed.num(4, &["hall_type_code", "hall_type", "hall"], 0.0)?;
                require_positive("SabineRT60 volume_m3", volume_m3)?;
                require_positive("SabineRT60 surface_area_m2", surface_area_m2)?;
                if !mean_absorption.is_finite() || !(0.0..=1.0).contains(&mean_absorption) {
                    return Err(format!(
                        "SabineRT60 mean_absorption must be within 0..=1, got {mean_absorption}"
                    ));
                }
                if !hall_type_code.is_finite() || !(0.0..=2.0).contains(&hall_type_code) {
                    return Err(format!(
                        "SabineRT60 hall_type_code must be within 0..=2, got {hall_type_code}"
                    ));
                }
                let report = compute_sabine_eyring_rt60(
                    volume_m3,
                    surface_area_m2,
                    mean_absorption,
                    audience_count,
                    hall_type_code as i32,
                );
                let bands = report
                    .band_rt60_s
                    .iter()
                    .map(|value| format!("{value:.4}"))
                    .collect::<Vec<_>>()
                    .join(",");
                Ok(format!(
                    "Created SabineRT60 volume_m3={volume_m3} surface_area_m2={surface_area_m2} mean_absorption={mean_absorption} audience_count={audience_count} hall_type_code={} rt60_sabine_s={:.4} rt60_eyring_s={:.4} band_rt60_s=[{bands}] optimal_deviation_s={:.4} iso3382_compliant={:.0}",
                    hall_type_code as i32,
                    report.rt60_sabine_s,
                    report.rt60_eyring_s,
                    report.optimal_deviation_s,
                    report.iso3382_compliant,
                ))
            }
            "auditoriumraytrace" | "auditorium_raytrace" => {
                // `AuditoriumRaytrace [length] [width] [height] [cols]
                // [rows] [canopy_tilt_deg]` — image-source C80 clarity,
                // STI estimate and a Viridis heatmap with reflection rays.
                let length = parsed.num(0, &["length", "l"], 42.0)?;
                let width = parsed.num(1, &["width", "w"], 26.0)?;
                let height = parsed.num(2, &["height", "h"], 16.0)?;
                let cols = arch_count(&parsed, 3, &["cols"], 14)?.clamp(4, 28);
                let rows = arch_count(&parsed, 4, &["rows"], 10)?.clamp(4, 20);
                let canopy_tilt_deg = parsed.num(5, &["canopy_tilt_deg", "tilt"], 12.0)?;
                require_positive("AuditoriumRaytrace length", length)?;
                require_positive("AuditoriumRaytrace width", width)?;
                require_positive("AuditoriumRaytrace height", height)?;
                if !canopy_tilt_deg.is_finite() || !(-35.0..=35.0).contains(&canopy_tilt_deg) {
                    return Err(format!(
                        "AuditoriumRaytrace canopy_tilt_deg must be within -35..=35, got {canopy_tilt_deg}"
                    ));
                }
                let report = compute_auditorium_raytrace(
                    length,
                    width,
                    height,
                    cols,
                    rows,
                    canopy_tilt_deg,
                );
                let receivers = report.clarity_c80_db.len();
                let mean_c80_db = report.mean_c80_db;
                let mean_sti = report.mean_sti;
                let early_energy_ratio = report.early_energy_ratio;
                let heatmap_tris = report.heatmap_mesh.triangle_count();
                let ray_count = report.rays.len();
                self.meshes.push(report.heatmap_mesh);
                self.curves.extend(report.rays);
                Ok(format!(
                    "Created AuditoriumRaytrace length={length} width={width} height={height} cols={cols} rows={rows} canopy_tilt_deg={canopy_tilt_deg} receivers={receivers} mean_c80_db={mean_c80_db:.4} mean_sti={mean_sti:.4} early_energy_ratio={early_energy_ratio:.4} rays={ray_count} heatmap_triangles={heatmap_tris}"
                ))
            }
            "concerthall" | "concert_hall" => {
                // `ConcertHall [length] [width] [height] [rake_deg]
                // [canopy_panels] [canopy_tilt_deg]` — hall shell, seats,
                // C80 heatmap, ray paths and Eyring RT60.
                let length = parsed.num(0, &["length", "l"], 44.0)?;
                let width = parsed.num(1, &["width", "w"], 26.0)?;
                let height = parsed.num(2, &["height", "h"], 16.0)?;
                let rake_deg = parsed.num(3, &["rake_deg", "rake"], 10.0)?;
                let canopy_panels =
                    arch_count(&parsed, 4, &["canopy_panels", "panels"], 7)?.clamp(1, 12);
                let canopy_tilt_deg = parsed.num(5, &["canopy_tilt_deg", "tilt"], 12.0)?;
                require_positive("ConcertHall length", length)?;
                require_positive("ConcertHall width", width)?;
                require_positive("ConcertHall height", height)?;
                if !rake_deg.is_finite() || !(0.0..=30.0).contains(&rake_deg) {
                    return Err(format!(
                        "ConcertHall rake_deg must be within 0..=30, got {rake_deg}"
                    ));
                }
                if !canopy_tilt_deg.is_finite() || !(-35.0..=35.0).contains(&canopy_tilt_deg) {
                    return Err(format!(
                        "ConcertHall canopy_tilt_deg must be within -35..=35, got {canopy_tilt_deg}"
                    ));
                }
                let result = generate_concert_hall_shell(
                    length,
                    width,
                    height,
                    rake_deg,
                    canopy_panels,
                    canopy_tilt_deg,
                );
                let rt60_eyring_s = result.rt60_eyring_s;
                let mean_c80_db = result.mean_c80_db;
                let mean_sti = result.mean_sti;
                let seat_count = result.seat_count;
                let mesh_tris = result.mesh.triangle_count();
                let heatmap_tris = result.heatmap_mesh.triangle_count();
                let ray_count = result.rays.len();
                self.meshes.push(result.mesh);
                self.meshes.push(result.heatmap_mesh);
                self.curves.extend(result.rays);
                Ok(format!(
                    "Created ConcertHall length={length} width={width} height={height} rake_deg={rake_deg} canopy_panels={canopy_panels} canopy_tilt_deg={canopy_tilt_deg} seats={seat_count} rt60_eyring_s={rt60_eyring_s:.4} mean_c80_db={mean_c80_db:.4} mean_sti={mean_sti:.4} rays={ray_count} triangles={mesh_tris} heatmap_triangles={heatmap_tris}"
                ))
            }
            "acousticcanopy" | "acoustic_canopy" => {
                // `AcousticCanopy [span_x] [span_y] [mount_height]
                // [panel_rows] [panel_cols] [target_focus_y]` — suspended
                // reflector panels, coverage heatmap and focus rays.
                let span_x = parsed.num(0, &["span_x"], 22.0)?;
                let span_y = parsed.num(1, &["span_y"], 18.0)?;
                let mount_height = parsed.num(2, &["mount_height", "height", "mount"], 11.5)?;
                let panel_rows = arch_count(&parsed, 3, &["panel_rows", "rows"], 5)?.clamp(1, 8);
                let panel_cols = arch_count(&parsed, 4, &["panel_cols", "cols"], 4)?.clamp(1, 8);
                let target_focus_y =
                    parsed.num(5, &["target_focus_y", "focus_y", "focus"], 26.0)?;
                require_positive("AcousticCanopy span_x", span_x)?;
                require_positive("AcousticCanopy span_y", span_y)?;
                require_positive("AcousticCanopy mount_height", mount_height)?;
                let result = generate_acoustic_canopy_array(
                    span_x,
                    span_y,
                    mount_height,
                    panel_rows,
                    panel_cols,
                    target_focus_y,
                );
                let coverage_uniformity = result.coverage_uniformity;
                let mean_gain_db = result.mean_gain_db;
                let mesh_tris = result.mesh.triangle_count();
                let heatmap_tris = result.heatmap_mesh.triangle_count();
                let ray_count = result.rays.len();
                self.meshes.push(result.mesh);
                self.meshes.push(result.heatmap_mesh);
                self.curves.extend(result.rays);
                Ok(format!(
                    "Created AcousticCanopy span_x={span_x} span_y={span_y} mount_height={mount_height} panel_rows={panel_rows} panel_cols={panel_cols} target_focus_y={target_focus_y} coverage_uniformity={coverage_uniformity:.4} mean_gain_db={mean_gain_db:.4} rays={ray_count} triangles={mesh_tris} heatmap_triangles={heatmap_tris}"
                ))
            }

            _ => unreachable!("internal command route mismatch"),
        }
    }
}
