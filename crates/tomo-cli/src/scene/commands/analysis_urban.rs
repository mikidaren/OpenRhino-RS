//! Analysis urban command execution.
use super::*;

impl SceneDoc {
    pub(super) fn apply_analysis_urban(&mut self, parsed: Parsed) -> CliResult<String> {
        match parsed.verb.as_str() {
            "unaanalyze" | "una_analyze" | "una" => {
                // `UnaAnalyze [width] [depth] [nx] [ny] [radius] [beta]`
                // builds a diagonal pedestrian grid, reports the MIT
                // UNA reach/gravity/betweenness leaders, and pushes the
                // street network curves into the document.
                let width = parsed.num(0, &["width", "w", "site_width"], 200.0)?;
                let depth = parsed.num(1, &["depth", "d", "site_depth"], 200.0)?;
                let nx = arch_count(&parsed, 2, &["nx", "columns", "cols"], 8)?.min(48);
                let ny = arch_count(&parsed, 3, &["ny", "rows"], 8)?.min(48);
                let default_radius = width.hypot(depth);
                let radius = parsed.num(4, &["radius", "r"], default_radius)?;
                let beta = parsed.num(5, &["beta", "decay"], 1.0)?;
                require_positive("UnaAnalyze width", width)?;
                require_positive("UnaAnalyze depth", depth)?;
                if !radius.is_finite() || radius < 0.0 {
                    return Err(format!(
                        "UnaAnalyze radius must be a non-negative number, got {radius}"
                    ));
                }
                if !beta.is_finite() || beta < 0.0 {
                    return Err(format!(
                        "UnaAnalyze beta must be a non-negative number, got {beta}"
                    ));
                }
                let network =
                    UnaNetwork::from_grid(width, depth, nx, ny, true);
                let reach = una_reach_all(&network, radius);
                let gravity = una_gravity_all(&network, radius, beta);
                let betweenness = una_betweenness(&network);
                let best_of = |values: &[f64]| -> usize {
                    values
                        .iter()
                        .enumerate()
                        .max_by(|a, b| a.1.total_cmp(b.1))
                        .map(|(i, _)| i)
                        .unwrap_or(0)
                };
                let reach_node = best_of(&reach);
                let gravity_node = best_of(&gravity);
                let betweenness_node = best_of(&betweenness);
                let (closeness, straightness) =
                    una_closeness_and_straightness(&network, gravity_node, radius);
                let mean_betweenness =
                    betweenness.iter().sum::<f64>() / betweenness.len().max(1) as f64;
                for edge in &network.edges {
                    self.curves.push(Curve::line(
                        network.nodes[edge.from].position,
                        network.nodes[edge.to].position,
                    ));
                }
                Ok(format!(
                    "UnaAnalyze width={width} depth={depth} nx={nx} ny={ny} radius={radius} beta={beta} nodes={} edges={} max_reach_node={reach_node} max_reach={} max_gravity_node={gravity_node} max_gravity={:.4} max_betweenness_node={betweenness_node} max_betweenness={:.4} mean_betweenness={mean_betweenness:.4} closeness={closeness:.4} straightness={straightness:.4}",
                    network.node_count(),
                    network.edge_count(),
                    reach[reach_node],
                    gravity[gravity_node],
                    betweenness[betweenness_node],
                ))
            }
            "commercialcluster" | "commercial_cluster" => {
                // `CommercialCluster [site_w] [site_d] [nx] [ny]
                // [anchors] [target_far] [beta]`
                let site_w = parsed.num(0, &["width", "w", "site_width"], 240.0)?;
                let site_d = parsed.num(1, &["depth", "d", "site_depth"], 240.0)?;
                let nx = arch_count(&parsed, 2, &["nx", "columns", "cols"], 10)?.min(48);
                let ny = arch_count(&parsed, 3, &["ny", "rows"], 10)?.min(48);
                let anchors = arch_count(&parsed, 4, &["anchors", "anchor_count"], 4)?;
                let target_far = parsed.num(5, &["target_far", "far"], 2.5)?;
                let beta = parsed.num(6, &["beta", "decay"], 1.0)?;
                require_positive("CommercialCluster width", site_w)?;
                require_positive("CommercialCluster depth", site_d)?;
                require_positive("CommercialCluster target_far", target_far)?;
                if !beta.is_finite() || beta < 0.0 {
                    return Err(format!(
                        "CommercialCluster beta must be a non-negative number, got {beta}"
                    ));
                }
                let result = generate_commercial_cluster(
                    site_w,
                    site_d,
                    nx,
                    ny,
                    anchors,
                    target_far,
                    beta,
                );
                let buildings = result.buildings.len();
                let anchor_count = result.anchor_count();
                let plazas = result.plazas.len();
                let achieved_far = result.achieved_far;
                let far_target = result.target_far;
                let total_floor_area = result.total_floor_area;
                let tris = result.mesh.triangle_count();
                let street_count = result.street_curves.len();
                self.meshes.push(result.mesh);
                self.curves.extend(result.street_curves);
                Ok(format!(
                    "Created CommercialCluster site={site_w}x{site_d} nx={nx} ny={ny} anchors={anchor_count} plazas={plazas} buildings={buildings} streets={street_count} achieved_far={achieved_far:.4} target_far={far_target:.4} FAR={achieved_far:.4} total_floor_area={total_floor_area:.2} triangles={tris}"
                ))
            }
            "optimizecluster" | "optimize_cluster" => {
                // `OptimizeCluster [site_w] [site_d] [target_far]
                // [candidates] [beta]` — Pareto sweep over
                // CommercialCluster configurations.
                let site_w = parsed.num(0, &["width", "w", "site_width"], 180.0)?;
                let site_d = parsed.num(1, &["depth", "d", "site_depth"], 140.0)?;
                let target_far = parsed.num(2, &["target_far", "far"], 3.0)?;
                let candidates =
                    arch_count(&parsed, 3, &["candidates", "num_candidates", "count"], 8)?
                        .clamp(3, 16);
                let beta = parsed.num(4, &["beta", "decay"], 1.0)?;
                require_positive("OptimizeCluster width", site_w)?;
                require_positive("OptimizeCluster depth", site_d)?;
                require_positive("OptimizeCluster target_far", target_far)?;
                if !beta.is_finite() || beta < 0.0 {
                    return Err(format!(
                        "OptimizeCluster beta must be a non-negative number, got {beta}"
                    ));
                }
                let report = optimize_commercial_cluster_pareto(
                    site_w,
                    site_d,
                    target_far,
                    candidates,
                    beta,
                );
                let candidate_count = report.candidates.len();
                let pareto_count = report.pareto_indices.len();
                let pareto_indices = report.pareto_indices.clone();
                let recommended = report.recommended_index;
                let best_candidate = &report.candidates[recommended];
                let (nx, ny, anchors) = (best_candidate.nx, best_candidate.ny, best_candidate.anchor_count);
                let achieved_far = best_candidate.achieved_far;
                let far_target = best_candidate.target_far;
                let far_accuracy = best_candidate.far_accuracy;
                let mean_gravity = best_candidate.mean_gravity;
                let daylight_svf = best_candidate.mean_daylight_svf;
                let best = report.best_cluster;
                let buildings = best.buildings.len();
                let plazas = best.plazas.len();
                let tris = best.mesh.triangle_count();
                let street_count = best.street_curves.len();
                self.meshes.push(best.mesh);
                self.meshes.push(best.heatmap_mesh);
                self.curves.extend(best.street_curves);
                Ok(format!(
                    "Created OptimizeCluster site={site_w}x{site_d} candidates={candidate_count} pareto={pareto_count} pareto_indices={pareto_indices:?} recommended={recommended} nx={nx} ny={ny} anchors={anchors} buildings={buildings} plazas={plazas} streets={street_count} target_far={far_target:.4} far={achieved:.4} FAR={achieved:.4} far_accuracy={far_accuracy:.4} gravity={mean_gravity:.4} svf={daylight_svf:.4} triangles={tris}",
                    achieved = achieved_far,
                ))
            }
            "spacesyntaxvga" | "space_syntax_vga" | "spacesyntax" | "vga" => {
                // `SpaceSyntaxVGA [width] [depth] [cols] [rows]`
                // analyses the document curves as obstacle walls (an
                // empty rectangle boundary when the document has no
                // curves) and reports depthmapX VGA aggregates.
                let width = parsed.num(0, &["width", "w"], 80.0)?;
                let depth = parsed.num(1, &["depth", "d"], 60.0)?;
                let cols = arch_count(&parsed, 2, &["cols", "columns", "count_x"], 24)?.min(64);
                let rows = arch_count(&parsed, 3, &["rows", "count_y"], 18)?.min(64);
                require_positive("SpaceSyntaxVGA width", width)?;
                require_positive("SpaceSyntaxVGA depth", depth)?;
                let walls: Vec<Curve> = if self.curves.is_empty() {
                    vec![Curve::rectangle(
                        Plane::from_origin_normal(
                            Vec3::new(width * 0.5, depth * 0.5, 0.0),
                            Vec3::unit_z(),
                        ),
                        width,
                        depth,
                    )]
                } else {
                    self.curves.clone()
                };
                let report = compute_vga_analysis(
                    Vec3::new(0.0, 0.0, 0.0),
                    Vec3::new(width, depth, 0.0),
                    cols,
                    rows,
                    &walls,
                );
                Ok(format!(
                    "SpaceSyntaxVGA width={width} depth={depth} cols={} rows={} cells={} free_cells={} obstacles={} mean_connectivity={:.4} mean_depth={:.4} mean_integration={:.4} vga_mean_integration={:.4} max_integration={:.4} mean_clustering={:.4} intelligibility_r2={:.4} vga_intelligibility_r2={:.4}",
                    report.cols,
                    report.rows,
                    report.cell_count,
                    report.free_cell_count,
                    report.obstacle_count,
                    report.mean_connectivity,
                    report.mean_depth,
                    report.mean_integration,
                    report.mean_integration,
                    report.max_integration,
                    report.mean_clustering_coefficient,
                    report.intelligibility_r2,
                    report.intelligibility_r2,
                ))
            }
            "commercialfloorplan" | "commercial_floorplan" => {
                // `CommercialFloorplan [width] [depth] [anchors]
                // [atrium_ratio] [shops]`
                let width = parsed.num(0, &["width", "w"], 100.0)?;
                let depth = parsed.num(1, &["depth", "d"], 70.0)?;
                let anchors = arch_count(&parsed, 2, &["anchors", "anchor_count"], 4)?;
                let atrium_ratio = parsed.num(3, &["atrium_ratio", "atrium"], 0.18)?;
                let shops = arch_count(
                    &parsed,
                    4,
                    &["shops", "shop_count", "target_shop_count"],
                    28,
                )?;
                require_positive("CommercialFloorplan width", width)?;
                require_positive("CommercialFloorplan depth", depth)?;
                if !atrium_ratio.is_finite() || !(0.0..=0.6).contains(&atrium_ratio) {
                    return Err(format!(
                        "CommercialFloorplan atrium_ratio must be between 0 and 0.6, got {atrium_ratio}"
                    ));
                }
                let plan = generate_commercial_floorplan(
                    width,
                    depth,
                    anchors,
                    atrium_ratio,
                    shops,
                );
                let anchor_count = plan.anchor_count;
                let shop_count = plan.shop_count;
                let wall_count = plan.wall_curves.len();
                let walls_tris = plan.walls_mesh.triangle_count();
                let floor_tris = plan.floor_mesh.triangle_count();
                let integration = plan.vga_mean_integration;
                let intelligibility = plan.vga_intelligibility_r2;
                let actual_ratio = plan.actual_atrium_ratio;
                self.meshes.push(plan.walls_mesh);
                self.meshes.push(plan.floor_mesh);
                self.curves.extend(plan.wall_curves);
                Ok(format!(
                    "Created CommercialFloorplan width={width} depth={depth} anchors={anchor_count} shops={shop_count} atrium_ratio={atrium_ratio} actual_atrium_ratio={actual_ratio:.4} vga_mean_integration={integration:.4} mean_integration={integration:.4} vga_intelligibility_r2={intelligibility:.4} intelligibility_r2={intelligibility:.4} wall_curves={wall_count} walls_triangles={walls_tris} floor_triangles={floor_tris}"
                ))
            }
            "walkshedisochrone" | "walkshed_isochrone" => {
                // `WalkshedIsochrone [width] [depth] [cols] [rows]
                // [walk_speed_mps] [transit_stops]` — 15-minute walkshed
                // heatmap, 5/10/15-minute coverage and contours.
                let width = parsed.num(0, &["width", "w"], 600.0)?;
                let depth = parsed.num(1, &["depth", "d"], 480.0)?;
                let cols = arch_count(&parsed, 2, &["cols"], 16)?.clamp(4, 32);
                let rows = arch_count(&parsed, 3, &["rows"], 12)?.clamp(4, 24);
                let walk_speed_mps =
                    parsed.num(4, &["walk_speed_mps", "walk_speed", "speed"], 1.35)?;
                let transit_stops =
                    arch_count(&parsed, 5, &["transit_stops", "stops"], 2)?.clamp(1, 6);
                require_positive("WalkshedIsochrone width", width)?;
                require_positive("WalkshedIsochrone depth", depth)?;
                require_positive("WalkshedIsochrone walk_speed_mps", walk_speed_mps)?;
                let report = compute_isochrone_walkshed(
                    width,
                    depth,
                    cols,
                    rows,
                    walk_speed_mps,
                    transit_stops,
                );
                let pct_within_5min = report.pct_within_5min;
                let pct_within_10min = report.pct_within_10min;
                let pct_within_15min = report.pct_within_15min;
                let mean_walk_min = report.mean_walk_min;
                let walk_cells = report.walk_time_min.len();
                let contour_count = report.contours.len();
                let heatmap_tris = report.heatmap_mesh.triangle_count();
                self.meshes.push(report.heatmap_mesh);
                self.curves.extend(report.contours);
                Ok(format!(
                    "Created WalkshedIsochrone width={width} depth={depth} cols={cols} rows={rows} walk_speed_mps={walk_speed_mps} transit_stops={transit_stops} cells={walk_cells} pct_within_5min={pct_within_5min:.4} pct_within_10min={pct_within_10min:.4} pct_within_15min={pct_within_15min:.4} mean_walk_min={mean_walk_min:.4} contours={contour_count} heatmap_triangles={heatmap_tris}"
                ))
            }
            "landuseentropy" | "land_use_entropy" => {
                // `LandUseEntropy [residential_gfa] [commercial_gfa]
                // [office_gfa] [civic_gfa] [park_area_m2] [site_area_m2]`
                // — Shannon entropy, jobs-housing balance and city15 score.
                let residential_gfa =
                    parsed.num(0, &["residential_gfa", "residential"], 45000.0)?;
                let commercial_gfa =
                    parsed.num(1, &["commercial_gfa", "commercial"], 18000.0)?;
                let office_gfa = parsed.num(2, &["office_gfa", "office"], 24000.0)?;
                let civic_gfa = parsed.num(3, &["civic_gfa", "civic"], 9000.0)?;
                let park_area_m2 = parsed.num(4, &["park_area_m2", "park"], 16000.0)?;
                let site_area_m2 = parsed.num(5, &["site_area_m2", "site_area", "site"], 120000.0)?;
                require_positive("LandUseEntropy site_area_m2", site_area_m2)?;
                for (label, value) in [
                    ("residential_gfa", residential_gfa),
                    ("commercial_gfa", commercial_gfa),
                    ("office_gfa", office_gfa),
                    ("civic_gfa", civic_gfa),
                    ("park_area_m2", park_area_m2),
                ] {
                    if !value.is_finite() || value < 0.0 {
                        return Err(format!(
                            "LandUseEntropy {label} must be a non-negative number, got {value}"
                        ));
                    }
                }
                let report = compute_land_use_entropy(
                    residential_gfa,
                    commercial_gfa,
                    office_gfa,
                    civic_gfa,
                    park_area_m2,
                    site_area_m2,
                );
                Ok(format!(
                    "Created LandUseEntropy residential_gfa={residential_gfa} commercial_gfa={commercial_gfa} office_gfa={office_gfa} civic_gfa={civic_gfa} park_area_m2={park_area_m2} site_area_m2={site_area_m2} shannon_entropy={:.4} jobs_housing_ratio={:.4} net_far={:.4} green_per_capita_m2={:.4} city15_score={:.4}",
                    report.shannon_entropy,
                    report.jobs_housing_ratio,
                    report.net_far,
                    report.green_per_capita_m2,
                    report.city15_score,
                ))
            }
            "todmasterplan" | "tod_masterplan" => {
                // `TodMasterplan [site_w] [site_d] [target_far] [grid_cols]
                // [grid_rows] [park_ratio]` — TOD district masterplan with
                // greenways, walk-time heatmap and city15 scoring.
                let site_w = parsed.num(0, &["site_w", "width", "w"], 360.0)?;
                let site_d = parsed.num(1, &["site_d", "depth", "d"], 280.0)?;
                let target_far = parsed.num(2, &["target_far", "far"], 3.2)?;
                let grid_cols = arch_count(&parsed, 3, &["grid_cols", "cols"], 6)?.clamp(4, 32);
                let grid_rows = arch_count(&parsed, 4, &["grid_rows", "rows"], 4)?.clamp(4, 24);
                let park_ratio = parsed.num(5, &["park_ratio", "park"], 0.22)?;
                require_positive("TodMasterplan site_w", site_w)?;
                require_positive("TodMasterplan site_d", site_d)?;
                require_positive("TodMasterplan target_far", target_far)?;
                if !park_ratio.is_finite() || !(0.0..=0.6).contains(&park_ratio) {
                    return Err(format!(
                        "TodMasterplan park_ratio must be within 0..=0.6, got {park_ratio}"
                    ));
                }
                let result = generate_tod_district_masterplan(
                    site_w,
                    site_d,
                    target_far,
                    grid_cols,
                    grid_rows,
                    park_ratio,
                );
                let achieved_far = result.achieved_far;
                let city15_score = result.city15_score;
                let pct_within_10min = result.pct_within_10min;
                let total_gfa_m2 = result.total_gfa_m2;
                let mesh_tris = result.mesh.triangle_count();
                let heatmap_tris = result.heatmap_mesh.triangle_count();
                let greenway_count = result.greenways.len();
                self.meshes.push(result.mesh);
                self.meshes.push(result.heatmap_mesh);
                self.curves.extend(result.greenways);
                Ok(format!(
                    "Created TodMasterplan site_w={site_w} site_d={site_d} target_far={target_far} grid_cols={grid_cols} grid_rows={grid_rows} park_ratio={park_ratio} achieved_far={achieved_far:.4} city15_score={city15_score:.4} pct_within_10min={pct_within_10min:.4} total_gfa_m2={total_gfa_m2:.4} greenways={greenway_count} triangles={mesh_tris} heatmap_triangles={heatmap_tris}"
                ))
            }
            "transitcorridor" | "transit_corridor" => {
                // `TransitCorridor [corridor_length] [corridor_width]
                // [station_spacing] [max_floors] [street_width]` — linear
                // transit corridor blocks, stations and catchment heatmap.
                let corridor_length =
                    parsed.num(0, &["corridor_length", "length"], 320.0)?;
                let corridor_width = parsed.num(1, &["corridor_width", "width"], 140.0)?;
                let station_spacing =
                    parsed.num(2, &["station_spacing", "spacing"], 160.0)?;
                let max_floors =
                    arch_count(&parsed, 3, &["max_floors", "floors"], 18)?.clamp(1, 40);
                let street_width =
                    parsed.num(4, &["street_width", "street"], 24.0)?;
                require_positive("TransitCorridor corridor_length", corridor_length)?;
                require_positive("TransitCorridor corridor_width", corridor_width)?;
                require_positive("TransitCorridor station_spacing", station_spacing)?;
                require_positive("TransitCorridor street_width", street_width)?;
                let result = generate_transit_corridor_blocks(
                    corridor_length,
                    corridor_width,
                    station_spacing,
                    max_floors,
                    street_width,
                );
                let mean_walk_min = result.mean_walk_min;
                let total_gfa_m2 = result.total_gfa_m2;
                let station_count = result.station_count;
                let mesh_tris = result.mesh.triangle_count();
                let heatmap_tris = result.heatmap_mesh.triangle_count();
                let axis_count = result.corridor_axis.len();
                self.meshes.push(result.mesh);
                self.meshes.push(result.heatmap_mesh);
                self.curves.extend(result.corridor_axis);
                Ok(format!(
                    "Created TransitCorridor corridor_length={corridor_length} corridor_width={corridor_width} station_spacing={station_spacing} max_floors={max_floors} street_width={street_width} station_count={station_count} mean_walk_min={mean_walk_min:.4} total_gfa_m2={total_gfa_m2:.4} corridor_axis={axis_count} triangles={mesh_tris} heatmap_triangles={heatmap_tris}"
                ))
            }

            _ => unreachable!("internal command route mismatch"),
        }
    }
}
