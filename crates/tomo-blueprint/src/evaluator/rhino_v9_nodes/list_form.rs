use super::*;
impl<'a> Evaluator<'a> {
    pub(super) fn v9_list_cull_pattern(&mut self, node: &NodeInstance) -> Vec<(String, PinValue)> {
                let points = self.in_vec3_list_v9(node, "points");
                let values = self.in_float_list_v9(node, "values");
                let pattern = parse_bool_pattern(&self.in_string(node, "pattern"));
                let culled_points = cull_by_pattern(&points, &pattern);
                // Values stay paired with their point by index.
                let culled_values: Vec<f64> = if values.is_empty() {
                    Vec::new()
                } else {
                    points
                        .iter()
                        .enumerate()
                        .filter(|(i, _)| pattern[*i % pattern.len()])
                        .filter_map(|(i, _)| values.get(i).copied())
                        .collect()
                };
                vec![
                    out("points", PinValue::Vec3List(culled_points.clone())),
                    out("values", PinValue::FloatList(culled_values)),
                    out("count", PinValue::Int(culled_points.len() as i64)),
                ]
    }
    pub(super) fn v9_list_dispatch(&mut self, node: &NodeInstance) -> Vec<(String, PinValue)> {
                let points = self.in_vec3_list_v9(node, "points");
                let pattern = parse_bool_pattern(&self.in_string(node, "pattern"));
                let (list_a, list_b) = dispatch_by_pattern(&points, &pattern);
                vec![
                    out("list_a", PinValue::Vec3List(list_a)),
                    out("list_b", PinValue::Vec3List(list_b)),
                ]
    }
    pub(super) fn v9_list_shift(&mut self, node: &NodeInstance) -> Vec<(String, PinValue)> {
                let points = self.in_vec3_list_v9(node, "points");
                let offset = self.in_i64(node, "offset") as isize;
                let wrap = self.in_bool(node, "wrap");
                let shifted = shift_list(&points, offset, wrap);
                vec![out("points", PinValue::Vec3List(shifted))]
    }
    pub(super) fn v9_list_weave(&mut self, node: &NodeInstance) -> Vec<(String, PinValue)> {
                let list_a = self.in_vec3_list_v9(node, "list_a");
                let list_b = self.in_vec3_list_v9(node, "list_b");
                let pattern = self.in_string(node, "pattern");
                let woven = if node.params.get("gh_stock_weave").and_then(PinValue::as_bool) == Some(true) {
                    let Some(points) = super::super::lists::stock_weave_points(&list_a, &list_b, &pattern) else {
                        self.diagnose(Some(&node.id), "error", "Expected stock Weave stream indices 0 or 1.".into());
                        return Vec::new();
                    };
                    points
                } else {
                    weave_lists(&list_a, &list_b, &parse_usize_pattern(&pattern))
                };
                vec![out("points", PinValue::Vec3List(woven))]
    }
    pub(super) fn v9_list_jitter(&mut self, node: &NodeInstance) -> Vec<(String, PinValue)> {
                let points = self.in_vec3_list_v9(node, "points");
                let values = self.in_float_list_v9(node, "values");
                let strength = finite_or(self.in_f64(node, "strength"), 0.5);
                let seed = self.in_i64(node, "seed") as u64;
                if points.is_empty() {
                    let jittered_values = jitter_list(&values, strength, seed);
                    vec![
                        out("points", PinValue::Vec3List(Vec::new())),
                        out("values", PinValue::FloatList(jittered_values)),
                    ]
                } else {
                    // One permutation applied to both lists keeps each
                    // value paired with its point.
                    let indices: Vec<usize> = (0..points.len()).collect();
                    let perm = jitter_list(&indices, strength, seed);
                    let jittered_points: Vec<Vec3> =
                        perm.iter().map(|&i| points[i]).collect();
                    let jittered_values: Vec<f64> = perm
                        .iter()
                        .filter_map(|&i| values.get(i).copied())
                        .collect();
                    vec![
                        out("points", PinValue::Vec3List(jittered_points)),
                        out("values", PinValue::FloatList(jittered_values)),
                    ]
                }
    }
    pub(super) fn v9_list_sub_list(&mut self, node: &NodeInstance) -> Vec<(String, PinValue)> {
                let points = self.in_vec3_list_v9(node, "points");
                let start = self.in_i64(node, "start").max(0) as usize;
                let end = self.in_i64(node, "end").max(0) as usize;
                let reverse = self.in_bool(node, "reverse");
                let sub = sub_list(&points, start, end, reverse);
                vec![
                    out("points", PinValue::Vec3List(sub.clone())),
                    out("count", PinValue::Int(sub.len() as i64)),
                ]
    }
    pub(super) fn v9_math_sun_position(&mut self, node: &NodeInstance) -> Vec<(String, PinValue)> {
                let latitude = finite_or(self.in_f64(node, "latitude"), 39.9);
                let month = self.in_i64(node, "month").clamp(1, 12) as u32;
                let day = self.in_i64(node, "day").clamp(1, 31) as u32;
                let hour = finite_or(self.in_f64(node, "hour"), 12.0);
                let north_angle = finite_or(self.in_f64(node, "north_angle"), 0.0);
                let pos =
                    compute_solar_position(latitude, month, day, hour, north_angle);
                vec![
                    out("sun_dir", PinValue::Vec3(pos.sun_dir)),
                    out("azimuth", PinValue::Float(pos.azimuth_deg)),
                    out("altitude", PinValue::Float(pos.altitude_deg)),
                    out("daylight_hours", PinValue::Float(pos.daylight_hours)),
                ]
    }
    pub(super) fn v9_solid_minimal_surface(&mut self, node: &NodeInstance) -> Vec<(String, PinValue)> {
                let kind_text = self.in_string(node, "kind").to_ascii_lowercase();
                let kind = if kind_text.contains("schwarz") && kind_text.contains('d')
                    || kind_text.contains("diamond")
                {
                    TpmsKind::SchwarzD
                } else if kind_text.contains("schwarz") {
                    TpmsKind::SchwarzP
                } else {
                    TpmsKind::Gyroid
                };
                let size = positive_or(self.in_f64(node, "size"), 8.0);
                let periods = positive_or(self.in_f64(node, "periods"), 1.5);
                let resolution = clamp_usize(self.in_i64(node, "resolution"), 6, 24);
                let iso_level = finite_or(self.in_f64(node, "iso_level"), 0.0);
                let mesh =
                    tpms_minimal_surface_mesh(kind, size, periods, resolution, iso_level);
                vec![out("geometry", PinValue::Geometry(mesh))]
    }
    pub(super) fn v9_solid_tensile_membrane(&mut self, node: &NodeInstance) -> Vec<(String, PinValue)> {
                let width = positive_or(self.in_f64(node, "width"), 12.0);
                let depth = positive_or(self.in_f64(node, "depth"), 10.0);
                let nx = clamp_usize(self.in_i64(node, "nx"), 4, 32);
                let ny = clamp_usize(self.in_i64(node, "ny"), 4, 32);
                let high_z = finite_or(self.in_f64(node, "high_z"), 5.0);
                let low_z = finite_or(self.in_f64(node, "low_z"), 1.0);
                let load_z = finite_or(self.in_f64(node, "load_z"), -0.08);
                let iterations = clamp_usize(self.in_i64(node, "iterations"), 1, 200);
                let mesh = tensile_membrane_relax(
                    width,
                    depth,
                    nx,
                    ny,
                    [high_z, high_z, low_z, low_z],
                    load_z,
                    iterations,
                );
                vec![out("geometry", PinValue::Geometry(mesh))]
    }
    pub(super) fn v9_solid_space_frame(&mut self, node: &NodeInstance) -> Vec<(String, PinValue)> {
                let width = positive_or(self.in_f64(node, "width"), 16.0);
                let depth = positive_or(self.in_f64(node, "depth"), 12.0);
                let depth_z = positive_or(self.in_f64(node, "depth_z"), 1.8);
                let nx = clamp_usize(self.in_i64(node, "nx"), 1, 32);
                let ny = clamp_usize(self.in_i64(node, "ny"), 1, 32);
                let member_radius = positive_or(self.in_f64(node, "member_radius"), 0.1);
                let mesh =
                    space_frame_truss_mesh(width, depth, depth_z, nx, ny, member_radius);
                vec![out("geometry", PinValue::Geometry(mesh))]
    }
    pub(super) fn v9_solid_louvre_facade(&mut self, node: &NodeInstance) -> Vec<(String, PinValue)> {
                let width = positive_or(self.in_f64(node, "width"), 14.0);
                let height = positive_or(self.in_f64(node, "height"), 6.0);
                let count = clamp_usize(self.in_i64(node, "count"), 1, 64);
                let blade_depth = positive_or(self.in_f64(node, "blade_depth"), 0.45);
                let sun_dir = self.dir_or_z(node, "sun_dir");
                let horizontal = self.in_bool(node, "horizontal");
                let mesh = kinetic_louvre_facade_mesh(
                    width,
                    height,
                    count,
                    blade_depth,
                    sun_dir,
                    horizontal,
                );
                vec![out("geometry", PinValue::Geometry(mesh))]
    }
    pub(super) fn v9_curve_streamlines_2d(&mut self, node: &NodeInstance) -> Vec<(String, PinValue)> {
                let mut attractors = self.in_vec3_list_v9(node, "attractors");
                let mut seeds = self.in_vec3_list_v9(node, "seeds");
                let step_size = positive_or(self.in_f64(node, "step_size"), 0.4);
                let steps = clamp_usize(self.in_i64(node, "steps"), 0, 512);
                let vortex = finite_or(self.in_f64(node, "vortex"), 0.5);
                if attractors.is_empty() && seeds.is_empty() {
                    attractors = vec![Vec3::zero()];
                    seeds = vec![
                        Vec3::new(2.0, 0.0, 0.0),
                        Vec3::new(0.0, 2.0, 0.0),
                        Vec3::new(-2.0, 0.0, 0.0),
                        Vec3::new(0.0, -2.0, 0.0),
                    ];
                } else if seeds.is_empty() {
                    seeds = attractors
                        .iter()
                        .map(|a| *a + Vec3::new(2.0, 0.0, 0.0))
                        .collect();
                }
                let curves =
                    vector_field_streamlines_2d(&attractors, &seeds, step_size, steps, vortex);
                vec![out("curves", PinValue::CurveList(curves))]
    }
    pub(super) fn v9_curve_medial_axis_2d(&mut self, node: &NodeInstance) -> Vec<(String, PinValue)> {
                let mut curve = self.in_curve(node, "curve");
                if curve.points.is_empty() {
                    curve = rect_curve(0.0, 0.0, 8.0, 4.0);
                }
                let resolution = clamp_usize(self.in_i64(node, "resolution"), 8, 32);
                let curves = medial_axis_skeleton_2d(&curve, resolution);
                vec![out("curves", PinValue::CurveList(curves))]
    }
    pub(super) fn v9_math_viewshed_isovist(&mut self, node: &NodeInstance) -> Vec<(String, PinValue)> {
                let observer = self.in_vec3(node, "observer");
                let obstacles = self.in_curve_list(node, "obstacles");
                let max_radius = positive_or(self.in_f64(node, "max_radius"), 15.0);
                let rays = clamp_usize(self.in_i64(node, "rays"), 16, 360);
                let result =
                    viewshed_isovist_2d(observer, &obstacles, max_radius, rays);
                vec![
                    out("curve", PinValue::Curve(result.polygon)),
                    out("area", PinValue::Float(result.area)),
                    out("perimeter", PinValue::Float(result.perimeter)),
                    out("compactness", PinValue::Float(result.compactness)),
                ]
    }
    pub(super) fn v9_math_daylight_factor(&mut self, node: &NodeInstance) -> Vec<(String, PinValue)> {
                let mut points = self.in_vec3_list_v9(node, "points");
                if points.is_empty() {
                    points = vec![
                        Vec3::zero(),
                        Vec3::new(3.0, 0.0, 0.0),
                        Vec3::new(0.0, 3.0, 0.0),
                    ];
                }
                let context = self.in_geometry(node, "context");
                let meshes = if context.positions.is_empty() || context.triangle_count() == 0 {
                    vec![make_box(4000.0, 4000.0, 0.5, Vec3::new(0.0, 0.0, 4.0))]
                } else {
                    vec![context]
                };
                let sky_rays = clamp_usize(self.in_i64(node, "sky_rays"), 8, 128);
                let values = daylight_sky_view_factor(&points, &meshes, sky_rays);
                let average = if values.is_empty() {
                    0.0
                } else {
                    values.iter().sum::<f64>() / values.len() as f64
                };
                vec![
                    out("values", PinValue::FloatList(values)),
                    out("average", PinValue::Float(average)),
                ]
    }
}
