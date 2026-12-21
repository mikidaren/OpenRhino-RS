//! Architecture node evaluators.
use crate::{graph::NodeInstance, types::PinValue};
use crate::evaluator::Evaluator;
use super::json_point;
use crate::evaluator::{clamp_usize,finite_or,positive_or};
use tomo_geom::{make_box_frame,make_extruded_profile,make_fluted_pier,make_stair_flight,make_tapered_piloti,make_wall_with_openings,make_window_bay,sweep_profile_along_path,Vec3};

/// Parses a semicolon-separated list of `x,z,w,h` opening tuples.
/// Empty (or all-whitespace) text means a solid wall. Returns the
/// parsed openings plus the number of malformed tuples that were
/// skipped, so the caller can warn about them.
fn parse_wall_openings(text: &str) -> (Vec<(f64, f64, f64, f64)>, usize) {
    let mut openings = Vec::new();
    let mut skipped = 0usize;
    for tuple in text.split(';') {
        let tuple = tuple.trim();
        if tuple.is_empty() {
            continue;
        }
        let parts: Vec<&str> = tuple.split(',').collect();
        let parsed: Option<(f64, f64, f64, f64)> = if parts.len() == 4 {
            let mut values = [0.0f64; 4];
            let mut ok = true;
            for (slot, part) in values.iter_mut().zip(parts.iter()) {
                match part.trim().parse::<f64>() {
                    Ok(value) if value.is_finite() => *slot = value,
                    _ => {
                        ok = false;
                        break;
                    }
                }
            }
            if ok {
                Some((values[0], values[1], values[2], values[3]))
            } else {
                None
            }
        } else {
            None
        };
        match parsed {
            Some(opening) => openings.push(opening),
            None => skipped += 1,
        }
    }
    (openings, skipped)
}
/// Fallback 2D profile for `arch.sweep_profile` (matches the catalog default).
const DEFAULT_PROFILE_XY: [[f64; 2]; 4] = [[0.0, 0.0], [0.35, 0.0], [0.35, 0.6], [0.0, 0.6]];

/// Fallback sweep path for `arch.sweep_profile` (matches the catalog default).
const DEFAULT_PATH_POINTS: [[f64; 3]; 4] = [
    [0.0, 0.0, 0.0],
    [10.0, 0.0, 0.0],
    [10.0, 8.0, 0.0],
    [0.0, 8.0, 0.0],
];

/// Parses a JSON array of `[x, y]` pairs into a sweep profile.
fn parse_profile_xy(text: &str) -> Option<Vec<[f64; 2]>> {
    let points: Vec<[f64; 2]> = serde_json::from_str(text).ok()?;
    if points.len() >= 3 && points.iter().all(|p| p[0].is_finite() && p[1].is_finite()) {
        Some(points)
    } else {
        None
    }
}


/// Parses a JSON array of 3D points (`[x,y,z]` arrays or `{x,y,z}`
/// objects), skipping malformed or non-finite entries.
fn parse_path_points_json(text: &str) -> Vec<Vec3> {
    let parsed: serde_json::Value = match serde_json::from_str(text) {
        Ok(value) => value,
        Err(_) => return Vec::new(),
    };
    match parsed {
        serde_json::Value::Array(items) => items.iter().filter_map(json_point).collect(),
        _ => Vec::new(),
    }
}

impl<'a> Evaluator<'a> {
    /// Reads a `Vec3List` input, accepting a single `Vec3` as a
    /// singleton list (same broadcasting as the list nodes).
    fn in_points_list(&mut self, node: &NodeInstance, pin_id: &str) -> Vec<Vec3> {
        match self.resolve_input(node, pin_id) {
            PinValue::Vec3List(values) => values,
            PinValue::Vec3(value) => vec![value],
            _ => Vec::new(),
        }
    }

    pub(super) fn compute_architecture(&mut self,node:&NodeInstance)->Option<Vec<(String,PinValue)>> {
        let outputs = match node.kind.as_str() {
            // ---- Arbitrary profile sweep -------------------------------
            "arch.sweep_profile" => {
                let profile = match parse_profile_xy(&self.in_string(node, "profile_xy_json")) {
                    Some(profile) => profile,
                    None => {
                        self.diagnose(
                            Some(&node.id),
                            "warning",
                            "arch.sweep_profile: profile_xy_json is not a JSON array of \
                             at least three finite [x,y] points; using the default profile."
                                .to_string(),
                        );
                        DEFAULT_PROFILE_XY.to_vec()
                    }
                };
                let wired_path = self.in_curve(node, "path");
                let path_points = if !wired_path.points.is_empty() {
                    wired_path.points
                } else {
                    let parsed = parse_path_points_json(&self.in_string(node, "path_points_json"));
                    if parsed.len() >= 2 {
                        parsed
                    } else {
                        self.diagnose(
                            Some(&node.id),
                            "warning",
                            "arch.sweep_profile: no wired path and path_points_json has \
                             fewer than two valid points; using the default path."
                                .to_string(),
                        );
                        DEFAULT_PATH_POINTS
                            .iter()
                            .map(|p| Vec3::new(p[0], p[1], p[2]))
                            .collect()
                    }
                };
                let closed_path = self.in_bool(node, "closed_path");
                let up = self.in_vec3(node, "up");
                let mesh = sweep_profile_along_path(&profile, &path_points, closed_path, up);
                vec![("geometry".to_string(), PinValue::Geometry(mesh))]
            }
            // ---- Glass curtain wall --------------------------------------
            // ---- Architectural primitives ------------------------------
            "arch.box_frame" => {
                let width = positive_or(self.in_f64(node, "width"), 3.6);
                let depth = positive_or(self.in_f64(node, "depth"), 2.0);
                let height = positive_or(self.in_f64(node, "height"), 3.0);
                let wall_t = finite_or(self.in_f64(node, "wall_t"), 0.25);
                let slab_t = finite_or(self.in_f64(node, "slab_t"), 0.25);
                let back_wall = self.in_bool(node, "back_wall");
                let origin = self.in_vec3(node, "origin");
                let mesh = make_box_frame(width, depth, height, wall_t, slab_t, back_wall, origin);
                vec![("geometry".to_string(), PinValue::Geometry(mesh))]
            }
            "arch.window_bay" => {
                let width = positive_or(self.in_f64(node, "width"), 3.0);
                let height = positive_or(self.in_f64(node, "height"), 3.2);
                let recess_depth = positive_or(self.in_f64(node, "recess_depth"), 0.45);
                let frame_w = finite_or(self.in_f64(node, "frame_w"), 0.12);
                let cols = clamp_usize(self.in_i64(node, "cols"), 1, 64);
                let rows = clamp_usize(self.in_i64(node, "rows"), 1, 64);
                let mullion_w = positive_or(self.in_f64(node, "mullion_w"), 0.06);
                let origin = self.in_vec3(node, "origin");
                let (frame, glass) = make_window_bay(
                    width,
                    height,
                    recess_depth,
                    frame_w,
                    cols,
                    rows,
                    mullion_w,
                    origin,
                );
                vec![
                    ("frame".to_string(), PinValue::Geometry(frame)),
                    ("glass".to_string(), PinValue::Geometry(glass)),
                ]
            }
            "arch.fluted_pier" => {
                let width = positive_or(self.in_f64(node, "width"), 0.85);
                let depth = positive_or(self.in_f64(node, "depth"), 0.65);
                let height = positive_or(self.in_f64(node, "height"), 3.8);
                let flute_depth = finite_or(self.in_f64(node, "flute_depth"), 0.22);
                let segments = clamp_usize(self.in_i64(node, "segments"), 1, 128);
                let origin = self.in_vec3(node, "origin");
                let mesh = make_fluted_pier(width, depth, height, flute_depth, segments, origin);
                vec![("geometry".to_string(), PinValue::Geometry(mesh))]
            }
            "arch.tapered_piloti" => {
                let bottom_w = positive_or(self.in_f64(node, "bottom_w"), 0.9);
                let bottom_d = positive_or(self.in_f64(node, "bottom_d"), 1.2);
                let top_w = positive_or(self.in_f64(node, "top_w"), 1.6);
                let top_d = positive_or(self.in_f64(node, "top_d"), 2.2);
                let height = positive_or(self.in_f64(node, "height"), 7.0);
                let origin = self.in_vec3(node, "origin");
                let mesh = make_tapered_piloti(bottom_w, bottom_d, top_w, top_d, height, origin);
                vec![("geometry".to_string(), PinValue::Geometry(mesh))]
            }
            "arch.wall_openings" => {
                let length = positive_or(self.in_f64(node, "length"), 10.0);
                let thickness = positive_or(self.in_f64(node, "thickness"), 0.3);
                let height = positive_or(self.in_f64(node, "height"), 3.2);
                let openings_csv = self.in_string(node, "openings_csv");
                let origin = self.in_vec3(node, "origin");
                let (openings, skipped) = parse_wall_openings(&openings_csv);
                if skipped > 0 {
                    self.diagnose(
                        Some(&node.id),
                        "warning",
                        format!(
                            "arch.wall_openings: skipped {skipped} malformed \
                             opening tuple(s); expected 'x,z,w,h' separated by ';'."
                        ),
                    );
                }
                let mesh = make_wall_with_openings(length, thickness, height, &openings, origin);
                vec![("geometry".to_string(), PinValue::Geometry(mesh))]
            }
            "arch.stair_flight" => {
                let width = positive_or(self.in_f64(node, "width"), 2.4);
                let rise = positive_or(self.in_f64(node, "rise"), 0.17);
                let run = positive_or(self.in_f64(node, "run"), 0.30);
                let steps = clamp_usize(self.in_i64(node, "steps"), 0, 512);
                let origin = self.in_vec3(node, "origin");
                let mesh = make_stair_flight(width, rise, run, steps, origin);
                vec![("geometry".to_string(), PinValue::Geometry(mesh))]
            }
            "arch.extrude_profile" => {
                let points = self.in_points_list(node, "points");
                let height = positive_or(self.in_f64(node, "height"), 3.0);
                let origin = self.in_vec3(node, "origin");
                if points.len() < 3 {
                    self.diagnose(
                        Some(&node.id),
                        "warning",
                        "arch.extrude_profile: at least three profile points \
                         are required."
                            .to_string(),
                    );
                }
                let profile: Vec<[f64; 2]> = points.iter().map(|p| [p.x, p.y]).collect();
                let mesh = make_extruded_profile(&profile, height, origin);
                vec![("geometry".to_string(), PinValue::Geometry(mesh))]
            }
            _ => return None,
        };
        Some(outputs)
    }
}
