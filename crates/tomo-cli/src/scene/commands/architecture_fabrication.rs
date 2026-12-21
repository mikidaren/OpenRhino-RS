//! Architecture fabrication command execution.
use super::*;

impl SceneDoc {
    pub(super) fn apply_architecture_fabrication(&mut self, parsed: Parsed) -> CliResult<String> {
        match parsed.verb.as_str() {
            "adaptiveshading" | "adaptive_shading" => {
                // `AdaptiveShading [facade_w] [facade_h] [cols] [rows]
                // [sun_alt_deg] [sun_az_deg] [target_lux]` — adaptive
                // louver solar shading, SHGC savings and heatmap.
                let facade_w = parsed.num(0, &["facade_w", "width", "w"], 48.0)?;
                let facade_h = parsed.num(1, &["facade_h", "height", "h"], 36.0)?;
                let cols = arch_count(&parsed, 2, &["cols"], 12)?.clamp(3, 24);
                let rows = arch_count(&parsed, 3, &["rows"], 9)?.clamp(2, 18);
                let sun_alt_deg = parsed.num(4, &["sun_alt_deg", "sun_alt", "altitude"], 42.0)?;
                let sun_az_deg = parsed.num(5, &["sun_az_deg", "sun_az", "azimuth"], 150.0)?;
                let target_lux = parsed.num(6, &["target_lux", "lux"], 500.0)?;
                require_positive("AdaptiveShading facade_w", facade_w)?;
                require_positive("AdaptiveShading facade_h", facade_h)?;
                require_positive("AdaptiveShading sun_alt_deg", sun_alt_deg)?;
                require_positive("AdaptiveShading target_lux", target_lux)?;
                let report = compute_adaptive_shading_solar(
                    facade_w,
                    facade_h,
                    cols,
                    rows,
                    sun_alt_deg,
                    sun_az_deg,
                    target_lux,
                );
                let louver_count = report.louver_angles_deg.len();
                let unshaded_shgc_kw = report.unshaded_shgc_kw;
                let shaded_shgc_kw = report.shaded_shgc_kw;
                let cooling_savings_pct = report.cooling_savings_pct;
                let daylight_autonomy_pct = report.daylight_autonomy_pct;
                let heatmap_tris = report.heatmap_mesh.triangle_count();
                self.meshes.push(report.heatmap_mesh);
                Ok(format!(
                    "Created AdaptiveShading facade_w={facade_w} facade_h={facade_h} cols={cols} rows={rows} sun_alt_deg={sun_alt_deg} sun_az_deg={sun_az_deg} target_lux={target_lux} louvers={louver_count} unshaded_shgc_kw={unshaded_shgc_kw:.4} shaded_shgc_kw={shaded_shgc_kw:.4} cooling_savings_pct={cooling_savings_pct:.4} daylight_autonomy_pct={daylight_autonomy_pct:.4} heatmap_triangles={heatmap_tris}"
                ))
            }
            "robotictoolpath" | "robotic_toolpath" => {
                // `RoboticToolpath [span_m] [bay_count] [beam_depth]
                // [kerf_mm] [feed_rate_mm_s]` — robotic timber CNC
                // finger-joint toolpaths, cut length and cycle time.
                let span_m = parsed.num(0, &["span_m", "span"], 18.0)?;
                let bay_count =
                    arch_count(&parsed, 1, &["bay_count", "bays"], 8)?.clamp(2, 24);
                let beam_depth = parsed.num(2, &["beam_depth", "depth"], 0.32)?;
                let kerf_mm = parsed.num(3, &["kerf_mm", "kerf"], 4.5)?;
                let feed_rate_mm_s =
                    parsed.num(4, &["feed_rate_mm_s", "feed_rate", "feed"], 65.0)?;
                require_positive("RoboticToolpath span_m", span_m)?;
                require_positive("RoboticToolpath beam_depth", beam_depth)?;
                require_positive("RoboticToolpath feed_rate_mm_s", feed_rate_mm_s)?;
                if !kerf_mm.is_finite() || kerf_mm < 0.0 {
                    return Err(format!(
                        "RoboticToolpath kerf_mm must be a non-negative number, got {kerf_mm}"
                    ));
                }
                let report = compute_robotic_timber_toolpath(
                    span_m,
                    bay_count,
                    beam_depth,
                    kerf_mm,
                    feed_rate_mm_s,
                );
                let joint_count = report.joint_count;
                let total_cut_length_m = report.total_cut_length_m;
                let cycle_time_min = report.cycle_time_min;
                let waste_ratio_pct = report.waste_ratio_pct;
                let toolpath_count = report.toolpaths.len();
                self.curves.extend(report.toolpaths);
                Ok(format!(
                    "Created RoboticToolpath span_m={span_m} bay_count={bay_count} beam_depth={beam_depth} kerf_mm={kerf_mm} feed_rate_mm_s={feed_rate_mm_s} joint_count={joint_count} total_cut_length_m={total_cut_length_m:.4} cycle_time_min={cycle_time_min:.4} waste_ratio_pct={waste_ratio_pct:.4} toolpaths={toolpath_count}"
                ))
            }
            "kineticorigamifacade" | "kinetic_origami_facade" => {
                // `KineticOrigamiFacade [facade_w] [facade_h] [cols]
                // [rows] [sun_alt_deg] [sun_az_deg]` — responsive
                // kinetic origami facade, sun rays and heatmap.
                let facade_w = parsed.num(0, &["facade_w", "width", "w"], 42.0)?;
                let facade_h = parsed.num(1, &["facade_h", "height", "h"], 28.0)?;
                let cols = arch_count(&parsed, 2, &["cols"], 10)?.clamp(3, 24);
                let rows = arch_count(&parsed, 3, &["rows"], 7)?.clamp(2, 18);
                let sun_alt_deg = parsed.num(4, &["sun_alt_deg", "sun_alt", "altitude"], 38.0)?;
                let sun_az_deg = parsed.num(5, &["sun_az_deg", "sun_az", "azimuth"], 145.0)?;
                require_positive("KineticOrigamiFacade facade_w", facade_w)?;
                require_positive("KineticOrigamiFacade facade_h", facade_h)?;
                require_positive("KineticOrigamiFacade sun_alt_deg", sun_alt_deg)?;
                let result = generate_kinetic_origami_facade(
                    facade_w,
                    facade_h,
                    cols,
                    rows,
                    sun_alt_deg,
                    sun_az_deg,
                );
                let cooling_savings_pct = result.cooling_savings_pct;
                let mean_aperture_ratio = result.mean_aperture_ratio;
                let panel_count = result.panel_count;
                let mesh_tris = result.mesh.triangle_count();
                let heatmap_tris = result.heatmap_mesh.triangle_count();
                let ray_count = result.sun_rays.len();
                self.meshes.push(result.mesh);
                self.meshes.push(result.heatmap_mesh);
                self.curves.extend(result.sun_rays);
                Ok(format!(
                    "Created KineticOrigamiFacade facade_w={facade_w} facade_h={facade_h} cols={cols} rows={rows} sun_alt_deg={sun_alt_deg} sun_az_deg={sun_az_deg} panel_count={panel_count} cooling_savings_pct={cooling_savings_pct:.4} mean_aperture_ratio={mean_aperture_ratio:.4} sun_rays={ray_count} triangles={mesh_tris} heatmap_triangles={heatmap_tris}"
                ))
            }
            "robotictimberpavilion" | "robotic_timber_pavilion" => {
                // `RoboticTimberPavilion [span_x] [span_y] [rise]
                // [rings] [sectors]` — segmented robotic timber
                // pavilion shell, heatmap and CNC kerf toolpaths.
                let span_x = parsed.num(0, &["span_x", "span", "width"], 22.0)?;
                let span_y = parsed.num(1, &["span_y", "depth"], 16.0)?;
                let rise = parsed.num(2, &["rise", "height"], 5.8)?;
                let rings = arch_count(&parsed, 3, &["rings"], 4)?.clamp(2, 8);
                let sectors = arch_count(&parsed, 4, &["sectors"], 12)?.clamp(6, 24);
                require_positive("RoboticTimberPavilion span_x", span_x)?;
                require_positive("RoboticTimberPavilion span_y", span_y)?;
                require_positive("RoboticTimberPavilion rise", rise)?;
                let result =
                    generate_robotic_timber_pavilion(span_x, span_y, rise, rings, sectors);
                let cassette_count = result.cassette_count;
                let total_cut_length_m = result.total_cut_length_m;
                let timber_volume_m3 = result.timber_volume_m3;
                let mesh_tris = result.mesh.triangle_count();
                let heatmap_tris = result.heatmap_mesh.triangle_count();
                let toolpath_count = result.toolpaths.len();
                self.meshes.push(result.mesh);
                self.meshes.push(result.heatmap_mesh);
                self.curves.extend(result.toolpaths);
                Ok(format!(
                    "Created RoboticTimberPavilion span_x={span_x} span_y={span_y} rise={rise} rings={rings} sectors={sectors} cassette_count={cassette_count} total_cut_length_m={total_cut_length_m:.4} timber_volume_m3={timber_volume_m3:.4} toolpaths={toolpath_count} triangles={mesh_tris} heatmap_triangles={heatmap_tris}"
                ))
            }
            "socialforcecrowd" | "social_force_crowd" => {
                // `SocialForceCrowd [hall_w] [hall_d] [agent_count]
                // [exit_width] [steps]` — Helbing social-force crowd
                // evacuation, Fruin LOS grade, heatmap and trajectories.
                let hall_w = parsed.num(0, &["hall_w", "width", "w"], 40.0)?;
                let hall_d = parsed.num(1, &["hall_d", "depth", "d"], 24.0)?;
                let agent_count =
                    arch_count(&parsed, 2, &["agent_count", "agents"], 60)?.clamp(8, 200);
                let exit_width = parsed.num(3, &["exit_width"], 4.0)?;
                let steps = arch_count(&parsed, 4, &["steps"], 50)?.clamp(10, 120);
                require_positive("SocialForceCrowd hall_w", hall_w)?;
                require_positive("SocialForceCrowd hall_d", hall_d)?;
                require_positive("SocialForceCrowd exit_width", exit_width)?;
                let report =
                    compute_social_force_crowd(hall_w, hall_d, agent_count, exit_width, steps);
                let peak_density_p_m2 = report.peak_density_p_m2;
                let mean_speed_mps = report.mean_speed_mps;
                let evacuation_time_s = report.evacuation_time_s;
                let fruin_los_grade = report.fruin_los_grade;
                let heatmap_tris = report.heatmap_mesh.triangle_count();
                let trajectory_count = report.trajectories.len();
                self.meshes.push(report.heatmap_mesh);
                self.curves.extend(report.trajectories);
                Ok(format!(
                    "Created SocialForceCrowd hall_w={hall_w} hall_d={hall_d} agent_count={agent_count} exit_width={exit_width} steps={steps} peak_density_p_m2={peak_density_p_m2:.4} mean_speed_mps={mean_speed_mps:.4} evacuation_time_s={evacuation_time_s:.4} fruin_los_grade={fruin_los_grade} trajectories={trajectory_count} heatmap_triangles={heatmap_tris}"
                ))
            }
            "fruinlosaudit" | "fruin_los_audit" => {
                // `FruinLosAudit [occupants] [corridor_width_m]
                // [exit_count] [exit_width_m] [concourse_area_m2]` —
                // Fruin LOS & NFPA 130 egress audit.
                let occupants_f =
                    parsed.num(0, &["occupants", "occupant_count", "people"], 1800.0)?;
                let corridor_width_m =
                    parsed.num(1, &["corridor_width_m", "corridor_width", "corridor"], 6.0)?;
                let exit_count =
                    arch_count(&parsed, 2, &["exit_count", "exits"], 4)?.clamp(1, 64);
                let exit_width_m = parsed.num(3, &["exit_width_m", "exit_width"], 2.2)?;
                let concourse_area_m2 =
                    parsed.num(4, &["concourse_area_m2", "concourse_area", "area"], 2400.0)?;
                require_positive("FruinLosAudit occupants", occupants_f)?;
                require_positive("FruinLosAudit corridor_width_m", corridor_width_m)?;
                require_positive("FruinLosAudit exit_width_m", exit_width_m)?;
                require_positive("FruinLosAudit concourse_area_m2", concourse_area_m2)?;
                let occupants = occupants_f as usize;
                let report = compute_fruin_los_audit(
                    occupants,
                    corridor_width_m,
                    exit_count,
                    exit_width_m,
                    concourse_area_m2,
                );
                let density_p_m2 = report.density_p_m2;
                let specific_flow_p_m_min = report.specific_flow_p_m_min;
                let clearance_time_min = report.clearance_time_min;
                let fruin_los_code = report.fruin_los_code;
                let nfpa130_compliant = report.nfpa130_compliant;
                Ok(format!(
                    "Created FruinLosAudit occupants={occupants} corridor_width_m={corridor_width_m} exit_count={exit_count} exit_width_m={exit_width_m} concourse_area_m2={concourse_area_m2} density_p_m2={density_p_m2:.4} specific_flow_p_m_min={specific_flow_p_m_min:.4} clearance_time_min={clearance_time_min:.4} fruin_los_code={fruin_los_code} nfpa130_compliant={nfpa130_compliant:.4}"
                ))
            }
            "transitconcourse" | "transit_concourse" | "transitconcoursehub"
            | "transit_concourse_hub" => {
                // `TransitConcourse [length] [width] [height]
                // [gate_count] [agent_count]` — transit concourse
                // crowd hub, heatmap and trajectories.
                let length = parsed.num(0, &["length", "span_x", "x"], 64.0)?;
                let width = parsed.num(1, &["width", "span_y", "y"], 32.0)?;
                let height = parsed.num(2, &["height", "h"], 12.0)?;
                let gate_count =
                    arch_count(&parsed, 3, &["gate_count", "gates"], 6)?.clamp(1, 12);
                let agent_count =
                    arch_count(&parsed, 4, &["agent_count", "agents"], 72)?.clamp(8, 200);
                require_positive("TransitConcourse length", length)?;
                require_positive("TransitConcourse width", width)?;
                require_positive("TransitConcourse height", height)?;
                let result =
                    generate_transit_concourse_hub(length, width, height, gate_count, agent_count);
                let peak_density_p_m2 = result.peak_density_p_m2;
                let evacuation_time_s = result.evacuation_time_s;
                let fruin_los_grade = result.fruin_los_grade;
                let mesh_tris = result.mesh.triangle_count();
                let heatmap_tris = result.heatmap_mesh.triangle_count();
                let trajectory_count = result.trajectories.len();
                self.meshes.push(result.mesh);
                self.meshes.push(result.heatmap_mesh);
                self.curves.extend(result.trajectories);
                Ok(format!(
                    "Created TransitConcourse length={length} width={width} height={height} gate_count={gate_count} agent_count={agent_count} peak_density_p_m2={peak_density_p_m2:.4} evacuation_time_s={evacuation_time_s:.4} fruin_los_grade={fruin_los_grade} trajectories={trajectory_count} triangles={mesh_tris} heatmap_triangles={heatmap_tris}"
                ))
            }
            "stadiumvomitory" | "stadium_vomitory" | "stadiumvomitorybowl"
            | "stadium_vomitory_bowl" => {
                // `StadiumVomitory [outer_radius] [inner_radius]
                // [tiers] [vomitories] [occupants]` — stadium
                // vomitory egress bowl, heatmap and flow paths.
                let outer_radius =
                    parsed.num(0, &["outer_radius", "outer", "radius"], 48.0)?;
                let inner_radius = parsed.num(1, &["inner_radius", "inner"], 24.0)?;
                let tiers = arch_count(&parsed, 2, &["tiers"], 10)?.clamp(1, 16);
                let vomitories =
                    arch_count(&parsed, 3, &["vomitories", "vomitory_count"], 8)?.clamp(1, 16);
                let occupants_f = parsed.num(4, &["occupants", "occupant_count", "people"], 6000.0)?;
                require_positive("StadiumVomitory outer_radius", outer_radius)?;
                require_positive("StadiumVomitory inner_radius", inner_radius)?;
                require_positive("StadiumVomitory occupants", occupants_f)?;
                let occupants = occupants_f as usize;
                let result = generate_stadium_vomitory_bowl(
                    outer_radius,
                    inner_radius,
                    tiers,
                    vomitories,
                    occupants,
                );
                let clearance_time_min = result.clearance_time_min;
                let peak_density_p_m2 = result.peak_density_p_m2;
                let seat_count = result.seat_count;
                let mesh_tris = result.mesh.triangle_count();
                let heatmap_tris = result.heatmap_mesh.triangle_count();
                let flow_path_count = result.flow_paths.len();
                self.meshes.push(result.mesh);
                self.meshes.push(result.heatmap_mesh);
                self.curves.extend(result.flow_paths);
                Ok(format!(
                    "Created StadiumVomitory outer_radius={outer_radius} inner_radius={inner_radius} tiers={tiers} vomitories={vomitories} occupants={occupants} clearance_time_min={clearance_time_min:.4} peak_density_p_m2={peak_density_p_m2:.4} seat_count={seat_count} flow_paths={flow_path_count} triangles={mesh_tris} heatmap_triangles={heatmap_tris}"
                ))
            }
            "diagrid" => {
                // `Diagrid [rb] [rt] [height] [u] [v] [member] [center]`
                let radius_bottom =
                    parsed.num(0, &["radius_bottom", "bottom_radius", "rb", "radius"], 10.0)?;
                let radius_top =
                    parsed.num(1, &["radius_top", "top_radius", "rt"], 8.0)?;
                let height = parsed.num(2, &["height", "h"], 30.0)?;
                let u = arch_count(
                    &parsed,
                    3,
                    &["u_divisions", "divisions_u", "count_u", "u"],
                    12,
                )?;
                let v = arch_count(
                    &parsed,
                    4,
                    &["v_divisions", "divisions_v", "count_v", "v"],
                    6,
                )?;
                let member =
                    parsed.num(5, &["member_radius", "member", "tube_radius"], 0.25)?;
                let center = parsed.center(6)?;
                require_positive("Diagrid radius_bottom", radius_bottom)?;
                require_positive("Diagrid radius_top", radius_top)?;
                require_positive("Diagrid height", height)?;
                if !member.is_finite() || member < 0.0 {
                    return Err(format!(
                        "Diagrid member_radius must be a non-negative number, got {member}"
                    ));
                }
                let mut mesh =
                    diagrid_frame_mesh(radius_bottom, radius_top, height, u, v, member);
                if center != Vec3::zero() {
                    mesh.translate(center);
                }
                let tris = mesh.triangle_count();
                self.meshes.push(mesh);
                Ok(format!(
                    "Created Diagrid frame {u} x {v} rb={radius_bottom} rt={radius_top} h={height} with {tris} triangle(s)"
                ))
            }
            "waffle" => {
                // `Waffle [nx] [ny] [thickness]` ribs inside the last mesh
                // (a default 10x10x10 box when the document is empty).
                let nx = arch_count(&parsed, 0, &["nx", "cells_x", "divisions_x", "cols"], 4)?;
                let ny = arch_count(&parsed, 1, &["ny", "cells_y", "divisions_y", "rows"], 4)?;
                let thickness = parsed.num(2, &["thickness", "t"], 0.2)?;
                if !thickness.is_finite() || thickness < 0.0 {
                    return Err(format!(
                        "Waffle thickness must be a non-negative number, got {thickness}"
                    ));
                }
                let source = self
                    .meshes
                    .last()
                    .cloned()
                    .unwrap_or_else(|| make_box(10.0, 10.0, 10.0, Vec3::zero()));
                let mesh = waffle_ribs_from_mesh(&source, nx.min(256), ny.min(256), thickness);
                let tris = mesh.triangle_count();
                self.meshes.push(mesh);
                Ok(format!(
                    "Created Waffle ribs {nx} x {ny} thickness={thickness} with {tris} triangle(s)"
                ))
            }
            "geodesicdome" | "geodesic_dome" => {
                // `GeodesicDome [radius] [frequency] [center]`
                let radius = parsed.num(0, &["radius", "r"], 10.0)?;
                let frequency =
                    arch_count(&parsed, 1, &["frequency", "freq", "detail"], 3)?;
                let center = parsed.center(2)?;
                require_positive("GeodesicDome radius", radius)?;
                let mesh = geodesic_dome_mesh(center, radius, frequency);
                let tris = mesh.triangle_count();
                self.meshes.push(mesh);
                Ok(format!(
                    "Created GeodesicDome r={radius} frequency={frequency} with {tris} triangle(s)"
                ))
            }
            "hexgrid" | "hex_grid" => {
                // `HexGrid [cols] [rows] [radius] [origin]`
                let cols = arch_count(&parsed, 0, &["cols", "columns", "count_x"], 4)?;
                let rows = arch_count(&parsed, 1, &["rows", "count_y"], 3)?;
                let radius = parsed.num(2, &["radius", "r"], 1.0)?;
                let origin = parsed.center(3)?;
                require_positive("HexGrid radius", radius)?;
                let curves =
                    hex_grid_curves(origin, cols.min(256), rows.min(256), radius);
                let count = curves.len();
                self.curves.extend(curves);
                Ok(format!(
                    "Created HexGrid with {count} hexagon(s) {cols} x {rows} r={radius}"
                ))
            }
            "spiralstair" | "spiral_stair" => {
                // `SpiralStair [inner] [outer] [height] [turns] [steps] [center]`
                let inner = parsed.num(
                    0,
                    &["inner_radius", "inner", "r_inner", "inner_r"],
                    1.0,
                )?;
                let outer = parsed.num(
                    1,
                    &["outer_radius", "outer", "r_outer", "outer_r"],
                    4.0,
                )?;
                let height = parsed.num(2, &["height", "h"], 3.0)?;
                let turns = parsed.num(3, &["turns", "revolutions", "turn"], 1.0)?;
                let steps =
                    arch_count(&parsed, 4, &["steps", "step_count", "count"], 16)?;
                let center = parsed.center(5)?;
                if !inner.is_finite() || inner < 0.0 {
                    return Err(format!(
                        "SpiralStair inner radius must be a non-negative number, got {inner}"
                    ));
                }
                if !outer.is_finite() || outer <= inner {
                    return Err(format!(
                        "SpiralStair outer radius must exceed inner radius {inner}, got {outer}"
                    ));
                }
                if !height.is_finite() || height == 0.0 {
                    return Err(format!(
                        "SpiralStair height must be a non-zero number, got {height}"
                    ));
                }
                if !turns.is_finite() {
                    return Err(format!(
                        "SpiralStair turns must be a finite number, got {turns}"
                    ));
                }
                let mesh = spiral_stair_mesh(center, inner, outer, height, turns, steps);
                let tris = mesh.triangle_count();
                self.meshes.push(mesh);
                Ok(format!(
                    "Created SpiralStair inner={inner} outer={outer} h={height} turns={turns} steps={steps} with {tris} triangle(s)"
                ))
            }
            "nest2d" | "nest_2d" | "nest" => {
                // `Nest2D [sheet_width sheet_height margin]` nests the
                // closed-curve outlines (or, failing those, each mesh's
                // XY hull; a default 10x10 part on an empty document)
                // onto one sheet and reports the exact utilization.
                let sheet_width = parsed.num(0, &["sheet_width", "width", "w"], 100.0)?;
                let sheet_height =
                    parsed.num(1, &["sheet_height", "height", "h", "depth", "d"], 100.0)?;
                let margin = parsed.num(2, &["margin", "m"], 0.0)?;
                require_positive("Nest2D sheet_width", sheet_width)?;
                require_positive("Nest2D sheet_height", sheet_height)?;
                if !margin.is_finite() || margin < 0.0 {
                    return Err(format!(
                        "Nest2D margin must be a non-negative number, got {margin}"
                    ));
                }
                if 2.0 * margin >= sheet_width.min(sheet_height) {
                    return Err("Nest2D margin leaves no usable sheet area".to_string());
                }
                let polygons = fab_nest_polygons(self);
                let total = polygons.len();
                let result =
                    nest_2d_polygons_sheet(&polygons, sheet_width, sheet_height, margin);
                Ok(format!(
                    "Nest2D placed {}/{} utilization={} usable_utilization={} unplaced={} sheet={}x{} margin={}",
                    result.placed_count,
                    total,
                    result.utilization,
                    result.usable_utilization,
                    result.unplaced_count,
                    sheet_width,
                    sheet_height,
                    margin
                ))
            }
            "codestairrun" | "code_stair_run" | "codestair" => {
                // `CodeStairRun [width] [rise] [tread] [steps] [landing_depth]`
                let width = parsed.num(0, &["width", "w"], 1.2)?;
                let rise = parsed.num(1, &["rise", "r"], 0.17)?;
                let tread = parsed.num(2, &["tread", "t"], 0.29)?;
                let steps =
                    arch_count(&parsed, 3, &["steps", "step_count", "count"], 12)?;
                let landing_depth =
                    parsed.num(4, &["landing_depth", "landing"], 1.5)?;
                require_positive("CodeStairRun width", width)?;
                require_positive("CodeStairRun rise", rise)?;
                require_positive("CodeStairRun tread", tread)?;
                if !landing_depth.is_finite() || landing_depth < 0.0 {
                    return Err(format!(
                        "CodeStairRun landing_depth must be a non-negative number, got {landing_depth}"
                    ));
                }
                let result =
                    code_stair_run_mesh(width, rise, tread, steps, landing_depth);
                let tris = result.mesh.triangle_count();
                self.meshes.push(result.mesh);
                Ok(format!(
                    "Created CodeStairRun width={width} rise={rise} tread={tread} steps={steps} landing={landing_depth} blondel={} compliant={} total_rise={} total_run={} with {tris} triangle(s)",
                    result.blondel, result.compliant, result.total_rise, result.total_run
                ))
            }
            "spaceframe" | "space_frame" => {
                // `SpaceFrame [width] [depth] [depth_z] [nx] [ny] [member_radius]`
                let width = parsed.num(0, &["width", "w"], 16.0)?;
                let depth = parsed.num(1, &["depth", "d"], 12.0)?;
                let depth_z = parsed.num(2, &["depth_z", "height"], 1.8)?;
                let nx = arch_count(&parsed, 3, &["nx"], 6)?;
                let ny = arch_count(&parsed, 4, &["ny"], 4)?;
                let member_radius =
                    parsed.num(5, &["member_radius", "radius", "r"], 0.1)?;
                require_positive("SpaceFrame width", width)?;
                require_positive("SpaceFrame depth", depth)?;
                require_positive("SpaceFrame depth_z", depth_z)?;
                require_positive("SpaceFrame member_radius", member_radius)?;
                let mesh =
                    space_frame_truss_mesh(width, depth, depth_z, nx, ny, member_radius);
                let tris = mesh.triangle_count();
                self.meshes.push(mesh);
                Ok(format!(
                    "Created SpaceFrame width={width} depth={depth} depth_z={depth_z} nx={nx} ny={ny} member_radius={member_radius} with {tris} triangle(s)"
                ))
            }

            _ => unreachable!("internal command route mismatch"),
        }
    }
}
