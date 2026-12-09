//! Curve pure node evaluators: line, circle, arc, rectangle, polygon, helix, nurbs wave.

use openrhino_geom::{Curve, Vec3};

use super::{clamp_usize, finite_or, plane_at, positive_or, Evaluator};
use crate::graph::NodeInstance;
use crate::types::PinValue;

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
            _ => return None,
        };
        Some(outputs)
    }
}
