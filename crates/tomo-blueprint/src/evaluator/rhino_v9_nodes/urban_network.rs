use super::*;
impl<'a> Evaluator<'a> {
    pub(super) fn v9_math_una_reach_gravity(&mut self, node: &NodeInstance) -> Vec<(String, PinValue)> {
                let width = positive_or(self.in_f64(node, "width"), 120.0);
                let depth = positive_or(self.in_f64(node, "depth"), 100.0);
                let nx = clamp_usize(self.in_i64(node, "nx"), 1, 256);
                let ny = clamp_usize(self.in_i64(node, "ny"), 1, 256);
                let radius = positive_or(self.in_f64(node, "radius"), 80.0);
                let beta = finite_or(self.in_f64(node, "beta"), 0.01);
                let diagonals = self.in_bool(node, "diagonals");
                let network = UnaNetwork::from_grid(width, depth, nx, ny, diagonals);
                let reach = una_reach_all(&network, radius);
                let gravity = una_gravity_all(&network, radius, beta);
                let mean_gravity = if gravity.is_empty() {
                    0.0
                } else {
                    finite_or(gravity.iter().sum::<f64>() / gravity.len() as f64, 0.0)
                };
                let max_reach = reach
                    .iter()
                    .copied()
                    .map(|v| finite_or(v, 0.0))
                    .fold(0.0f64, f64::max);
                vec![
                    out("reach", PinValue::FloatList(reach)),
                    out("gravity", PinValue::FloatList(gravity)),
                    out("mean_gravity", PinValue::Float(mean_gravity)),
                    out("max_reach", PinValue::Float(max_reach)),
                ]
    }
    pub(super) fn v9_math_una_betweenness(&mut self, node: &NodeInstance) -> Vec<(String, PinValue)> {
                let width = positive_or(self.in_f64(node, "width"), 120.0);
                let depth = positive_or(self.in_f64(node, "depth"), 100.0);
                let nx = clamp_usize(self.in_i64(node, "nx"), 1, 256);
                let ny = clamp_usize(self.in_i64(node, "ny"), 1, 256);
                let radius = positive_or(self.in_f64(node, "radius"), 100.0);
                let diagonals = self.in_bool(node, "diagonals");
                let network = UnaNetwork::from_grid(width, depth, nx, ny, diagonals);
                let values = una_betweenness_within_radius(&network, radius);
                let peak = values
                    .iter()
                    .copied()
                    .map(|v| finite_or(v, 0.0))
                    .fold(0.0f64, f64::max);
                let curves: Vec<Curve> = network
                    .edges
                    .iter()
                    .filter(|e| e.from < network.nodes.len() && e.to < network.nodes.len())
                    .map(|e| Curve {
                        points: vec![
                            network.nodes[e.from].position,
                            network.nodes[e.to].position,
                        ],
                        closed: false,
                        kind: CurveKind::Polyline,
                    })
                    .collect();
                vec![
                    out("values", PinValue::FloatList(values)),
                    out("peak", PinValue::Float(peak)),
                    out("curves", PinValue::CurveList(curves)),
                ]
    }
    pub(super) fn v9_math_una_closeness_straightness(&mut self, node: &NodeInstance) -> Vec<(String, PinValue)> {
                let width = positive_or(self.in_f64(node, "width"), 120.0);
                let depth = positive_or(self.in_f64(node, "depth"), 100.0);
                let nx = clamp_usize(self.in_i64(node, "nx"), 1, 256);
                let ny = clamp_usize(self.in_i64(node, "ny"), 1, 256);
                let radius = positive_or(self.in_f64(node, "radius"), 120.0);
                let diagonals = self.in_bool(node, "diagonals");
                let network = UnaNetwork::from_grid(width, depth, nx, ny, diagonals);
                let mut closeness = Vec::with_capacity(network.nodes.len());
                let mut straightness = Vec::with_capacity(network.nodes.len());
                for src in 0..network.nodes.len() {
                    let (c, s) =
                        una_closeness_and_straightness(&network, src, radius);
                    closeness.push(finite_or(c, 0.0));
                    straightness.push(finite_or(s, 0.0));
                }
                let mean_straightness = if straightness.is_empty() {
                    0.0
                } else {
                    finite_or(
                        straightness.iter().sum::<f64>() / straightness.len() as f64,
                        0.0,
                    )
                };
                vec![
                    out("closeness", PinValue::FloatList(closeness)),
                    out("straightness", PinValue::FloatList(straightness)),
                    out("mean_straightness", PinValue::Float(mean_straightness)),
                ]
    }
    pub(super) fn v9_math_una_huff_patronage(&mut self, node: &NodeInstance) -> Vec<(String, PinValue)> {
                let width = positive_or(self.in_f64(node, "width"), 120.0);
                let depth = positive_or(self.in_f64(node, "depth"), 100.0);
                let nx = clamp_usize(self.in_i64(node, "nx"), 1, 256);
                let ny = clamp_usize(self.in_i64(node, "ny"), 1, 256);
                let anchor_count = clamp_usize(self.in_i64(node, "anchor_count"), 1, 256);
                let radius = positive_or(self.in_f64(node, "radius"), 120.0);
                let beta = finite_or(self.in_f64(node, "beta"), 0.015);
                let network = UnaNetwork::from_grid(width, depth, nx, ny, true);
                let gravity = una_gravity_all(&network, radius, beta);
                let mut ranked: Vec<usize> = (0..network.nodes.len()).collect();
                ranked.sort_by(|&a, &b| {
                    let ga = gravity.get(a).copied().map(|v| finite_or(v, 0.0)).unwrap_or(0.0);
                    let gb = gravity.get(b).copied().map(|v| finite_or(v, 0.0)).unwrap_or(0.0);
                    gb.partial_cmp(&ga).unwrap_or(std::cmp::Ordering::Equal)
                });
                let anchors: Vec<usize> = ranked
                    .into_iter()
                    .take(anchor_count.min(network.nodes.len()))
                    .collect();
                let anchor_positions: Vec<Vec3> = anchors
                    .iter()
                    .filter_map(|&id| network.nodes.get(id))
                    .map(|n| n.position)
                    .collect();
                let mut patronage = vec![0.0f64; anchors.len()];
                for origin in 0..network.nodes.len() {
                    let visits =
                        una_huff_expected_visits(&network, origin, &anchors, beta);
                    for (i, v) in visits.iter().enumerate() {
                        if let Some(slot) = patronage.get_mut(i) {
                            *slot += finite_or(*v, 0.0);
                        }
                    }
                }
                let patronage: Vec<f64> =
                    patronage.iter().map(|v| finite_or(*v, 0.0)).collect();
                let total_visits = patronage.iter().sum::<f64>();
                vec![
                    out("patronage", PinValue::FloatList(patronage)),
                    out("anchor_positions", PinValue::Vec3List(anchor_positions)),
                    out("total_visits", PinValue::Float(finite_or(total_visits, 0.0))),
                ]
    }
    pub(super) fn v9_solid_commercial_cluster(&mut self, node: &NodeInstance) -> Vec<(String, PinValue)> {
                let site_width = positive_or(self.in_f64(node, "site_width"), 120.0);
                let site_depth = positive_or(self.in_f64(node, "site_depth"), 90.0);
                let nx = clamp_usize(self.in_i64(node, "nx"), 2, 48);
                let ny = clamp_usize(self.in_i64(node, "ny"), 2, 48);
                let anchor_count = clamp_usize(self.in_i64(node, "anchor_count"), 1, 64);
                let target_far = finite_or(self.in_f64(node, "target_far"), 2.2);
                let beta = finite_or(self.in_f64(node, "beta"), 0.012);
                let result = generate_commercial_cluster(
                    site_width,
                    site_depth,
                    nx,
                    ny,
                    anchor_count,
                    target_far,
                    beta,
                );
                let mean_gravity = if result.gravity.is_empty() {
                    0.0
                } else {
                    finite_or(
                        result.gravity.iter().sum::<f64>() / result.gravity.len() as f64,
                        0.0,
                    )
                };
                let peak_betweenness = result
                    .betweenness
                    .iter()
                    .copied()
                    .map(|v| finite_or(v, 0.0))
                    .fold(0.0f64, f64::max);
                let achieved_far = finite_or(result.achieved_far, 0.0);
                let streets = result.street_curves.clone();
                let mut plazas = TriMesh::new("commercial_cluster_plazas");
                for plaza in &result.plazas {
                    let slab = make_box(
                        plaza.width.max(1.0),
                        plaza.depth.max(1.0),
                        0.5,
                        Vec3::new(plaza.center.x, plaza.center.y, 0.25),
                    );
                    plazas = merge_two(plazas, slab);
                }
                vec![
                    out("geometry", PinValue::Geometry(result.mesh)),
                    out("plazas", PinValue::Geometry(plazas)),
                    out("streets", PinValue::CurveList(streets)),
                    out("mean_gravity", PinValue::Float(mean_gravity)),
                    out("peak_betweenness", PinValue::Float(peak_betweenness)),
                    out("achieved_far", PinValue::Float(achieved_far)),
                ]
    }
    pub(super) fn v9_math_vga_analysis(&mut self, node: &NodeInstance) -> Vec<(String, PinValue)> {
                let bounds_min = self.in_vec3(node, "bounds_min");
                let bounds_max = self.in_vec3(node, "bounds_max");
                let cols = clamp_usize(self.in_i64(node, "cols"), 1, 256);
                let rows = clamp_usize(self.in_i64(node, "rows"), 1, 256);
                let obstacles = self.in_curve_list(node, "obstacles");
                let report =
                    compute_vga_analysis(bounds_min, bounds_max, cols, rows, &obstacles);
                let integration: Vec<f64> = report
                    .cells
                    .iter()
                    .map(|c| finite_or(c.integration, 0.0))
                    .collect();
                let connectivity: Vec<f64> =
                    report.cells.iter().map(|c| c.connectivity as f64).collect();
                let mean_depth: Vec<f64> = report
                    .cells
                    .iter()
                    .map(|c| finite_or(c.mean_depth, 0.0))
                    .collect();
                vec![
                    out("integration", PinValue::FloatList(integration)),
                    out("connectivity", PinValue::FloatList(connectivity)),
                    out("mean_depth", PinValue::FloatList(mean_depth)),
                    out(
                        "intelligibility_r2",
                        PinValue::Float(finite_or(report.intelligibility_r2, 0.0)),
                    ),
                    out(
                        "mean_integration",
                        PinValue::Float(finite_or(report.mean_integration, 0.0)),
                    ),
                ]
    }
    pub(super) fn v9_math_axial_analysis(&mut self, node: &NodeInstance) -> Vec<(String, PinValue)> {
                let mut lines = self.in_curve_list(node, "axial_lines");
                if lines.is_empty() {
                    lines = vec![
                        Curve {
                            points: vec![Vec3::new(0.0, 0.0, 0.0), Vec3::new(10.0, 0.0, 0.0)],
                            closed: false,
                            kind: CurveKind::Polyline,
                        },
                        Curve {
                            points: vec![Vec3::new(5.0, -5.0, 0.0), Vec3::new(5.0, 5.0, 0.0)],
                            closed: false,
                            kind: CurveKind::Polyline,
                        },
                    ];
                }
                let report = compute_axial_analysis(&lines);
                let integration: Vec<f64> = report
                    .lines
                    .iter()
                    .map(|l| finite_or(l.integration, 0.0))
                    .collect();
                let connectivity: Vec<f64> =
                    report.lines.iter().map(|l| l.connectivity as f64).collect();
                let choice = axial_choice(&lines);
                vec![
                    out("integration", PinValue::FloatList(integration)),
                    out("choice", PinValue::FloatList(choice)),
                    out("connectivity", PinValue::FloatList(connectivity)),
                    out(
                        "intelligibility_r2",
                        PinValue::Float(finite_or(report.intelligibility_r2, 0.0)),
                    ),
                ]
    }
    pub(super) fn v9_curve_syntax_agents(&mut self, node: &NodeInstance) -> Vec<(String, PinValue)> {
                let bounds_min = self.in_vec3(node, "bounds_min");
                let bounds_max = self.in_vec3(node, "bounds_max");
                let cols = clamp_usize(self.in_i64(node, "cols"), 1, 256);
                let rows = clamp_usize(self.in_i64(node, "rows"), 1, 256);
                let obstacles = self.in_curve_list(node, "obstacles");
                let agent_count = clamp_usize(self.in_i64(node, "agent_count"), 0, 1024);
                let steps = clamp_usize(self.in_i64(node, "steps"), 0, 512);
                let seed = self.in_i64(node, "seed") as u64;
                let report =
                    compute_vga_analysis(bounds_min, bounds_max, cols, rows, &obstacles);
                let curves = simulate_space_syntax_agents(&report, steps, agent_count, seed);
                vec![out("curves", PinValue::CurveList(curves))]
    }
    pub(super) fn v9_solid_commercial_floorplan(&mut self, node: &NodeInstance) -> Vec<(String, PinValue)> {
                let width = positive_or(self.in_f64(node, "width"), 60.0);
                let depth = positive_or(self.in_f64(node, "depth"), 40.0);
                let anchor_count = clamp_usize(self.in_i64(node, "anchor_count"), 0, 32);
                let atrium_ratio = finite_or(self.in_f64(node, "atrium_ratio"), 0.22);
                let target_shops = clamp_usize(self.in_i64(node, "target_shops"), 1, 128);
                let result = generate_commercial_floorplan(
                    width,
                    depth,
                    anchor_count,
                    atrium_ratio,
                    target_shops,
                );
                let shop_count = result.shop_count as i64;
                let mean_integration = finite_or(result.mean_integration, 0.0);
                let intelligibility_r2 = finite_or(result.intelligibility_r2, 0.0);
                let walls = result.wall_curves.clone();
                let corridors = result.corridor_curves.clone();
                let floor = result.floor_mesh.clone();
                vec![
                    out("geometry", PinValue::Geometry(result.mesh)),
                    out("floor", PinValue::Geometry(floor)),
                    out("walls", PinValue::CurveList(walls)),
                    out("corridors", PinValue::CurveList(corridors)),
                    out("shop_count", PinValue::Int(shop_count)),
                    out("mean_integration", PinValue::Float(mean_integration)),
                    out("intelligibility_r2", PinValue::Float(intelligibility_r2)),
                ]
    }
    pub(super) fn v9_solid_heatmap_grid(&mut self, node: &NodeInstance) -> Vec<(String, PinValue)> {
                let bounds_min = self.in_vec3(node, "bounds_min");
                let bounds_max = self.in_vec3(node, "bounds_max");
                let cols = clamp_usize(self.in_i64(node, "cols"), 1, 256);
                let rows = clamp_usize(self.in_i64(node, "rows"), 1, 256);
                let elevation = finite_or(self.in_f64(node, "elevation"), 0.1);
                let height_scale = finite_or(self.in_f64(node, "height_scale"), 2.5);
                let supplied = self.in_float_list_v9(node, "values");
                let cell_count = cols.saturating_mul(rows).max(1);
                let mut values: Vec<f64> = Vec::with_capacity(cell_count);
                for idx in 0..cell_count {
                    let col = idx % cols.max(1);
                    let row = idx / cols.max(1);
                    let v = if supplied.is_empty() {
                        (((col * 7 + row * 13) % 17) as f64) / 16.0
                    } else {
                        finite_or(supplied[idx % supplied.len()], 0.0)
                    };
                    values.push(v);
                }
                let min_val = values.iter().copied().fold(f64::INFINITY, f64::min);
                let max_val = values.iter().copied().fold(f64::NEG_INFINITY, f64::max);
                let min_val = finite_or(min_val, 0.0);
                let max_val = finite_or(max_val, min_val);
                let span_x_raw = finite_or(bounds_max.x - bounds_min.x, 0.0);
                let span_y_raw = finite_or(bounds_max.y - bounds_min.y, 0.0);
                let span_x = if span_x_raw > 0.0 { span_x_raw } else { cols as f64 };
                let span_y = if span_y_raw > 0.0 { span_y_raw } else { rows as f64 };
                let range = max_val - min_val;
                let mut mesh = TriMesh::new("spatial_heatmap");
                let mut ids: Vec<u32> = Vec::with_capacity(cell_count);
                for row in 0..rows {
                    for col in 0..cols {
                        let idx = row * cols + col;
                        let v = values.get(idx).copied().unwrap_or(min_val);
                        let normalized = if range > 0.0 {
                            ((v - min_val) / range).clamp(0.0, 1.0)
                        } else {
                            0.0
                        };
                        let fx = if cols > 1 {
                            col as f64 / (cols - 1) as f64
                        } else {
                            0.0
                        };
                        let fy = if rows > 1 {
                            row as f64 / (rows - 1) as f64
                        } else {
                            0.0
                        };
                        let point = Vec3::new(
                            bounds_min.x + fx * span_x,
                            bounds_min.y + fy * span_y,
                            elevation + normalized * height_scale,
                        );
                        ids.push(mesh.add_vertex(point));
                    }
                }
                for row in 0..rows.saturating_sub(1) {
                    for col in 0..cols.saturating_sub(1) {
                        let a = ids[row * cols + col];
                        let b = ids[row * cols + col + 1];
                        let c = ids[(row + 1) * cols + col];
                        let d = ids[(row + 1) * cols + col + 1];
                        mesh.add_triangle_indices(a, b, c);
                        mesh.add_triangle_indices(b, d, c);
                    }
                }
                if cols == 1 && rows == 1 {
                    mesh.add_triangle_indices(0, 0, 0);
                }
                mesh.compute_flat_normals();
                vec![
                    out("geometry", PinValue::Geometry(mesh)),
                    out("min_val", PinValue::Float(min_val)),
                    out("max_val", PinValue::Float(max_val)),
                ]
    }
}
