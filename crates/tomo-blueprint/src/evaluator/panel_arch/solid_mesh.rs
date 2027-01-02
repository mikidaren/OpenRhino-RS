//! Solid mesh node evaluators.
use crate::{graph::NodeInstance, types::PinValue};
use crate::evaluator::Evaluator;
use super::preserve_pbr_from;
use crate::evaluator::{finite_or,positive_or};
use tomo_geom::{csg_difference,csg_intersection,csg_union,split_mesh_by_plane,TriMesh,Vec3};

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
/// matching `tomo_geom::make_box`.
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

impl<'a> Evaluator<'a> {

    pub(super) fn compute_solid_mesh(&mut self,node:&NodeInstance)->Option<Vec<(String,PinValue)>> {
        let outputs = match node.kind.as_str() {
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
                if self.in_bool(node, "local_frame") {
                    self.diagnose(Some(&node.id), "warning", "Local Frame needs the native B-Rep source placement; no mesh substitute.".into());
                    return None;
                }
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
            _ => return None,
        };
        Some(outputs)
    }
}
