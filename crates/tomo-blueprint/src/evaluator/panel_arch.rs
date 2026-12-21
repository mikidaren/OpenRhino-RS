//! Architecture and panel evaluator dispatch, shared source helpers.
use tomo_geom::{TriMesh,Vec3};
use super::{finite_or,Evaluator};
use crate::{graph::NodeInstance,types::PinValue};
mod materials;
mod solid_mesh;
mod architecture;
mod panel_nurbs;
mod instances_lists;

/// Clamps one RGB channel (given as a float) into `0..=255`.
fn color_channel(value: f64, fallback: f64) -> u8 {
    finite_or(value, fallback).round().clamp(0.0, 255.0) as u8
}

/// Copies name, color and PBR fields from a non-empty `source` mesh
/// onto `mesh`. Used by the CSG / slice nodes so the `a` operand's
/// material survives even when a backend path rebuilds the mesh.
pub(super) fn preserve_pbr_from(mut mesh: TriMesh, source: &TriMesh) -> TriMesh {
    if source.triangle_count() > 0 {
        mesh.color = source.color;
        mesh.opacity = source.opacity;
        mesh.roughness = source.roughness;
        mesh.metalness = source.metalness;
        if !source.name.is_empty() {
            mesh.name = source.name.clone();
        }
    }
    mesh
}

/// Parses one JSON point: `[x, y, z]` array or `{x, y, z}` object.
fn json_point(value: &serde_json::Value) -> Option<Vec3> {
    match value {
        serde_json::Value::Array(coords) if coords.len() >= 3 => {
            let x = coords[0].as_f64()?;
            let y = coords[1].as_f64()?;
            let z = coords[2].as_f64()?;
            if x.is_finite() && y.is_finite() && z.is_finite() {
                Some(Vec3::new(x, y, z))
            } else {
                None
            }
        }
        serde_json::Value::Object(map) => {
            let x = map.get("x")?.as_f64()?;
            let y = map.get("y")?.as_f64()?;
            let z = map.get("z")?.as_f64()?;
            if x.is_finite() && y.is_finite() && z.is_finite() {
                Some(Vec3::new(x, y, z))
            } else {
                None
            }
        }
        _ => None,
    }
}

impl<'a> Evaluator<'a> {
    pub(super) fn compute_panel_arch_node(
        &mut self,
        node: &NodeInstance,
    ) -> Option<Vec<(String, PinValue)>> {
        match node.kind.as_str() {
            "transform.set_color" | "transform.color_pattern" | "material.pbr" => self.compute_materials(node),
            "solid.boolean_union" | "solid.boolean_difference" | "solid.boolean_intersection" | "solid.slice_plane" | "solid.chamfer_box" => self.compute_solid_mesh(node),
            "arch.sweep_profile" | "arch.box_frame" | "arch.window_bay" | "arch.fluted_pier" | "arch.tapered_piloti" | "arch.wall_openings" | "arch.stair_flight" | "arch.extrude_profile" => self.compute_architecture(node),
            "arch.glass_curtain" | "panel.shell" | "panel.diagrid_brep" | "panel.quad_grid" | "panel.diagrid" | "panel.hex_grid" | "panel.louvers" | "nurbs.fillet_corner" | "nurbs.offset_curve" | "nurbs.iso_curve" | "nurbs.curvature_sample" => self.compute_panel_nurbs(node),
            "block.instance_array" | "arch.level_stack" | "transform.orient" | "list.array_2d" | "list.collect_curves" | "list.collect_geometry" | "transform.scale_xyz" => self.compute_instances_lists(node),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests;
