use super::*;

fn point_shift_offset(offset: i64, len: usize, wrap: bool) -> isize {
    let len = len as i64;
    // Reduce the authored integer before converting to the target's isize.
    // A point slice's length fits in isize even on wasm32.
    if len == 0 {
        0
    } else if wrap {
        offset.rem_euclid(len) as isize
    } else {
        offset.clamp(-len, len) as isize
    }
}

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
                let offset = self.in_i64(node, "offset");
                let wrap = self.in_bool(node, "wrap");
                let shifted = shift_list(&points, point_shift_offset(offset, points.len(), wrap), wrap);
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

#[cfg(test)]
mod shift_integer_tests {
    use super::*;
    use crate::{
        evaluator::brep_v2_bridge::{evaluate_exact_bake_pins, evaluate_exact_preview_batch, ExactBakePin, ExactOutputPin},
        BlueprintGraph, Wire,
    };
    use std::collections::BTreeSet;
    use tomo_nurbs::brep::v2::{
        command::{EntityIdV2, KernelCommandV2},
        session::KernelSessionV2,
        BodyId,
    };

    #[test]
    fn shift_integer_is_reduced_before_the_target_width_conversion() {
        // Assert the pre-cast stage, not only equivalent outputs on a 64-bit host.
        let wide = (1_i64 << 32) + 2;
        for (offset, wrapping, nonwrapping) in [
            (wide, 3, 5), (-wide, 2, -5),
            (i64::MAX, 2, 5), (i64::MIN, 2, -5),
            (0, 0, 0), (2, 2, 2), (-2, 3, -2),
        ] {
            let as_wasm32 = |wrap| i32::try_from(point_shift_offset(offset, 5, wrap)).unwrap();
            assert_eq!(as_wasm32(true), wrapping);
            assert_eq!(as_wasm32(false), nonwrapping);
            assert_eq!(point_shift_offset(offset, 0, true), 0);
            assert_eq!(point_shift_offset(offset, 0, false), 0);
        }
        for narrow in [(wide as i32) as isize, (-wide as i32) as isize] {
            let original = [1, 2, 3, 3, 5];
            // Explicit-width replay of the prior wasm32 failure: the narrowed
            // offsets manufactured three objects in the no-wrap case.
            assert_eq!(shift_list(&original, narrow, false).len(), 3);
        }
    }

    fn graph(points: &[Vec3], offset: i64, wrap: bool, count: bool) -> BlueprintGraph {
        let node = |id: &str, kind: &str, params: &[(&str, PinValue)]| NodeInstance {
            id: id.into(), kind: kind.into(), label: None, position: [0., 0.],
            params: params.iter().map(|(k, v)| ((*k).into(), v.clone())).collect(),
        };
        let wire = |a: &str, b: &str, c: &str, d: &str| Wire {
            id: format!("{a}:{b}:{c}:{d}"), from_node: a.into(), from_pin: b.into(),
            to_node: c.into(), to_pin: d.into(),
        };
        let mut nodes = vec![
            node("offset", "input.int_slider", &[("value", PinValue::Int(offset))]),
            node("shift", "list.shift", &[("points", PinValue::Vec3List(points.to_vec())), ("wrap", PinValue::Bool(wrap))]),
            node("ball", "solid.sphere", &[("radius", PinValue::Float(0.5))]),
        ];
        let mut wires = vec![wire("offset", "value", "shift", "offset")];
        if count {
            nodes.push(node("length", "list.length", &[]));
            nodes.push(node("positive", "math.add", &[("b", PinValue::Float(1.))]));
            wires.extend([wire("shift", "points", "length", "values"), wire("length", "count", "positive", "a"),
                wire("positive", "result", "ball", "radius")]);
        } else {
            wires.push(wire("shift", "points", "ball", "center"));
        }
        BlueprintGraph { version: "1.0".into(), name: "wide exact shift".into(), description: String::new(), nodes, wires }
    }

    fn publish_and_reopen(graph: &BlueprintGraph, centers: &[Vec3], radius: f64) {
        let output = ExactOutputPin { node: "ball".into(), port: "geometry".into(), body: BodyId("out".into()) };
        let preview = evaluate_exact_preview_batch(graph, &[output.clone()]).unwrap();
        assert!(preview.diagnostics.is_empty(), "{:?}", preview.diagnostics);
        let ids = if let Some(group) = preview.groups.first() {
            assert_eq!(group.members.iter().collect::<BTreeSet<_>>().len(), centers.len());
            group.members.clone()
        } else {
            assert_eq!(centers.len(), 1);
            vec![output.body]
        };
        let pins = ids.iter().enumerate().map(|(item, id)| ExactBakePin {
            node: "ball", port: "geometry", body: id, item: (!preview.groups.is_empty()).then_some(item),
        }).collect::<Vec<_>>();
        let baked = evaluate_exact_bake_pins(graph, &pins).unwrap();
        assert_eq!(baked, preview.bodies);
        assert_eq!(baked.iter().map(|b| b.placement.frame().origin).collect::<Vec<_>>(), centers);
        for body in &baked {
            assert!(body.faces.iter().all(|face| matches!(
                face.surface, tomo_nurbs::brep::v2::Surface3D::Sphere { radius: actual, .. } if actual == radius
            )));
        }
        let mut doc = KernelSessionV2::new("shift-publish").unwrap();
        assert_eq!(doc.import_bodies_atomic_at(0, baked).unwrap().revision, 1);
        assert_eq!(doc.history_depths(), (1, 0));
        let checkpoint = doc.export_checkpoint_json().unwrap();
        let mut cold = KernelSessionV2::import_checkpoint_json("shift-cold", &checkpoint).unwrap();
        cold.execute(KernelCommandV2::Undo {}).unwrap();
        assert_eq!(cold.entities().count(), 0);
        cold.execute(KernelCommandV2::Redo {}).unwrap();
        for body in &preview.bodies {
            assert_eq!(cold.body(&EntityIdV2::from(&body.id)).unwrap(), body);
        }
    }

    #[test]
    fn shift_integer_preserves_exact_brep_wrap_and_empty_no_wrap() {
        let authored = [1., 2., 3., 3., 5.].map(|x| Vec3::new(x, 0., 0.));
        let wide = 4_294_967_298;
        for (offset, rotate) in [(wide, 3), (-wide, 2), (i64::MAX, 2), (i64::MIN, 2), (0, 0)] {
            let mut expected = authored;
            expected.rotate_left(rotate);
            publish_and_reopen(&graph(&authored, offset, true, false), &expected, 0.5);
        }
        publish_and_reopen(&graph(&authored, 2, false, false), &authored[2..], 0.5);
        publish_and_reopen(&graph(&authored, -2, false, false), &authored[..3], 0.5);
        for offset in [wide, -wide, i64::MAX, i64::MIN] {
            publish_and_reopen(&graph(&authored, offset, false, true), &[Vec3::zero()], 1.);
            publish_and_reopen(&graph(&[], offset, true, true), &[Vec3::zero()], 1.);
        }
    }
}
