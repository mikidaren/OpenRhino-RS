//! Wave R6-8A: Rhino 6.0 mesh primitives, mesh booleans, mesh
//! collapse / extraction / diagnostics, and UDT-style transforms.
//!
//! Notes on semantics chosen where Rhino itself is a UI command:
//! * Booleans delegate to the BSP CSG kernel (`csg_union` etc.).
//! * "Collapse … by X" removes faces failing the criterion (keeping
//!   faces that pass), which is the complement of the matching
//!   "extract … by X" filter.
//! * Draft angle is measured against +Z: a horizontal face has
//!   draft 90°, a vertical wall 0° (`90° - angle(normal, +Z)`,
//!   unsigned).

use crate::boolean::{csg_difference, csg_intersection, csg_union};
use crate::curve::Curve;
use crate::math::{Plane, Vec3};
use crate::mesh::TriMesh;
use crate::solid::{
    make_box, make_cone, make_cylinder, make_plane_surface, make_sphere, make_torus,
};
use crate::GeomError;
use std::collections::{HashMap, HashSet, VecDeque};

const EPS: f64 = 1e-9;

// ---------------------------------------------------------------------
// Small helpers
// ---------------------------------------------------------------------

fn pos_of(p: [f32; 3]) -> Vec3 {
    Vec3::from_f32(p)
}

fn tri_points(mesh: &TriMesh, tri_index: usize) -> Option<[Vec3; 3]> {
    let base = tri_index.checked_mul(3)?;
    let (ia, ib, ic) = (
        *mesh.indices.get(base)? as usize,
        *mesh.indices.get(base + 1)? as usize,
        *mesh.indices.get(base + 2)? as usize,
    );
    if ia >= mesh.positions.len() || ib >= mesh.positions.len() || ic >= mesh.positions.len() {
        return None;
    }
    Some([
        pos_of(mesh.positions[ia]),
        pos_of(mesh.positions[ib]),
        pos_of(mesh.positions[ic]),
    ])
}

fn tri_area_pts([a, b, c]: [Vec3; 3]) -> f64 {
    (b - a).cross(c - a).length() * 0.5
}

fn tri_normal_pts([a, b, c]: [Vec3; 3]) -> Vec3 {
    (b - a).cross(c - a).normalize()
}

fn tri_aspect_pts([a, b, c]: [Vec3; 3]) -> f64 {
    let (ab, bc, ca) = (a.distance(b), b.distance(c), c.distance(a));
    let min = ab.min(bc).min(ca);
    if min <= EPS {
        return f64::INFINITY;
    }
    ab.max(bc).max(ca) / min
}

fn tri_max_edge_pts([a, b, c]: [Vec3; 3]) -> f64 {
    a.distance(b).max(b.distance(c)).max(c.distance(a))
}

fn tri_centroid_pts([a, b, c]: [Vec3; 3]) -> Vec3 {
    (a + b + c).scale(1.0 / 3.0)
}

/// A fresh mesh carrying `template`'s name / layer / material.
fn shell_like(template: &TriMesh, name: &str) -> TriMesh {
    let mut mesh = TriMesh::new(name.to_string());
    mesh.layer.clone_from(&template.layer);
    mesh.color = template.color;
    mesh.opacity = template.opacity;
    mesh.roughness = template.roughness;
    mesh.metalness = template.metalness;
    mesh
}

fn refresh_normals(mesh: &mut TriMesh) {
    if mesh.positions.is_empty() {
        mesh.normals.clear();
    } else if mesh.positions.len() == mesh.indices.len() {
        mesh.compute_flat_normals();
    } else {
        mesh.compute_smooth_normals();
    }
}

/// Builds an indexed mesh from explicit positions and triangles.
fn build_indexed(
    template: &TriMesh,
    positions: Vec<Vec3>,
    tris: Vec<[usize; 3]>,
) -> TriMesh {
    let mut mesh = shell_like(template, &template.name.clone());
    for p in &positions {
        mesh.add_vertex(*p);
    }
    for [a, b, c] in &tris {
        mesh.add_triangle_indices(
            u32::try_from(*a).unwrap_or(u32::MAX),
            u32::try_from(*b).unwrap_or(u32::MAX),
            u32::try_from(*c).unwrap_or(u32::MAX),
        );
    }
    mesh.compute_smooth_normals();
    mesh
}

/// Builds a triangle-soup mesh containing the given face indices.
fn submesh(mesh: &TriMesh, face_indices: &[usize], name: &str) -> TriMesh {
    let mut out = shell_like(mesh, name);
    for &fi in face_indices {
        if let Some([a, b, c]) = tri_points(mesh, fi) {
            out.add_triangle(a, b, c);
        }
    }
    out.compute_flat_normals();
    out
}

fn filter_mesh(mesh: &TriMesh, name: &str, keep: impl Fn([Vec3; 3], usize) -> bool) -> TriMesh {
    let mut selected = Vec::new();
    for fi in 0..mesh.triangle_count() {
        if let Some(pts) = tri_points(mesh, fi) {
            if keep(pts, fi) {
                selected.push(fi);
            }
        }
    }
    submesh(mesh, &selected, name)
}

/// Applies a point map to positions and wireframe edges, then refreshes
/// normals (flat for triangle soup, smooth for indexed meshes).
fn map_mesh_points(mesh: &TriMesh, f: impl Fn(Vec3) -> Vec3) -> TriMesh {
    let mut out = mesh.clone();
    for p in out.positions.iter_mut() {
        *p = f(pos_of(*p)).to_f32();
    }
    for e in out.edges.iter_mut() {
        *e = f(pos_of(*e)).to_f32();
    }
    refresh_normals(&mut out);
    out
}

fn qkey(p: Vec3) -> (i64, i64, i64) {
    (
        (p.x * 1e6).round() as i64,
        (p.y * 1e6).round() as i64,
        (p.z * 1e6).round() as i64,
    )
}

fn edge_key(a: Vec3, b: Vec3) -> ((i64, i64, i64), (i64, i64, i64)) {
    let (ka, kb) = (qkey(a), qkey(b));
    if ka <= kb {
        (ka, kb)
    } else {
        (kb, ka)
    }
}

/// Welds vertices closer than `tolerance` to a shared centroid vertex,
/// remapping indices and dropping faces that become degenerate.
/// Returns the welded mesh plus the old-index -> new-index map.
fn weld_compact(mesh: &TriMesh, tolerance: f64) -> (TriMesh, Vec<usize>) {
    let tol = if tolerance.is_finite() {
        tolerance.max(0.0)
    } else {
        0.0
    };
    let mut rep_sum: Vec<Vec3> = Vec::new();
    let mut rep_count: Vec<usize> = Vec::new();
    let mut mapping: Vec<usize> = Vec::with_capacity(mesh.positions.len());

    for raw in &mesh.positions {
        let p = pos_of(*raw);
        let mut found: Option<usize> = None;
        for (i, (sum, count)) in rep_sum.iter().zip(&rep_count).enumerate() {
            let centroid = sum.scale(1.0 / *count as f64);
            if centroid.distance(p) <= tol {
                found = Some(i);
                break;
            }
        }
        let idx = match found {
            Some(i) => i,
            None => {
                rep_sum.push(Vec3::zero());
                rep_count.push(0);
                rep_sum.len() - 1
            }
        };
        rep_sum[idx] = rep_sum[idx] + p;
        rep_count[idx] += 1;
        mapping.push(idx);
    }

    let positions: Vec<Vec3> = rep_sum
        .iter()
        .zip(&rep_count)
        .map(|(sum, count)| sum.scale(1.0 / *count as f64))
        .collect();

    let mut tris = Vec::new();
    for tri in mesh.indices.chunks_exact(3) {
        let mapped = [
            mapping.get(tri[0] as usize).copied(),
            mapping.get(tri[1] as usize).copied(),
            mapping.get(tri[2] as usize).copied(),
        ];
        if let [Some(a), Some(b), Some(c)] = mapped {
            if a != b && b != c && a != c {
                tris.push([a, b, c]);
            }
        }
    }
    (build_indexed(mesh, positions, tris), mapping)
}

// =====================================================================
// 1. Mesh primitives & booleans
// =====================================================================

/// Axis-aligned box mesh (`width` × `depth` × `height`) at `center`.
pub fn mesh_box(width: f64, depth: f64, height: f64, center: Vec3) -> TriMesh {
    make_box(width, depth, height, center)
}

/// Sphere mesh of `radius` at `center`.
pub fn mesh_sphere(
    radius: f64,
    u_segments: usize,
    v_segments: usize,
    center: Vec3,
) -> TriMesh {
    make_sphere(radius, u_segments, v_segments, center)
}

/// Cylinder mesh (base at `base_center`, extending +Z by `height`).
pub fn mesh_cylinder(radius: f64, height: f64, segments: usize, base_center: Vec3) -> TriMesh {
    make_cylinder(radius, height, segments, base_center)
}

/// Cone mesh (base at `base_center`, apex at `base_center.z + height`).
pub fn mesh_cone(radius: f64, height: f64, segments: usize, base_center: Vec3) -> TriMesh {
    make_cone(radius, height, segments, base_center)
}

/// Torus mesh with major/minor radii, centred at `center`.
pub fn mesh_torus(
    major_radius: f64,
    minor_radius: f64,
    u_segments: usize,
    v_segments: usize,
    center: Vec3,
) -> TriMesh {
    make_torus(major_radius, minor_radius, u_segments, v_segments, center)
}

/// Flat rectangular plane mesh in the XY plane at `center`.
pub fn mesh_plane(width: f64, depth: f64, center: Vec3) -> TriMesh {
    make_plane_surface(width, depth, center)
}

/// Builds a triangulated grid mesh from row-major points
/// (`pts.len() == grid_nx * grid_ny`, `grid_nx` points per row).
pub fn mesh_from_points(
    pts: &[Vec3],
    grid_nx: usize,
    grid_ny: usize,
) -> Result<TriMesh, GeomError> {
    if grid_nx < 2 || grid_ny < 2 {
        return Err(GeomError::InvalidGeometry(
            "mesh_from_points grid dimensions must be at least 2x2".to_string(),
        ));
    }
    if pts.len() != grid_nx * grid_ny {
        return Err(GeomError::InvalidGeometry(format!(
            "mesh_from_points expected {} points for a {grid_nx}x{grid_ny} grid, got {}",
            grid_nx * grid_ny,
            pts.len()
        )));
    }
    if pts
        .iter()
        .any(|p| !p.x.is_finite() || !p.y.is_finite() || !p.z.is_finite())
    {
        return Err(GeomError::InvalidGeometry(
            "mesh_from_points points must be finite".to_string(),
        ));
    }

    let mut mesh = shell_like(
        &TriMesh::new("MeshFromPoints"),
        "MeshFromPoints",
    );
    for p in pts {
        mesh.add_vertex(*p);
    }
    let idx = |col: usize, row: usize| (row * grid_nx + col) as u32;
    for row in 0..grid_ny - 1 {
        for col in 0..grid_nx - 1 {
            let (a, b) = (idx(col, row), idx(col + 1, row));
            let (c, d) = (idx(col + 1, row + 1), idx(col, row + 1));
            mesh.add_triangle_indices(a, b, c);
            mesh.add_triangle_indices(a, c, d);
        }
    }
    // Border wireframe edges.
    let pt = |col: usize, row: usize| pts[row * grid_nx + col];
    for col in 0..grid_nx - 1 {
        mesh.add_edge(pt(col, 0), pt(col + 1, 0));
        mesh.add_edge(pt(col, grid_ny - 1), pt(col + 1, grid_ny - 1));
    }
    for row in 0..grid_ny - 1 {
        mesh.add_edge(pt(0, row), pt(0, row + 1));
        mesh.add_edge(pt(grid_nx - 1, row), pt(grid_nx - 1, row + 1));
    }
    mesh.compute_smooth_normals();
    Ok(mesh)
}

/// Mesh boolean union (`a + b`) via the BSP CSG kernel.
pub fn mesh_boolean_union(a: &TriMesh, b: &TriMesh) -> TriMesh {
    csg_union(a, b)
}

/// Mesh boolean difference (`a - b`) via the BSP CSG kernel.
pub fn mesh_boolean_difference(a: &TriMesh, b: &TriMesh) -> TriMesh {
    csg_difference(a, b)
}

/// Mesh boolean intersection (`a ∩ b`) via the BSP CSG kernel.
pub fn mesh_boolean_intersection(a: &TriMesh, b: &TriMesh) -> TriMesh {
    csg_intersection(a, b)
}

/// Splits `a` by `b`, returning the non-empty pieces of `a`
/// (`a - b` and `a ∩ b`).
pub fn mesh_boolean_split(a: &TriMesh, b: &TriMesh) -> Vec<TriMesh> {
    let mut pieces = Vec::new();
    let diff = csg_difference(a, b);
    if diff.triangle_count() > 0 {
        pieces.push(diff);
    }
    let inter = csg_intersection(a, b);
    if inter.triangle_count() > 0 {
        pieces.push(inter);
    }
    pieces
}

/// Möller–Trumbore ray/triangle test; returns ray parameter `t`.
fn ray_triangle_t(origin: Vec3, dir: Vec3, a: Vec3, b: Vec3, c: Vec3) -> Option<f64> {
    let e1 = b - a;
    let e2 = c - a;
    let pvec = dir.cross(e2);
    let det = e1.dot(pvec);
    if det.abs() < 1e-12 {
        return None;
    }
    let inv = 1.0 / det;
    let tvec = origin - a;
    let u = tvec.dot(pvec) * inv;
    if !(-1e-9..=1.0 + 1e-9).contains(&u) {
        return None;
    }
    let qvec = tvec.cross(e1);
    let v = dir.dot(qvec) * inv;
    if v < -1e-9 || u + v > 1.0 + 1e-9 {
        return None;
    }
    let t = e2.dot(qvec) * inv;
    if t.is_finite() {
        Some(t)
    } else {
        None
    }
}

/// Intersection point of segment `a–b` with a triangle, if any.
fn segment_triangle_point(a: Vec3, b: Vec3, tri: [Vec3; 3]) -> Option<Vec3> {
    let dir = b - a;
    if dir.length() < EPS {
        return None;
    }
    let t = ray_triangle_t(a, dir, tri[0], tri[1], tri[2])?;
    if (-1e-9..=1.0 + 1e-9).contains(&t) {
        Some(a.lerp(b, t.clamp(0.0, 1.0)))
    } else {
        None
    }
}

/// All intersection points between the triangles of two meshes.
fn mesh_intersection_points(a: &TriMesh, b: &TriMesh) -> Vec<Vec3> {
    let mut points: Vec<Vec3> = Vec::new();
    let push = |points: &mut Vec<Vec3>, p: Vec3| {
        if points.iter().all(|q| q.distance(p) > 1e-7) {
            points.push(p);
        }
    };
    for ia in 0..a.triangle_count() {
        let Some(ta) = tri_points(a, ia) else { continue };
        for ib in 0..b.triangle_count() {
            let Some(tb) = tri_points(b, ib) else { continue };
            for (p, q) in [(ta[0], ta[1]), (ta[1], ta[2]), (ta[2], ta[0])] {
                if let Some(hit) = segment_triangle_point(p, q, tb) {
                    push(&mut points, hit);
                }
            }
            for (p, q) in [(tb[0], tb[1]), (tb[1], tb[2]), (tb[2], tb[0])] {
                if let Some(hit) = segment_triangle_point(p, q, ta) {
                    push(&mut points, hit);
                }
            }
        }
    }
    points
}

/// Intersection curves between two meshes: one straight segment per
/// intersecting triangle pair (between its farthest-apart hit points).
pub fn mesh_intersect_curves(a: &TriMesh, b: &TriMesh) -> Vec<Curve> {
    let mut curves = Vec::new();
    for ia in 0..a.triangle_count() {
        let Some(ta) = tri_points(a, ia) else { continue };
        for ib in 0..b.triangle_count() {
            let Some(tb) = tri_points(b, ib) else { continue };
            let mut hits: Vec<Vec3> = Vec::new();
            let mut add = |p: Vec3| {
                if hits.iter().all(|q| q.distance(p) > 1e-7) {
                    hits.push(p);
                }
            };
            for (p, q) in [(ta[0], ta[1]), (ta[1], ta[2]), (ta[2], ta[0])] {
                if let Some(hit) = segment_triangle_point(p, q, tb) {
                    add(hit);
                }
            }
            for (p, q) in [(tb[0], tb[1]), (tb[1], tb[2]), (tb[2], tb[0])] {
                if let Some(hit) = segment_triangle_point(p, q, ta) {
                    add(hit);
                }
            }
            if hits.len() >= 2 {
                // Farthest pair among the hits defines the segment.
                let mut best = (hits[0], hits[1]);
                let mut best_len = -1.0f64;
                for i in 0..hits.len() {
                    for j in i + 1..hits.len() {
                        let d = hits[i].distance(hits[j]);
                        if d > best_len {
                            best_len = d;
                            best = (hits[i], hits[j]);
                        }
                    }
                }
                if best_len > EPS {
                    curves.push(Curve::line(best.0, best.1));
                }
            }
        }
    }
    curves
}

/// Silhouette / outline curves of a mesh seen along `view_dir`:
/// edges shared by a front- and a back-facing triangle, plus boundary
/// edges of open meshes. A zero view direction means +Z.
pub fn mesh_outline_2d(mesh: &TriMesh, view_dir: Vec3) -> Vec<Curve> {
    let view = {
        let v = view_dir.normalize();
        if v == Vec3::zero() {
            Vec3::unit_z()
        } else {
            v
        }
    };
    // Edge (by coincident endpoints) -> (endpoints, face indices).
    let mut edges: HashMap<
        ((i64, i64, i64), (i64, i64, i64)),
        (Vec3, Vec3, Vec<usize>),
    > = HashMap::new();
    for fi in 0..mesh.triangle_count() {
        let Some(pts) = tri_points(mesh, fi) else { continue };
        for (p, q) in [(pts[0], pts[1]), (pts[1], pts[2]), (pts[2], pts[0])] {
            let key = edge_key(p, q);
            let entry = edges.entry(key).or_insert((p, q, Vec::new()));
            entry.2.push(fi);
        }
    }
    let mut curves = Vec::new();
    for (p, q, faces) in edges.values() {
        let is_outline = if faces.len() == 1 {
            true
        } else if faces.len() >= 2 {
            let mut front = false;
            let mut back = false;
            for &fi in faces {
                if let Some(pts) = tri_points(mesh, fi) {
                    let d = tri_normal_pts(pts).dot(view);
                    if d > 1e-9 {
                        front = true;
                    } else if d < -1e-9 {
                        back = true;
                    }
                }
            }
            front && back
        } else {
            false
        };
        if is_outline && p.distance(*q) > EPS {
            curves.push(Curve::line(*p, *q));
        }
    }
    curves
}

// =====================================================================
// 2. Mesh collapse, extraction & diagnostics
// =====================================================================

/// Collapses the edge between vertices `v0` and `v1` to their midpoint
/// (stored at `v0`); faces containing both endpoints are dropped.
pub fn collapse_mesh_edge(mesh: &TriMesh, v0: usize, v1: usize) -> TriMesh {
    if v0 == v1 || v0 >= mesh.positions.len() || v1 >= mesh.positions.len() {
        return mesh.clone();
    }
    let mut positions: Vec<Vec3> = mesh.positions.iter().map(|p| pos_of(*p)).collect();
    let mid = positions[v0].lerp(positions[v1], 0.5);
    positions[v0] = mid;
    positions[v1] = mid;
    let map_idx = |i: usize| if i == v1 { v0 } else { i };
    let mut tris = Vec::new();
    for tri in mesh.indices.chunks_exact(3) {
        let mapped = [
            map_idx(tri[0] as usize),
            map_idx(tri[1] as usize),
            map_idx(tri[2] as usize),
        ];
        if mapped[0] != mapped[1] && mapped[1] != mapped[2] && mapped[0] != mapped[2] {
            if mapped.iter().all(|&i| i < positions.len()) {
                tris.push(mapped);
            }
        }
    }
    build_indexed(mesh, positions, tris)
}

/// Removes a single face (triangle index `face_index`).
pub fn collapse_mesh_face(mesh: &TriMesh, face_index: usize) -> TriMesh {
    let selected: Vec<usize> = (0..mesh.triangle_count())
        .filter(|&i| i != face_index)
        .collect();
    submesh(mesh, &selected, &format!("{}Collapsed", mesh.name))
}

/// Removes faces whose area is below `min_area`.
pub fn collapse_mesh_faces_by_area(mesh: &TriMesh, min_area: f64) -> TriMesh {
    filter_mesh(mesh, &format!("{}Collapsed", mesh.name), |pts, _| {
        tri_area_pts(pts) >= min_area
    })
}

/// Removes faces whose aspect ratio exceeds `max_aspect_ratio`.
pub fn collapse_mesh_faces_by_aspect_ratio(mesh: &TriMesh, max_aspect_ratio: f64) -> TriMesh {
    filter_mesh(mesh, &format!("{}Collapsed", mesh.name), |pts, _| {
        tri_aspect_pts(pts) <= max_aspect_ratio
    })
}

/// Removes faces whose longest edge exceeds `max_edge_length`.
pub fn collapse_mesh_faces_by_edge_length(mesh: &TriMesh, max_edge_length: f64) -> TriMesh {
    filter_mesh(mesh, &format!("{}Collapsed", mesh.name), |pts, _| {
        tri_max_edge_pts(pts) <= max_edge_length
    })
}

/// Moves a vertex to the centroid of its neighbouring vertices and
/// drops faces that become degenerate.
pub fn collapse_mesh_vertex(mesh: &TriMesh, vertex_index: usize) -> TriMesh {
    if vertex_index >= mesh.positions.len() {
        return mesh.clone();
    }
    let mut neighbours: HashSet<usize> = HashSet::new();
    for tri in mesh.indices.chunks_exact(3) {
        if tri.contains(&(vertex_index as u32)) {
            for &idx in tri {
                if idx as usize != vertex_index {
                    neighbours.insert(idx as usize);
                }
            }
        }
    }
    if neighbours.is_empty() {
        return mesh.clone();
    }
    let mut positions: Vec<Vec3> = mesh.positions.iter().map(|p| pos_of(*p)).collect();
    let mut sum = Vec3::zero();
    for &n in &neighbours {
        if n < positions.len() {
            sum = sum + positions[n];
        }
    }
    positions[vertex_index] = sum.scale(1.0 / neighbours.len() as f64);

    let mut tris = Vec::new();
    for tri in mesh.indices.chunks_exact(3) {
        let idx = [tri[0] as usize, tri[1] as usize, tri[2] as usize];
        if idx.iter().all(|&i| i < positions.len()) {
            let pts = [positions[idx[0]], positions[idx[1]], positions[idx[2]]];
            if tri_area_pts(pts) > 1e-12 {
                tris.push(idx);
            }
        }
    }
    build_indexed(mesh, positions, tris)
}

/// Returns every copy of faces that occur more than once (matched by
/// their three corner positions, order-independent).
pub fn extract_duplicate_mesh_faces(mesh: &TriMesh) -> TriMesh {
    let mut counts: HashMap<Vec<(i64, i64, i64)>, usize> = HashMap::new();
    let mut keys: Vec<Vec<(i64, i64, i64)>> = Vec::with_capacity(mesh.triangle_count());
    for fi in 0..mesh.triangle_count() {
        let mut key = match tri_points(mesh, fi) {
            Some(pts) => {
                let mut k: Vec<(i64, i64, i64)> = pts.iter().map(|p| qkey(*p)).collect();
                k.sort();
                k
            }
            None => Vec::new(),
        };
        if key.is_empty() {
            key = vec![(i64::MAX, 0, 0)];
        }
        *counts.entry(key.clone()).or_insert(0) += 1;
        keys.push(key);
    }
    let selected: Vec<usize> = keys
        .iter()
        .enumerate()
        .filter(|(_, k)| counts.get(*k).copied().unwrap_or(0) >= 2)
        .map(|(i, _)| i)
        .collect();
    submesh(mesh, &selected, &format!("{}Duplicates", mesh.name))
}

/// Extracts faces with area at least `min_area`.
pub fn extract_mesh_faces_by_area(mesh: &TriMesh, min_area: f64) -> TriMesh {
    filter_mesh(mesh, &format!("{}ByArea", mesh.name), |pts, _| {
        tri_area_pts(pts) >= min_area
    })
}

/// Extracts faces whose aspect ratio is at most `max_aspect_ratio`.
pub fn extract_mesh_faces_by_aspect_ratio(mesh: &TriMesh, max_aspect_ratio: f64) -> TriMesh {
    filter_mesh(mesh, &format!("{}ByAspect", mesh.name), |pts, _| {
        tri_aspect_pts(pts) <= max_aspect_ratio
    })
}

/// Extracts faces whose draft angle (against +Z; vertical wall = 0°,
/// horizontal face = 90°) is at least `min_draft_deg`.
pub fn extract_mesh_faces_by_draft_angle(mesh: &TriMesh, min_draft_deg: f64) -> TriMesh {
    filter_mesh(mesh, &format!("{}ByDraft", mesh.name), |pts, _| {
        let n = tri_normal_pts(pts);
        if n == Vec3::zero() {
            return false;
        }
        let dot = n.dot(Vec3::unit_z()).abs().clamp(0.0, 1.0);
        let draft_deg = 90.0 - dot.acos().to_degrees();
        draft_deg >= min_draft_deg
    })
}

/// Extracts faces whose longest edge is at most `max_edge_length`.
pub fn extract_mesh_faces_by_edge_length(mesh: &TriMesh, max_edge_length: f64) -> TriMesh {
    filter_mesh(mesh, &format!("{}ByEdgeLength", mesh.name), |pts, _| {
        tri_max_edge_pts(pts) <= max_edge_length
    })
}

/// Connected-component extraction: all faces reachable from
/// `face_index` through shared edges (matched by corner positions,
/// so triangle soup works too).
pub fn extract_connected_mesh_faces(mesh: &TriMesh, face_index: usize) -> TriMesh {
    if face_index >= mesh.triangle_count() {
        return shell_like(mesh, &format!("{}ConnectedPart", mesh.name));
    }
    // Edge key -> face indices.
    let mut edge_faces: HashMap<((i64, i64, i64), (i64, i64, i64)), Vec<usize>> = HashMap::new();
    for fi in 0..mesh.triangle_count() {
        let Some(pts) = tri_points(mesh, fi) else { continue };
        for (p, q) in [(pts[0], pts[1]), (pts[1], pts[2]), (pts[2], pts[0])] {
            edge_faces.entry(edge_key(p, q)).or_default().push(fi);
        }
    }
    let mut visited: HashSet<usize> = HashSet::new();
    let mut queue: VecDeque<usize> = VecDeque::new();
    visited.insert(face_index);
    queue.push_back(face_index);
    while let Some(fi) = queue.pop_front() {
        let Some(pts) = tri_points(mesh, fi) else { continue };
        for (p, q) in [(pts[0], pts[1]), (pts[1], pts[2]), (pts[2], pts[0])] {
            if let Some(neighbours) = edge_faces.get(&edge_key(p, q)) {
                for &n in neighbours {
                    if visited.insert(n) {
                        queue.push_back(n);
                    }
                }
            }
        }
    }
    let mut selected: Vec<usize> = visited.into_iter().collect();
    selected.sort_unstable();
    submesh(mesh, &selected, &format!("{}ConnectedPart", mesh.name))
}

/// Extracts the contiguous mesh part containing `face_index`
/// (same component logic as [`extract_connected_mesh_faces`]).
pub fn extract_mesh_part(mesh: &TriMesh, face_index: usize) -> TriMesh {
    extract_connected_mesh_faces(mesh, face_index)
}

/// Unique undirected edges of the mesh as endpoint pairs.
pub fn extract_mesh_edges(mesh: &TriMesh) -> Vec<[Vec3; 2]> {
    let mut seen: HashSet<((i64, i64, i64), (i64, i64, i64))> = HashSet::new();
    let mut edges = Vec::new();
    for fi in 0..mesh.triangle_count() {
        let Some(pts) = tri_points(mesh, fi) else { continue };
        for (p, q) in [(pts[0], pts[1]), (pts[1], pts[2]), (pts[2], pts[0])] {
            if p.distance(q) > EPS && seen.insert(edge_key(p, q)) {
                edges.push([p, q]);
            }
        }
    }
    edges
}

/// Boundary (hole) loops of an open mesh as curves: edges used by a
/// single triangle, chained end-to-end. Closed meshes yield none.
pub fn dup_mesh_hole_boundary(mesh: &TriMesh) -> Vec<Curve> {
    let mut counts: HashMap<((i64, i64, i64), (i64, i64, i64)), (Vec3, Vec3, usize)> =
        HashMap::new();
    for fi in 0..mesh.triangle_count() {
        let Some(pts) = tri_points(mesh, fi) else { continue };
        for (p, q) in [(pts[0], pts[1]), (pts[1], pts[2]), (pts[2], pts[0])] {
            let entry = counts.entry(edge_key(p, q)).or_insert((p, q, 0));
            entry.2 += 1;
        }
    }
    let mut segments: Vec<(Vec3, Vec3)> = counts
        .values()
        .filter(|(_, _, count)| *count == 1)
        .map(|(p, q, _)| (*p, *q))
        .collect();

    let mut curves = Vec::new();
    while let Some((start, next)) = segments.pop() {
        let mut chain = vec![start, next];
        loop {
            let last = *chain.last().unwrap();
            if last.distance(chain[0]) <= 1e-6 && chain.len() > 2 {
                chain.pop();
                curves.push(Curve::from_polyline(chain, true));
                break;
            }
            let Some(pos) = segments.iter().position(|(a, b)| {
                a.distance(last) <= 1e-6 || b.distance(last) <= 1e-6
            }) else {
                curves.push(Curve::from_polyline(chain, false));
                break;
            };
            let (a, b) = segments.swap_remove(pos);
            chain.push(if a.distance(last) <= 1e-6 { b } else { a });
        }
    }
    curves
}

/// Extrudes the selected faces along their face normals by
/// `distance` (negative retracts), adding side walls; the original
/// selected faces are replaced by their offset copies.
pub fn extrude_mesh_faces(mesh: &TriMesh, face_indices: &[usize], distance: f64) -> TriMesh {
    let selected: HashSet<usize> = face_indices.iter().copied().collect();
    let mut out = shell_like(mesh, &format!("{}Extruded", mesh.name));
    for fi in 0..mesh.triangle_count() {
        let Some(pts) = tri_points(mesh, fi) else { continue };
        if !selected.contains(&fi) {
            out.add_triangle(pts[0], pts[1], pts[2]);
            continue;
        }
        let mut normal = tri_normal_pts(pts);
        if normal == Vec3::zero() {
            normal = Vec3::unit_z();
        }
        let offset = normal.scale(distance);
        let moved = [pts[0] + offset, pts[1] + offset, pts[2] + offset];
        // Side walls, then the moved top face; the base face stays open.
        for (i, j) in [(0usize, 1usize), (1, 2), (2, 0)] {
            out.add_triangle(pts[i], pts[j], moved[j]);
            out.add_triangle(pts[i], moved[j], moved[i]);
        }
        out.add_triangle(moved[0], moved[1], moved[2]);
    }
    out.compute_flat_normals();
    out
}

/// A mesh consisting of the single face `face_index` (a patch made of
/// that one triangle); an out-of-range index yields an empty mesh.
pub fn patch_single_face(mesh: &TriMesh, face_index: usize) -> TriMesh {
    submesh(mesh, &[face_index], &format!("{}Patch", mesh.name))
}

/// Snaps vertices lying within `tolerance` of each other onto shared
/// (centroid) vertices, compacting the vertex list; wireframe edge
/// endpoints are snapped along.
pub fn align_mesh_vertices(mesh: &TriMesh, tolerance: f64) -> TriMesh {
    let (mut welded, mapping) = weld_compact(mesh, tolerance);
    let tol = if tolerance.is_finite() {
        tolerance.max(0.0)
    } else {
        0.0
    };
    let snap_point = |p: Vec3| -> Vec3 {
        // Nearest original vertex wins; fall back to the point itself.
        let mut best: Option<(usize, f64)> = None;
        for (i, raw) in mesh.positions.iter().enumerate() {
            let d = pos_of(*raw).distance(p);
            if best.map_or(true, |(_, bd)| d < bd) {
                best = Some((i, d));
            }
        }
        match best {
            Some((old, d)) if d <= tol.max(1e-9) => {
                match mapping
                    .get(old)
                    .and_then(|&new| welded.positions.get(new))
                {
                    Some(np) => pos_of(*np),
                    None => p,
                }
            }
            _ => p,
        }
    };
    let snapped_edges: Vec<[f32; 3]> = mesh.edges.iter().map(|e| snap_point(pos_of(*e)).to_f32()).collect();
    welded.edges = snapped_edges;
    welded
}

/// Welds coincident vertices (within `tolerance`) so that edges sharing
/// an endpoint also share a vertex, and rebuilds the wireframe edge
/// list from the welded triangles.
pub fn match_mesh_edges(mesh: &TriMesh, tolerance: f64) -> TriMesh {
    let (mut welded, _) = weld_compact(mesh, tolerance);
    welded.edges.clear();
    let mut seen: HashSet<(u32, u32)> = HashSet::new();
    let welded_tris: Vec<[u32; 3]> = welded
        .indices
        .chunks_exact(3)
        .map(|t| [t[0], t[1], t[2]])
        .collect();
    for tri in welded_tris {
        for (a, b) in [(tri[0], tri[1]), (tri[1], tri[2]), (tri[2], tri[0])] {
            let key = if a <= b { (a, b) } else { (b, a) };
            if a != b && seen.insert(key) {
                if let (Some(pa), Some(pb)) = (
                    welded.positions.get(a as usize),
                    welded.positions.get(b as usize),
                ) {
                    let (pa, pb) = (*pa, *pb);
                    welded.add_edge(pos_of(pa), pos_of(pb));
                }
            }
        }
    }
    welded
}

/// Deletes the faces listed in `face_indices` (out-of-range ones are
/// ignored).
pub fn delete_mesh_faces(mesh: &TriMesh, face_indices: &[usize]) -> TriMesh {
    let remove: HashSet<usize> = face_indices.iter().copied().collect();
    let selected: Vec<usize> = (0..mesh.triangle_count())
        .filter(|i| !remove.contains(i))
        .collect();
    submesh(mesh, &selected, &format!("{}Deleted", mesh.name))
}

/// Casts a ray from `point` in a generic direction and reports whether
/// it is inside the (closed) mesh (odd crossing count).
fn point_in_mesh(mesh: &TriMesh, point: Vec3) -> bool {
    if mesh.triangle_count() == 0 {
        return false;
    }
    let dir = Vec3::new(1.0, 0.43, 0.71).normalize();
    let mut crossings = 0usize;
    for fi in 0..mesh.triangle_count() {
        let Some(pts) = tri_points(mesh, fi) else { continue };
        if let Some(t) = ray_triangle_t(point, dir, pts[0], pts[1], pts[2]) {
            if t > 1e-9 {
                crossings += 1;
            }
        }
    }
    crossings % 2 == 1
}

/// Clash detection: true when the meshes' bounding boxes overlap and
/// either their surfaces intersect or one mesh lies inside the other.
pub fn clash_detect_meshes(a: &TriMesh, b: &TriMesh) -> bool {
    if a.triangle_count() == 0 || b.triangle_count() == 0 {
        return false;
    }
    let (ba, bb) = (a.bounding_box(), b.bounding_box());
    if !ba.is_valid() || !bb.is_valid() {
        return false;
    }
    let overlaps = ba.min.x < bb.max.x
        && ba.max.x > bb.min.x
        && ba.min.y < bb.max.y
        && ba.max.y > bb.min.y
        && ba.min.z < bb.max.z
        && ba.max.z > bb.min.z;
    if !overlaps {
        return false;
    }
    if !mesh_intersection_points(a, b).is_empty() {
        return true;
    }
    // Nested solids: a vertex of one inside the other.
    a.positions
        .iter()
        .any(|p| point_in_mesh(b, pos_of(*p)))
        || b.positions
            .iter()
            .any(|p| point_in_mesh(a, pos_of(*p)))
}

/// Hydrostatics at waterline `water_z`: returns
/// `(displaced volume below the waterline, centre of buoyancy)`.
/// Triangles are clipped to `z <= water_z` and their signed tetrahedra
/// (about a point in the cutting plane) are summed exactly.
pub fn hydrostatics_report(mesh: &TriMesh, water_z: f64) -> (f64, Vec3) {
    if !water_z.is_finite() {
        return (0.0, Vec3::zero());
    }
    let reference = Vec3::new(0.0, 0.0, water_z);
    let mut volume = 0.0f64;
    let mut moment = Vec3::zero();
    for fi in 0..mesh.triangle_count() {
        let Some(pts) = tri_points(mesh, fi) else { continue };
        // Sutherland–Hodgman clip against z <= water_z.
        let mut poly: Vec<Vec3> = Vec::new();
        for i in 0..3 {
            let (cur, prev) = (pts[i], pts[(i + 2) % 3]);
            let cur_in = cur.z <= water_z;
            let prev_in = prev.z <= water_z;
            if cur_in != prev_in {
                let denom = cur.z - prev.z;
                let t = if denom.abs() < EPS {
                    0.0
                } else {
                    (water_z - prev.z) / denom
                };
                poly.push(prev.lerp(cur, t.clamp(0.0, 1.0)));
            }
            if cur_in {
                poly.push(cur);
            }
        }
        for k in 1..poly.len().saturating_sub(1) {
            let (p, q, r) = (poly[0], poly[k], poly[k + 1]);
            let tetra_vol = (p - reference).dot((q - reference).cross(r - reference)) / 6.0;
            volume += tetra_vol;
            let centroid = (p + q + r + reference).scale(0.25);
            moment = moment + centroid.scale(tetra_vol);
        }
    }
    if volume.abs() < EPS {
        (0.0, reference)
    } else {
        (volume.abs(), moment.scale(1.0 / volume))
    }
}

/// Surface-area moments: `(total area, area-weighted centroid)`.
pub fn area_moments(mesh: &TriMesh) -> (f64, Vec3) {
    let mut area = 0.0f64;
    let mut moment = Vec3::zero();
    for fi in 0..mesh.triangle_count() {
        let Some(pts) = tri_points(mesh, fi) else { continue };
        let a = tri_area_pts(pts);
        area += a;
        moment = moment + tri_centroid_pts(pts).scale(a);
    }
    if area <= EPS {
        (0.0, Vec3::zero())
    } else {
        (area, moment.scale(1.0 / area))
    }
}

// =====================================================================
// 3. UDT & transforms
// =====================================================================

/// Maelstrom twist about the vertical axis through `center`:
/// points rotate by `angle_deg` scaled linearly from full at the axis
/// to zero at `radius` (beyond it, points are unchanged). A
/// non-positive radius rotates everything by the full angle.
pub fn maelstrom_mesh(mesh: &TriMesh, center: Vec3, angle_deg: f64, radius: f64) -> TriMesh {
    map_mesh_points(mesh, |p| {
        let rel = p - center;
        let radial = (rel.x * rel.x + rel.y * rel.y).sqrt();
        let falloff = if radius > 0.0 && radius.is_finite() {
            (1.0 - radial / radius).clamp(0.0, 1.0)
        } else {
            1.0
        };
        center + rel.rotate_z_deg(angle_deg * falloff)
    })
}

/// FlowAlongSrf-style remap: the mesh's base bounding box
/// (`base_min`..`base_max`) is mapped onto a target box anchored at
/// `target_origin` with the same extents, plus a sinusoidal bulge of
/// `bend_z` peaking at the centre of the base rectangle.
pub fn flow_along_srf_mesh(
    mesh: &TriMesh,
    base_min: Vec3,
    base_max: Vec3,
    target_origin: Vec3,
    bend_z: f64,
) -> TriMesh {
    let span = base_max - base_min;
    let frac = |v: f64, lo: f64, s: f64| {
        if s.abs() < EPS {
            0.0
        } else {
            (v - lo) / s
        }
    };
    map_mesh_points(mesh, |p| {
        let (u, v, w) = (
            frac(p.x, base_min.x, span.x),
            frac(p.y, base_min.y, span.y),
            frac(p.z, base_min.z, span.z),
        );
        let bulge = bend_z * (std::f64::consts::PI * u).sin() * (std::f64::consts::PI * v).sin();
        Vec3::new(
            target_origin.x + u * span.x,
            target_origin.y + v * span.y,
            target_origin.z + w * span.z + bulge,
        )
    })
}

/// Soft-move: displaces points by `delta` with a smoothstep falloff
/// that is full at `center` and zero at `radius` (and beyond). A
/// non-positive radius leaves the mesh unchanged.
pub fn soft_move_mesh(mesh: &TriMesh, center: Vec3, radius: f64, delta: Vec3) -> TriMesh {
    if !(radius > 0.0) || !radius.is_finite() {
        return mesh.clone();
    }
    map_mesh_points(mesh, |p| {
        let t = (1.0 - p.distance(center) / radius).clamp(0.0, 1.0);
        let weight = t * t * (3.0 - 2.0 * t);
        p + delta.scale(weight)
    })
}

/// Scales a point list about `origin` by the uniform `factor`.
pub fn scale_positions(pts: &[Vec3], origin: Vec3, factor: f64) -> Vec<Vec3> {
    pts.iter()
        .map(|p| origin + (*p - origin).scale(factor))
        .collect()
}

/// Arrays copies of `mesh` along `curve` (one per sampled point,
/// `count` samples by arc length), each copy's bounding-box centre
/// placed on the sample point.
pub fn array_crv_on_srf(mesh: &TriMesh, curve: &Curve, count: usize) -> Vec<TriMesh> {
    if count == 0 || curve.points.is_empty() {
        return Vec::new();
    }
    let bbox = mesh.bounding_box();
    let centre = if bbox.is_valid() {
        bbox.center()
    } else {
        Vec3::zero()
    };
    curve
        .sample(count)
        .into_iter()
        .map(|target| {
            let mut copy = mesh.clone();
            copy.translate(target - centre);
            copy
        })
        .collect()
}

/// Arrays `nx × ny` copies of `mesh` on `plane`, offset along the
/// plane axes by `spacing_u` / `spacing_v`; the first copy coincides
/// with the input mesh.
pub fn array_srf(
    mesh: &TriMesh,
    plane: Plane,
    nx: usize,
    ny: usize,
    spacing_u: f64,
    spacing_v: f64,
) -> Vec<TriMesh> {
    let mut out = Vec::new();
    for row in 0..ny {
        for col in 0..nx {
            let offset = plane
                .x_axis
                .scale(col as f64 * spacing_u)
                + plane.y_axis.scale(row as f64 * spacing_v);
            let mut copy = mesh.clone();
            copy.translate(offset);
            out.push(copy);
        }
    }
    out
}

/// Orients `mesh` onto `curve`: its bounding-box centre is placed at
/// the curve start and it is yaw-rotated (about Z) so its local +X
/// aligns with the initial curve tangent.
pub fn orient_on_crv(mesh: &TriMesh, curve: &Curve) -> TriMesh {
    if curve.points.is_empty() {
        return mesh.clone();
    }
    let start = curve.points[0];
    let tangent = if curve.points.len() >= 2 {
        curve.points[1] - curve.points[0]
    } else {
        Vec3::unit_x()
    };
    let tangent = if tangent.length() < EPS {
        Vec3::unit_x()
    } else {
        tangent
    };
    let bbox = mesh.bounding_box();
    let centre = if bbox.is_valid() {
        bbox.center()
    } else {
        Vec3::zero()
    };
    let yaw_deg = tangent.y.atan2(tangent.x).to_degrees();
    let mut out = mesh.clone();
    out.translate(start - centre);
    out.rotate_z_deg(yaw_deg, start);
    out
}

/// Orients `mesh` onto `plane`: coordinates relative to the mesh
/// bounding-box centre are re-expressed in the plane basis, with the
/// centre placed at the plane origin.
pub fn orient_on_srf(mesh: &TriMesh, plane: Plane) -> TriMesh {
    let bbox = mesh.bounding_box();
    let centre = if bbox.is_valid() {
        bbox.center()
    } else {
        Vec3::zero()
    };
    map_mesh_points(mesh, |p| {
        let rel = p - centre;
        plane.origin
            + plane.x_axis.scale(rel.x)
            + plane.y_axis.scale(rel.y)
            + plane.normal.scale(rel.z)
    })
}

/// Remaps a mesh from construction plane `from` to construction plane
/// `to`, preserving plane-local (u, v, w) coordinates.
pub fn remap_cplane_mesh(mesh: &TriMesh, from: Plane, to: Plane) -> TriMesh {
    map_mesh_points(mesh, |p| {
        let rel = p - from.origin;
        let (u, v, w) = (
            rel.dot(from.x_axis),
            rel.dot(from.y_axis),
            rel.dot(from.normal),
        );
        to.origin
            + to.x_axis.scale(u)
            + to.y_axis.scale(v)
            + to.normal.scale(w)
    })
}

// =====================================================================
// Tests
// =====================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use crate::solid::mesh_volume_and_area;

    fn approx(actual: f64, expected: f64) {
        assert!(
            (actual - expected).abs() < 1e-6,
            "expected {actual} ~= {expected}"
        );
    }

    fn vec_approx(actual: Vec3, expected: Vec3) {
        approx(actual.x, expected.x);
        approx(actual.y, expected.y);
        approx(actual.z, expected.z);
    }

    fn p(mesh: &TriMesh, i: usize) -> Vec3 {
        Vec3::from_f32(mesh.positions[i])
    }

    fn two_tri_mesh() -> TriMesh {
        let mut mesh = TriMesh::new("Two");
        // Small right triangle (area 0.5) and big one (area 6).
        mesh.add_triangle(Vec3::zero(), Vec3::unit_x(), Vec3::unit_y());
        mesh.add_triangle(
            Vec3::new(5.0, 0.0, 0.0),
            Vec3::new(8.0, 0.0, 0.0),
            Vec3::new(5.0, 4.0, 0.0),
        );
        mesh.compute_flat_normals();
        mesh
    }

    #[test]
    fn mesh_box_dims_and_volume() {
        let mesh = mesh_box(2.0, 3.0, 4.0, Vec3::zero());
        assert_eq!(mesh.triangle_count(), 12);
        let (volume, area) = mesh_volume_and_area(&mesh);
        approx(volume.abs(), 24.0);
        approx(area, 52.0);
        let bbox = mesh.bounding_box();
        vec_approx(bbox.min, Vec3::new(-1.0, -1.5, -2.0));
        vec_approx(bbox.max, Vec3::new(1.0, 1.5, 2.0));
    }

    #[test]
    fn mesh_sphere_cylinder_cone_torus_plane() {
        let sphere = mesh_sphere(2.0, 16, 8, Vec3::new(1.0, 2.0, 3.0));
        let (sv, _) = mesh_volume_and_area(&sphere);
        assert!(sv.abs() > 30.0 && sv.abs() < 33.6, "sphere volume {sv}");
        vec_approx(sphere.bounding_box().max, Vec3::new(3.0, 4.0, 5.0));

        let cyl = mesh_cylinder(2.0, 3.0, 16, Vec3::new(10.0, 0.0, 5.0));
        let (cv, _) = mesh_volume_and_area(&cyl);
        assert!(cv.abs() > 35.0 && cv.abs() < 37.7, "cylinder volume {cv}");

        let cone = mesh_cone(2.0, 3.0, 16, Vec3::zero());
        assert_eq!(cone.triangle_count(), 32);
        approx(cone.bounding_box().max.z, 3.0);

        let torus = mesh_torus(2.0, 0.5, 12, 8, Vec3::zero());
        assert_eq!(torus.triangle_count(), 2 * 12 * 8);
        vec_approx(torus.bounding_box().max, Vec3::new(2.5, 2.5, 0.5));

        let plane = mesh_plane(4.0, 2.0, Vec3::new(10.0, 20.0, 30.0));
        assert_eq!(plane.triangle_count(), 2);
        let (_, pa) = mesh_volume_and_area(&plane);
        approx(pa, 8.0);
    }

    #[test]
    fn mesh_from_points_grid_and_errors() {
        let pts = vec![
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(1.0, 0.0, 0.5),
            Vec3::new(0.0, 1.0, 0.0),
            Vec3::new(1.0, 1.0, 0.5),
        ];
        let mesh = mesh_from_points(&pts, 2, 2).unwrap();
        assert_eq!(mesh.triangle_count(), 2);
        assert_eq!(mesh.vertex_count(), 4);
        // First triangle normal tilts toward -Z? Points rise toward +X,
        // so normal has a negative x component and positive z.
        let n = Vec3::from_f32(mesh.normals[0]);
        assert!(n.z > 0.0, "normal {n:?}");
        assert!(mesh_from_points(&pts, 3, 2).is_err());
        assert!(mesh_from_points(&pts, 1, 4).is_err());
        let bad = vec![Vec3::new(f64::NAN, 0.0, 0.0); 4];
        assert!(mesh_from_points(&bad, 2, 2).is_err());
    }

    #[test]
    fn boolean_disjoint_boxes() {
        let a = mesh_box(2.0, 2.0, 2.0, Vec3::zero());
        let b = mesh_box(2.0, 2.0, 2.0, Vec3::new(10.0, 0.0, 0.0));
        let union = mesh_boolean_union(&a, &b);
        approx(mesh_volume_and_area(&union).0.abs(), 16.0);
        approx(
            mesh_volume_and_area(&mesh_boolean_difference(&a, &b)).0.abs(),
            8.0,
        );
        assert_eq!(
            mesh_boolean_intersection(&a, &b).triangle_count(),
            0
        );
        let pieces = mesh_boolean_split(&a, &b);
        assert_eq!(pieces.len(), 1);
        approx(mesh_volume_and_area(&pieces[0]).0.abs(), 8.0);
    }

    #[test]
    fn boolean_overlapping_boxes() {
        let a = mesh_box(2.0, 2.0, 2.0, Vec3::zero());
        let b = mesh_box(2.0, 2.0, 2.0, Vec3::new(1.0, 0.0, 0.0));
        let inter = mesh_boolean_intersection(&a, &b);
        assert!(inter.triangle_count() > 0);
        approx(mesh_volume_and_area(&inter).0.abs(), 4.0);
        let union = mesh_boolean_union(&a, &b);
        approx(mesh_volume_and_area(&union).0.abs(), 12.0);
        let diff = mesh_boolean_difference(&a, &b);
        approx(mesh_volume_and_area(&diff).0.abs(), 4.0);
        let pieces = mesh_boolean_split(&a, &b);
        assert!(pieces.len() >= 2);
    }

    #[test]
    fn mesh_intersect_curves_overlap_and_disjoint() {
        let a = mesh_box(2.0, 2.0, 2.0, Vec3::zero());
        let b = mesh_box(2.0, 2.0, 2.0, Vec3::new(1.0, 0.0, 0.0));
        let curves = mesh_intersect_curves(&a, &b);
        assert!(!curves.is_empty());
        for c in &curves {
            assert!(c.length() > 0.0);
        }
        let far = mesh_box(2.0, 2.0, 2.0, Vec3::new(10.0, 0.0, 0.0));
        assert!(mesh_intersect_curves(&a, &far).is_empty());
    }

    #[test]
    fn mesh_outline_plane_and_sphere() {
        let plane = mesh_plane(4.0, 2.0, Vec3::zero());
        // Open plane: 4 boundary edges (viewing along -Z).
        let outline = mesh_outline_2d(&plane, Vec3::new(0.0, 0.0, -1.0));
        assert_eq!(outline.len(), 4);
        // Sphere silhouette seen from +Z is a non-empty set of segments.
        let sphere = mesh_sphere(1.0, 24, 12, Vec3::zero());
        let silhouette = mesh_outline_2d(&sphere, Vec3::unit_z());
        assert!(!silhouette.is_empty());
        // Zero view direction falls back to +Z.
        assert_eq!(
            mesh_outline_2d(&plane, Vec3::zero()).len(),
            outline.len()
        );
    }

    #[test]
    fn collapse_mesh_edge_and_face() {
        let plane = mesh_plane(2.0, 2.0, Vec3::zero());
        let collapsed = collapse_mesh_edge(&plane, 0, 1);
        assert_eq!(collapsed.triangle_count(), 1);
        // Midpoint of (-1,-1,0) and (1,-1,0).
        vec_approx(p(&collapsed, 0), Vec3::new(0.0, -1.0, 0.0));
        // Out-of-range collapse is a no-op clone.
        assert_eq!(collapse_mesh_edge(&plane, 0, 99).triangle_count(), 2);

        let bx = mesh_box(2.0, 2.0, 2.0, Vec3::zero());
        assert_eq!(collapse_mesh_face(&bx, 0).triangle_count(), 11);
        assert_eq!(collapse_mesh_face(&bx, 99).triangle_count(), 12);
    }

    #[test]
    fn collapse_by_area_aspect_edge_length() {
        let mesh = two_tri_mesh();
        // Small triangle (area 0.5) removed at threshold 1.0.
        let by_area = collapse_mesh_faces_by_area(&mesh, 1.0);
        assert_eq!(by_area.triangle_count(), 1);
        // Both triangles are right-isosceles-ish: aspect of the small
        // one is sqrt(2) ~= 1.414 (max/min edge), big one 5/3 ~= 1.67.
        let by_aspect = collapse_mesh_faces_by_aspect_ratio(&mesh, 1.5);
        assert_eq!(by_aspect.triangle_count(), 1);
        // Big triangle has a 5-long edge; at 2.0 only the small remains.
        let by_edge = collapse_mesh_faces_by_edge_length(&mesh, 2.0);
        assert_eq!(by_edge.triangle_count(), 1);
        let (_, area) = mesh_volume_and_area(&by_edge);
        approx(area, 0.5);
    }

    #[test]
    fn collapse_mesh_vertex_moves_to_neighbour_centroid() {
        // Indexed quad fan: vertex 0 neighbours 1, 2, 3 (not collinear,
        // so neither face degenerates when 0 moves to their centroid).
        let mut mesh = TriMesh::new("Quad");
        let v0 = mesh.add_vertex(Vec3::zero());
        let v1 = mesh.add_vertex(Vec3::unit_x());
        let v2 = mesh.add_vertex(Vec3::new(1.0, 1.0, 0.0));
        let v3 = mesh.add_vertex(Vec3::unit_y());
        mesh.add_triangle_indices(v0, v1, v2);
        mesh.add_triangle_indices(v0, v2, v3);
        mesh.compute_smooth_normals();
        let collapsed = collapse_mesh_vertex(&mesh, 0);
        assert_eq!(collapsed.triangle_count(), 2);
        vec_approx(
            p(&collapsed, 0),
            Vec3::new(2.0 / 3.0, 2.0 / 3.0, 0.0),
        );
        assert_eq!(collapse_mesh_vertex(&mesh, 99).triangle_count(), 2);
    }

    #[test]
    fn extract_by_area_aspect_edge_length() {
        let mesh = two_tri_mesh();
        assert_eq!(extract_mesh_faces_by_area(&mesh, 1.0).triangle_count(), 1);
        assert_eq!(
            extract_mesh_faces_by_aspect_ratio(&mesh, 1.5).triangle_count(),
            1
        );
        let by_edge = extract_mesh_faces_by_edge_length(&mesh, 2.0);
        assert_eq!(by_edge.triangle_count(), 1);
        let (_, area) = mesh_volume_and_area(&by_edge);
        approx(area, 0.5);
        approx(mesh_volume_and_area(&extract_mesh_faces_by_area(&mesh, 0.0)).1, 6.5);
    }

    #[test]
    fn extract_by_draft_angle_box() {
        let bx = mesh_box(2.0, 2.0, 2.0, Vec3::zero());
        // Top + bottom faces (4 triangles) have draft 90 degrees.
        let steep = extract_mesh_faces_by_draft_angle(&bx, 45.0);
        assert_eq!(steep.triangle_count(), 4);
        // Everything passes a 0-degree threshold.
        assert_eq!(
            extract_mesh_faces_by_draft_angle(&bx, 0.0).triangle_count(),
            12
        );
    }

    #[test]
    fn extract_duplicate_faces() {
        let mut mesh = TriMesh::new("Dup");
        mesh.add_triangle(Vec3::zero(), Vec3::unit_x(), Vec3::unit_y());
        // Same corners, different order -> duplicate.
        mesh.add_triangle(Vec3::unit_x(), Vec3::zero(), Vec3::unit_y());
        mesh.add_triangle(
            Vec3::new(3.0, 0.0, 0.0),
            Vec3::new(4.0, 0.0, 0.0),
            Vec3::new(3.0, 1.0, 0.0),
        );
        mesh.compute_flat_normals();
        assert_eq!(extract_duplicate_mesh_faces(&mesh).triangle_count(), 2);
    }

    #[test]
    fn extract_connected_and_part() {
        let bx = mesh_box(2.0, 2.0, 2.0, Vec3::zero());
        assert_eq!(extract_connected_mesh_faces(&bx, 0).triangle_count(), 12);
        assert_eq!(extract_mesh_part(&bx, 5).triangle_count(), 12);
        assert_eq!(extract_connected_mesh_faces(&bx, 99).triangle_count(), 0);

        // Two disjoint triangles: each component has one face.
        let mesh = two_tri_mesh();
        assert_eq!(extract_connected_mesh_faces(&mesh, 0).triangle_count(), 1);
        assert_eq!(extract_mesh_part(&mesh, 1).triangle_count(), 1);
    }

    #[test]
    fn extract_mesh_edges_unique() {
        let mut mesh = TriMesh::new("Tri");
        mesh.add_triangle(Vec3::zero(), Vec3::unit_x(), Vec3::unit_y());
        mesh.compute_flat_normals();
        assert_eq!(extract_mesh_edges(&mesh).len(), 3);
        let bx = mesh_box(2.0, 2.0, 2.0, Vec3::zero());
        // Cube edges (12) plus one diagonal per face (6) = 18.
        assert_eq!(extract_mesh_edges(&bx).len(), 18);
    }

    #[test]
    fn dup_hole_boundary_plane_closed_box() {
        let plane = mesh_plane(4.0, 2.0, Vec3::zero());
        let loops = dup_mesh_hole_boundary(&plane);
        assert_eq!(loops.len(), 1);
        assert!(loops[0].closed);
        assert_eq!(loops[0].points.len(), 4);
        approx(loops[0].length(), 12.0);
        let bx = mesh_box(2.0, 2.0, 2.0, Vec3::zero());
        assert!(dup_mesh_hole_boundary(&bx).is_empty());
    }

    #[test]
    fn extrude_mesh_faces_single() {
        let plane = mesh_plane(2.0, 2.0, Vec3::zero());
        let out = extrude_mesh_faces(&plane, &[0], 2.0);
        // Other face (1) + top (1) + 3 side walls x 2 triangles.
        assert_eq!(out.triangle_count(), 8);
        assert!(out.bounding_box().max.z >= 2.0 - 1e-6);
        // Empty selection keeps the mesh intact.
        assert_eq!(extrude_mesh_faces(&plane, &[], 2.0).triangle_count(), 2);
    }

    #[test]
    fn patch_single_face_and_delete_faces() {
        let bx = mesh_box(2.0, 2.0, 2.0, Vec3::zero());
        let patch = patch_single_face(&bx, 3);
        assert_eq!(patch.triangle_count(), 1);
        approx(mesh_volume_and_area(&patch).1, 2.0);
        assert_eq!(patch_single_face(&bx, 99).triangle_count(), 0);
        assert_eq!(delete_mesh_faces(&bx, &[0, 1]).triangle_count(), 10);
        assert_eq!(delete_mesh_faces(&bx, &[]).triangle_count(), 12);
    }

    #[test]
    fn align_and_match_mesh_vertices() {
        let bx = mesh_box(2.0, 2.0, 2.0, Vec3::zero());
        assert_eq!(bx.vertex_count(), 24);
        let aligned = align_mesh_vertices(&bx, 1e-6);
        assert_eq!(aligned.vertex_count(), 8);
        assert_eq!(aligned.triangle_count(), 12);
        vec_approx(aligned.bounding_box().min, Vec3::new(-1.0, -1.0, -1.0));

        let matched = match_mesh_edges(&bx, 1e-6);
        assert_eq!(matched.vertex_count(), 8);
        assert_eq!(matched.triangle_count(), 12);
        // 12 cube edges + 6 face diagonals, two points per edge.
        assert_eq!(matched.edges.len(), 2 * 18);
    }

    #[test]
    fn clash_detect_cases() {
        let a = mesh_box(2.0, 2.0, 2.0, Vec3::zero());
        let overlapping = mesh_box(2.0, 2.0, 2.0, Vec3::new(1.0, 0.0, 0.0));
        assert!(clash_detect_meshes(&a, &overlapping));
        let far = mesh_box(2.0, 2.0, 2.0, Vec3::new(10.0, 0.0, 0.0));
        assert!(!clash_detect_meshes(&a, &far));
        // Fully nested (no surface intersection) still clashes.
        let nested = mesh_box(1.0, 1.0, 1.0, Vec3::new(0.25, 0.0, 0.0));
        assert!(clash_detect_meshes(&a, &nested));
        let empty = TriMesh::new("Empty");
        assert!(!clash_detect_meshes(&a, &empty));
    }

    #[test]
    fn hydrostatics_half_and_full_box() {
        let bx = mesh_box(2.0, 2.0, 2.0, Vec3::zero());
        let (volume, cob) = hydrostatics_report(&bx, 0.0);
        approx(volume, 4.0);
        vec_approx(cob, Vec3::new(0.0, 0.0, -0.5));
        let (full, _) = hydrostatics_report(&bx, 5.0);
        approx(full, 8.0);
        let (none, _) = hydrostatics_report(&bx, -5.0);
        approx(none, 0.0);
    }

    #[test]
    fn area_moments_box_and_empty() {
        let bx = mesh_box(2.0, 3.0, 4.0, Vec3::new(1.0, 2.0, 3.0));
        let (area, centroid) = area_moments(&bx);
        approx(area, 52.0);
        vec_approx(centroid, Vec3::new(1.0, 2.0, 3.0));
        let empty = TriMesh::new("Empty");
        assert_eq!(area_moments(&empty), (0.0, Vec3::zero()));
    }

    #[test]
    fn maelstrom_twists_with_falloff() {
        let mut mesh = TriMesh::new("Spin");
        mesh.add_triangle(
            Vec3::new(1.0, 0.0, 0.0),
            Vec3::new(2.0, 0.0, 0.0),
            Vec3::new(1.0, 1.0, 0.0),
        );
        mesh.compute_flat_normals();
        let out = maelstrom_mesh(&mesh, Vec3::zero(), 90.0, 2.0);
        // r = 1 -> falloff 0.5 -> 45 degrees.
        let s = (std::f64::consts::FRAC_PI_4).sin();
        let c = (std::f64::consts::FRAC_PI_4).cos();
        vec_approx(p(&out, 0), Vec3::new(c, s, 0.0));
        // r = 2 -> falloff 0 -> unchanged.
        vec_approx(p(&out, 1), Vec3::new(2.0, 0.0, 0.0));
    }

    #[test]
    fn flow_along_srf_zero_and_bend() {
        let bx = mesh_box(2.0, 2.0, 2.0, Vec3::zero());
        let flat = flow_along_srf_mesh(
            &bx,
            Vec3::new(-1.0, -1.0, -1.0),
            Vec3::new(1.0, 1.0, 1.0),
            Vec3::new(10.0, 0.0, 0.0),
            0.0,
        );
        // base_min maps onto target_origin (the minimum corner).
        vec_approx(flat.bounding_box().min, Vec3::new(10.0, 0.0, 0.0));
        vec_approx(flat.bounding_box().max, Vec3::new(12.0, 2.0, 2.0));
        // A bulge lifts the centre of the base rectangle (u = v = 0.5)
        // by bend_z, but not its corners.
        let grid_pts: Vec<Vec3> = (-1..=1)
            .flat_map(|y| (-1..=1).map(move |x| Vec3::new(x as f64, y as f64, 0.0)))
            .collect();
        let grid = mesh_from_points(&grid_pts, 3, 3).unwrap();
        let bent = flow_along_srf_mesh(
            &grid,
            Vec3::new(-1.0, -1.0, 0.0),
            Vec3::new(1.0, 1.0, 0.0),
            Vec3::new(10.0, 0.0, 0.0),
            5.0,
        );
        vec_approx(p(&bent, 4), Vec3::new(11.0, 1.0, 5.0));
        assert!(bent.bounding_box().max.z > 4.9);
    }

    #[test]
    fn soft_move_falloff() {
        let mut mesh = TriMesh::new("Soft");
        mesh.add_triangle(
            Vec3::zero(),
            Vec3::new(10.0, 0.0, 0.0),
            Vec3::new(0.0, 10.0, 0.0),
        );
        mesh.compute_flat_normals();
        let out = soft_move_mesh(&mesh, Vec3::zero(), 2.0, Vec3::new(0.0, 0.0, 5.0));
        vec_approx(p(&out, 0), Vec3::new(0.0, 0.0, 5.0));
        vec_approx(p(&out, 1), Vec3::new(10.0, 0.0, 0.0));
        assert_eq!(
            soft_move_mesh(&mesh, Vec3::zero(), 0.0, Vec3::unit_z()).positions,
            mesh.positions
        );
    }

    #[test]
    fn scale_positions_about_origin() {
        let pts = vec![Vec3::new(2.0, 0.0, 0.0), Vec3::new(1.0, 1.0, 1.0)];
        let scaled = scale_positions(&pts, Vec3::unit_x(), 2.0);
        vec_approx(scaled[0], Vec3::new(3.0, 0.0, 0.0));
        vec_approx(scaled[1], Vec3::new(1.0, 2.0, 2.0));
        assert!(scale_positions(&[], Vec3::zero(), 2.0).is_empty());
    }

    #[test]
    fn array_crv_on_srf_along_line() {
        let bx = mesh_box(2.0, 2.0, 2.0, Vec3::zero());
        let path = Curve::line(Vec3::zero(), Vec3::new(10.0, 0.0, 0.0));
        let copies = array_crv_on_srf(&bx, &path, 3);
        assert_eq!(copies.len(), 3);
        approx(copies[2].bounding_box().min.x, 9.0);
        approx(copies[1].bounding_box().center().x, 5.0);
        assert!(array_crv_on_srf(&bx, &path, 0).is_empty());
    }

    #[test]
    fn array_srf_grid() {
        let bx = mesh_box(2.0, 2.0, 2.0, Vec3::zero());
        let copies = array_srf(&bx, Plane::xy(), 2, 2, 10.0, 20.0);
        assert_eq!(copies.len(), 4);
        // Far corner copy centre at (+10, +20).
        vec_approx(copies[3].bounding_box().center(), Vec3::new(10.0, 20.0, 0.0));
        assert!(array_srf(&bx, Plane::xy(), 0, 3, 10.0, 10.0).is_empty());
    }

    #[test]
    fn orient_on_crv_yaw() {
        let bx = mesh_box(2.0, 4.0, 2.0, Vec3::zero());
        let path = Curve::line(Vec3::new(5.0, 0.0, 0.0), Vec3::new(5.0, 10.0, 0.0));
        let out = orient_on_crv(&bx, &path);
        // Rotated 90 degrees about Z at (5,0,0): X/Y extents swap.
        vec_approx(out.bounding_box().min, Vec3::new(3.0, -1.0, -1.0));
        vec_approx(out.bounding_box().max, Vec3::new(7.0, 1.0, 1.0));
        // Empty curve returns the mesh unchanged.
        let empty = Curve {
            points: Vec::new(),
            closed: false,
            kind: crate::curve::CurveKind::Polyline,
        };
        assert_eq!(orient_on_crv(&bx, &empty).positions, bx.positions);
    }

    #[test]
    fn orient_on_srf_places_on_plane() {
        let bx = mesh_box(2.0, 4.0, 2.0, Vec3::zero());
        let plane = Plane::from_origin_normal(Vec3::new(0.0, 0.0, 10.0), Vec3::unit_z());
        let out = orient_on_srf(&bx, plane);
        vec_approx(out.bounding_box().min, Vec3::new(-1.0, -2.0, 9.0));
        vec_approx(out.bounding_box().max, Vec3::new(1.0, 2.0, 11.0));
    }

    #[test]
    fn remap_cplane_mesh_shifts_plane() {
        let bx = mesh_box(2.0, 2.0, 2.0, Vec3::zero());
        let to = Plane::from_origin_normal(Vec3::new(10.0, 0.0, 0.0), Vec3::unit_z());
        let out = remap_cplane_mesh(&bx, Plane::xy(), to);
        vec_approx(out.bounding_box().min, Vec3::new(9.0, -1.0, -1.0));
        vec_approx(out.bounding_box().max, Vec3::new(11.0, 1.0, 1.0));
        // Round-trip restores the original placement.
        let back = remap_cplane_mesh(&out, to, Plane::xy());
        vec_approx(back.bounding_box().min, Vec3::new(-1.0, -1.0, -1.0));
    }
}
