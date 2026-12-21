//! Analysis environment command execution.
use super::*;

impl SceneDoc {
    pub(super) fn apply_analysis_environment(&mut self, parsed: Parsed) -> CliResult<String> {
        match parsed.verb.as_str() {
            "solarradiation" | "solar_radiation" => {
                // `SolarRadiation [width] [depth] [cols] [rows] [latitude]`
                // — annual solar radiation over the existing document
                // meshes as obstacles, as a heatmap mesh.
                let width = parsed.num(0, &["width", "w"], 80.0)?;
                let depth = parsed.num(1, &["depth", "d"], 60.0)?;
                let cols = arch_count(&parsed, 2, &["cols", "columns", "count_x"], 12)?.min(256);
                let rows = arch_count(&parsed, 3, &["rows", "count_y"], 10)?.min(256);
                let latitude = parsed.num(4, &["latitude", "lat"], 39.9)?;
                require_positive("SolarRadiation width", width)?;
                require_positive("SolarRadiation depth", depth)?;
                let obstacles = self.meshes.clone();
                let report =
                    compute_solar_radiation_grid(width, depth, cols, rows, latitude, &obstacles);
                let (cols, rows) = (report.cols, report.rows);
                let mean_kwh = report.mean_kwh_m2;
                let max_kwh = report.max_kwh_m2;
                let shaded_ratio = report.shaded_ratio;
                let tris = report.heatmap_mesh.triangle_count();
                self.meshes.push(report.heatmap_mesh);
                Ok(format!(
                    "Created SolarRadiation width={width} depth={depth} cols={cols} rows={rows} latitude={latitude} mean_kwh={mean_kwh:.4} mean_kwh_m2={mean_kwh:.4} max_kwh={max_kwh:.4} max_kwh_m2={max_kwh:.4} shaded_ratio={shaded_ratio:.4} obstacles={} triangles={tris}",
                    obstacles.len()
                ))
            }
            "windcanyon" | "wind_canyon" => {
                // `WindCanyon [width] [depth] [cols] [rows] [wind_speed]
                // [wind_dir_deg] [ribbon_count]` — pedestrian wind over
                // the existing document meshes as obstacles, as a
                // heatmap plus streamline ribbons and curves.
                let width = parsed.num(0, &["width", "w"], 80.0)?;
                let depth = parsed.num(1, &["depth", "d"], 60.0)?;
                let cols = arch_count(&parsed, 2, &["cols", "columns", "count_x"], 12)?.min(256);
                let rows = arch_count(&parsed, 3, &["rows", "count_y"], 10)?.min(256);
                let wind_speed = parsed.num(4, &["wind_speed", "speed"], 4.5)?;
                let wind_dir_deg =
                    parsed.num(5, &["wind_dir_deg", "wind_dir", "direction"], 315.0)?;
                let ribbon_count = arch_count(
                    &parsed,
                    6,
                    &["ribbon_count", "ribbons", "streamline_count"],
                    9,
                )?;
                require_positive("WindCanyon width", width)?;
                require_positive("WindCanyon depth", depth)?;
                if !wind_speed.is_finite() || wind_speed < 0.0 {
                    return Err(format!(
                        "WindCanyon wind_speed must be a non-negative number, got {wind_speed}"
                    ));
                }
                let obstacles = self.meshes.clone();
                let report = compute_wind_canyon(
                    width,
                    depth,
                    cols,
                    rows,
                    wind_speed,
                    wind_dir_deg,
                    &obstacles,
                );
                let (cols, rows) = (report.cols, report.rows);
                let format_stat = |v: Option<f64>| {
                    v.map_or_else(|| "unavailable".to_owned(), |x| format!("{x:.4}"))
                };
                let mean_speed = format_stat(report.mean_speed_ms);
                let venturi_peak = format_stat(report.venturi_peak_ms);
                let comfort_ratio = format_stat(report.comfort_ratio);
                let (eligible, excluded, qualifying) =
                    (report.eligible_cells, report.excluded_cells, report.qualifying_cells);
                let (ribbon_mesh, streamline_curves) = generate_wind_streamlines(
                    width,
                    depth,
                    wind_dir_deg,
                    wind_speed,
                    ribbon_count,
                    &obstacles,
                );
                let streamline_count = streamline_curves.len();
                let heatmap_tris = report.heatmap_mesh.triangle_count();
                let ribbon_tris = ribbon_mesh.triangle_count();
                self.meshes.push(report.heatmap_mesh);
                self.meshes.push(ribbon_mesh);
                self.curves.extend(streamline_curves);
                Ok(format!(
                    "Created WindCanyon width={width} depth={depth} cols={cols} rows={rows} wind_speed={wind_speed} wind_dir_deg={wind_dir_deg} mean_speed={mean_speed} mean_speed_ms={mean_speed} venturi_peak={venturi_peak} venturi_peak_ms={venturi_peak} comfort_ratio={comfort_ratio} eligible_cells={eligible} excluded_cells={excluded} qualifying_cells={qualifying} streamlines={streamline_count} obstacles={} heatmap_triangles={heatmap_tris} ribbon_triangles={ribbon_tris}",
                    obstacles.len()
                ))
            }
            "solarcourtyard" | "solar_courtyard" => {
                // `SolarCourtyard [site_w] [site_d] [target_far]
                // [latitude] [south_step_ratio]`
                let site_w = parsed.num(0, &["site_w", "width", "w"], 100.0)?;
                let site_d = parsed.num(1, &["site_d", "depth", "d"], 80.0)?;
                let target_far = parsed.num(2, &["target_far", "far"], 2.6)?;
                let latitude = parsed.num(3, &["latitude", "lat"], 39.9)?;
                let south_step_ratio =
                    parsed.num(4, &["south_step_ratio", "step_ratio"], 0.45)?;
                require_positive("SolarCourtyard site_w", site_w)?;
                require_positive("SolarCourtyard site_d", site_d)?;
                require_positive("SolarCourtyard target_far", target_far)?;
                let result =
                    generate_solar_courtyard(site_w, site_d, target_far, latitude, south_step_ratio);
                let far = result.achieved_far;
                let sun_hours = result.courtyard_sun_hours;
                let pv_mwh = result.annual_pv_yield_mwh;
                let mean_kwh = result.mean_solar_kwh_m2;
                let mesh_tris = result.mesh.triangle_count();
                let heatmap_tris = result.heatmap_mesh.triangle_count();
                self.meshes.push(result.mesh);
                self.meshes.push(result.heatmap_mesh);
                Ok(format!(
                    "Created SolarCourtyard site_w={site_w} site_d={site_d} target_far={target_far} latitude={latitude} far={far:.4} achieved_far={far:.4} sun_hours={sun_hours:.4} courtyard_sun_hours={sun_hours:.4} pv_mwh={pv_mwh:.4} pv_yield_mwh={pv_mwh:.4} mean_kwh={mean_kwh:.4} triangles={mesh_tris} heatmap_triangles={heatmap_tris}"
                ))
            }
            "egressanalyze" | "egress_analyze" => {
                // `EgressAnalyze [width] [depth] [cols] [rows]
                // [sprinklered=1]` — multi-source Dijkstra fire
                // egress over the existing document meshes as
                // obstacles, emitted as a depthmapX heatmap mesh.
                let width = parsed.num(0, &["width", "w"], 48.0)?;
                let depth = parsed.num(1, &["depth", "d"], 36.0)?;
                let cols = arch_count(&parsed, 2, &["cols", "columns", "count_x"], 16)?;
                let rows = arch_count(&parsed, 3, &["rows", "count_y"], 12)?;
                let sprinklered = if parsed.has_token(&["true", "yes"]) {
                    true
                } else if parsed.has_token(&["false", "no"]) {
                    false
                } else {
                    parsed.num(4, &["sprinklered", "sprinkler"], 1.0)? != 0.0
                };
                require_positive("EgressAnalyze width", width)?;
                require_positive("EgressAnalyze depth", depth)?;
                let obstacles = self.meshes.clone();
                let report =
                    compute_egress_dijkstra(width, depth, cols, rows, &[], &obstacles, sprinklered);
                let (cols, rows) = (report.cols, report.rows);
                let max_travel_m = report.max_travel_m;
                let mean_travel_m = report.mean_travel_m;
                let ibc_compliant = report.ibc_compliant;
                let heatmap_tris = report.heatmap_mesh.triangle_count();
                self.meshes.push(report.heatmap_mesh);
                Ok(format!(
                    "Created EgressAnalyze width={width} depth={depth} cols={cols} rows={rows} sprinklered={} max_travel_m={max_travel_m:.4} mean_travel_m={mean_travel_m:.4} max_allowed_m={:.1} ibc_compliant={} reachable_ratio={:.4} obstacles={} heatmap_triangles={heatmap_tris}",
                    sprinklered as u8,
                    report.max_allowed_m,
                    ibc_compliant,
                    report.reachable_ratio,
                    obstacles.len()
                ))
            }
            "daylightdepth" | "daylight_depth" => {
                // `DaylightDepth [width] [depth] [cols] [rows]
                // [floor_height]` — EN 17037 perimeter daylight
                // depth over the existing document meshes as
                // obstacles, emitted as a viridis heatmap mesh.
                let width = parsed.num(0, &["width", "w"], 48.0)?;
                let depth = parsed.num(1, &["depth", "d"], 36.0)?;
                let cols = arch_count(&parsed, 2, &["cols", "columns", "count_x"], 16)?;
                let rows = arch_count(&parsed, 3, &["rows", "count_y"], 12)?;
                let floor_height = parsed.num(4, &["floor_height", "height"], 4.0)?;
                require_positive("DaylightDepth width", width)?;
                require_positive("DaylightDepth depth", depth)?;
                require_positive("DaylightDepth floor_height", floor_height)?;
                let obstacles = self.meshes.clone();
                let report =
                    compute_daylight_depth(width, depth, cols, rows, floor_height, &obstacles);
                let (cols, rows) = (report.cols, report.rows);
                let mean_depth_m = report.mean_depth_m;
                let daylit_ratio = report.daylit_ratio;
                let heatmap_tris = report.heatmap_mesh.triangle_count();
                self.meshes.push(report.heatmap_mesh);
                Ok(format!(
                    "Created DaylightDepth width={width} depth={depth} cols={cols} rows={rows} floor_height={floor_height} mean_depth_m={mean_depth_m:.4} daylit_ratio={daylit_ratio:.4} daylit_threshold_m={:.4} obstacles={} heatmap_triangles={heatmap_tris}",
                    report.daylit_threshold_m,
                    obstacles.len()
                ))
            }
            "towercoreplan" | "tower_core_plan" | "corefloorplan" => {
                // `TowerCorePlan [width] [depth] [floors]
                // [floor_height] [lease_bays]` — high-rise core &
                // leasing floorplan with egress/daylight
                // certification, emitted as mesh + heatmap +
                // loop corridor curves.
                let width = parsed.num(0, &["width", "w"], 48.0)?;
                let depth = parsed.num(1, &["depth", "d"], 36.0)?;
                let floors = arch_count(&parsed, 2, &["floors", "floor_count", "levels"], 24)?;
                let floor_height = parsed.num(3, &["floor_height", "height"], 4.0)?;
                let lease_bays =
                    arch_count(&parsed, 4, &["lease_bays", "bays"], 8)?;
                require_positive("TowerCorePlan width", width)?;
                require_positive("TowerCorePlan depth", depth)?;
                require_positive("TowerCorePlan floor_height", floor_height)?;
                let result = generate_core_floorplan(width, depth, floors, floor_height, lease_bays);
                let efficiency = result.core_efficiency;
                let max_egress_m = result.max_egress_m;
                let daylit_ratio = result.daylit_ratio;
                let ibc_compliant = result.ibc_compliant;
                let mesh_tris = result.mesh.triangle_count();
                let heatmap_tris = result.heatmap_mesh.triangle_count();
                let corridor_count = result.corridor_curves.len();
                self.meshes.push(result.mesh);
                self.meshes.push(result.heatmap_mesh);
                self.curves.extend(result.corridor_curves);
                Ok(format!(
                    "Created TowerCorePlan width={width} depth={depth} floors={} floor_height={floor_height} lease_bays={lease_bays} efficiency={efficiency:.4} core_efficiency={efficiency:.4} max_egress_m={max_egress_m:.4} daylit_ratio={daylit_ratio:.4} ibc_compliant={} elevators={} stair_separation_m={:.4} corridors={corridor_count} triangles={mesh_tris} heatmap_triangles={heatmap_tris}",
                    result.floors,
                    ibc_compliant,
                    result.elevator_count,
                    result.stair_separation_m
                ))
            }
            "parkinglayout" | "parking_layout" => {
                // `ParkingLayout [width] [depth] [stall_w]
                // [stall_d] [aisle_w]` — automated underground
                // parking layout with ADA bays, column grid and
                // drive-aisle curves.
                let width = parsed.num(0, &["width", "w"], 72.0)?;
                let depth = parsed.num(1, &["depth", "d"], 54.0)?;
                let stall_w = parsed.num(2, &["stall_w", "stall_width"], 2.5)?;
                let stall_d = parsed.num(3, &["stall_d", "stall_depth"], 5.2)?;
                let aisle_w = parsed.num(4, &["aisle_w", "aisle_width", "aisle"], 6.0)?;
                require_positive("ParkingLayout width", width)?;
                require_positive("ParkingLayout depth", depth)?;
                require_positive("ParkingLayout stall_w", stall_w)?;
                require_positive("ParkingLayout stall_d", stall_d)?;
                require_positive("ParkingLayout aisle_w", aisle_w)?;
                let result = generate_parking_layout(width, depth, stall_w, stall_d, aisle_w);
                let stalls = result.stall_count;
                let ada = result.ada_stall_count;
                let area_per_stall = result.area_per_stall_m2;
                let mesh_tris = result.mesh.triangle_count();
                let aisle_count = result.aisle_curves.len();
                self.meshes.push(result.mesh);
                self.curves.extend(result.aisle_curves);
                Ok(format!(
                    "Created ParkingLayout width={width} depth={depth} stall_w={stall_w} stall_d={stall_d} aisle_w={aisle_w} stalls={stalls} stall_count={stalls} ada={ada} ada_stall_count={ada} columns={} area_per_stall={area_per_stall:.4} area_per_stall_m2={area_per_stall:.4} aisles={aisle_count} triangles={mesh_tris}",
                    result.column_count
                ))
            }
            "solaranalysis" | "solar_analysis" | "solar" => {
                // `SolarAnalysis [sun x,y,z]` (also `sun=`/`azimuth=`+`elevation=`)
                // over the last mesh (default box when empty); prints metrics.
                let sun = arch_sun_dir(&parsed)?;
                let source = self
                    .meshes
                    .last()
                    .cloned()
                    .unwrap_or_else(|| make_box(10.0, 10.0, 10.0, Vec3::zero()));
                let values = solar_incidence_analysis(&source, sun);
                let (mean, min_value, max_value) = arch_metrics(&values);
                let lit = values.iter().filter(|v| **v > 0.0).count();
                Ok(format!(
                    "SolarAnalysis triangles={} mean={} min={} max={} lit={} sun=({},{},{})",
                    values.len(),
                    mean,
                    min_value,
                    max_value,
                    lit,
                    sun.x,
                    sun.y,
                    sun.z
                ))
            }
            "shadowstudy" | "shadow_study" => {
                // `ShadowStudy [sun x,y,z] [ground_z]` (also `sun=` and
                // `ground_z=` keys) over all meshes; a 2x2x4 box on
                // z=0..4 is the empty-document fallback.
                let sun = parsed
                    .vec_arg(Some(0), &["sun", "sun_dir", "direction"])?
                    .unwrap_or(Vec3::new(0.5, -0.5, 1.0));
                let ground_z = parsed.num(1, &["ground_z", "ground", "z"], 0.0)?;
                let meshes: Vec<TriMesh> = if self.meshes.is_empty() {
                    vec![make_box(2.0, 2.0, 4.0, Vec3::new(0.0, 0.0, 2.0))]
                } else {
                    self.meshes.clone()
                };
                let result = shadow_cast_polygons(&meshes, sun, ground_z);
                let count = result.curves.len();
                let area = result.total_area;
                self.curves.extend(result.curves);
                Ok(format!(
                    "Created ShadowStudy with {count} footprint curve(s) area={area} ground_z={ground_z} sun=({},{},{})",
                    sun.x, sun.y, sun.z
                ))
            }
            "sunposition" | "sun_position" => {
                // `SunPosition [Lat=.. Month=.. Day=.. Hour=.. North=..]`
                // (positional lat month day hour north also accepted);
                // defaults are Beijing summer-solstice noon.
                let finite_or = |v: f64, fallback: f64| if v.is_finite() { v } else { fallback };
                let latitude =
                    finite_or(parsed.num(0, &["lat", "latitude"], 39.9)?, 39.9);
                let month_raw =
                    finite_or(parsed.num(1, &["month"], 6.0)?, 6.0);
                let month = month_raw.round().clamp(1.0, 12.0) as u32;
                let day_raw = finite_or(parsed.num(2, &["day"], 21.0)?, 21.0);
                let day = day_raw.round().clamp(1.0, 31.0) as u32;
                let hour = finite_or(parsed.num(3, &["hour"], 12.0)?, 12.0);
                let north_angle = finite_or(
                    parsed.num(4, &["north", "north_angle", "northangle"], 0.0)?,
                    0.0,
                );
                let pos =
                    compute_solar_position(latitude, month, day, hour, north_angle);
                Ok(format!(
                    "SunPosition lat={latitude} month={month} day={day} hour={hour} north={north_angle} azimuth={} altitude={} daylight_hours={} sunrise={} sunset={} sun_dir=({},{},{})",
                    pos.azimuth_deg,
                    pos.altitude_deg,
                    pos.daylight_hours,
                    pos.sunrise_hour,
                    pos.sunset_hour,
                    pos.sun_dir.x,
                    pos.sun_dir.y,
                    pos.sun_dir.z
                ))
            }
            "isovist" | "viewshed" => {
                // `Isovist [x,y,z] [max_radius] [rays]` — existing document
                // curves act as obstacles; the visibility polygon is appended.
                let first_is_vec = parsed
                    .pos
                    .get(0)
                    .map(|t| t.contains(',') || t.starts_with('[') || t.starts_with('('))
                    .unwrap_or(false);
                let observer = parsed
                    .vec_arg(Some(0), &["observer", "at", "center", "point"])?
                    .unwrap_or(Vec3::zero());
                let radius_index = if first_is_vec { 1 } else { 0 };
                let max_radius =
                    parsed.num(radius_index, &["max_radius", "radius", "r"], 15.0)?;
                let rays = arch_count(
                    &parsed,
                    radius_index + 1,
                    &["rays", "ray_count"],
                    72,
                )?;
                require_positive("Isovist max_radius", max_radius)?;
                let obstacles = self.curves.clone();
                let obstacle_count = obstacles.len();
                let result =
                    viewshed_isovist_2d(observer, &obstacles, max_radius, rays);
                self.curves.push(result.polygon);
                Ok(format!(
                    "Created Isovist observer=({},{},{}) max_radius={max_radius} rays={rays} obstacles={obstacle_count} area={} perimeter={} compactness={}",
                    observer.x,
                    observer.y,
                    observer.z,
                    result.area,
                    result.perimeter,
                    result.compactness
                ))
            }
            "daylightfactor" | "daylight_factor" | "skyviewfactor" => {
                // `DaylightFactor [x,y,z] [sky_rays]` — evaluates the point
                // (default origin) against existing meshes, or a default
                // canopy slab when the document has no meshes.
                let first_is_vec = parsed
                    .pos
                    .get(0)
                    .map(|t| t.contains(',') || t.starts_with('[') || t.starts_with('('))
                    .unwrap_or(false);
                let point = parsed
                    .vec_arg(Some(0), &["point", "at", "center", "observer"])?
                    .unwrap_or(Vec3::zero());
                let rays_index = if first_is_vec { 1 } else { 0 };
                let sky_rays =
                    arch_count(&parsed, rays_index, &["sky_rays", "rays"], 32)?;
                let (meshes, context_label) = if self.meshes.is_empty() {
                    (
                        vec![make_box(4000.0, 4000.0, 0.5, Vec3::new(0.0, 0.0, 4.0))],
                        "canopy",
                    )
                } else {
                    (self.meshes.clone(), "document")
                };
                let mesh_count = meshes.len();
                let values =
                    daylight_sky_view_factor(&[point], &meshes, sky_rays);
                let average = if values.is_empty() {
                    0.0
                } else {
                    values.iter().sum::<f64>() / values.len() as f64
                };
                let (point_x, point_y, point_z) = (point.x, point.y, point.z);
                Ok(format!(
                    "DaylightFactor point=({point_x},{point_y},{point_z}) sky_rays={sky_rays} context={context_label} meshes={mesh_count} values={values:?} average={average}"
                ))
            }


            _ => unreachable!("internal command route mismatch"),
        }
    }
}
