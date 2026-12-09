//! Solid pure node evaluators: box, cylinder, sphere, cone, torus, plane,
//! extrude, revolve, pipe, lofted tower, beam, rectangular sweep, and
//! section loft.

use openrhino_geom::{
    beam_between, extrude_curve, loft_curves, loft_sections, make_box, make_cone,
    make_cylinder, make_plane_surface, make_sphere, make_torus, pipe_curve, revolve_curve,
    sweep_rect_along_curve, Curve, TriMesh, Vec3,
};

use super::{clamp_usize, finite_or, plane_at, positive_or, Evaluator};
use crate::graph::NodeInstance;
use crate::types::PinValue;

impl<'a> Evaluator<'a> {
    pub(super) fn compute_solid_node(
        &mut self,
        node: &NodeInstance,
    ) -> Option<Vec<(String, PinValue)>> {
        let outputs = match node.kind.as_str() {
            // ---- Solid --------------------------------------------------
            "solid.box" => {
                let width = positive_or(self.in_f64(node, "width"), 2.0);
                let depth = positive_or(self.in_f64(node, "depth"), 2.0);
                let height = positive_or(self.in_f64(node, "height"), 2.0);
                let center = self.in_vec3(node, "center");
                vec![(
                    "geometry".to_string(),
                    PinValue::Geometry(make_box(width, depth, height, center)),
                )]
            }
            "solid.cylinder" => {
                let radius = positive_or(self.in_f64(node, "radius"), 1.0);
                let height = positive_or(self.in_f64(node, "height"), 1.0);
                let segments = clamp_usize(self.in_i64(node, "segments"), 3, 128);
                let base = self.in_vec3(node, "base");
                vec![(
                    "geometry".to_string(),
                    PinValue::Geometry(make_cylinder(radius, height, segments, base)),
                )]
            }
            "solid.sphere" => {
                let radius = positive_or(self.in_f64(node, "radius"), 1.0);
                let u_segments = clamp_usize(self.in_i64(node, "segments"), 3, 128);
                let v_segments = (u_segments / 2).max(3);
                let center = self.in_vec3(node, "center");
                vec![(
                    "geometry".to_string(),
                    PinValue::Geometry(make_sphere(radius, u_segments, v_segments, center)),
                )]
            }
            "solid.cone" => {
                let radius = positive_or(self.in_f64(node, "radius"), 4.0);
                let height = positive_or(self.in_f64(node, "height"), 10.0);
                let segments = clamp_usize(self.in_i64(node, "segments"), 3, 128);
                let base = self.in_vec3(node, "base");
                vec![(
                    "geometry".to_string(),
                    PinValue::Geometry(make_cone(radius, height, segments, base)),
                )]
            }
            "solid.torus" => {
                let major_radius = positive_or(self.in_f64(node, "major_radius"), 6.0);
                let minor_radius = positive_or(self.in_f64(node, "minor_radius"), 1.8);
                let u_segments = clamp_usize(self.in_i64(node, "u_segments"), 3, 128);
                let v_segments = clamp_usize(self.in_i64(node, "v_segments"), 3, 128);
                let center = self.in_vec3(node, "center");
                vec![(
                    "geometry".to_string(),
                    PinValue::Geometry(make_torus(
                        major_radius,
                        minor_radius,
                        u_segments,
                        v_segments,
                        center,
                    )),
                )]
            }
            "solid.plane" => {
                let width = positive_or(self.in_f64(node, "width"), 20.0);
                let depth = positive_or(self.in_f64(node, "depth"), 20.0);
                let center = self.in_vec3(node, "center");
                vec![(
                    "geometry".to_string(),
                    PinValue::Geometry(make_plane_surface(width, depth, center)),
                )]
            }
            "solid.extrude" => {
                let curve = self.in_curve(node, "curve");
                let direction = self.in_vec3(node, "direction");
                let cap = self.in_bool(node, "cap");
                vec![(
                    "geometry".to_string(),
                    PinValue::Geometry(extrude_curve(&curve, direction, cap)),
                )]
            }
            "solid.revolve" => {
                let curve = self.in_curve(node, "curve");
                let angle = finite_or(self.in_f64(node, "angle_deg"), 360.0);
                let segments = clamp_usize(self.in_i64(node, "segments"), 3, 128);
                vec![(
                    "geometry".to_string(),
                    PinValue::Geometry(revolve_curve(
                        &curve,
                        Vec3::zero(),
                        Vec3::unit_z(),
                        angle,
                        segments,
                    )),
                )]
            }
            "solid.pipe" => {
                let curve = self.in_curve(node, "curve");
                let radius = positive_or(self.in_f64(node, "radius"), 0.25);
                let segments = clamp_usize(self.in_i64(node, "segments"), 3, 64);
                vec![(
                    "geometry".to_string(),
                    PinValue::Geometry(pipe_curve(&curve, radius, segments, true)),
                )]
            }
            "solid.loft_tower" => {
                let radius = positive_or(self.in_f64(node, "radius"), 1.0);
                let sides = clamp_usize(self.in_i64(node, "sides"), 3, 64);
                let height = finite_or(self.in_f64(node, "height"), 0.0).max(0.0);
                let floors = clamp_usize(self.in_i64(node, "floors"), 1, 128);
                let twist_deg = finite_or(self.in_f64(node, "twist_deg"), 0.0);
                let taper = finite_or(self.in_f64(node, "taper"), 1.0).max(0.0);

                let mut curves: Vec<Curve> = Vec::with_capacity(floors + 1);
                for level in 0..=floors {
                    let t = level as f64 / floors as f64;
                    let level_radius = (radius * (1.0 + (taper - 1.0) * t)).max(0.001);
                    let center = Vec3::new(0.0, 0.0, height * t);
                    let profile = Curve::polygon(plane_at(center), level_radius, sides);
                    curves.push(profile.rotate_z_deg(twist_deg * t, center));
                }
                let mesh = loft_curves(&curves, true);
                vec![
                    ("geometry".to_string(), PinValue::Geometry(mesh)),
                    ("curves".to_string(), PinValue::CurveList(curves)),
                ]
            }
            "solid.beam" => {
                let start = self.in_vec3(node, "start");
                let end = self.in_vec3(node, "end");
                let width = positive_or(self.in_f64(node, "width"), 0.4);
                let depth = positive_or(self.in_f64(node, "depth"), 0.4);
                // <= 0 end dimensions fall back to width/depth in the geom layer.
                let end_width = finite_or(self.in_f64(node, "end_width"), 0.0);
                let end_depth = finite_or(self.in_f64(node, "end_depth"), 0.0);
                let mesh =
                    match beam_between(start, end, width, depth, end_width, end_depth) {
                        Ok(mesh) => mesh,
                        Err(e) => {
                            self.diagnose(
                                Some(&node.id),
                                "warning",
                                format!("solid.beam: {e}"),
                            );
                            TriMesh::new("")
                        }
                    };
                vec![("geometry".to_string(), PinValue::Geometry(mesh))]
            }
            "solid.sweep_rect" => {
                let curve = self.in_curve(node, "curve");
                let width = positive_or(self.in_f64(node, "width"), 0.4);
                let depth = positive_or(self.in_f64(node, "depth"), 0.2);
                let up = self.in_vec3(node, "up");
                let mesh = match sweep_rect_along_curve(&curve, width, depth, up) {
                    Ok(mesh) => mesh,
                    Err(e) => {
                        self.diagnose(
                            Some(&node.id),
                            "warning",
                            format!("solid.sweep_rect: {e}"),
                        );
                        TriMesh::new("")
                    }
                };
                vec![("geometry".to_string(), PinValue::Geometry(mesh))]
            }
            "solid.loft_sections" => {
                let cap = self.in_bool(node, "cap");
                let mut sections: Vec<Curve> = Vec::with_capacity(4);
                for pin in ["a", "b", "c", "d"] {
                    let section = self.in_curve(node, pin);
                    if !section.points.is_empty() {
                        sections.push(section);
                    }
                }
                let mesh = if sections.len() < 2 {
                    self.diagnose(
                        Some(&node.id),
                        "warning",
                        "solid.loft_sections: at least two non-empty section curves are required."
                            .to_string(),
                    );
                    TriMesh::new("")
                } else {
                    match loft_sections(&sections, cap) {
                        Ok(mesh) => mesh,
                        Err(e) => {
                            self.diagnose(
                                Some(&node.id),
                                "warning",
                                format!("solid.loft_sections: {e}"),
                            );
                            TriMesh::new("")
                        }
                    }
                };
                vec![("geometry".to_string(), PinValue::Geometry(mesh))]
            }
            _ => return None,
        };
        Some(outputs)
    }
}
