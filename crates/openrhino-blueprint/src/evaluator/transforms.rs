//! Transform pure node evaluators (move, rotate, scale, mirror, twist, arrays,
//! merge) and viewport output execution.

use openrhino_geom::{linear_array, mirror_mesh, polar_array, twist_mesh, TriMesh};

use super::{clamp_u8, clamp_usize, finite_or, merge_two, Evaluator};
use crate::graph::NodeInstance;
use crate::types::PinValue;

impl<'a> Evaluator<'a> {
    pub(super) fn compute_transform_node(
        &mut self,
        node: &NodeInstance,
    ) -> Option<Vec<(String, PinValue)>> {
        let outputs = match node.kind.as_str() {
            // ---- Transform ----------------------------------------------
            "transform.move" => {
                let mut mesh = self.in_geometry(node, "geometry");
                let offset = self.in_vec3(node, "offset");
                mesh.translate(offset);
                vec![("geometry".to_string(), PinValue::Geometry(mesh))]
            }
            "transform.rotate_z" => {
                let mut mesh = self.in_geometry(node, "geometry");
                let angle = finite_or(self.in_f64(node, "angle_deg"), 0.0);
                let center = self.in_vec3(node, "center");
                mesh.rotate_z_deg(angle, center);
                vec![("geometry".to_string(), PinValue::Geometry(mesh))]
            }
            "transform.rotate_axis" => {
                let mut mesh = self.in_geometry(node, "geometry");
                let origin = self.in_vec3(node, "origin");
                let axis = self.in_vec3(node, "axis");
                let angle_deg = finite_or(self.in_f64(node, "angle_deg"), 90.0);
                mesh.rotate_axis(origin, axis, angle_deg);
                vec![("geometry".to_string(), PinValue::Geometry(mesh))]
            }
            "transform.scale" => {
                let mut mesh = self.in_geometry(node, "geometry");
                let factor = self.in_vec3(node, "factor");
                let center = self.in_vec3(node, "center");
                mesh.scale(factor, center);
                vec![("geometry".to_string(), PinValue::Geometry(mesh))]
            }
            "transform.twist" => {
                let mesh = self.in_geometry(node, "geometry");
                let angle = finite_or(self.in_f64(node, "angle_deg"), 0.0);
                vec![(
                    "geometry".to_string(),
                    PinValue::Geometry(twist_mesh(&mesh, angle)),
                )]
            }
            "transform.linear_array" => {
                let mesh = self.in_geometry(node, "geometry");
                let count = clamp_usize(self.in_i64(node, "count"), 1, 128);
                let step = self.in_vec3(node, "step");
                vec![(
                    "geometry".to_string(),
                    PinValue::Geometry(linear_array(&mesh, count, step)),
                )]
            }
            "transform.polar_array" => {
                let mesh = self.in_geometry(node, "geometry");
                let count = clamp_usize(self.in_i64(node, "count"), 1, 128);
                let center = self.in_vec3(node, "center");
                let total = finite_or(self.in_f64(node, "total_angle_deg"), 360.0);
                vec![(
                    "geometry".to_string(),
                    PinValue::Geometry(polar_array(&mesh, count, center, total)),
                )]
            }
            "transform.mirror" => {
                let mesh = self.in_geometry(node, "geometry");
                let origin = self.in_vec3(node, "origin");
                let normal = self.in_vec3(node, "normal");
                vec![(
                    "geometry".to_string(),
                    PinValue::Geometry(mirror_mesh(&mesh, origin, normal)),
                )]
            }
            "transform.merge" => {
                let a = self.in_geometry(node, "a");
                let b = self.in_geometry(node, "b");
                vec![(
                    "geometry".to_string(),
                    PinValue::Geometry(merge_two(a, b)),
                )]
            }
            _ => return None,
        };
        Some(outputs)
    }

    pub(super) fn execute_viewport(&mut self, node: &NodeInstance) {
        let value = self.resolve_input(node, "geometry");
        let name = self.in_string(node, "name");
        let layer = self.in_string(node, "layer");
        let r = self.in_i64(node, "r");
        let g = self.in_i64(node, "g");
        let b = self.in_i64(node, "b");
        // Explicit color only when set in params or wired; otherwise an
        // upstream mesh color (e.g. from transform.set_color) is preserved
        // instead of being overwritten by viewport defaults.
        let explicit_color = ["r", "g", "b"].iter().any(|pin| {
            node.params.contains_key(*pin)
                || self
                    .incoming
                    .contains_key(&(node.id.clone(), (*pin).to_string()))
        });

        let mut incoming_meshes: Vec<TriMesh> = match value {
            PinValue::Geometry(mesh) => vec![mesh],
            PinValue::GeometryList(list) => list,
            _ => Vec::new(),
        };
        if incoming_meshes.is_empty() {
            self.diagnose(
                Some(&node.id),
                "warning",
                "output.viewport received no geometry.".to_string(),
            );
            return;
        }
        let multiple = incoming_meshes.len() > 1;
        for (index, mut mesh) in incoming_meshes.drain(..).enumerate() {
            if !name.trim().is_empty() {
                mesh.name = if multiple && index > 0 {
                    format!("{name} {index}")
                } else {
                    name.clone()
                };
            } else if mesh.name.trim().is_empty() {
                mesh.name = "Mesh".to_string();
            }
            if !layer.trim().is_empty() {
                mesh.layer = layer.clone();
            } else if mesh.layer.trim().is_empty() {
                mesh.layer = "Default".to_string();
            }
            let preserve_upstream_color = !explicit_color
                && mesh.color != [192, 192, 192]
                && mesh.color != [255, 255, 255];
            if !preserve_upstream_color
                && explicit_color
                && !(r == 0 && g == 0 && b == 0)
            {
                mesh.color = [clamp_u8(r), clamp_u8(g), clamp_u8(b)];
            }
            if mesh.id.trim().is_empty() {
                mesh.id = format!("{}-{index}", node.id);
            }
            self.meshes.push(mesh);
        }
    }
}
