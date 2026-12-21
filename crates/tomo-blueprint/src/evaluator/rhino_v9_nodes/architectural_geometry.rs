use super::*;
impl<'a> Evaluator<'a> {
    pub(super) fn v9_curve_voronoi_2d(&mut self, node: &NodeInstance) -> Vec<(String, PinValue)> {
                let mut points = self.in_vec3_list_v9(node, "points");
                if points.is_empty() {
                    points = fallback_sites();
                }
                let sites: Vec<[f64; 2]> = points.iter().map(|p| [p.x, p.y]).collect();
                let bounds_min = self.in_vec3(node, "bounds_min");
                let bounds_max = self.in_vec3(node, "bounds_max");
                let cells = voronoi_cells_2d(
                    &sites,
                    [bounds_min.x, bounds_min.y],
                    [bounds_max.x, bounds_max.y],
                );
                vec![out("curves", PinValue::CurveList(cells))]
    }
    pub(super) fn v9_solid_delaunay_mesh(&mut self, node: &NodeInstance) -> Vec<(String, PinValue)> {
                let mut points = self.in_vec3_list_v9(node, "points");
                if points.is_empty() {
                    points = fallback_grid_points();
                }
                let mesh = delaunay_triangulation_2d(&points);
                vec![out("geometry", PinValue::Geometry(mesh))]
    }
    pub(super) fn v9_solid_convex_hull_3d(&mut self, node: &NodeInstance) -> Vec<(String, PinValue)> {
                let mut points = self.in_vec3_list_v9(node, "points");
                if points.is_empty() {
                    points = fallback_cube_points();
                }
                let mesh = convex_hull_3d(&points);
                vec![out("geometry", PinValue::Geometry(mesh))]
    }
    pub(super) fn v9_solid_diagrid_frame(&mut self, node: &NodeInstance) -> Vec<(String, PinValue)> {
                let radius_bottom = finite_or(self.in_f64(node, "radius_bottom"), 8.0).abs();
                let radius_top = finite_or(self.in_f64(node, "radius_top"), 5.0).abs();
                let height = finite_or(self.in_f64(node, "height"), 20.0).abs();
                let u_divisions = clamp_usize(self.in_i64(node, "u_divisions"), 3, 128);
                let v_divisions = clamp_usize(self.in_i64(node, "v_divisions"), 1, 128);
                let member_radius = positive_or(self.in_f64(node, "member_radius"), 0.18);
                let mesh = diagrid_frame_mesh(
                    radius_bottom,
                    radius_top,
                    height,
                    u_divisions,
                    v_divisions,
                    member_radius,
                );
                vec![out("geometry", PinValue::Geometry(mesh))]
    }
    pub(super) fn v9_solid_waffle_ribs(&mut self, node: &NodeInstance) -> Vec<(String, PinValue)> {
                let mesh = self.in_geometry_or(node, "geometry", fallback_box());
                let nx = clamp_usize(self.in_i64(node, "nx"), 0, 128);
                let ny = clamp_usize(self.in_i64(node, "ny"), 0, 128);
                let thickness = positive_or(self.in_f64(node, "thickness"), 0.18);
                let ribs = waffle_ribs_from_mesh(&mesh, nx, ny, thickness);
                vec![out("geometry", PinValue::Geometry(ribs))]
    }
    pub(super) fn v9_math_attractor_field(&mut self, node: &NodeInstance) -> Vec<(String, PinValue)> {
                let mut points = self.in_vec3_list_v9(node, "points");
                if points.is_empty() {
                    points = vec![
                        Vec3::zero(),
                        Vec3::new(3.0, 0.0, 0.0),
                        Vec3::new(6.0, 0.0, 0.0),
                    ];
                }
                let mut attractors = self.in_vec3_list_v9(node, "attractors");
                if attractors.is_empty() {
                    attractors = vec![Vec3::zero()];
                }
                let radius = finite_or(self.in_f64(node, "radius"), 6.0);
                let min_val = finite_or(self.in_f64(node, "min_val"), 0.0);
                let max_val = finite_or(self.in_f64(node, "max_val"), 1.0);
                let values = attractor_field_weights(&points, &attractors, radius, min_val, max_val);
                vec![out("values", PinValue::FloatList(values))]
    }
    pub(super) fn v9_solid_geodesic_dome(&mut self, node: &NodeInstance) -> Vec<(String, PinValue)> {
                let center = self.in_vec3(node, "center");
                let radius = positive_or(self.in_f64(node, "radius"), 5.0);
                let frequency = clamp_usize(self.in_i64(node, "frequency"), 1, 32);
                let mesh = geodesic_dome_mesh(center, radius, frequency);
                vec![out("geometry", PinValue::Geometry(mesh))]
    }
    pub(super) fn v9_curve_hex_grid(&mut self, node: &NodeInstance) -> Vec<(String, PinValue)> {
                let origin = self.in_vec3(node, "origin");
                let cols = clamp_usize(self.in_i64(node, "cols"), 0, 256);
                let rows = clamp_usize(self.in_i64(node, "rows"), 0, 256);
                let radius = positive_or(self.in_f64(node, "radius"), 1.0);
                let curves = hex_grid_curves(origin, cols, rows, radius);
                vec![out("curves", PinValue::CurveList(curves))]
    }
    pub(super) fn v9_solid_spiral_stair(&mut self, node: &NodeInstance) -> Vec<(String, PinValue)> {
                let center = self.in_vec3(node, "center");
                let inner = finite_or(self.in_f64(node, "inner_radius"), 1.5).abs();
                let outer = finite_or(self.in_f64(node, "outer_radius"), 4.0).abs();
                let height = finite_or(self.in_f64(node, "height"), 6.0);
                let turns = finite_or(self.in_f64(node, "turns"), 1.5);
                let steps = clamp_usize(self.in_i64(node, "steps"), 1, 4096);
                let mesh = spiral_stair_mesh(center, inner, outer, height, turns, steps);
                vec![out("geometry", PinValue::Geometry(mesh))]
    }
    pub(super) fn v9_solid_voxel_massing(&mut self, node: &NodeInstance) -> Vec<(String, PinValue)> {
                let mesh = self.in_geometry_or(node, "geometry", fallback_box());
                let voxel_size = positive_or(self.in_f64(node, "voxel_size"), 0.5);
                let remeshed = mesh_voxel_remesh(&mesh, voxel_size);
                vec![out("geometry", PinValue::Geometry(remeshed))]
    }
    pub(super) fn v9_math_solar_incidence(&mut self, node: &NodeInstance) -> Vec<(String, PinValue)> {
                let mesh = self.in_geometry_or(node, "geometry", fallback_box());
                let mut sun_dir = self.in_vec3(node, "sun_dir");
                if sun_dir.length() < 1e-12 {
                    sun_dir = Vec3::new(0.5, 0.5, 1.0);
                }
                let values = solar_incidence_analysis(&mesh, sun_dir);
                vec![out("values", PinValue::FloatList(values))]
    }
    pub(super) fn v9_curve_mesh_short_path(&mut self, node: &NodeInstance) -> Vec<(String, PinValue)> {
                let mesh = self.in_geometry_or(node, "geometry", fallback_box());
                let start = clamp_usize(self.in_i64(node, "start_vertex"), 0, usize::MAX);
                let end = clamp_usize(self.in_i64(node, "end_vertex"), 0, usize::MAX);
                let curve = shortest_path_on_mesh(&mesh, start, end);
                vec![out("curve", PinValue::Curve(curve))]
    }
    pub(super) fn v9_curve_isolines_2d(&mut self, node: &NodeInstance) -> Vec<(String, PinValue)> {
                let cols = clamp_usize(self.in_i64(node, "cols"), 2, 256);
                let rows = clamp_usize(self.in_i64(node, "rows"), 2, 256);
                let mut values = self.in_float_list_v9(node, "values");
                if values.is_empty() {
                    // Canonical radial bump field over the grid.
                    values = Vec::with_capacity(cols * rows);
                    for r in 0..rows {
                        for c in 0..cols {
                            let dx = c as f64 - (cols - 1) as f64 * 0.5;
                            let dy = r as f64 - (rows - 1) as f64 * 0.5;
                            let sigma = (cols.min(rows) as f64 * 0.3).max(1.0);
                            values.push((-((dx * dx + dy * dy) / (2.0 * sigma * sigma))).exp());
                        }
                    }
                }
                let bounds_min = self.in_vec3(node, "bounds_min");
                let bounds_max = self.in_vec3(node, "bounds_max");
                let level = finite_or(self.in_f64(node, "level"), 0.5);
                let curves = marching_squares_isolines(
                    &values,
                    cols,
                    rows,
                    [bounds_min.x, bounds_min.y],
                    [bounds_max.x, bounds_max.y],
                    level,
                );
                vec![out("curves", PinValue::CurveList(curves))]
    }
    pub(super) fn v9_curve_boolean_2d(&mut self, node: &NodeInstance) -> Vec<(String, PinValue)> {
                let mut curve_a = self.in_curve(node, "curve_a");
                let mut curve_b = self.in_curve(node, "curve_b");
                if curve_a.points.is_empty() || curve_b.points.is_empty() {
                    curve_a = rect_curve(0.0, 0.0, 4.0, 4.0);
                    curve_b = rect_curve(2.0, 2.0, 6.0, 6.0);
                }
                let op = match self.in_string(node, "operation").to_ascii_lowercase().as_str() {
                    "difference" | "diff" | "subtract" | "minus" => CurveBool2DOp::Difference,
                    "intersection" | "intersect" | "and" => CurveBool2DOp::Intersection,
                    "xor" | "symmetric_difference" | "symmetricdifference" => CurveBool2DOp::Xor,
                    _ => CurveBool2DOp::Union,
                };
                let curves = curve_boolean_2d(&curve_a, &curve_b, op);
                vec![out("curves", PinValue::CurveList(curves))]
    }
    pub(super) fn v9_curve_offset_2d_miter(&mut self, node: &NodeInstance) -> Vec<(String, PinValue)> {
                let mut curve = self.in_curve(node, "curve");
                if curve.points.is_empty() {
                    curve = rect_curve(0.0, 0.0, 4.0, 4.0);
                }
                let distance = finite_or(self.in_f64(node, "distance"), 0.5);
                let miter_limit = finite_or(self.in_f64(node, "miter_limit"), 4.0);
                let offset = curve_offset_2d_miter(&curve, distance, miter_limit);
                vec![out("curve", PinValue::Curve(offset))]
    }
    pub(super) fn v9_math_section_props_2d(&mut self, node: &NodeInstance) -> Vec<(String, PinValue)> {
                let mut curve = self.in_curve(node, "curve");
                if curve.points.is_empty() {
                    curve = rect_curve(0.0, 0.0, 2.0, 4.0);
                }
                let pts: Vec<[f64; 2]> = curve.points.iter().map(|p| [p.x, p.y]).collect();
                let props = cross_section_properties_2d(&pts);
                let z_mean = {
                    let zs: Vec<f64> = curve
                        .points
                        .iter()
                        .map(|p| p.z)
                        .filter(|z| z.is_finite())
                        .collect();
                    if zs.is_empty() {
                        0.0
                    } else {
                        zs.iter().sum::<f64>() / zs.len() as f64
                    }
                };
                vec![
                    out("area", PinValue::Float(props.area)),
                    out("perimeter", PinValue::Float(props.perimeter)),
                    out(
                        "centroid",
                        PinValue::Vec3(Vec3::new(props.centroid[0], props.centroid[1], z_mean)),
                    ),
                    out("ixx", PinValue::Float(props.ixx)),
                    out("iyy", PinValue::Float(props.iyy)),
                    out("section_modulus_x", PinValue::Float(props.section_modulus_x)),
                    out("section_modulus_y", PinValue::Float(props.section_modulus_y)),
                ]
    }
    pub(super) fn v9_curve_shadow_footprint(&mut self, node: &NodeInstance) -> Vec<(String, PinValue)> {
                let mesh = self.in_geometry(node, "geometry");
                let meshes = if mesh.positions.is_empty() || mesh.triangle_count() == 0 {
                    vec![make_box(2.0, 2.0, 4.0, Vec3::new(0.0, 0.0, 2.0))]
                } else {
                    vec![mesh]
                };
                let sun_dir = self.in_vec3(node, "sun_dir");
                let ground_z = finite_or(self.in_f64(node, "ground_z"), 0.0);
                let result = shadow_cast_polygons(&meshes, sun_dir, ground_z);
                vec![
                    out("curves", PinValue::CurveList(result.curves)),
                    out("area", PinValue::Float(result.total_area)),
                ]
    }
    pub(super) fn v9_solid_code_stair_run(&mut self, node: &NodeInstance) -> Vec<(String, PinValue)> {
                let width = positive_or(self.in_f64(node, "width"), 1.2);
                let rise = positive_or(self.in_f64(node, "rise"), 0.17);
                let tread = positive_or(self.in_f64(node, "tread"), 0.29);
                let steps = clamp_usize(self.in_i64(node, "steps"), 1, 4096);
                let landing_depth =
                    finite_or(self.in_f64(node, "landing_depth"), 1.5).max(0.0);
                let result = code_stair_run_mesh(width, rise, tread, steps, landing_depth);
                vec![
                    out("geometry", PinValue::Geometry(result.mesh)),
                    out("blondel", PinValue::Float(result.blondel)),
                    out("compliant", PinValue::Bool(result.compliant)),
                ]
    }
}
