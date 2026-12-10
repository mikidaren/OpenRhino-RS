//! Panelization, kinetic-louver, architectural-primitive, color and
//! 2D-array pure node evaluators.
//!
//! The `panel.*` nodes lift a [`CurveList`] input to exact NURBS curves
//! (same helper as `nurbs.loft`), loft them into a [`NurbsSurface`] and
//! feed that surface to the `openrhino-nurbs` panelization generators
//! (thickened offset shell, quad grid, diagrid, hex grid and kinetic
//! louvers). The `arch.*` nodes are thin, sanitising wrappers around
//! the `openrhino-geom` architectural primitives. `transform.set_color`
//! tags a mesh with an RGB color (and optional name) and
//! `list.array_2d` replicates a geometry over a two-axis grid that can
//! express either a horizontal floor-plate plan or a stacked facade
//! elevation.

use openrhino_geom::{
    csg_difference, csg_intersection, csg_union, make_box_frame, make_extruded_profile,
    make_fluted_pier, make_stair_flight, make_tapered_piloti, make_wall_with_openings,
    make_window_bay, split_mesh_by_plane, sweep_profile_along_path, Curve, CurveKind, TriMesh,
    Vec3,
};
use openrhino_nurbs::{
    nurbs_fillet_corner, nurbs_offset_planar_curve, nurbs_surface_curvature,
    nurbs_surface_iso_curve, offset_surface_shell, panelize_diagrid, panelize_diagrid_brep,
    panelize_hex_grid, panelize_louvers, panelize_quad_grid, surface_from_grid, BrepFace,
    BrepSolid, NurbsCurve, NurbsSurface,
};

use super::nurbs_subd::curve_to_nurbs;
use super::{clamp_usize, finite_or, merge_two, positive_or, Evaluator};
use crate::graph::NodeInstance;
use crate::types::PinValue;

/// Samples a NURBS curve back into a blueprint (`CurveKind::Nurbs`)
/// curve at `samples` evenly spaced parameters (at least 2).
fn sample_nurbs_curve(curve: &NurbsCurve, samples: usize) -> Curve {
    let n = samples.max(2);
    let (u0, u1) = curve.domain();
    let points: Vec<Vec3> = (0..n)
        .map(|i| {
            let t = i as f64 / (n - 1) as f64;
            curve.evaluate(u0 + (u1 - u0) * t)
        })
        .collect();
    Curve {
        points,
        closed: curve.closed,
        kind: CurveKind::Nurbs,
    }
}

/// The empty curve returned alongside a warning by the `nurbs.*`
/// curve nodes when their input cannot be processed.
fn empty_nurbs_curve() -> Curve {
    Curve {
        points: Vec::new(),
        closed: false,
        kind: CurveKind::Nurbs,
    }
}

/// Clamps one RGB channel (given as a float) into `0..=255`.
fn color_channel(value: f64, fallback: f64) -> u8 {
    finite_or(value, fallback).round().clamp(0.0, 255.0) as u8
}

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

/// Default palette for `transform.color_pattern` when the CSV text yields
/// no valid `r,g,b` triple.
const DEFAULT_COLOR_PALETTE: [[u8; 3]; 4] =
    [[204, 62, 52], [226, 182, 52], [46, 98, 168], [58, 138, 88]];

/// Parses a semicolon-separated list of `r,g,b` triples, skipping
/// malformed tuples. Falls back to [`DEFAULT_COLOR_PALETTE`] when no
/// valid triple survives.
fn parse_color_palette(text: &str) -> Vec<[u8; 3]> {
    let mut palette: Vec<[u8; 3]> = Vec::new();
    for tuple in text.split(';') {
        let tuple = tuple.trim();
        if tuple.is_empty() {
            continue;
        }
        let parts: Vec<&str> = tuple.split(',').collect();
        if parts.len() != 3 {
            continue;
        }
        let mut color = [0u8; 3];
        let mut ok = true;
        for (slot, part) in color.iter_mut().zip(parts.iter()) {
            match part.trim().parse::<f64>() {
                Ok(value) if value.is_finite() => *slot = color_channel(value, 0.0),
                _ => {
                    ok = false;
                    break;
                }
            }
        }
        if ok {
            palette.push(color);
        }
    }
    if palette.is_empty() {
        DEFAULT_COLOR_PALETTE.to_vec()
    } else {
        palette
    }
}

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

/// Appends one face (a triangle, or a quad triangulated as a fan) whose
/// winding is flipped when needed so its normal points along `outward`.
fn push_oriented_face(positions: &[Vec3], indices: &mut Vec<u32>, face: &[u32], outward: Vec3) {
    if face.len() < 3 {
        return;
    }
    let normal = (positions[face[1] as usize] - positions[face[0] as usize])
        .cross(positions[face[2] as usize] - positions[face[0] as usize]);
    let order: Vec<u32> = if normal.dot(outward) < 0.0 {
        face.iter().rev().copied().collect()
    } else {
        face.to_vec()
    };
    for corner in 1..order.len() - 1 {
        indices.extend_from_slice(&[order[0], order[corner], order[corner + 1]]);
    }
}

/// Builds a watertight chamfered box centred at `center`: 6 inset flat
/// faces, 12 rectangular 45-degree edge chamfers and 8 triangular corner
/// chamfers (44 triangles). `bevel` is clamped to at most 45% of the
/// smallest dimension. The result is triangle soup with flat normals,
/// matching `openrhino_geom::make_box`.
fn chamfer_box_mesh(width: f64, depth: f64, height: f64, bevel_in: f64, center: Vec3) -> TriMesh {
    let width = positive_or(width, 2.0);
    let depth = positive_or(depth, 2.0);
    let height = positive_or(height, 2.0);
    let (hx, hy, hz) = (width * 0.5, depth * 0.5, height * 0.5);
    let max_bevel = width.min(depth).min(height) * 0.45;
    let bevel = finite_or(bevel_in, 0.15).clamp(0.0, max_bevel);
    let bevel = if bevel > 1e-9 {
        bevel
    } else {
        max_bevel.min(1e-4)
    };

    // 24 vertices: for every corner (sx, sy, sz) one point on each of the
    // three faces meeting at that corner, inset by `bevel` along the two
    // in-face axes. Vertex index = ((sx_idx*2 + sy_idx)*2 + sz_idx)*3 + axis
    // where axis 0/1/2 picks the X/Y/Z-face point.
    let mut points: Vec<Vec3> = Vec::with_capacity(24);
    for sx in [-1.0f64, 1.0] {
        for sy in [-1.0f64, 1.0] {
            for sz in [-1.0f64, 1.0] {
                points.push(Vec3::new(
                    center.x + sx * hx,
                    center.y + sy * (hy - bevel),
                    center.z + sz * (hz - bevel),
                ));
                points.push(Vec3::new(
                    center.x + sx * (hx - bevel),
                    center.y + sy * hy,
                    center.z + sz * (hz - bevel),
                ));
                points.push(Vec3::new(
                    center.x + sx * (hx - bevel),
                    center.y + sy * (hy - bevel),
                    center.z + sz * hz,
                ));
            }
        }
    }
    let vertex = |sx: i32, sy: i32, sz: i32, axis: u32| -> u32 {
        let sx_idx = usize::try_from(sx + 1).unwrap_or(0) / 2;
        let sy_idx = usize::try_from(sy + 1).unwrap_or(0) / 2;
        let sz_idx = usize::try_from(sz + 1).unwrap_or(0) / 2;
        u32::try_from(((sx_idx * 2 + sy_idx) * 2 + sz_idx) * 3 + axis as usize).unwrap_or(u32::MAX)
    };

    let mut indices: Vec<u32> = Vec::new();
    // 6 inset flat faces.
    for sx in [-1i32, 1] {
        push_oriented_face(
            &points,
            &mut indices,
            &[
                vertex(sx, 1, 1, 0),
                vertex(sx, -1, 1, 0),
                vertex(sx, -1, -1, 0),
                vertex(sx, 1, -1, 0),
            ],
            Vec3::new(f64::from(sx), 0.0, 0.0),
        );
    }
    for sy in [-1i32, 1] {
        push_oriented_face(
            &points,
            &mut indices,
            &[
                vertex(1, sy, 1, 1),
                vertex(1, sy, -1, 1),
                vertex(-1, sy, -1, 1),
                vertex(-1, sy, 1, 1),
            ],
            Vec3::new(0.0, f64::from(sy), 0.0),
        );
    }
    for sz in [-1i32, 1] {
        push_oriented_face(
            &points,
            &mut indices,
            &[
                vertex(1, 1, sz, 2),
                vertex(-1, 1, sz, 2),
                vertex(-1, -1, sz, 2),
                vertex(1, -1, sz, 2),
            ],
            Vec3::new(0.0, 0.0, f64::from(sz)),
        );
    }
    // 12 edge chamfers.
    for sy in [-1i32, 1] {
        for sz in [-1i32, 1] {
            push_oriented_face(
                &points,
                &mut indices,
                &[
                    vertex(-1, sy, sz, 1),
                    vertex(1, sy, sz, 1),
                    vertex(1, sy, sz, 2),
                    vertex(-1, sy, sz, 2),
                ],
                Vec3::new(0.0, f64::from(sy), f64::from(sz)),
            );
        }
    }
    for sx in [-1i32, 1] {
        for sz in [-1i32, 1] {
            push_oriented_face(
                &points,
                &mut indices,
                &[
                    vertex(sx, -1, sz, 0),
                    vertex(sx, 1, sz, 0),
                    vertex(sx, 1, sz, 2),
                    vertex(sx, -1, sz, 2),
                ],
                Vec3::new(f64::from(sx), 0.0, f64::from(sz)),
            );
        }
    }
    for sx in [-1i32, 1] {
        for sy in [-1i32, 1] {
            push_oriented_face(
                &points,
                &mut indices,
                &[
                    vertex(sx, sy, -1, 0),
                    vertex(sx, sy, 1, 0),
                    vertex(sx, sy, 1, 1),
                    vertex(sx, sy, -1, 1),
                ],
                Vec3::new(f64::from(sx), f64::from(sy), 0.0),
            );
        }
    }
    // 8 corner triangles.
    for sx in [-1i32, 1] {
        for sy in [-1i32, 1] {
            for sz in [-1i32, 1] {
                push_oriented_face(
                    &points,
                    &mut indices,
                    &[
                        vertex(sx, sy, sz, 0),
                        vertex(sx, sy, sz, 1),
                        vertex(sx, sy, sz, 2),
                    ],
                    Vec3::new(f64::from(sx), f64::from(sy), f64::from(sz)),
                );
            }
        }
    }

    // Expand to triangle soup so each face keeps its own flat normal
    // (house style, cf. `make_box`), then flatten the normals.
    let mut mesh = TriMesh::new("ChamferBox");
    mesh.positions = indices
        .iter()
        .map(|&i| points[i as usize].to_f32())
        .collect();
    mesh.indices = (0..u32::try_from(mesh.positions.len()).unwrap_or(u32::MAX)).collect();
    mesh.compute_flat_normals();
    mesh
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
    /// Reads a `Vec3List` input, accepting a single `Vec3` as a
    /// singleton list (same broadcasting as the list nodes).
    fn in_points_list(&mut self, node: &NodeInstance, pin_id: &str) -> Vec<Vec3> {
        match self.resolve_input(node, pin_id) {
            PinValue::Vec3List(values) => values,
            PinValue::Vec3(value) => vec![value],
            _ => Vec::new(),
        }
    }

    /// Lifts the node's `curves` input to NURBS curves and lofts them
    /// into one surface. Warns and returns `None` when fewer than two
    /// non-empty curves survive the lift.
    fn loft_surface_for_panel(&mut self, node: &NodeInstance) -> Option<NurbsSurface> {
        let curves = self.in_curve_list(node, "curves");
        let sections: Vec<NurbsCurve> = curves.iter().filter_map(curve_to_nurbs).collect();
        if sections.len() < 2 {
            self.diagnose(
                Some(&node.id),
                "warning",
                format!(
                    "{}: at least two non-empty curves are required to loft a surface.",
                    node.kind
                ),
            );
            return None;
        }
        Some(NurbsSurface::loft(&sections))
    }

    /// Builds a NURBS surface directly from the rectangular grid of
    /// control points given by the node's `curves` input (one curve
    /// per row, via `surface_from_grid`). Warns and returns `None`
    /// when fewer than two curves, or curves of unequal length (< 2
    /// points), are supplied.
    fn grid_surface_for_nurbs(&mut self, node: &NodeInstance) -> Option<NurbsSurface> {
        let curves: Vec<Curve> = self
            .in_curve_list(node, "curves")
            .into_iter()
            .filter(|curve| !curve.points.is_empty())
            .collect();
        if curves.len() >= 2
            && curves
                .iter()
                .all(|curve| curve.points.len() == curves[0].points.len())
            && curves[0].points.len() >= 2
        {
            let grid: Vec<Vec<Vec3>> = curves.iter().map(|curve| curve.points.clone()).collect();
            match surface_from_grid(&grid, 3, 3) {
                Ok(surface) => Some(surface),
                Err(error) => {
                    self.diagnose(
                        Some(&node.id),
                        "warning",
                        format!(
                            "{}: could not build a grid surface from the curves ({error}).",
                            node.kind
                        ),
                    );
                    None
                }
            }
        } else {
            self.diagnose(
                Some(&node.id),
                "warning",
                format!(
                    "{}: at least two curves with equal, non-zero point counts \
                     are required to build a grid surface.",
                    node.kind
                ),
            );
            None
        }
    }

    pub(super) fn compute_panel_arch_node(
        &mut self,
        node: &NodeInstance,
    ) -> Option<Vec<(String, PinValue)>> {
        let outputs = match node.kind.as_str() {
            // ---- Color tagging -----------------------------------------
            "transform.set_color" => {
                // `in_geometry` merges a wired `GeometryList` into one
                // mesh, so list inputs are handled gracefully too.
                let mut mesh = self.in_geometry(node, "geometry");
                let r = color_channel(self.in_f64(node, "r"), 220.0);
                let g = color_channel(self.in_f64(node, "g"), 220.0);
                let b = color_channel(self.in_f64(node, "b"), 225.0);
                let name = self.in_string(node, "name");
                mesh.color = [r, g, b];
                if !name.trim().is_empty() {
                    mesh.name = name;
                }
                vec![("geometry".to_string(), PinValue::Geometry(mesh))]
            }
            // ---- Color pattern over a geometry list --------------------
            "transform.color_pattern" => {
                let mut list = match self.resolve_input(node, "list") {
                    PinValue::GeometryList(values) => values,
                    PinValue::Geometry(mesh) => vec![mesh],
                    _ => Vec::new(),
                };
                let palette = parse_color_palette(&self.in_string(node, "palette_csv"));
                let stride = self.in_i64(node, "stride").max(1) as usize;
                for (idx, mesh) in list.iter_mut().enumerate() {
                    mesh.color = palette[(idx / stride) % palette.len()];
                }
                vec![("list".to_string(), PinValue::GeometryList(list))]
            }
            // ---- PBR material tagging ----------------------------------
            "material.pbr" => {
                let mut mesh = self.in_geometry(node, "geometry");
                let r = finite_or(self.in_f64(node, "r"), -1.0);
                let g = finite_or(self.in_f64(node, "g"), -1.0);
                let b = finite_or(self.in_f64(node, "b"), -1.0);
                if r >= 0.0 && g >= 0.0 && b >= 0.0 {
                    mesh.color = [
                        color_channel(r, 0.0),
                        color_channel(g, 0.0),
                        color_channel(b, 0.0),
                    ];
                }
                let opacity = finite_or(self.in_f64(node, "opacity"), 1.0) as f32;
                let roughness = finite_or(self.in_f64(node, "roughness"), 0.55) as f32;
                let metalness = finite_or(self.in_f64(node, "metalness"), 0.0) as f32;
                let name = self.in_string(node, "name");
                mesh = mesh.with_pbr(opacity, roughness, metalness);
                if !name.is_empty() {
                    mesh.name = name;
                }
                vec![("geometry".to_string(), PinValue::Geometry(mesh))]
            }
            // ---- CSG booleans (preserve a's material) --------------------
            "solid.boolean_union" => {
                let a = self.in_geometry(node, "a");
                let b = self.in_geometry(node, "b");
                let mesh = preserve_pbr_from(csg_union(&a, &b), &a);
                vec![("geometry".to_string(), PinValue::Geometry(mesh))]
            }
            "solid.boolean_difference" => {
                let a = self.in_geometry(node, "a");
                let b = self.in_geometry(node, "b");
                let mesh = preserve_pbr_from(csg_difference(&a, &b), &a);
                vec![("geometry".to_string(), PinValue::Geometry(mesh))]
            }
            "solid.boolean_intersection" => {
                let a = self.in_geometry(node, "a");
                let b = self.in_geometry(node, "b");
                let mesh = preserve_pbr_from(csg_intersection(&a, &b), &a);
                vec![("geometry".to_string(), PinValue::Geometry(mesh))]
            }
            // ---- Slice by a plane ----------------------------------------
            "solid.slice_plane" => {
                let mesh = self.in_geometry(node, "geometry");
                let origin = self.in_vec3(node, "origin");
                let normal = self.in_vec3(node, "normal");
                let cap = self.in_bool(node, "cap");
                let (front, back) = split_mesh_by_plane(&mesh, origin, normal, cap);
                vec![
                    (
                        "front".to_string(),
                        PinValue::Geometry(preserve_pbr_from(front, &mesh)),
                    ),
                    (
                        "back".to_string(),
                        PinValue::Geometry(preserve_pbr_from(back, &mesh)),
                    ),
                ]
            }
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
            "arch.glass_curtain" => {
                let u_divs = clamp_usize(self.in_i64(node, "u_divs"), 1, 128);
                let v_divs = clamp_usize(self.in_i64(node, "v_divs"), 1, 128);
                let mullion_w = positive_or(self.in_f64(node, "mullion_w"), 0.08);
                let mullion_d = positive_or(self.in_f64(node, "mullion_d"), 0.15);
                let glass_opacity = finite_or(self.in_f64(node, "glass_opacity"), 0.42);
                let glass_color = [
                    color_channel(self.in_f64(node, "glass_r"), 148.0),
                    color_channel(self.in_f64(node, "glass_g"), 198.0),
                    color_channel(self.in_f64(node, "glass_b"), 228.0),
                ];
                let frame_color = [
                    color_channel(self.in_f64(node, "frame_r"), 52.0),
                    color_channel(self.in_f64(node, "frame_g"), 58.0),
                    color_channel(self.in_f64(node, "frame_b"), 66.0),
                ];
                let curves: Vec<Curve> = self
                    .in_curve_list(node, "curves")
                    .into_iter()
                    .filter(|curve| !curve.points.is_empty())
                    .collect();
                // Prefer a control-point grid surface when every curve
                // shares one point count; otherwise fall back to lofting.
                let grid_surface = if curves.len() >= 2
                    && curves
                        .iter()
                        .all(|curve| curve.points.len() == curves[0].points.len())
                    && curves[0].points.len() >= 2
                {
                    let grid: Vec<Vec<Vec3>> =
                        curves.iter().map(|curve| curve.points.clone()).collect();
                    surface_from_grid(&grid, 3, 3).ok()
                } else {
                    None
                };
                let surface = match grid_surface {
                    Some(surface) => Some(surface),
                    None => self.loft_surface_for_panel(node),
                };
                let (frames, glass) = match surface {
                    Some(surface) => {
                        panelize_quad_grid(&surface, u_divs, v_divs, mullion_w, mullion_d, true)
                    }
                    None => (TriMesh::new(""), TriMesh::new("")),
                };
                let frames = frames.with_color(frame_color).with_pbr(1.0, 0.28, 0.65);
                let glass =
                    glass
                        .with_color(glass_color)
                        .with_pbr(glass_opacity as f32, 0.08, 0.08);
                vec![
                    ("frames".to_string(), PinValue::Geometry(frames)),
                    ("glass".to_string(), PinValue::Geometry(glass)),
                ]
            }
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
            // ---- Chamfered box solid -----------------------------------
            "solid.chamfer_box" => {
                let width = positive_or(self.in_f64(node, "width"), 2.0);
                let depth = positive_or(self.in_f64(node, "depth"), 2.0);
                let height = positive_or(self.in_f64(node, "height"), 2.0);
                let bevel = finite_or(self.in_f64(node, "bevel"), 0.15);
                let center = self.in_vec3(node, "center");
                vec![(
                    "geometry".to_string(),
                    PinValue::Geometry(chamfer_box_mesh(width, depth, height, bevel, center)),
                )]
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
            // ---- Panelization on a lofted NURBS surface ----------------
            "panel.shell" => {
                let thickness = positive_or(self.in_f64(node, "thickness"), 0.6);
                let u_divs = clamp_usize(self.in_i64(node, "u_divs"), 1, 128);
                let v_divs = clamp_usize(self.in_i64(node, "v_divs"), 1, 128);
                // Accepted for catalog compatibility; `NurbsSurface::loft`
                // picks its v-degree internally from the section count.
                let degree_v = clamp_usize(self.in_i64(node, "degree_v"), 1, 3);
                let _ = degree_v;
                match self.loft_surface_for_panel(node) {
                    Some(surf) => {
                        let mesh = offset_surface_shell(&surf, thickness, u_divs, v_divs);
                        // Exact B-Rep of the same shell: trimming the lofted
                        // surface over its natural boundary and offsetting it
                        // keeps every skin exact NURBS for STEP export.
                        let brep = match BrepFace::trimmed(surf.clone(), None, &[], 8) {
                            Ok(face) => BrepSolid::offset_trimmed_shell(
                                &face,
                                thickness,
                                "PanelShell",
                            )
                            .unwrap_or(BrepSolid {
                                name: "PanelShell".to_string(),
                                faces: vec![face],
                                closed: false,
                            }),
                            Err(_) => BrepSolid::from_surface(surf, "PanelShell"),
                        };
                        vec![
                            ("geometry".to_string(), PinValue::Geometry(mesh)),
                            ("brep".to_string(), PinValue::Brep(brep)),
                        ]
                    }
                    None => vec![
                        ("geometry".to_string(), PinValue::Geometry(TriMesh::new(""))),
                        (
                            "brep".to_string(),
                            PinValue::Brep(BrepSolid {
                                name: "PanelShell".to_string(),
                                faces: Vec::new(),
                                closed: false,
                            }),
                        ),
                    ],
                }
            }
            "panel.diagrid_brep" => {
                let u_divs = clamp_usize(self.in_i64(node, "u_divs"), 2, 128);
                let v_divs = clamp_usize(self.in_i64(node, "v_divs"), 2, 128);
                let strut_w = positive_or(self.in_f64(node, "strut_w"), 0.12);
                let strut_d = positive_or(self.in_f64(node, "strut_d"), 0.18);
                let inset_glass = finite_or(self.in_f64(node, "inset_glass"), 0.04).max(0.0);
                // Accept a B-Rep face or a bare NurbsSurface on the `brep`
                // pin; a NurbsSurface wraps into a single full-domain face.
                let face = match self.resolve_input(node, "brep") {
                    PinValue::Brep(solid) => solid.faces.first().cloned(),
                    PinValue::BrepList(list) => {
                        list.first().and_then(|solid| solid.faces.first().cloned())
                    }
                    PinValue::NurbsSurface(surface) => {
                        BrepFace::trimmed(surface, None, &[], 8).ok()
                    }
                    _ => None,
                };
                match face {
                    Some(face) => {
                        let (frame_breps, glass_breps, frames, glass) = panelize_diagrid_brep(
                            &face,
                            u_divs,
                            v_divs,
                            strut_w,
                            strut_d,
                            inset_glass,
                        );
                        vec![
                            (
                                "frames_brep".to_string(),
                                PinValue::BrepList(frame_breps),
                            ),
                            ("glass_brep".to_string(), PinValue::BrepList(glass_breps)),
                            ("frames".to_string(), PinValue::Geometry(frames)),
                            ("glass".to_string(), PinValue::Geometry(glass)),
                        ]
                    }
                    None => {
                        self.diagnose(
                            Some(&node.id),
                            "warning",
                            "panel.diagrid_brep: brep must carry a B-Rep face or a \
                             NurbsSurface."
                                .to_string(),
                        );
                        vec![
                            ("frames_brep".to_string(), PinValue::BrepList(Vec::new())),
                            ("glass_brep".to_string(), PinValue::BrepList(Vec::new())),
                            ("frames".to_string(), PinValue::Geometry(TriMesh::new(""))),
                            ("glass".to_string(), PinValue::Geometry(TriMesh::new(""))),
                        ]
                    }
                }
            }
            "panel.quad_grid" => {
                let u_divs = clamp_usize(self.in_i64(node, "u_divs"), 1, 128);
                let v_divs = clamp_usize(self.in_i64(node, "v_divs"), 1, 128);
                let frame_w = positive_or(self.in_f64(node, "frame_w"), 0.18);
                let frame_d = positive_or(self.in_f64(node, "frame_d"), 0.25);
                let inset_glass = self.in_bool(node, "inset_glass");
                let (frames, glass) = match self.loft_surface_for_panel(node) {
                    Some(surf) => {
                        panelize_quad_grid(&surf, u_divs, v_divs, frame_w, frame_d, inset_glass)
                    }
                    None => (TriMesh::new(""), TriMesh::new("")),
                };
                vec![
                    ("frames".to_string(), PinValue::Geometry(frames)),
                    ("glass".to_string(), PinValue::Geometry(glass)),
                ]
            }
            "panel.diagrid" => {
                let u_divs = clamp_usize(self.in_i64(node, "u_divs"), 1, 128);
                let v_divs = clamp_usize(self.in_i64(node, "v_divs"), 1, 128);
                let strut_w = positive_or(self.in_f64(node, "strut_w"), 0.22);
                let strut_d = positive_or(self.in_f64(node, "strut_d"), 0.32);
                let inset_glass = self.in_bool(node, "inset_glass");
                let (frames, glass) = match self.loft_surface_for_panel(node) {
                    Some(surf) => {
                        panelize_diagrid(&surf, u_divs, v_divs, strut_w, strut_d, inset_glass)
                    }
                    None => (TriMesh::new(""), TriMesh::new("")),
                };
                vec![
                    ("frames".to_string(), PinValue::Geometry(frames)),
                    ("glass".to_string(), PinValue::Geometry(glass)),
                ]
            }
            "panel.hex_grid" => {
                let u_divs = clamp_usize(self.in_i64(node, "u_divs"), 1, 128);
                let v_divs = clamp_usize(self.in_i64(node, "v_divs"), 1, 128);
                let frame_w = positive_or(self.in_f64(node, "frame_w"), 0.20);
                let frame_d = positive_or(self.in_f64(node, "frame_d"), 0.28);
                let inset_glass = self.in_bool(node, "inset_glass");
                let (frames, glass) = match self.loft_surface_for_panel(node) {
                    Some(surf) => {
                        panelize_hex_grid(&surf, u_divs, v_divs, frame_w, frame_d, inset_glass)
                    }
                    None => (TriMesh::new(""), TriMesh::new("")),
                };
                vec![
                    ("frames".to_string(), PinValue::Geometry(frames)),
                    ("glass".to_string(), PinValue::Geometry(glass)),
                ]
            }
            "panel.louvers" => {
                let u_divs = clamp_usize(self.in_i64(node, "u_divs"), 1, 128);
                let v_divs = clamp_usize(self.in_i64(node, "v_divs"), 1, 128);
                let blade_d = positive_or(self.in_f64(node, "blade_d"), 0.65);
                let blade_t = positive_or(self.in_f64(node, "blade_t"), 0.06);
                let open_angle_deg = finite_or(self.in_f64(node, "open_angle_deg"), 35.0);
                let along_u = self.in_bool(node, "along_u");
                let mesh = match self.loft_surface_for_panel(node) {
                    Some(surf) => panelize_louvers(
                        &surf,
                        u_divs,
                        v_divs,
                        blade_d,
                        blade_t,
                        open_angle_deg.to_radians(),
                        along_u,
                    ),
                    None => TriMesh::new(""),
                };
                vec![("geometry".to_string(), PinValue::Geometry(mesh))]
            }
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
            // ---- NURBS engineering curves & surface samples ----------
            "nurbs.fillet_corner" => {
                let p0 = self.in_vec3(node, "p0");
                let corner = self.in_vec3(node, "corner");
                let p1 = self.in_vec3(node, "p1");
                let radius = finite_or(self.in_f64(node, "radius"), 1.0);
                let samples = clamp_usize(self.in_i64(node, "samples"), 2, 512);
                match nurbs_fillet_corner(p0, corner, p1, radius) {
                    Some((t0, t1, arc)) => vec![
                        (
                            "curve".to_string(),
                            PinValue::Curve(sample_nurbs_curve(&arc, samples)),
                        ),
                        ("t0".to_string(), PinValue::Vec3(t0)),
                        ("t1".to_string(), PinValue::Vec3(t1)),
                    ],
                    None => {
                        self.diagnose(
                            Some(&node.id),
                            "warning",
                            format!(
                                "nurbs.fillet_corner: cannot fillet this corner with \
                                 radius {radius} (degenerate/collinear segments or the \
                                 tangent length exceeds a segment); returning an empty \
                                 curve with t0 = t1 = corner."
                            ),
                        );
                        vec![
                            ("curve".to_string(), PinValue::Curve(empty_nurbs_curve())),
                            ("t0".to_string(), PinValue::Vec3(corner)),
                            ("t1".to_string(), PinValue::Vec3(corner)),
                        ]
                    }
                }
            }
            "nurbs.offset_curve" => {
                let curve = self.in_curve(node, "curve");
                let distance = finite_or(self.in_f64(node, "distance"), 0.5);
                let samples = clamp_usize(self.in_i64(node, "samples"), 2, 512);
                match curve_to_nurbs(&curve) {
                    Some(nurbs) => {
                        let offset = nurbs_offset_planar_curve(&nurbs, distance, samples);
                        vec![(
                            "curve".to_string(),
                            PinValue::Curve(sample_nurbs_curve(&offset, samples)),
                        )]
                    }
                    None => {
                        self.diagnose(
                            Some(&node.id),
                            "warning",
                            "nurbs.offset_curve: input curve has fewer than two \
                             finite points; returning an empty curve."
                                .to_string(),
                        );
                        vec![("curve".to_string(), PinValue::Curve(empty_nurbs_curve()))]
                    }
                }
            }
            "nurbs.iso_curve" => {
                let along_u = self.in_bool(node, "along_u");
                let param = finite_or(self.in_f64(node, "param"), 0.5);
                let samples = clamp_usize(self.in_i64(node, "samples"), 2, 512);
                match self.grid_surface_for_nurbs(node) {
                    Some(surface) => {
                        let iso = nurbs_surface_iso_curve(&surface, along_u, param, samples);
                        vec![(
                            "curve".to_string(),
                            PinValue::Curve(sample_nurbs_curve(&iso, samples)),
                        )]
                    }
                    None => {
                        vec![("curve".to_string(), PinValue::Curve(empty_nurbs_curve()))]
                    }
                }
            }
            "nurbs.curvature_sample" => {
                let u = finite_or(self.in_f64(node, "u"), 0.5);
                let v = finite_or(self.in_f64(node, "v"), 0.5);
                match self.grid_surface_for_nurbs(node) {
                    Some(surface) => {
                        let sample = nurbs_surface_curvature(&surface, u, v);
                        vec![
                            ("point".to_string(), PinValue::Vec3(sample.point)),
                            ("normal".to_string(), PinValue::Vec3(sample.normal)),
                            ("gaussian".to_string(), PinValue::Float(sample.gaussian)),
                            ("mean".to_string(), PinValue::Float(sample.mean)),
                        ]
                    }
                    None => vec![
                        ("point".to_string(), PinValue::Vec3(Vec3::zero())),
                        (
                            "normal".to_string(),
                            PinValue::Vec3(Vec3::new(0.0, 0.0, 1.0)),
                        ),
                        ("gaussian".to_string(), PinValue::Float(0.0)),
                        ("mean".to_string(), PinValue::Float(0.0)),
                    ],
                }
            }
            _ => return None,
        };
        Some(outputs)
    }
}

#[cfg(test)]
mod tests {
    use super::super::{evaluate_graph, Evaluator};
    use super::*;
    use crate::graph::{BlueprintGraph, NodeInstance, Wire};
    use openrhino_geom::{Curve, CurveKind};

    fn node(id: &str, kind: &str, params: Vec<(&str, PinValue)>) -> NodeInstance {
        NodeInstance {
            id: id.to_string(),
            kind: kind.to_string(),
            position: [0.0, 0.0],
            params: params
                .into_iter()
                .map(|(k, v)| (k.to_string(), v))
                .collect(),
            label: None,
        }
    }

    fn wire(id: &str, from_node: &str, from_pin: &str, to_node: &str, to_pin: &str) -> Wire {
        Wire {
            id: id.to_string(),
            from_node: from_node.to_string(),
            from_pin: from_pin.to_string(),
            to_node: to_node.to_string(),
            to_pin: to_pin.to_string(),
        }
    }

    fn graph(name: &str, nodes: Vec<NodeInstance>, wires: Vec<Wire>) -> BlueprintGraph {
        BlueprintGraph {
            version: "1.0".to_string(),
            name: name.to_string(),
            description: "Panel/arch node test".to_string(),
            nodes,
            wires,
        }
    }

    fn output_value(graph: &BlueprintGraph, node_id: &str, pin_id: &str) -> PinValue {
        let mut evaluator = Evaluator::new(graph);
        evaluator.evaluate_output(node_id, pin_id)
    }

    fn geometry_output(graph: &BlueprintGraph, node_id: &str, pin: &str) -> TriMesh {
        match output_value(graph, node_id, pin) {
            PinValue::Geometry(mesh) => mesh,
            other => panic!("expected Geometry from '{node_id}.{pin}', got {other:?}"),
        }
    }

    fn assert_valid_mesh(mesh: &TriMesh) {
        assert!(
            mesh.triangle_count() > 0,
            "mesh '{}' has no triangles",
            mesh.name
        );
        assert_eq!(mesh.indices.len() % 3, 0, "index count not a multiple of 3");
        assert!(
            mesh.indices
                .iter()
                .all(|&i| (i as usize) < mesh.positions.len()),
            "index out of range"
        );
        assert!(
            mesh.positions
                .iter()
                .all(|p| p.iter().all(|x| x.is_finite())),
            "non-finite position"
        );
    }

    fn curve_output(graph: &BlueprintGraph, node_id: &str, pin: &str) -> Curve {
        match output_value(graph, node_id, pin) {
            PinValue::Curve(curve) => curve,
            other => panic!("expected Curve from '{node_id}.{pin}', got {other:?}"),
        }
    }

    fn vec3_output(graph: &BlueprintGraph, node_id: &str, pin: &str) -> Vec3 {
        match output_value(graph, node_id, pin) {
            PinValue::Vec3(value) => value,
            other => panic!("expected Vec3 from '{node_id}.{pin}', got {other:?}"),
        }
    }

    fn float_output(graph: &BlueprintGraph, node_id: &str, pin: &str) -> f64 {
        match output_value(graph, node_id, pin) {
            PinValue::Float(value) => value,
            other => panic!("expected Float from '{node_id}.{pin}', got {other:?}"),
        }
    }

    /// One horizontal grid row: x = 0, 4, 8 at height `y`, z = 0.
    fn row_curve(y: f64) -> Curve {
        Curve {
            points: vec![
                Vec3::new(0.0, y, 0.0),
                Vec3::new(4.0, y, 0.0),
                Vec3::new(8.0, y, 0.0),
            ],
            closed: false,
            kind: CurveKind::Polyline,
        }
    }

    /// Flat 3x3 control grid: rows at y = 0, 2, 4 in the z = 0 plane.
    fn flat_grid_curves() -> Vec<Curve> {
        vec![row_curve(0.0), row_curve(2.0), row_curve(4.0)]
    }

    /// Curved 5x5 control grid lifting a paraboloid z = 0.25 (x² + y²)
    /// over x, y in -2..=2.
    fn paraboloid_grid_curves() -> Vec<Curve> {
        (-2..=2)
            .map(|j| {
                let y = j as f64;
                Curve {
                    points: (-2..=2)
                        .map(|i| {
                            let x = i as f64;
                            Vec3::new(x, y, 0.25 * (x * x + y * y))
                        })
                        .collect(),
                    closed: false,
                    kind: CurveKind::Polyline,
                }
            })
            .collect()
    }

    fn rect_curve(half: f64, z: f64) -> Curve {
        Curve {
            points: vec![
                Vec3::new(-half, -half, z),
                Vec3::new(half, -half, z),
                Vec3::new(half, half, z),
                Vec3::new(-half, half, z),
            ],
            closed: true,
            kind: CurveKind::Polyline,
        }
    }

    fn box_node(id: &str) -> NodeInstance {
        node(
            id,
            "solid.box",
            vec![
                ("width", PinValue::Float(1.0)),
                ("depth", PinValue::Float(1.0)),
                ("height", PinValue::Float(1.0)),
                ("center", PinValue::Vec3(Vec3::zero())),
            ],
        )
    }

    #[test]
    fn set_color_tags_mesh_rgb_and_name() {
        let g = graph(
            "Set Color",
            vec![
                box_node("box"),
                node(
                    "tint",
                    "transform.set_color",
                    vec![
                        ("r", PinValue::Float(300.0)),
                        ("g", PinValue::Float(-5.0)),
                        ("b", PinValue::Float(128.0)),
                        ("name", PinValue::String("Tinted".to_string())),
                    ],
                ),
                node("tint_default", "transform.set_color", vec![]),
            ],
            vec![
                wire("w1", "box", "geometry", "tint", "geometry"),
                wire("w2", "box", "geometry", "tint_default", "geometry"),
            ],
        );
        let mesh = geometry_output(&g, "tint", "geometry");
        assert_valid_mesh(&mesh);
        assert_eq!(mesh.triangle_count(), 12);
        // 300 clamps to 255, -5 clamps to 0.
        assert_eq!(mesh.color, [255, 0, 128]);
        assert_eq!(mesh.name, "Tinted");

        // No params: catalog defaults 220/220/225, source name preserved.
        let mesh = geometry_output(&g, "tint_default", "geometry");
        assert_eq!(mesh.color, [220, 220, 225]);
        assert!(!mesh.name.is_empty());

        // A GeometryList input is merged gracefully and still tagged.
        let list_graph = graph(
            "Set Color List",
            vec![node(
                "tint",
                "transform.set_color",
                vec![
                    ("geometry", PinValue::GeometryList(vec![mesh_for_list()])),
                    ("r", PinValue::Float(10.0)),
                    ("g", PinValue::Float(20.0)),
                    ("b", PinValue::Float(30.0)),
                ],
            )],
            vec![],
        );
        let mesh = geometry_output(&list_graph, "tint", "geometry");
        assert_eq!(mesh.color, [10, 20, 30]);
        assert_eq!(mesh.triangle_count(), 12);
    }

    fn mesh_for_list() -> TriMesh {
        let graph = graph("Box Only", vec![box_node("box")], vec![]);
        geometry_output(&graph, "box", "geometry")
    }

    #[test]
    fn panel_shell_and_diagrid_on_lofted_arch() {
        let curves = || PinValue::CurveList(vec![rect_curve(1.0, 0.0), rect_curve(2.0, 3.0)]);
        let graph = graph(
            "Panel Shell And Diagrid",
            vec![
                node(
                    "shell",
                    "panel.shell",
                    vec![
                        ("curves", curves()),
                        ("thickness", PinValue::Float(0.6)),
                        ("u_divs", PinValue::Int(8)),
                        ("v_divs", PinValue::Int(6)),
                        ("degree_v", PinValue::Int(3)),
                    ],
                ),
                node(
                    "diagrid",
                    "panel.diagrid",
                    vec![
                        ("curves", curves()),
                        ("u_divs", PinValue::Int(6)),
                        ("v_divs", PinValue::Int(4)),
                        ("strut_w", PinValue::Float(0.22)),
                        ("strut_d", PinValue::Float(0.32)),
                        ("inset_glass", PinValue::Bool(true)),
                    ],
                ),
            ],
            vec![],
        );

        let shell = geometry_output(&graph, "shell", "geometry");
        assert_valid_mesh(&shell);
        let (volume, _) = openrhino_geom::mesh_volume_and_area(&shell);
        assert!(volume > 0.0, "shell volume {volume}");
        let bbox = shell.bounding_box();
        // Loft spans z 0..3; the 0.6 shell thickens it slightly on both sides.
        assert!(
            bbox.max.z - bbox.min.z > 3.0,
            "shell z extent {}",
            bbox.max.z - bbox.min.z
        );
        assert!(
            bbox.max.z - bbox.min.z < 3.9,
            "shell z extent {}",
            bbox.max.z - bbox.min.z
        );

        let frames = geometry_output(&graph, "diagrid", "frames");
        let glass = geometry_output(&graph, "diagrid", "glass");
        assert_valid_mesh(&frames);
        assert_valid_mesh(&glass);
        assert!(frames.triangle_count() >= 12);
        assert!(glass.triangle_count() >= 8);
    }

    #[test]
    fn panel_shell_emits_exact_brep_and_diagrid_brep_trims_a_face() {
        let curves = || PinValue::CurveList(vec![rect_curve(1.0, 0.0), rect_curve(2.0, 3.0)]);
        let shell_graph = graph(
            "Panel Shell Brep",
            vec![node(
                "shell",
                "panel.shell",
                vec![
                    ("curves", curves()),
                    ("thickness", PinValue::Float(0.6)),
                    ("u_divs", PinValue::Int(8)),
                    ("v_divs", PinValue::Int(6)),
                ],
            )],
            vec![],
        );
        let brep = output_value(&shell_graph, "shell", "brep");
        let brep = brep.as_brep().expect("panel.shell must emit a brep");
        assert!(!brep.faces.is_empty(), "panel.shell brep has no faces");
        let (geometry, _) = openrhino_geom::mesh_volume_and_area(&geometry_output(
            &shell_graph, "shell", "geometry",
        ));
        assert!(geometry > 0.0, "shell geometry volume {geometry}");

        // A planar NurbsSurface face on the `brep` pin is panelized into
        // exact NURBS struts and glass panes clipped to the face domain.
        let surface = openrhino_nurbs::NurbsSurface::plane(openrhino_geom::Plane::xy(), 8.0, 6.0);
        let diagrid = graph(
            "Diagrid Brep",
            vec![node(
                "diagrid",
                "panel.diagrid_brep",
                vec![
                    ("brep", PinValue::NurbsSurface(surface)),
                    ("u_divs", PinValue::Int(4)),
                    ("v_divs", PinValue::Int(4)),
                    ("strut_w", PinValue::Float(0.12)),
                    ("strut_d", PinValue::Float(0.18)),
                    ("inset_glass", PinValue::Float(0.04)),
                ],
            )],
            vec![],
        );
        match output_value(&diagrid, "diagrid", "frames_brep") {
            PinValue::BrepList(list) => {
                assert!(!list.is_empty(), "diagrid frames_brep is empty");
                assert!(list.iter().all(|brep| !brep.faces.is_empty()));
            }
            other => panic!("expected BrepList frames_brep, got {other:?}"),
        }
        match output_value(&diagrid, "diagrid", "glass_brep") {
            PinValue::BrepList(list) => {
                assert!(!list.is_empty(), "diagrid glass_brep is empty");
            }
            other => panic!("expected BrepList glass_brep, got {other:?}"),
        }
        let frames = geometry_output(&diagrid, "diagrid", "frames");
        let glass = geometry_output(&diagrid, "diagrid", "glass");
        assert_valid_mesh(&frames);
        assert_valid_mesh(&glass);
    }

    #[test]
    fn panel_louvers_responds_to_open_angle_deg() {
        let curves = || PinValue::CurveList(vec![rect_curve(2.0, 0.0), rect_curve(2.0, 3.0)]);
        let louver_node = |id: &str, angle: f64| {
            node(
                id,
                "panel.louvers",
                vec![
                    ("curves", curves()),
                    ("u_divs", PinValue::Int(4)),
                    ("v_divs", PinValue::Int(2)),
                    ("blade_d", PinValue::Float(0.65)),
                    ("blade_t", PinValue::Float(0.06)),
                    ("open_angle_deg", PinValue::Float(angle)),
                    ("along_u", PinValue::Bool(true)),
                ],
            )
        };
        let graph = graph(
            "Louvers",
            vec![louver_node("closed", 0.0), louver_node("open", 90.0)],
            vec![],
        );
        let closed = geometry_output(&graph, "closed", "geometry");
        let open = geometry_output(&graph, "open", "geometry");
        assert_valid_mesh(&closed);
        assert_valid_mesh(&open);
        // One 12-triangle blade box per cell in both cases.
        assert_eq!(closed.triangle_count(), 4 * 2 * 12);
        assert_eq!(open.triangle_count(), closed.triangle_count());
        // Rotating the blades by 90 degrees visibly moves the vertices.
        assert_ne!(closed.positions, open.positions);
    }

    #[test]
    fn arch_window_bay_and_fluted_pier_nodes() {
        let graph = graph(
            "Arch Bay And Pier",
            vec![
                node(
                    "bay",
                    "arch.window_bay",
                    vec![
                        ("width", PinValue::Float(3.0)),
                        ("height", PinValue::Float(3.2)),
                        ("recess_depth", PinValue::Float(0.45)),
                        ("frame_w", PinValue::Float(0.12)),
                        ("cols", PinValue::Int(3)),
                        ("rows", PinValue::Int(2)),
                        ("mullion_w", PinValue::Float(0.06)),
                        ("origin", PinValue::Vec3(Vec3::zero())),
                    ],
                ),
                node(
                    "pier",
                    "arch.fluted_pier",
                    vec![
                        ("width", PinValue::Float(0.85)),
                        ("depth", PinValue::Float(0.65)),
                        ("height", PinValue::Float(3.8)),
                        ("flute_depth", PinValue::Float(0.22)),
                        ("segments", PinValue::Int(12)),
                        ("origin", PinValue::Vec3(Vec3::zero())),
                    ],
                ),
            ],
            vec![],
        );
        let frame = geometry_output(&graph, "bay", "frame");
        let glass = geometry_output(&graph, "bay", "glass");
        assert_valid_mesh(&frame);
        assert_valid_mesh(&glass);
        // 4 perimeter boxes + 2 mullions + 1 transom; one glass box.
        assert_eq!(frame.triangle_count(), 7 * 12);
        assert_eq!(glass.triangle_count(), 12);

        let pier = geometry_output(&graph, "pier", "geometry");
        assert_valid_mesh(&pier);
        let bbox = pier.bounding_box();
        assert!((bbox.max.z - bbox.min.z - 3.8).abs() < 1e-4, "pier height");
        assert!((bbox.max.x - bbox.min.x - 0.85).abs() < 1e-4, "pier width");
        assert!((bbox.max.y - bbox.min.y - 0.65).abs() < 1e-4, "pier depth");
    }

    #[test]
    fn arch_wall_openings_parses_csv_and_cuts_voids() {
        let graph = graph(
            "Wall Openings",
            vec![
                node(
                    "wall",
                    "arch.wall_openings",
                    vec![
                        ("length", PinValue::Float(10.0)),
                        ("thickness", PinValue::Float(0.3)),
                        ("height", PinValue::Float(3.2)),
                        (
                            "openings_csv",
                            PinValue::String("1.5,0.9,2.0,1.5;5.5,0.0,1.2,2.2".to_string()),
                        ),
                        ("origin", PinValue::Vec3(Vec3::zero())),
                    ],
                ),
                node(
                    "solid",
                    "arch.wall_openings",
                    vec![
                        ("length", PinValue::Float(10.0)),
                        ("thickness", PinValue::Float(0.3)),
                        ("height", PinValue::Float(3.2)),
                        ("openings_csv", PinValue::String(String::new())),
                    ],
                ),
            ],
            vec![],
        );
        let wall = geometry_output(&graph, "wall", "geometry");
        assert_valid_mesh(&wall);
        // 10*0.3*3.2 - (2*1.5 + 1.2*2.2)*0.3 = 9.6 - 1.692.
        let (volume, _) = openrhino_geom::mesh_volume_and_area(&wall);
        assert!((volume - 7.908).abs() < 1e-3, "wall volume {volume}");

        // Empty CSV is a solid wall.
        let solid = geometry_output(&graph, "solid", "geometry");
        let (volume, _) = openrhino_geom::mesh_volume_and_area(&solid);
        assert!((volume - 9.6).abs() < 1e-3, "solid wall volume {volume}");
    }

    #[test]
    fn list_array_2d_replicates_facade_grid() {
        let graph = graph(
            "Array 2D",
            vec![
                box_node("box"),
                node(
                    "array",
                    "list.array_2d",
                    vec![
                        ("count_x", PinValue::Int(3)),
                        ("count_y", PinValue::Int(2)),
                        ("step_x", PinValue::Float(3.6)),
                        ("step_y", PinValue::Float(0.0)),
                        ("step_z", PinValue::Float(3.2)),
                        ("merge", PinValue::Bool(true)),
                    ],
                ),
                node(
                    "array_split",
                    "list.array_2d",
                    vec![
                        ("count_x", PinValue::Int(3)),
                        ("count_y", PinValue::Int(2)),
                        ("step_x", PinValue::Float(3.6)),
                        ("step_y", PinValue::Float(0.0)),
                        ("step_z", PinValue::Float(3.2)),
                        ("merge", PinValue::Bool(false)),
                    ],
                ),
            ],
            vec![
                wire("w1", "box", "geometry", "array", "geometry"),
                wire("w2", "box", "geometry", "array_split", "geometry"),
            ],
        );

        let source = geometry_output(&graph, "box", "geometry");
        let merged = geometry_output(&graph, "array", "geometry");
        assert_valid_mesh(&merged);
        assert_eq!(merged.triangle_count(), source.triangle_count() * 6);
        assert_eq!(merged.name, source.name);
        assert_eq!(merged.color, source.color);
        // Grid spans x -0.5 .. 2*3.6+0.5 and z -0.5 .. 3.2+0.5 (vertical stack).
        let bbox = merged.bounding_box();
        assert!((bbox.min.x - (-0.5)).abs() < 1e-4, "min.x {}", bbox.min.x);
        assert!((bbox.max.x - 7.7).abs() < 1e-4, "max.x {}", bbox.max.x);
        assert!((bbox.min.z - (-0.5)).abs() < 1e-4, "min.z {}", bbox.min.z);
        assert!((bbox.max.z - 3.7).abs() < 1e-4, "max.z {}", bbox.max.z);

        match output_value(&graph, "array", "list") {
            PinValue::GeometryList(list) => {
                assert_eq!(list.len(), 6);
                for mesh in &list {
                    assert_eq!(mesh.triangle_count(), source.triangle_count());
                    assert_eq!(mesh.name, source.name);
                }
            }
            other => panic!("expected GeometryList from 'array.list', got {other:?}"),
        }

        // merge=false: geometry stays empty, the list still carries the copies.
        let split = geometry_output(&graph, "array_split", "geometry");
        assert!(
            split.positions.is_empty(),
            "unmerged geometry must be empty"
        );
        match output_value(&graph, "array_split", "list") {
            PinValue::GeometryList(list) => assert_eq!(list.len(), 6),
            other => panic!("expected GeometryList, got {other:?}"),
        }

        // The graph also evaluates end-to-end through a viewport.
        let _ = evaluate_graph(&graph);
    }

    #[test]
    fn collect_curves_feeds_panel_shell() {
        let graph = graph(
            "Collect Curves Feeds Panel Shell",
            vec![
                node(
                    "collect",
                    "list.collect_curves",
                    vec![
                        ("list_a", PinValue::CurveList(vec![rect_curve(1.0, 0.0)])),
                        ("c0", PinValue::Curve(rect_curve(2.0, 3.0))),
                    ],
                ),
                node(
                    "shell",
                    "panel.shell",
                    vec![
                        ("thickness", PinValue::Float(0.6)),
                        ("u_divs", PinValue::Int(8)),
                        ("v_divs", PinValue::Int(6)),
                        ("degree_v", PinValue::Int(3)),
                    ],
                ),
            ],
            vec![wire("w1", "collect", "curves", "shell", "curves")],
        );

        // list_a contributes one curve, wired/param c0 one more; the
        // remaining unwired c1..c11 slots (empty defaults) add nothing.
        match output_value(&graph, "collect", "curves") {
            PinValue::CurveList(curves) => {
                assert_eq!(curves.len(), 2);
                assert_eq!(curves[0].points.len(), 4);
                assert_eq!(curves[1].points.len(), 4);
            }
            other => panic!("expected CurveList from 'collect.curves', got {other:?}"),
        }
        match output_value(&graph, "collect", "count") {
            PinValue::Int(count) => assert_eq!(count, 2),
            other => panic!("expected Int from 'collect.count', got {other:?}"),
        }

        let shell = geometry_output(&graph, "shell", "geometry");
        assert_valid_mesh(&shell);
        let (volume, _) = openrhino_geom::mesh_volume_and_area(&shell);
        assert!(volume > 0.0, "panel shell volume {volume}");
        let bbox = shell.bounding_box();
        assert!(bbox.max.z - bbox.min.z > 3.0, "shell z extent");
    }

    #[test]
    fn collect_geometry_merges_wired_parts() {
        let graph = graph(
            "Collect Geometry",
            vec![
                box_node("box_a"),
                box_node("box_b"),
                node(
                    "tint",
                    "transform.set_color",
                    vec![
                        ("r", PinValue::Float(10.0)),
                        ("g", PinValue::Float(20.0)),
                        ("b", PinValue::Float(30.0)),
                        ("name", PinValue::String("Tinted".to_string())),
                    ],
                ),
                node(
                    "collect",
                    "list.collect_geometry",
                    vec![("merge", PinValue::Bool(true))],
                ),
                node(
                    "collect_split",
                    "list.collect_geometry",
                    vec![("merge", PinValue::Bool(false))],
                ),
            ],
            vec![
                wire("w1", "box_a", "geometry", "tint", "geometry"),
                wire("w2", "tint", "geometry", "collect", "g0"),
                wire("w3", "box_b", "geometry", "collect", "g1"),
                wire("w4", "tint", "geometry", "collect_split", "g0"),
                wire("w5", "box_b", "geometry", "collect_split", "g1"),
            ],
        );

        match output_value(&graph, "collect", "list") {
            PinValue::GeometryList(list) => {
                assert_eq!(list.len(), 2);
                assert!(list.iter().all(|mesh| !mesh.positions.is_empty()));
            }
            other => panic!("expected GeometryList from 'collect.list', got {other:?}"),
        }

        let merged = geometry_output(&graph, "collect", "geometry");
        assert_valid_mesh(&merged);
        // Two 1x1x1 boxes (12 triangles each), merged into one geometry
        // carrying the first non-empty name and first non-default color.
        assert_eq!(merged.triangle_count(), 24);
        assert_eq!(merged.name, "Tinted");
        assert_eq!(merged.color, [10, 20, 30]);

        // merge=false keeps the list but leaves the geometry empty.
        match output_value(&graph, "collect_split", "list") {
            PinValue::GeometryList(list) => assert_eq!(list.len(), 2),
            other => panic!("expected GeometryList, got {other:?}"),
        }
        let split = geometry_output(&graph, "collect_split", "geometry");
        assert!(
            split.positions.is_empty(),
            "unmerged geometry must be empty"
        );
    }

    #[test]
    fn scale_xyz_non_uniform_bbox() {
        let scaled = |id: &str, sx: f64, sy: f64, sz: f64, center: Vec3| {
            graph(
                "Scale XYZ",
                vec![
                    box_node("box"),
                    node(
                        id,
                        "transform.scale_xyz",
                        vec![
                            ("sx", PinValue::Float(sx)),
                            ("sy", PinValue::Float(sy)),
                            ("sz", PinValue::Float(sz)),
                            ("center", PinValue::Vec3(center)),
                        ],
                    ),
                ],
                vec![wire("w1", "box", "geometry", id, "geometry")],
            )
        };

        // 1x1x1 box at the origin scaled by (2, 3, 4) about the origin:
        // resulting 2x3x4 box, volume 24.
        let graph = scaled("scaled", 2.0, 3.0, 4.0, Vec3::zero());
        let mesh = geometry_output(&graph, "scaled", "geometry");
        assert_valid_mesh(&mesh);
        assert_eq!(mesh.triangle_count(), 12);
        let bbox = mesh.bounding_box();
        assert!((bbox.min.x - (-1.0)).abs() < 1e-4, "min.x {}", bbox.min.x);
        assert!((bbox.max.x - 1.0).abs() < 1e-4, "max.x {}", bbox.max.x);
        assert!((bbox.min.y - (-1.5)).abs() < 1e-4, "min.y {}", bbox.min.y);
        assert!((bbox.max.y - 1.5).abs() < 1e-4, "max.y {}", bbox.max.y);
        assert!((bbox.min.z - (-2.0)).abs() < 1e-4, "min.z {}", bbox.min.z);
        assert!((bbox.max.z - 2.0).abs() < 1e-4, "max.z {}", bbox.max.z);
        let (volume, _) = openrhino_geom::mesh_volume_and_area(&mesh);
        assert!((volume - 24.0).abs() < 1e-3, "volume {volume}");
        assert!(
            mesh.normals
                .iter()
                .all(|n| n.iter().all(|x| x.is_finite()) && n.iter().any(|x| *x != 0.0)),
            "normals must be finite and non-zero"
        );

        // Negative determinant: winding flips, volume/bbox stay correct.
        let graph = scaled("mirrored", -2.0, 3.0, 4.0, Vec3::zero());
        let mesh = geometry_output(&graph, "mirrored", "geometry");
        assert_valid_mesh(&mesh);
        let (volume, _) = openrhino_geom::mesh_volume_and_area(&mesh);
        assert!((volume - 24.0).abs() < 1e-3, "mirrored volume {volume}");
        let bbox = mesh.bounding_box();
        assert!((bbox.min.x - (-1.0)).abs() < 1e-4, "min.x {}", bbox.min.x);
        assert!((bbox.max.x - 1.0).abs() < 1e-4, "max.x {}", bbox.max.x);

        // Scaling about an off-origin center: x -0.5..0.5 about x=1 by 2
        // gives 1 + (-1.5*2) .. 1 + (-0.5*2) = -2..0.
        let graph = scaled("centered", 2.0, 1.0, 1.0, Vec3::new(1.0, 0.0, 0.0));
        let mesh = geometry_output(&graph, "centered", "geometry");
        assert_valid_mesh(&mesh);
        let bbox = mesh.bounding_box();
        assert!((bbox.min.x - (-2.0)).abs() < 1e-4, "min.x {}", bbox.min.x);
        assert!((bbox.max.x - 0.0).abs() < 1e-4, "max.x {}", bbox.max.x);
    }

    #[test]
    fn viewport_preserves_upstream_set_color() {
        // No r/g/b in viewport params and none wired: the color tagged
        // upstream by transform.set_color must survive the viewport.
        let tinted = |viewport_params: Vec<(&str, PinValue)>| {
            graph(
                "Viewport Color",
                vec![
                    box_node("box"),
                    node(
                        "tint",
                        "transform.set_color",
                        vec![
                            ("r", PinValue::Float(10.0)),
                            ("g", PinValue::Float(20.0)),
                            ("b", PinValue::Float(30.0)),
                        ],
                    ),
                    node("vp", "output.viewport", viewport_params),
                ],
                vec![
                    wire("w1", "box", "geometry", "tint", "geometry"),
                    wire("w2", "tint", "geometry", "vp", "geometry"),
                ],
            )
        };

        let result = evaluate_graph(&tinted(vec![(
            "name",
            PinValue::String("Kept".to_string()),
        )]));
        assert_eq!(result.meshes.len(), 1);
        assert_eq!(result.meshes[0].color, [10, 20, 30]);

        // Explicit r/g/b params still override the upstream color.
        let result = evaluate_graph(&tinted(vec![
            ("name", PinValue::String("Overridden".to_string())),
            ("r", PinValue::Int(200)),
            ("g", PinValue::Int(150)),
            ("b", PinValue::Int(80)),
        ]));
        assert_eq!(result.meshes.len(), 1);
        assert_eq!(result.meshes[0].color, [200, 150, 80]);
    }

    #[test]
    fn color_pattern_cycles_palette() {
        let five_boxes = || {
            PinValue::GeometryList(vec![
                mesh_for_list(),
                mesh_for_list(),
                mesh_for_list(),
                mesh_for_list(),
                mesh_for_list(),
            ])
        };
        let graph = graph(
            "Color Pattern",
            vec![
                node(
                    "pattern",
                    "transform.color_pattern",
                    vec![
                        ("list", five_boxes()),
                        (
                            "palette_csv",
                            PinValue::String("204,62,52;226,182,52".to_string()),
                        ),
                        ("stride", PinValue::Int(2)),
                    ],
                ),
                node(
                    "pattern_default",
                    "transform.color_pattern",
                    vec![("list", five_boxes())],
                ),
            ],
            vec![],
        );

        // stride 2: indices 0,1 -> palette[0]; 2,3 -> palette[1]; 4 -> palette[0].
        match output_value(&graph, "pattern", "list") {
            PinValue::GeometryList(list) => {
                assert_eq!(list.len(), 5);
                let colors: Vec<[u8; 3]> = list.iter().map(|mesh| mesh.color).collect();
                assert_eq!(
                    colors,
                    vec![
                        [204, 62, 52],
                        [204, 62, 52],
                        [226, 182, 52],
                        [226, 182, 52],
                        [204, 62, 52],
                    ]
                );
            }
            other => panic!("expected GeometryList from 'pattern.list', got {other:?}"),
        }

        // No palette param: the catalog default palette cycles with stride 1.
        match output_value(&graph, "pattern_default", "list") {
            PinValue::GeometryList(list) => {
                assert_eq!(list.len(), 5);
                assert_eq!(list[0].color, [204, 62, 52]);
                assert_eq!(list[1].color, [226, 182, 52]);
                assert_eq!(list[2].color, [46, 98, 168]);
                assert_eq!(list[3].color, [58, 138, 88]);
                assert_eq!(list[4].color, [204, 62, 52]);
            }
            other => {
                panic!("expected GeometryList from 'pattern_default.list', got {other:?}")
            }
        }
    }

    #[test]
    fn chamfer_box_is_watertight_and_smaller_than_full_box() {
        let chamfer = |id: &str, bevel: f64| {
            graph(
                "Chamfer Box",
                vec![node(
                    id,
                    "solid.chamfer_box",
                    vec![
                        ("width", PinValue::Float(2.0)),
                        ("depth", PinValue::Float(2.0)),
                        ("height", PinValue::Float(2.0)),
                        ("bevel", PinValue::Float(bevel)),
                        ("center", PinValue::Vec3(Vec3::zero())),
                    ],
                )],
                vec![],
            )
        };

        let mesh = geometry_output(&chamfer("chamfered", 0.15), "chamfered", "geometry");
        assert_valid_mesh(&mesh);
        // 6 flat quads (12 tris) + 12 edge quads (24 tris) + 8 corner tris.
        assert_eq!(mesh.triangle_count(), 44);
        let bbox = mesh.bounding_box();
        assert!((bbox.min.x - (-1.0)).abs() < 1e-4, "min.x {}", bbox.min.x);
        assert!((bbox.max.x - 1.0).abs() < 1e-4, "max.x {}", bbox.max.x);
        assert!((bbox.min.y - (-1.0)).abs() < 1e-4, "min.y {}", bbox.min.y);
        assert!((bbox.max.y - 1.0).abs() < 1e-4, "max.y {}", bbox.max.y);
        assert!((bbox.min.z - (-1.0)).abs() < 1e-4, "min.z {}", bbox.min.z);
        assert!((bbox.max.z - 1.0).abs() < 1e-4, "max.z {}", bbox.max.z);

        let (volume, _) = openrhino_geom::mesh_volume_and_area(&mesh);
        assert!(volume > 6.0 && volume < 8.0, "chamfer volume {volume}");

        // Watertight by spatial position: every directed edge occurs
        // exactly once and its reverse occurs exactly once.
        let key = |p: [f32; 3]| {
            (
                (f64::from(p[0]) * 1e4).round() as i64,
                (f64::from(p[1]) * 1e4).round() as i64,
                (f64::from(p[2]) * 1e4).round() as i64,
            )
        };
        let mut directed: std::collections::HashMap<((i64, i64, i64), (i64, i64, i64)), usize> =
            std::collections::HashMap::new();
        for tri in mesh.indices.chunks_exact(3) {
            let keys = [
                key(mesh.positions[tri[0] as usize]),
                key(mesh.positions[tri[1] as usize]),
                key(mesh.positions[tri[2] as usize]),
            ];
            for (u, v) in [(keys[0], keys[1]), (keys[1], keys[2]), (keys[2], keys[0])] {
                *directed.entry((u, v)).or_insert(0) += 1;
            }
        }
        assert!(!directed.is_empty());
        for (&(u, v), &count) in &directed {
            assert_eq!(count, 1, "directed edge {u:?}->{v:?} used {count} times");
            assert_eq!(
                directed.get(&(v, u)),
                Some(&1),
                "missing reverse of edge {u:?}->{v:?}"
            );
        }

        // Flat normals are unit length.
        for normal in &mesh.normals {
            let length = Vec3::from_f32(*normal).length();
            assert!((length - 1.0).abs() < 1e-5, "normal length {length}");
        }

        // An oversized bevel clamps to 45% of the smallest dimension.
        let clamped = geometry_output(&chamfer("clamped", 10.0), "clamped", "geometry");
        assert_valid_mesh(&clamped);
        assert_eq!(clamped.triangle_count(), 44);
        let (volume, _) = openrhino_geom::mesh_volume_and_area(&clamped);
        assert!(volume > 0.0 && volume < 8.0, "clamped volume {volume}");
    }

    #[test]
    fn level_stack_and_orient_place_floors() {
        let stack_graph = graph(
            "Level Stack",
            vec![
                box_node("box"),
                node(
                    "stack",
                    "arch.level_stack",
                    vec![
                        ("levels_csv", PinValue::String("0,4.0,8.0".to_string())),
                        ("merge", PinValue::Bool(true)),
                    ],
                ),
                node(
                    "stack_split",
                    "arch.level_stack",
                    vec![
                        ("levels_csv", PinValue::String("0,4.0,8.0".to_string())),
                        ("merge", PinValue::Bool(false)),
                    ],
                ),
            ],
            vec![
                wire("w1", "box", "geometry", "stack", "geometry"),
                wire("w2", "box", "geometry", "stack_split", "geometry"),
            ],
        );

        let merged = geometry_output(&stack_graph, "stack", "geometry");
        assert_valid_mesh(&merged);
        assert_eq!(merged.triangle_count(), 36);
        let bbox = merged.bounding_box();
        assert!((bbox.min.z - (-0.5)).abs() < 1e-4, "min.z {}", bbox.min.z);
        assert!((bbox.max.z - 8.5).abs() < 1e-4, "max.z {}", bbox.max.z);

        match output_value(&stack_graph, "stack", "list") {
            PinValue::GeometryList(list) => {
                assert_eq!(list.len(), 3);
                let top = list[2].bounding_box();
                assert!(
                    (top.min.z - 7.5).abs() < 1e-4,
                    "level 3 min.z {}",
                    top.min.z
                );
                assert!(
                    (top.max.z - 8.5).abs() < 1e-4,
                    "level 3 max.z {}",
                    top.max.z
                );
            }
            other => panic!("expected GeometryList from 'stack.list', got {other:?}"),
        }

        // merge=false: geometry stays empty, the list still carries the floors.
        let split = geometry_output(&stack_graph, "stack_split", "geometry");
        assert!(
            split.positions.is_empty(),
            "unmerged geometry must be empty"
        );
        match output_value(&stack_graph, "stack_split", "list") {
            PinValue::GeometryList(list) => assert_eq!(list.len(), 3),
            other => panic!("expected GeometryList, got {other:?}"),
        }

        // orient: tilt 90deg about X, then facing 90deg about Z, then origin.
        // A 2(x) x 1(y) x 1(z) box maps (x,y,z) -> (z,x,y) + (10,0,0), so the
        // extents become x: 1 wide at x=10, y: 2 wide, z: 1 tall.
        let orient_graph = graph(
            "Orient",
            vec![
                node(
                    "slab",
                    "solid.box",
                    vec![
                        ("width", PinValue::Float(2.0)),
                        ("depth", PinValue::Float(1.0)),
                        ("height", PinValue::Float(1.0)),
                        ("center", PinValue::Vec3(Vec3::zero())),
                    ],
                ),
                node(
                    "oriented",
                    "transform.orient",
                    vec![
                        ("origin", PinValue::Vec3(Vec3::new(10.0, 0.0, 0.0))),
                        ("facing_deg", PinValue::Float(90.0)),
                        ("tilt_deg", PinValue::Float(90.0)),
                    ],
                ),
            ],
            vec![wire("w1", "slab", "geometry", "oriented", "geometry")],
        );
        let mesh = geometry_output(&orient_graph, "oriented", "geometry");
        assert_valid_mesh(&mesh);
        let bbox = mesh.bounding_box();
        assert!((bbox.min.x - 9.5).abs() < 1e-4, "min.x {}", bbox.min.x);
        assert!((bbox.max.x - 10.5).abs() < 1e-4, "max.x {}", bbox.max.x);
        assert!((bbox.min.y - (-1.0)).abs() < 1e-4, "min.y {}", bbox.min.y);
        assert!((bbox.max.y - 1.0).abs() < 1e-4, "max.y {}", bbox.max.y);
        assert!((bbox.min.z - (-0.5)).abs() < 1e-4, "min.z {}", bbox.min.z);
        assert!((bbox.max.z - 0.5).abs() < 1e-4, "max.z {}", bbox.max.z);
        let (volume, _) = openrhino_geom::mesh_volume_and_area(&mesh);
        assert!((volume - 2.0).abs() < 1e-3, "oriented volume {volume}");
    }

    #[test]
    fn material_pbr_preserves_through_output_viewport() {
        let graph = graph(
            "Material PBR Through Viewport",
            vec![
                box_node("box"),
                node(
                    "glass",
                    "material.pbr",
                    vec![
                        ("r", PinValue::Float(10.0)),
                        ("g", PinValue::Float(20.0)),
                        ("b", PinValue::Float(30.0)),
                        ("opacity", PinValue::Float(0.42)),
                        ("roughness", PinValue::Float(0.08)),
                        ("metalness", PinValue::Float(0.65)),
                        ("name", PinValue::String("Glassy".to_string())),
                    ],
                ),
                node(
                    "plain",
                    "material.pbr",
                    vec![("opacity", PinValue::Float(0.5))],
                ),
                node("vp", "output.viewport", vec![]),
            ],
            vec![
                wire("w1", "box", "geometry", "glass", "geometry"),
                wire("w2", "box", "geometry", "plain", "geometry"),
                wire("w3", "glass", "geometry", "vp", "geometry"),
            ],
        );

        let source = geometry_output(&graph, "box", "geometry");
        let mesh = geometry_output(&graph, "glass", "geometry");
        assert_valid_mesh(&mesh);
        assert_eq!(mesh.color, [10, 20, 30]);
        assert_eq!(mesh.name, "Glassy");
        assert!(
            (mesh.opacity - 0.42).abs() < 1e-6,
            "opacity {}",
            mesh.opacity
        );
        assert!(
            (mesh.roughness - 0.08).abs() < 1e-6,
            "roughness {}",
            mesh.roughness
        );
        assert!(
            (mesh.metalness - 0.65).abs() < 1e-6,
            "metalness {}",
            mesh.metalness
        );

        // Negative r/g/b defaults keep the source color and name; the
        // roughness/metalness catalog defaults (0.55 / 0.0) apply.
        let mesh = geometry_output(&graph, "plain", "geometry");
        assert_valid_mesh(&mesh);
        assert_eq!(mesh.color, source.color);
        assert_eq!(mesh.name, source.name);
        assert!(
            (mesh.opacity - 0.5).abs() < 1e-6,
            "opacity {}",
            mesh.opacity
        );
        assert!(
            (mesh.roughness - 0.55).abs() < 1e-6,
            "roughness {}",
            mesh.roughness
        );
        assert!(
            (mesh.metalness - 0.0).abs() < 1e-6,
            "metalness {}",
            mesh.metalness
        );

        // output.viewport must never reset opacity/roughness/metalness.
        let result = evaluate_graph(&graph);
        assert_eq!(result.meshes.len(), 1);
        let mesh = &result.meshes[0];
        assert_eq!(mesh.name, "Glassy");
        assert_eq!(mesh.color, [10, 20, 30]);
        assert!(
            (mesh.opacity - 0.42).abs() < 1e-6,
            "opacity {}",
            mesh.opacity
        );
        assert!(
            (mesh.roughness - 0.08).abs() < 1e-6,
            "roughness {}",
            mesh.roughness
        );
        assert!(
            (mesh.metalness - 0.65).abs() < 1e-6,
            "metalness {}",
            mesh.metalness
        );
    }

    #[test]
    fn solid_boolean_difference_and_union_nodes() {
        let big_box = |id: &str| {
            node(
                id,
                "solid.box",
                vec![
                    ("width", PinValue::Float(2.0)),
                    ("depth", PinValue::Float(2.0)),
                    ("height", PinValue::Float(2.0)),
                    ("center", PinValue::Vec3(Vec3::zero())),
                ],
            )
        };
        let graph = graph(
            "Boolean Nodes",
            vec![
                big_box("big"),
                node(
                    "offset",
                    "solid.box",
                    vec![
                        ("width", PinValue::Float(2.0)),
                        ("depth", PinValue::Float(2.0)),
                        ("height", PinValue::Float(2.0)),
                        ("center", PinValue::Vec3(Vec3::new(1.0, 0.0, 0.0))),
                    ],
                ),
                box_node("unit"),
                node(
                    "big_pbr",
                    "material.pbr",
                    vec![
                        ("r", PinValue::Float(10.0)),
                        ("g", PinValue::Float(20.0)),
                        ("b", PinValue::Float(30.0)),
                        ("opacity", PinValue::Float(0.5)),
                        ("roughness", PinValue::Float(0.2)),
                        ("metalness", PinValue::Float(0.3)),
                        ("name", PinValue::String("BigPBR".to_string())),
                    ],
                ),
                node("union", "solid.boolean_union", vec![]),
                node("diff", "solid.boolean_difference", vec![]),
                node("inter", "solid.boolean_intersection", vec![]),
            ],
            vec![
                wire("w1", "big", "geometry", "big_pbr", "geometry"),
                wire("w2", "big_pbr", "geometry", "union", "a"),
                wire("w3", "offset", "geometry", "union", "b"),
                wire("w4", "big_pbr", "geometry", "diff", "a"),
                wire("w5", "unit", "geometry", "diff", "b"),
                wire("w6", "big", "geometry", "inter", "a"),
                wire("w7", "offset", "geometry", "inter", "b"),
            ],
        );

        // Union of two 2x2x2 boxes offset by 1 in x: 8 + 8 - 4 overlap.
        let union = geometry_output(&graph, "union", "geometry");
        assert_valid_mesh(&union);
        let (volume, _) = openrhino_geom::mesh_volume_and_area(&union);
        assert!((volume - 12.0).abs() < 1e-3, "union volume {volume}");

        // Difference: 2x2x2 box minus the nested 1x1x1 unit box = 7,
        // and a's PBR material is preserved.
        let diff = geometry_output(&graph, "diff", "geometry");
        assert_valid_mesh(&diff);
        let (volume, _) = openrhino_geom::mesh_volume_and_area(&diff);
        assert!((volume - 7.0).abs() < 1e-3, "difference volume {volume}");
        assert_eq!(diff.color, [10, 20, 30]);
        assert_eq!(diff.name, "BigPBR");
        assert!(
            (diff.opacity - 0.5).abs() < 1e-6,
            "opacity {}",
            diff.opacity
        );
        assert!(
            (diff.roughness - 0.2).abs() < 1e-6,
            "roughness {}",
            diff.roughness
        );
        assert!(
            (diff.metalness - 0.3).abs() < 1e-6,
            "metalness {}",
            diff.metalness
        );

        // Intersection of the offset pair: the 1 x 2 x 2 overlap = 4.
        let inter = geometry_output(&graph, "inter", "geometry");
        assert_valid_mesh(&inter);
        let (volume, _) = openrhino_geom::mesh_volume_and_area(&inter);
        assert!((volume - 4.0).abs() < 1e-3, "intersection volume {volume}");
    }

    #[test]
    fn solid_slice_plane_splits_box() {
        let graph = graph(
            "Slice Plane",
            vec![
                node(
                    "big",
                    "solid.box",
                    vec![
                        ("width", PinValue::Float(2.0)),
                        ("depth", PinValue::Float(2.0)),
                        ("height", PinValue::Float(2.0)),
                        ("center", PinValue::Vec3(Vec3::zero())),
                    ],
                ),
                node(
                    "slice",
                    "solid.slice_plane",
                    vec![
                        ("origin", PinValue::Vec3(Vec3::zero())),
                        ("normal", PinValue::Vec3(Vec3::unit_z())),
                        ("cap", PinValue::Bool(true)),
                    ],
                ),
                node("slice_default", "solid.slice_plane", vec![]),
            ],
            vec![
                wire("w1", "big", "geometry", "slice", "geometry"),
                wire("w2", "big", "geometry", "slice_default", "geometry"),
            ],
        );

        let front = geometry_output(&graph, "slice", "front");
        let back = geometry_output(&graph, "slice", "back");
        assert_valid_mesh(&front);
        assert_valid_mesh(&back);
        let (front_volume, _) = openrhino_geom::mesh_volume_and_area(&front);
        let (back_volume, _) = openrhino_geom::mesh_volume_and_area(&back);
        assert!(
            (front_volume - 4.0).abs() < 1e-3,
            "front volume {front_volume}"
        );
        assert!(
            (back_volume - 4.0).abs() < 1e-3,
            "back volume {back_volume}"
        );
        assert!(
            (front_volume + back_volume - 8.0).abs() < 1e-3,
            "halves must sum to the whole box"
        );

        // One half occupies z -1..0, the other z 0..1 (order-independent).
        let halves = [front.bounding_box(), back.bounding_box()];
        let lower = halves
            .iter()
            .min_by(|a, b| a.min.z.partial_cmp(&b.min.z).unwrap())
            .unwrap();
        let upper = halves
            .iter()
            .max_by(|a, b| a.min.z.partial_cmp(&b.min.z).unwrap())
            .unwrap();
        assert!(
            (lower.min.z - (-1.0)).abs() < 1e-4,
            "lower min.z {}",
            lower.min.z
        );
        assert!(lower.max.z.abs() < 1e-4, "lower max.z {}", lower.max.z);
        assert!(upper.min.z.abs() < 1e-4, "upper min.z {}", upper.min.z);
        assert!(
            (upper.max.z - 1.0).abs() < 1e-4,
            "upper max.z {}",
            upper.max.z
        );

        // No params: catalog defaults are origin 0, normal +Z, capped.
        let front = geometry_output(&graph, "slice_default", "front");
        let back = geometry_output(&graph, "slice_default", "back");
        assert_valid_mesh(&front);
        assert_valid_mesh(&back);
        let (front_volume, _) = openrhino_geom::mesh_volume_and_area(&front);
        let (back_volume, _) = openrhino_geom::mesh_volume_and_area(&back);
        assert!(
            (front_volume - 4.0).abs() < 1e-3 && (back_volume - 4.0).abs() < 1e-3,
            "default slice volumes {front_volume} / {back_volume}"
        );
    }

    #[test]
    fn arch_sweep_profile_closed_perimeter_node() {
        let graph = graph(
            "Sweep Profile",
            vec![
                node(
                    "closed",
                    "arch.sweep_profile",
                    vec![
                        (
                            "profile_xy_json",
                            PinValue::String("[[0,0],[0.35,0],[0.35,0.6],[0,0.6]]".to_string()),
                        ),
                        (
                            "path_points_json",
                            PinValue::String("[[0,0,0],[10,0,0],[10,8,0],[0,8,0]]".to_string()),
                        ),
                        ("closed_path", PinValue::Bool(true)),
                        ("up", PinValue::Vec3(Vec3::unit_z())),
                    ],
                ),
                node(
                    "path_curve",
                    "curve.polyline",
                    vec![(
                        "points_json",
                        PinValue::String("[[0,0,0],[6,0,0],[6,4,0]]".to_string()),
                    )],
                ),
                node(
                    "wired",
                    "arch.sweep_profile",
                    vec![(
                        "profile_xy_json",
                        PinValue::String("[[0,0],[0.5,0],[0.5,0.5],[0,0.5]]".to_string()),
                    )],
                ),
                node("defaulted", "arch.sweep_profile", vec![]),
            ],
            vec![wire("w1", "path_curve", "curve", "wired", "path")],
        );

        // Closed rectangular perimeter (36 long) swept with the default
        // 0.35 x 0.6 profile (area 0.21): volume roughly 0.21 * 36 = 7.56.
        let closed = geometry_output(&graph, "closed", "geometry");
        assert_valid_mesh(&closed);
        let (volume, _) = openrhino_geom::mesh_volume_and_area(&closed);
        assert!(
            volume > 4.0 && volume < 12.0,
            "closed sweep volume {volume}"
        );
        let bbox = closed.bounding_box();
        assert!(bbox.min.x > -1.0 && bbox.max.x < 11.0, "closed bbox x");
        assert!(bbox.min.y > -1.0 && bbox.max.y < 9.0, "closed bbox y");

        // A wired path curve takes precedence over path_points_json.
        let wired = geometry_output(&graph, "wired", "geometry");
        assert_valid_mesh(&wired);
        let (volume, _) = openrhino_geom::mesh_volume_and_area(&wired);
        assert!(volume > 1.0 && volume < 4.0, "wired sweep volume {volume}");
        let bbox = wired.bounding_box();
        assert!(
            bbox.max.x > 5.0 && bbox.max.x < 7.0,
            "wired bbox max.x {}",
            bbox.max.x
        );
        assert!(
            bbox.max.y > 3.0 && bbox.max.y < 5.0,
            "wired bbox max.y {}",
            bbox.max.y
        );

        // No params at all: catalog defaults build an open perimeter sweep.
        let defaulted = geometry_output(&graph, "defaulted", "geometry");
        assert_valid_mesh(&defaulted);
        let (volume, _) = openrhino_geom::mesh_volume_and_area(&defaulted);
        assert!(volume > 0.0, "default sweep volume {volume}");
    }

    #[test]
    fn arch_glass_curtain_outputs_translucent_glass_and_metal_frames() {
        let curves = || PinValue::CurveList(vec![rect_curve(2.0, 0.0), rect_curve(2.0, 3.0)]);
        let graph = graph(
            "Glass Curtain",
            vec![
                node("curtain", "arch.glass_curtain", vec![("curves", curves())]),
                node(
                    "curtain_custom",
                    "arch.glass_curtain",
                    vec![
                        ("curves", curves()),
                        ("glass_opacity", PinValue::Float(0.3)),
                    ],
                ),
            ],
            vec![],
        );

        let frames = geometry_output(&graph, "curtain", "frames");
        let glass = geometry_output(&graph, "curtain", "glass");
        assert_valid_mesh(&frames);
        assert_valid_mesh(&glass);
        assert_eq!(frames.color, [52, 58, 66]);
        assert!(
            (frames.opacity - 1.0).abs() < 1e-6,
            "frame opacity {}",
            frames.opacity
        );
        assert!(
            (frames.roughness - 0.28).abs() < 1e-6,
            "frame roughness {}",
            frames.roughness
        );
        assert!(
            (frames.metalness - 0.65).abs() < 1e-6,
            "frame metalness {}",
            frames.metalness
        );
        assert_eq!(glass.color, [148, 198, 228]);
        assert!(
            (glass.opacity - 0.42).abs() < 1e-6,
            "glass opacity {}",
            glass.opacity
        );
        assert!(
            (glass.roughness - 0.08).abs() < 1e-6,
            "glass roughness {}",
            glass.roughness
        );
        assert!(
            (glass.metalness - 0.08).abs() < 1e-6,
            "glass metalness {}",
            glass.metalness
        );

        // An explicit glass_opacity overrides the catalog default.
        let glass = geometry_output(&graph, "curtain_custom", "glass");
        assert_valid_mesh(&glass);
        assert!(
            (glass.opacity - 0.3).abs() < 1e-6,
            "custom glass opacity {}",
            glass.opacity
        );
        assert_eq!(glass.color, [148, 198, 228]);
    }

    #[test]
    fn block_instance_array_places_rotated_scaled_copies() {
        let graph = graph(
            "Block Instance Array",
            vec![
                box_node("box"),
                node(
                    "block",
                    "material.pbr",
                    vec![
                        ("r", PinValue::Float(10.0)),
                        ("g", PinValue::Float(20.0)),
                        ("b", PinValue::Float(30.0)),
                        ("opacity", PinValue::Float(0.7)),
                        ("roughness", PinValue::Float(0.2)),
                        ("metalness", PinValue::Float(0.4)),
                        ("name", PinValue::String("Block".to_string())),
                    ],
                ),
                node(
                    "instances",
                    "block.instance_array",
                    vec![(
                        "transforms_json",
                        PinValue::String(
                            "[{\"pos\":[5,0,0],\"rot_z\":90,\"scale\":[2,1,1]},\
                             [0,0,0,0],[10,0,0]]"
                                .to_string(),
                        ),
                    )],
                ),
                node("instances_default", "block.instance_array", vec![]),
            ],
            vec![
                wire("w1", "box", "geometry", "block", "geometry"),
                wire("w2", "block", "geometry", "instances", "geometry"),
                wire("w3", "block", "geometry", "instances_default", "geometry"),
            ],
        );

        let source = geometry_output(&graph, "block", "geometry");
        let merged = geometry_output(&graph, "instances", "geometry");
        assert_valid_mesh(&merged);
        // Three copies: object form (scaled + rotated), [x,y,z,rot] and
        // plain [x,y,z] forms all parsed.
        assert_eq!(merged.triangle_count(), source.triangle_count() * 3);
        // Source color, name and PBR survive the merge.
        assert_eq!(merged.color, [10, 20, 30]);
        assert_eq!(merged.name, "Block");
        assert!(
            (merged.opacity - 0.7).abs() < 1e-6,
            "opacity {}",
            merged.opacity
        );
        assert!(
            (merged.roughness - 0.2).abs() < 1e-6,
            "roughness {}",
            merged.roughness
        );
        assert!(
            (merged.metalness - 0.4).abs() < 1e-6,
            "metalness {}",
            merged.metalness
        );
        // Volumes: scaled copy 2, two plain copies 1 each.
        let (volume, _) = openrhino_geom::mesh_volume_and_area(&merged);
        assert!((volume - 4.0).abs() < 1e-3, "instances volume {volume}");
        // The 2x-scaled copy rotated 90 degrees about Z spans y -1..1;
        // the [10,0,0] copy takes the merged bbox out to x = 10.5.
        let bbox = merged.bounding_box();
        assert!((bbox.min.x - (-0.5)).abs() < 1e-4, "min.x {}", bbox.min.x);
        assert!((bbox.max.x - 10.5).abs() < 1e-4, "max.x {}", bbox.max.x);
        assert!((bbox.min.y - (-1.0)).abs() < 1e-4, "min.y {}", bbox.min.y);
        assert!((bbox.max.y - 1.0).abs() < 1e-4, "max.y {}", bbox.max.y);
        assert!((bbox.min.z - (-0.5)).abs() < 1e-4, "min.z {}", bbox.min.z);
        assert!((bbox.max.z - 0.5).abs() < 1e-4, "max.z {}", bbox.max.z);

        // No params: catalog default places copies at x = 0 and x = 5.
        let defaulted = geometry_output(&graph, "instances_default", "geometry");
        assert_valid_mesh(&defaulted);
        assert_eq!(defaulted.triangle_count(), source.triangle_count() * 2);
        let bbox = defaulted.bounding_box();
        assert!((bbox.min.x - (-0.5)).abs() < 1e-4, "min.x {}", bbox.min.x);
        assert!((bbox.max.x - 5.5).abs() < 1e-4, "max.x {}", bbox.max.x);
    }

    #[test]
    fn nurbs_fillet_corner_node_produces_exact_arc() {
        // Catalog defaults: p0 (4,0,0), corner (0,0,0), p1 (0,4,0),
        // radius 1 -> right-angle fillet, tangent length d = 1/tan(45°) = 1,
        // arc centre (1,1,0), every arc point at distance 1 from it.
        let graph = graph(
            "NURBS Fillet Corner",
            vec![node("fillet", "nurbs.fillet_corner", vec![])],
            vec![],
        );

        let t0 = vec3_output(&graph, "fillet", "t0");
        let t1 = vec3_output(&graph, "fillet", "t1");
        assert!((t0 - Vec3::new(1.0, 0.0, 0.0)).length() < 1e-9, "t0 {t0:?}");
        assert!((t1 - Vec3::new(0.0, 1.0, 0.0)).length() < 1e-9, "t1 {t1:?}");

        let curve = curve_output(&graph, "fillet", "curve");
        assert_eq!(curve.kind, CurveKind::Nurbs);
        assert_eq!(curve.points.len(), 24, "default samples");
        assert!(
            (curve.points[0] - t0).length() < 1e-9,
            "first {:?}",
            curve.points[0]
        );
        assert!(
            (curve.points[23] - t1).length() < 1e-9,
            "last {:?}",
            curve.points[23]
        );
        let centre = Vec3::new(1.0, 1.0, 0.0);
        for point in &curve.points {
            let distance = (*point - centre).length();
            assert!(
                (distance - 1.0).abs() < 1e-6,
                "arc point {point:?} at distance {distance} from centre"
            );
        }
    }

    #[test]
    fn nurbs_offset_curve_node_shifts_parallel_distance() {
        // Straight segment along +X at y = 0; a +0.5 offset goes along
        // the left-hand normal (-t_y, t_x) = (0, 1), i.e. to y = 0.5,
        // keeping x running 0..8.
        let line = Curve {
            points: vec![Vec3::new(0.0, 0.0, 0.0), Vec3::new(8.0, 0.0, 0.0)],
            closed: false,
            kind: CurveKind::Line,
        };
        let graph = graph(
            "NURBS Offset Curve",
            vec![node(
                "offset",
                "nurbs.offset_curve",
                vec![
                    ("curve", PinValue::Curve(line)),
                    ("distance", PinValue::Float(0.5)),
                    ("samples", PinValue::Int(32)),
                ],
            )],
            vec![],
        );

        let curve = curve_output(&graph, "offset", "curve");
        assert_eq!(curve.points.len(), 32);
        for point in &curve.points {
            assert!(
                (point.y - 0.5).abs() < 1e-6 && point.z.abs() < 1e-6,
                "offset point {point:?} is not 0.5 left of the line"
            );
        }
        assert!(
            curve.points[0].x.abs() < 1e-6,
            "first {:?}",
            curve.points[0]
        );
        assert!(
            (curve.points[31].x - 8.0).abs() < 1e-6,
            "last {:?}",
            curve.points[31]
        );
    }

    #[test]
    fn nurbs_iso_curve_node_extracts_mid_section() {
        // Flat grid (rows y = 0,2,4; columns x = 0,4,8): along_u at
        // v = 0.5 is the line x = 4 running y 0..4; along_v at u = 0.5
        // is the line y = 2 running x 0..8.
        let graph = graph(
            "NURBS Iso Curve",
            vec![
                node(
                    "iso_u",
                    "nurbs.iso_curve",
                    vec![
                        ("curves", PinValue::CurveList(flat_grid_curves())),
                        ("along_u", PinValue::Bool(true)),
                        ("param", PinValue::Float(0.5)),
                        ("samples", PinValue::Int(32)),
                    ],
                ),
                node(
                    "iso_v",
                    "nurbs.iso_curve",
                    vec![
                        ("curves", PinValue::CurveList(flat_grid_curves())),
                        ("along_u", PinValue::Bool(false)),
                        ("param", PinValue::Float(0.5)),
                        ("samples", PinValue::Int(32)),
                    ],
                ),
            ],
            vec![],
        );

        let along_u = curve_output(&graph, "iso_u", "curve");
        assert_eq!(along_u.points.len(), 32);
        for point in &along_u.points {
            assert!(
                (point.x - 4.0).abs() < 1e-6 && point.z.abs() < 1e-6,
                "iso-u point {point:?} is not on x = 4"
            );
        }
        assert!(
            along_u.points[0].y.abs() < 1e-6,
            "first {:?}",
            along_u.points[0]
        );
        assert!(
            (along_u.points[31].y - 4.0).abs() < 1e-6,
            "last {:?}",
            along_u.points[31]
        );

        let along_v = curve_output(&graph, "iso_v", "curve");
        assert_eq!(along_v.points.len(), 32);
        for point in &along_v.points {
            assert!(
                (point.y - 2.0).abs() < 1e-6 && point.z.abs() < 1e-6,
                "iso-v point {point:?} is not on y = 2"
            );
        }
        assert!(
            along_v.points[0].x.abs() < 1e-6,
            "first {:?}",
            along_v.points[0]
        );
        assert!(
            (along_v.points[31].x - 8.0).abs() < 1e-6,
            "last {:?}",
            along_v.points[31]
        );
    }

    #[test]
    fn nurbs_curvature_sample_node_flat_and_curved_surface() {
        let graph = graph(
            "NURBS Curvature Sample",
            vec![
                node(
                    "flat",
                    "nurbs.curvature_sample",
                    vec![("curves", PinValue::CurveList(flat_grid_curves()))],
                ),
                node(
                    "curved",
                    "nurbs.curvature_sample",
                    vec![("curves", PinValue::CurveList(paraboloid_grid_curves()))],
                ),
            ],
            vec![],
        );

        // Flat grid at (u, v) = (0.5, 0.5): centre of the plane,
        // normal -Z (rows run +Y, columns +X), zero curvature.
        let point = vec3_output(&graph, "flat", "point");
        assert!(
            (point - Vec3::new(4.0, 2.0, 0.0)).length() < 1e-6,
            "flat point {point:?}"
        );
        let normal = vec3_output(&graph, "flat", "normal");
        assert!(
            (normal - Vec3::new(0.0, 0.0, -1.0)).length() < 1e-6,
            "flat normal {normal:?}"
        );
        let gaussian = float_output(&graph, "flat", "gaussian");
        let mean = float_output(&graph, "flat", "mean");
        assert!(gaussian.abs() < 1e-6, "flat gaussian {gaussian}");
        assert!(mean.abs() < 1e-6, "flat mean {mean}");

        // Paraboloid grid: by symmetry the centre sample sits on the
        // axis (x = y = 0, lifted z > 0) with a vertical normal and a
        // clearly positive Gaussian curvature.
        let point = vec3_output(&graph, "curved", "point");
        assert!(
            point.x.abs() < 1e-6 && point.y.abs() < 1e-6 && point.z > 0.0,
            "curved point {point:?}"
        );
        let normal = vec3_output(&graph, "curved", "normal");
        assert!(
            normal.x.abs() < 0.01 && normal.y.abs() < 0.01 && normal.z.abs() > 0.99,
            "curved normal {normal:?}"
        );
        let gaussian = float_output(&graph, "curved", "gaussian");
        let mean = float_output(&graph, "curved", "mean");
        assert!(gaussian > 0.001, "curved gaussian {gaussian}");
        assert!(mean.abs() > 0.01, "curved mean {mean}");
    }

    #[test]
    fn nurbs_fillet_corner_degenerate_emits_warning() {
        // p0 coincides with the corner: zero-length segment, so the
        // fillet is impossible and must warn, returning an empty
        // curve with t0 = t1 = corner.
        let graph = graph(
            "NURBS Fillet Degenerate",
            vec![node(
                "fillet",
                "nurbs.fillet_corner",
                vec![
                    ("p0", PinValue::Vec3(Vec3::zero())),
                    ("corner", PinValue::Vec3(Vec3::zero())),
                    ("p1", PinValue::Vec3(Vec3::new(0.0, 4.0, 0.0))),
                    ("radius", PinValue::Float(1.0)),
                ],
            )],
            vec![],
        );

        let mut evaluator = Evaluator::new(&graph);
        let value = evaluator.evaluate_output("fillet", "curve");
        match value {
            PinValue::Curve(curve) => {
                assert!(curve.points.is_empty(), "degenerate curve {curve:?}");
            }
            other => panic!("expected empty Curve, got {other:?}"),
        }
        assert!(
            evaluator
                .diagnostics
                .iter()
                .any(|d| d.severity == "warning" && d.message.contains("nurbs.fillet_corner")),
            "expected a nurbs.fillet_corner warning, got {:?}",
            evaluator.diagnostics
        );
        let t0 = vec3_output(&graph, "fillet", "t0");
        let t1 = vec3_output(&graph, "fillet", "t1");
        assert!(t0.length() < 1e-12, "t0 {t0:?}");
        assert!(t1.length() < 1e-12, "t1 {t1:?}");
    }
}
