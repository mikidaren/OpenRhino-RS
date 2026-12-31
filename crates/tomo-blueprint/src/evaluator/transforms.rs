//! Transform pure node evaluators (move, rotate, scale, mirror, twist, arrays,
//! merge) and viewport output execution.

use tomo_geom::{
    bend_mesh, cage_edit_ffd, linear_array, mirror_mesh, polar_array, shear_mesh, stretch_mesh,
    taper_mesh, twist_mesh, GeomError, TriMesh, Vec3,
};

use super::{clamp_u8, clamp_usize, finite_or, merge_two, pin_as_mesh, Evaluator};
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
                // Polymorphic (TS parity): dispatch on the resolved pin
                // value, not the catalog pin type. A `Curve` input (e.g.
                // from `curve.rectangle`, wired into the `geometry` pin)
                // stays a `Curve` — translated points with `closed`/`kind`
                // intact — so a downstream Curve consumer such as
                // `solid.extrude` can still consume it. Every other input
                // keeps the legacy geometry path below (`TriMesh::translate`
                // touches only positions/edges, leaving normals and all
                // mesh properties untouched).
                let input = self.resolve_input(node, "geometry");
                let offset = self.in_vec3(node, "offset");
                match input {
                    PinValue::Curve(curve) => vec![(
                        "geometry".to_string(),
                        PinValue::Curve(curve.translate(offset)),
                    )],
                    value => {
                        let mut mesh =
                            pin_as_mesh(&value).unwrap_or_else(|| TriMesh::new(""));
                        mesh.translate(offset);
                        vec![("geometry".to_string(), PinValue::Geometry(mesh))]
                    }
                }
            }
            "transform.rotate_z" => {
                let input = self.resolve_input(node, "geometry");
                let angle = finite_or(self.in_f64(node, "angle_deg"), 0.0);
                let center = self.in_vec3(node, "center");
                let rotated = match input {
                    PinValue::Curve(curve) => PinValue::Curve(curve.rotate_axis(center, Vec3::unit_z(), angle)),
                    value => {
                        let mut mesh = pin_as_mesh(&value).unwrap_or_else(super::empty_mesh);
                        mesh.rotate_z_deg(angle, center);
                        PinValue::Geometry(mesh)
                    }
                };
                vec![("geometry".to_string(), rotated)]
            }
            "transform.rotate_axis" => {
                let input = self.resolve_input(node, "geometry");
                let origin = self.in_vec3(node, "origin");
                let axis = self.in_vec3(node, "axis");
                let angle_deg = finite_or(self.in_f64(node, "angle_deg"), 90.0);
                let rotated = match input {
                    PinValue::Curve(curve) => PinValue::Curve(curve.rotate_axis(origin, axis, angle_deg)),
                    value => {
                        let mut mesh = pin_as_mesh(&value).unwrap_or_else(super::empty_mesh);
                        mesh.rotate_axis(origin, axis, angle_deg);
                        PinValue::Geometry(mesh)
                    }
                };
                vec![("geometry".to_string(), rotated)]
            }
            "transform.scale" => {
                let input = self.resolve_input(node, "geometry");
                let factor = self.resolve_input(node, "factor");
                let center = self.in_vec3(node, "center");
                let scaled = match input {
                    PinValue::Curve(curve) => {
                        use tomo_geom::CurveKind;
                        // A nonsingular diagonal map preserves straight segments,
                        // but would mislabel a deformed Circle as a Circle.
                        let linear = matches!(curve.kind, CurveKind::Line | CurveKind::Polyline);
                        let factors = factor.as_vec3().or_else(|| {
                            factor.as_f64().map(|k| Vec3::new(k, k, k))
                        });
                        if let Some(v) = factors.filter(|v| {
                            [v.x, v.y, v.z].iter().all(|k| k.is_finite() && *k != 0.0)
                                && (linear || (v.x == v.y && v.y == v.z))
                        }) {
                            PinValue::Curve(curve.scale(v, center))
                        } else {
                            self.diagnose(Some(&node.id), "error",
                                "transform.scale.factor: use finite, nonzero factors. Only Line and Polyline support non-uniform scale.".to_string());
                            PinValue::Geometry(super::empty_mesh())
                        }
                    }
                    value => {
                        let mut mesh = pin_as_mesh(&value).unwrap_or_else(super::empty_mesh);
                        mesh.scale(factor.as_vec3().unwrap_or_else(Vec3::zero), center);
                        PinValue::Geometry(mesh)
                    }
                };
                vec![("geometry".to_string(), scaled)]
            }
            "transform.twist" => {
                let input = self.resolve_input(node, "geometry");
                if matches!(input, PinValue::Curve(_)) {
                    self.diagnose(Some(&node.id), "error",
                        "transform.twist.geometry: Twist cannot preserve a Curve. Extrude first, then twist the mesh.".to_string());
                    return Some(vec![("geometry".to_string(), PinValue::Geometry(super::empty_mesh()))]);
                }
                let mesh = pin_as_mesh(&input).unwrap_or_else(super::empty_mesh);
                let angle = finite_or(self.in_f64(node, "angle_deg"), 0.0);
                vec![(
                    "geometry".to_string(),
                    PinValue::Geometry(twist_mesh(&mesh, angle)),
                )]
            }
            "transform.bend" => {
                let mesh = self.in_geometry(node, "geometry");
                let angle = finite_or(self.in_f64(node, "angle_deg"), 90.0);
                let mesh = self.deform_mesh(node, "transform.bend", bend_mesh(&mesh, angle));
                vec![("geometry".to_string(), PinValue::Geometry(mesh))]
            }
            "transform.taper" => {
                let mesh = self.in_geometry(node, "geometry");
                let top_scale = finite_or(self.in_f64(node, "top_scale"), 0.5);
                let mesh = self.deform_mesh(node, "transform.taper", taper_mesh(&mesh, top_scale));
                vec![("geometry".to_string(), PinValue::Geometry(mesh))]
            }
            "transform.stretch" => {
                let mesh = self.in_geometry(node, "geometry");
                let factor = finite_or(self.in_f64(node, "factor"), 2.0);
                let origin = self.in_vec3(node, "origin");
                let axis = self.in_vec3(node, "axis");
                let mesh = self.deform_mesh(
                    node,
                    "transform.stretch",
                    stretch_mesh(&mesh, factor, origin, axis),
                );
                vec![("geometry".to_string(), PinValue::Geometry(mesh))]
            }
            "transform.shear" => {
                let mesh = self.in_geometry(node, "geometry");
                let shear_x = finite_or(self.in_f64(node, "shear_x"), 0.5);
                let shear_y = finite_or(self.in_f64(node, "shear_y"), 0.0);
                let mesh = self.deform_mesh(
                    node,
                    "transform.shear",
                    shear_mesh(&mesh, shear_x, shear_y),
                );
                vec![("geometry".to_string(), PinValue::Geometry(mesh))]
            }
            "transform.cage_edit" => {
                let mesh = self.in_geometry(node, "geometry");
                let origin = self.in_vec3(node, "origin");
                let size = self.in_vec3(node, "size");
                let dx = clamp_usize(self.in_i64(node, "degree_x"), 0, 8);
                let dy = clamp_usize(self.in_i64(node, "degree_y"), 0, 8);
                let dz = clamp_usize(self.in_i64(node, "degree_z"), 0, 8);
                let expected = (dx + 1) * (dy + 1) * (dz + 1);
                let mut displacements: Vec<Vec3> = match self.resolve_input(node, "displacements") {
                    PinValue::Vec3List(values) => values,
                    _ => Vec::new(),
                };
                if displacements.is_empty() {
                    displacements = vec![Vec3::zero(); expected];
                }
                let mesh = self.deform_mesh(
                    node,
                    "transform.cage_edit",
                    cage_edit_ffd(&mesh, origin, size, (dx, dy, dz), &displacements),
                );
                vec![("geometry".to_string(), PinValue::Geometry(mesh))]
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
                let axis = self.in_vec3(node, "axis");
                let result = if axis == Vec3::unit_z() {
                    polar_array(&mesh, count, center, total)
                } else {
                    let mut result = TriMesh::new(&mesh.name);
                    result.layer = mesh.layer.clone();
                    result.color = mesh.color;
                    let denominator = if total.abs() >= 360. - 1e-9 { count } else { count.saturating_sub(1).max(1) };
                    for i in 0..count {
                        let mut copy=mesh.clone();
                        copy.rotate_axis(center,axis,total*i as f64/denominator as f64);
                        result.merge(&copy);
                    }
                    result
                };
                vec![("geometry".to_string(), PinValue::Geometry(result))]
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
                vec![("geometry".to_string(), PinValue::Geometry(merge_two(a, b)))]
            }
            _ => return None,
        };
        Some(outputs)
    }

    /// Maps a fallible mesh deformation result: failures become a node
    /// warning and an empty mesh instead of aborting the graph.
    fn deform_mesh(
        &mut self,
        node: &NodeInstance,
        label: &str,
        result: Result<TriMesh, GeomError>,
    ) -> TriMesh {
        match result {
            Ok(mesh) => mesh,
            Err(e) => {
                self.diagnose(Some(&node.id), "warning", format!("{label}: {e}"));
                TriMesh::new("")
            }
        }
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
            let preserve_upstream_color =
                !explicit_color && mesh.color != [192, 192, 192] && mesh.color != [255, 255, 255];
            if !preserve_upstream_color && explicit_color && !(r == 0 && g == 0 && b == 0) {
                mesh.color = [clamp_u8(r), clamp_u8(g), clamp_u8(b)];
            }
            if mesh.id.trim().is_empty() {
                mesh.id = format!("{}-{index}", node.id);
            }
            self.meshes.push(mesh);
        }
    }
}
