//! Curve pure node evaluators: line, circle, arc, rectangle, polygon, helix, nurbs wave,
//! plane-oriented curves, JSON polyline/nurbs points, and arbitrary-axis rotation.

use openrhino_geom::{Curve, Vec3};

use super::{clamp_usize, empty_curve, finite_or, plane_at, positive_or, Evaluator};
use crate::graph::NodeInstance;
use crate::types::PinValue;

/// Parses a JSON array of points, each either `[x, y, z]` or
/// `{"x": .., "y": .., "z": ..}`. Extra array elements are ignored.
fn parse_points_json(text: &str) -> Result<Vec<Vec3>, String> {
    let value: serde_json::Value =
        serde_json::from_str(text).map_err(|e| format!("invalid points_json: {e}"))?;
    let items = value
        .as_array()
        .ok_or_else(|| "points_json must be a JSON array of points".to_string())?;
    let mut points = Vec::with_capacity(items.len());
    for (index, item) in items.iter().enumerate() {
        let point = match item {
            serde_json::Value::Array(coords) => {
                if coords.len() < 3 {
                    return Err(format!(
                        "points_json point {index} must have at least 3 coordinates"
                    ));
                }
                let mut xyz = [0.0; 3];
                for (axis, coord) in coords[..3].iter().enumerate() {
                    xyz[axis] = coord
                        .as_f64()
                        .filter(|v| v.is_finite())
                        .ok_or_else(|| {
                            format!("points_json point {index} has a non-finite coordinate")
                        })?;
                }
                Vec3::new(xyz[0], xyz[1], xyz[2])
            }
            serde_json::Value::Object(map) => {
                let mut xyz = [0.0; 3];
                for (axis, key) in ["x", "y", "z"].iter().enumerate() {
                    xyz[axis] = map
                        .get(*key)
                        .and_then(serde_json::Value::as_f64)
                        .filter(|v| v.is_finite())
                        .ok_or_else(|| {
                            format!("points_json point {index} must have a finite \"{key}\"")
                        })?;
                }
                Vec3::new(xyz[0], xyz[1], xyz[2])
            }
            _ => {
                return Err(format!(
                    "points_json point {index} must be an [x,y,z] array or an {{x,y,z}} object"
                ));
            }
        };
        points.push(point);
    }
    Ok(points)
}

impl<'a> Evaluator<'a> {
    pub(super) fn compute_curve_node(
        &mut self,
        node: &NodeInstance,
    ) -> Option<Vec<(String, PinValue)>> {
        let outputs = match node.kind.as_str() {
            // ---- Curve --------------------------------------------------
            "curve.line" => {
                let start = self.in_vec3(node, "start");
                let end = self.in_vec3(node, "end");
                vec![("curve".to_string(), PinValue::Curve(Curve::line(start, end)))]
            }
            "curve.circle" => {
                let center = self.in_vec3(node, "center");
                let radius = positive_or(self.in_f64(node, "radius"), 1.0);
                let segments = clamp_usize(self.in_i64(node, "segments"), 3, 256);
                vec![(
                    "curve".to_string(),
                    PinValue::Curve(Curve::circle(plane_at(center), radius, segments)),
                )]
            }
            "curve.rectangle" => {
                let center = self.in_vec3(node, "center");
                let width = positive_or(self.in_f64(node, "width"), 1.0);
                let depth = positive_or(self.in_f64(node, "depth"), 1.0);
                vec![(
                    "curve".to_string(),
                    PinValue::Curve(Curve::rectangle(plane_at(center), width, depth)),
                )]
            }
            "curve.polygon" => {
                let center = self.in_vec3(node, "center");
                let radius = positive_or(self.in_f64(node, "radius"), 1.0);
                let sides = clamp_usize(self.in_i64(node, "sides"), 3, 128);
                vec![(
                    "curve".to_string(),
                    PinValue::Curve(Curve::polygon(plane_at(center), radius, sides)),
                )]
            }
            "curve.arc" => {
                let center = self.in_vec3(node, "center");
                let radius = positive_or(self.in_f64(node, "radius"), 1.0);
                let start_deg = finite_or(self.in_f64(node, "start_deg"), 0.0);
                let end_deg = finite_or(self.in_f64(node, "end_deg"), 180.0);
                let segments = clamp_usize(self.in_i64(node, "segments"), 3, 256);
                vec![(
                    "curve".to_string(),
                    PinValue::Curve(Curve::arc(
                        plane_at(center),
                        radius,
                        start_deg,
                        end_deg,
                        segments,
                    )),
                )]
            }
            "curve.helix" => {
                let origin = self.in_vec3(node, "origin");
                let radius = positive_or(self.in_f64(node, "radius"), 1.0);
                let height = finite_or(self.in_f64(node, "height"), 0.0);
                let turns = finite_or(self.in_f64(node, "turns"), 0.0);
                let segments = clamp_usize(self.in_i64(node, "segments"), 4, 512);
                vec![(
                    "curve".to_string(),
                    PinValue::Curve(Curve::helix(origin, radius, height, turns, segments)),
                )]
            }
            "curve.nurbs_wave" => {
                let span = positive_or(self.in_f64(node, "span"), 12.0);
                let height = finite_or(self.in_f64(node, "height"), 0.0);
                let amplitude = finite_or(self.in_f64(node, "amplitude"), 0.0);
                let samples = clamp_usize(self.in_i64(node, "samples"), 4, 512);
                let mut control: Vec<Vec3> = Vec::with_capacity(9);
                for step in 0..=8usize {
                    let t = step as f64 / 8.0;
                    let x = -span / 2.0 + span * t;
                    let arch = height * (std::f64::consts::PI * t).sin();
                    let wave = amplitude
                        * (2.0 * std::f64::consts::PI * t).sin()
                        * (std::f64::consts::PI * t).sin();
                    control.push(Vec3::new(x, 0.0, arch + wave));
                }
                vec![(
                    "curve".to_string(),
                    PinValue::Curve(Curve::nurbs_cubic(&control, samples, false)),
                )]
            }
            "curve.arc_plane" => {
                let plane = self.in_plane(node, "plane");
                let radius = positive_or(self.in_f64(node, "radius"), 5.0);
                let start_deg = finite_or(self.in_f64(node, "start_deg"), 0.0);
                let end_deg = finite_or(self.in_f64(node, "end_deg"), 180.0);
                let segments = clamp_usize(self.in_i64(node, "segments"), 1, 256);
                let curve = match Curve::arc_on_plane(
                    plane,
                    radius,
                    start_deg,
                    end_deg,
                    segments,
                ) {
                    Ok(curve) => curve,
                    Err(e) => {
                        self.diagnose(
                            Some(&node.id),
                            "warning",
                            format!("curve.arc_plane: {e}"),
                        );
                        empty_curve()
                    }
                };
                vec![("curve".to_string(), PinValue::Curve(curve))]
            }
            "curve.circle_plane" => {
                let plane = self.in_plane(node, "plane");
                let radius = positive_or(self.in_f64(node, "radius"), 5.0);
                let segments = clamp_usize(self.in_i64(node, "segments"), 3, 256);
                let curve = match Curve::circle_on_plane(plane, radius, segments) {
                    Ok(curve) => curve,
                    Err(e) => {
                        self.diagnose(
                            Some(&node.id),
                            "warning",
                            format!("curve.circle_plane: {e}"),
                        );
                        empty_curve()
                    }
                };
                vec![("curve".to_string(), PinValue::Curve(curve))]
            }
            "curve.rectangle_plane" => {
                let plane = self.in_plane(node, "plane");
                let width = positive_or(self.in_f64(node, "width"), 6.0);
                let depth = positive_or(self.in_f64(node, "depth"), 4.0);
                let curve = match Curve::rectangle_on_plane(plane, width, depth) {
                    Ok(curve) => curve,
                    Err(e) => {
                        self.diagnose(
                            Some(&node.id),
                            "warning",
                            format!("curve.rectangle_plane: {e}"),
                        );
                        empty_curve()
                    }
                };
                vec![("curve".to_string(), PinValue::Curve(curve))]
            }
            "curve.polyline" => {
                let points_json = self.in_string(node, "points_json");
                let closed = self.in_bool(node, "closed");
                let curve = match parse_points_json(&points_json) {
                    Ok(points) if !points.is_empty() => Curve::from_polyline(points, closed),
                    Ok(_) => {
                        self.diagnose(
                            Some(&node.id),
                            "warning",
                            "curve.polyline: points_json contains no points.".to_string(),
                        );
                        empty_curve()
                    }
                    Err(message) => {
                        self.diagnose(
                            Some(&node.id),
                            "warning",
                            format!("curve.polyline: {message}"),
                        );
                        empty_curve()
                    }
                };
                vec![("curve".to_string(), PinValue::Curve(curve))]
            }
            "curve.nurbs_points" => {
                let points_json = self.in_string(node, "points_json");
                let closed = self.in_bool(node, "closed");
                let samples = clamp_usize(self.in_i64(node, "samples"), 1, 512);
                let curve = match parse_points_json(&points_json) {
                    Ok(points) => match Curve::nurbs_from_points(points, closed, samples) {
                        Ok(curve) => curve,
                        Err(e) => {
                            self.diagnose(
                                Some(&node.id),
                                "warning",
                                format!("curve.nurbs_points: {e}"),
                            );
                            empty_curve()
                        }
                    },
                    Err(message) => {
                        self.diagnose(
                            Some(&node.id),
                            "warning",
                            format!("curve.nurbs_points: {message}"),
                        );
                        empty_curve()
                    }
                };
                vec![("curve".to_string(), PinValue::Curve(curve))]
            }
            "curve.rotate_axis" => {
                let curve = self.in_curve(node, "curve");
                let origin = self.in_vec3(node, "origin");
                let axis = self.in_vec3(node, "axis");
                let angle_deg = finite_or(self.in_f64(node, "angle_deg"), 90.0);
                vec![(
                    "curve".to_string(),
                    PinValue::Curve(curve.rotate_axis(origin, axis, angle_deg)),
                )]
            }
            _ => return None,
        };
        Some(outputs)
    }
}
