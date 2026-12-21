//! Instances lists node evaluators.
use crate::{graph::NodeInstance, types::PinValue};
use crate::evaluator::Evaluator;
use super::json_point;
use crate::evaluator::{clamp_usize,finite_or,merge_two};
use tomo_geom::{Curve,TriMesh,Vec3};

/// Parses comma-separated Z elevations for `arch.level_stack`, skipping
/// empty or non-finite entries. Falls back to a single level at z = 0.
fn parse_levels(text: &str) -> Vec<f64> {
    let levels: Vec<f64> = text
        .split(',')
        .filter_map(|part| match part.trim().parse::<f64>() {
            Ok(value) if value.is_finite() => Some(value),
            _ => None,
        })
        .collect();
    if levels.is_empty() {
        vec![0.0]
    } else {
        levels
    }
}
/// One placement for `block.instance_array`: translate by `pos` after
/// rotating around Z by `rot_z_deg` and scaling by `scale` (all about
/// the origin, in that order).
#[derive(Debug, Clone, Copy)]
struct InstanceTransform {
    pos: Vec3,
    rot_z_deg: f64,
    scale: Vec3,
}

impl InstanceTransform {
    fn identity() -> Self {
        Self {
            pos: Vec3::zero(),
            rot_z_deg: 0.0,
            scale: Vec3::new(1.0, 1.0, 1.0),
        }
    }
}

/// Parses `block.instance_array` transforms. Each entry may be
/// `[x, y, z]`, `[x, y, z, rot_z_deg]`, or an object
/// `{"pos":[x,y,z], "rot_z":deg, "scale":[sx,sy,sz]}` (scale may also
/// be a single number). Malformed entries are skipped.
fn parse_instance_transforms(text: &str) -> Vec<InstanceTransform> {
    let parsed: serde_json::Value = match serde_json::from_str(text) {
        Ok(value) => value,
        Err(_) => return Vec::new(),
    };
    let serde_json::Value::Array(items) = parsed else {
        return Vec::new();
    };
    let unit = Vec3::new(1.0, 1.0, 1.0);
    let mut transforms = Vec::new();
    for item in &items {
        match item {
            serde_json::Value::Array(_) => {
                if let Some(pos) = json_point(item) {
                    let rot_z_deg = match item {
                        serde_json::Value::Array(coords) if coords.len() >= 4 => coords[3]
                            .as_f64()
                            .filter(|value| value.is_finite())
                            .unwrap_or(0.0),
                        _ => 0.0,
                    };
                    transforms.push(InstanceTransform {
                        pos,
                        rot_z_deg,
                        scale: unit,
                    });
                }
            }
            serde_json::Value::Object(map) => {
                let pos = ["pos", "position", "translation", "origin"]
                    .iter()
                    .find_map(|key| map.get(*key).and_then(json_point))
                    .unwrap_or_else(Vec3::zero);
                let rot_z_deg = [
                    "rot_z",
                    "rot_z_deg",
                    "rotation_z",
                    "rotation_z_deg",
                    "angle_deg",
                ]
                .iter()
                .find_map(|key| {
                    map.get(*key)
                        .and_then(serde_json::Value::as_f64)
                        .filter(|value| value.is_finite())
                })
                .unwrap_or(0.0);
                let scale = match map.get("scale") {
                    Some(serde_json::Value::Array(_)) => {
                        map.get("scale").and_then(json_point).unwrap_or(unit)
                    }
                    Some(value) => value
                        .as_f64()
                        .filter(|value| value.is_finite())
                        .map(|s| Vec3::new(s, s, s))
                        .unwrap_or(unit),
                    None => unit,
                };
                transforms.push(InstanceTransform {
                    pos,
                    rot_z_deg,
                    scale,
                });
            }
            _ => {}
        }
    }
    transforms
}

impl<'a> Evaluator<'a> {

    pub(super) fn compute_instances_lists(&mut self,node:&NodeInstance)->Option<Vec<(String,PinValue)>> {
        let outputs = match node.kind.as_str() {
            // ---- Block instances -----------------------------------------
            "block.instance_array" => {
                let source = self.in_geometry(node, "geometry");
                let transforms =
                    parse_instance_transforms(&self.in_string(node, "transforms_json"));
                if source.positions.is_empty() {
                    self.diagnose(
                        Some(&node.id),
                        "warning",
                        "block.instance_array: geometry is empty.".to_string(),
                    );
                    vec![("geometry".to_string(), PinValue::Geometry(source))]
                } else {
                    let transforms = if transforms.is_empty() {
                        self.diagnose(
                            Some(&node.id),
                            "warning",
                            "block.instance_array: transforms_json has no valid \
                             [x,y,z] / [x,y,z,rot_z] / {pos,rot_z,scale} entries; \
                             placing the source once at the identity."
                                .to_string(),
                        );
                        vec![InstanceTransform::identity()]
                    } else {
                        transforms
                    };
                    let mut merged = TriMesh::new("");
                    for transform in &transforms {
                        let mut copy = source.clone();
                        // Scale, then rotate around Z, then translate.
                        copy.scale(transform.scale, Vec3::zero());
                        if transform.rot_z_deg != 0.0 {
                            copy.rotate_z_deg(transform.rot_z_deg, Vec3::zero());
                        }
                        copy.translate(transform.pos);
                        if transform.scale.x * transform.scale.y * transform.scale.z < 0.0 {
                            for tri in copy.indices.chunks_exact_mut(3) {
                                tri.swap(1, 2);
                            }
                            if !copy.positions.is_empty() && !copy.indices.is_empty() {
                                if copy.positions.len() == copy.indices.len() {
                                    copy.compute_flat_normals();
                                } else {
                                    copy.compute_smooth_normals();
                                }
                            }
                        }
                        merged = merge_two(merged, copy);
                    }
                    merged.name = source.name.clone();
                    merged.color = source.color;
                    merged.opacity = source.opacity;
                    merged.roughness = source.roughness;
                    merged.metalness = source.metalness;
                    vec![("geometry".to_string(), PinValue::Geometry(merged))]
                }
            }
            // ---- Facade level stacking ---------------------------------
            "arch.level_stack" => {
                let source = self.in_geometry(node, "geometry");
                let levels = parse_levels(&self.in_string(node, "levels_csv"));
                let merge = self.in_bool(node, "merge");
                if source.positions.is_empty() {
                    self.diagnose(
                        Some(&node.id),
                        "warning",
                        "arch.level_stack: geometry is empty.".to_string(),
                    );
                    vec![
                        (
                            "geometry".to_string(),
                            PinValue::Geometry(
                                TriMesh::new(source.name.clone()).with_color(source.color),
                            ),
                        ),
                        ("list".to_string(), PinValue::GeometryList(Vec::new())),
                    ]
                } else {
                    let list: Vec<TriMesh> = levels
                        .iter()
                        .map(|&z| {
                            let mut copy = source.clone();
                            copy.translate(Vec3::new(0.0, 0.0, z));
                            copy
                        })
                        .collect();
                    let geometry = if merge {
                        let mut merged = list
                            .iter()
                            .fold(TriMesh::new(""), |acc, mesh| merge_two(acc, mesh.clone()));
                        merged.name = source.name.clone();
                        merged.color = source.color;
                        merged
                    } else {
                        TriMesh::new(source.name.clone()).with_color(source.color)
                    };
                    vec![
                        ("geometry".to_string(), PinValue::Geometry(geometry)),
                        ("list".to_string(), PinValue::GeometryList(list)),
                    ]
                }
            }
            // ---- Facade orientation (tilt, facing, origin) -------------
            "transform.orient" => {
                let mut mesh = self.in_geometry(node, "geometry");
                let origin = self.in_vec3(node, "origin");
                let facing_deg = finite_or(self.in_f64(node, "facing_deg"), 0.0);
                let tilt_deg = finite_or(self.in_f64(node, "tilt_deg"), 0.0);
                mesh.rotate_axis(Vec3::zero(), Vec3::unit_x(), tilt_deg);
                mesh.rotate_axis(Vec3::zero(), Vec3::unit_z(), facing_deg);
                mesh.translate(origin);
                vec![("geometry".to_string(), PinValue::Geometry(mesh))]
            }
            // ---- Two-axis replication ----------------------------------
            "list.array_2d" => {
                let source = self.in_geometry(node, "geometry");
                let count_x = clamp_usize(self.in_i64(node, "count_x"), 0, 128);
                let count_y = clamp_usize(self.in_i64(node, "count_y"), 0, 128);
                let step_x = finite_or(self.in_f64(node, "step_x"), 3.6);
                let step_y = finite_or(self.in_f64(node, "step_y"), 0.0);
                let step_z = finite_or(self.in_f64(node, "step_z"), 3.2);
                let merge = self.in_bool(node, "merge");
                if source.positions.is_empty() {
                    self.diagnose(
                        Some(&node.id),
                        "warning",
                        "list.array_2d: geometry is empty.".to_string(),
                    );
                    vec![
                        (
                            "geometry".to_string(),
                            PinValue::Geometry(TriMesh::new(source.name.clone())),
                        ),
                        ("list".to_string(), PinValue::GeometryList(Vec::new())),
                    ]
                } else if count_x == 0 || count_y == 0 {
                    vec![
                        (
                            "geometry".to_string(),
                            PinValue::Geometry(TriMesh::new(source.name.clone())),
                        ),
                        ("list".to_string(), PinValue::GeometryList(Vec::new())),
                    ]
                } else {
                    // Translation is (ix * step_x, iy * step_y, iy * step_z):
                    // with step_z = 0 this is a horizontal plan grid, with
                    // step_y = 0 it stacks a vertical facade elevation.
                    let mut list: Vec<TriMesh> = Vec::with_capacity(count_x * count_y);
                    for iy in 0..count_y {
                        for ix in 0..count_x {
                            let mut copy = source.clone();
                            copy.translate(Vec3::new(
                                ix as f64 * step_x,
                                iy as f64 * step_y,
                                iy as f64 * step_z,
                            ));
                            list.push(copy);
                        }
                    }
                    let merged = if merge {
                        list.iter()
                            .fold(TriMesh::new(""), |acc, mesh| merge_two(acc, mesh.clone()))
                    } else {
                        TriMesh::new(source.name.clone()).with_color(source.color)
                    };
                    vec![
                        ("geometry".to_string(), PinValue::Geometry(merged)),
                        ("list".to_string(), PinValue::GeometryList(list)),
                    ]
                }
            }
            // ---- Collect curves / geometry, non-uniform scale ----------
            "list.collect_curves" => {
                let mut curves: Vec<Curve> = Vec::new();
                for pin in ["list_a", "list_b"] {
                    for curve in self.in_curve_list(node, pin) {
                        if !curve.points.is_empty() {
                            curves.push(curve);
                        }
                    }
                }
                for pin in [
                    "c0", "c1", "c2", "c3", "c4", "c5", "c6", "c7", "c8", "c9", "c10", "c11",
                ] {
                    match self.resolve_input(node, pin) {
                        PinValue::Curve(curve) => {
                            if !curve.points.is_empty() {
                                curves.push(curve);
                            }
                        }
                        PinValue::CurveList(list) => {
                            curves
                                .extend(list.into_iter().filter(|curve| !curve.points.is_empty()));
                        }
                        _ => {}
                    }
                }
                let count = curves.len() as i64;
                vec![
                    ("curves".to_string(), PinValue::CurveList(curves)),
                    ("count".to_string(), PinValue::Int(count)),
                ]
            }
            "list.collect_geometry" => {
                let mut list: Vec<TriMesh> = Vec::new();
                match self.resolve_input(node, "list_a") {
                    PinValue::GeometryList(values) => {
                        list.extend(values.into_iter().filter(|mesh| !mesh.positions.is_empty()));
                    }
                    PinValue::Geometry(mesh) => {
                        if !mesh.positions.is_empty() {
                            list.push(mesh);
                        }
                    }
                    _ => {}
                }
                for pin in ["g0", "g1", "g2", "g3", "g4", "g5", "g6", "g7"] {
                    match self.resolve_input(node, pin) {
                        PinValue::Geometry(mesh) => {
                            if !mesh.positions.is_empty() {
                                list.push(mesh);
                            }
                        }
                        PinValue::GeometryList(values) => {
                            list.extend(
                                values.into_iter().filter(|mesh| !mesh.positions.is_empty()),
                            );
                        }
                        _ => {}
                    }
                }
                let merge = self.in_bool(node, "merge");
                let geometry = if merge {
                    let name = list
                        .iter()
                        .find(|mesh| !mesh.name.trim().is_empty())
                        .map(|mesh| mesh.name.clone())
                        .unwrap_or_default();
                    let color = list
                        .iter()
                        .find(|mesh| mesh.color != [192, 192, 192])
                        .map(|mesh| mesh.color)
                        .unwrap_or([192, 192, 192]);
                    let mut merged = list
                        .iter()
                        .fold(TriMesh::new(""), |acc, mesh| merge_two(acc, mesh.clone()));
                    if !merged.positions.is_empty() {
                        merged.name = name;
                        merged.color = color;
                    }
                    merged
                } else {
                    TriMesh::new("")
                };
                vec![
                    ("list".to_string(), PinValue::GeometryList(list)),
                    ("geometry".to_string(), PinValue::Geometry(geometry)),
                ]
            }
            "transform.scale_xyz" => {
                let mut mesh = self.in_geometry(node, "geometry");
                let sx = finite_or(self.in_f64(node, "sx"), 1.0);
                let sy = finite_or(self.in_f64(node, "sy"), 1.0);
                let sz = finite_or(self.in_f64(node, "sz"), 1.0);
                let center = self.in_vec3(node, "center");
                mesh.scale(Vec3::new(sx, sy, sz), center);
                if sx * sy * sz < 0.0 {
                    for tri in mesh.indices.chunks_exact_mut(3) {
                        tri.swap(1, 2);
                    }
                }
                if !mesh.positions.is_empty() && !mesh.indices.is_empty() {
                    if mesh.positions.len() == mesh.indices.len() {
                        mesh.compute_flat_normals();
                    } else {
                        mesh.compute_smooth_normals();
                    }
                }
                vec![("geometry".to_string(), PinValue::Geometry(mesh))]
            }
            _ => return None,
        };
        Some(outputs)
    }
}
