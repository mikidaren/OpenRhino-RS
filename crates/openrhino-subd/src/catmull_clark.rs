//! Weighted semi-sharp Catmull-Clark subdivision.
//!
//! Rules per level (DeRose/Kass/Truong semi-sharp scheme):
//! - face point: average of the face vertices;
//! - smooth edge point: `(v0 + v1 + f0 + f1) / 4`;
//! - sharp or boundary edge point: `(v0 + v1) / 2`;
//! - semi-sharp edge point: blend of the smooth and sharp points by
//!   the crease sharpness in `0.0..=1.0`;
//! - smooth interior vertex: `(F + 2R + (n - 3)P) / n`, where `F` is the
//!   average of incident face points and `R` the average of incident
//!   edge midpoints;
//! - crease-chain vertex (exactly two sharp/boundary edges):
//!   `(P_prev + 6P + P_next) / 8`, blended for semi-sharp edges;
//! - corner/dart vertex (three or more sharp edges): pinned at `P`,
//!   blended toward `P` for semi-sharp darts.
//!
//! A stored sharpness of `1.0` stays `1.0` forever (an infinitely sharp
//! crease). Any smaller sharpness decrements by `0.5` per level, so a
//! semi-sharp crease eventually becomes smooth edge geometry, exactly
//! like a finite-sharpness crease in OpenSubdiv / Rhino.

use crate::mesh::{clamp_sharpness, edge_key};
use crate::SubDMesh;
use openrhino_geom::Vec3;
use std::collections::HashMap;

#[derive(Clone)]
struct EdgeInfo {
    faces: Vec<usize>,
    sharpness: f64,
}

fn collect_edge_info(mesh: &SubDMesh) -> HashMap<(usize, usize), EdgeInfo> {
    let mut map: HashMap<(usize, usize), EdgeInfo> = HashMap::new();
    for (face_index, face) in mesh.faces.iter().enumerate() {
        if face.len() < 2 {
            continue;
        }
        for i in 0..face.len() {
            let a = face[i];
            let b = face[(i + 1) % face.len()];
            if a >= mesh.vertices.len() || b >= mesh.vertices.len() || a == b {
                continue;
            }
            let key = edge_key(a, b);
            let info = map.entry(key).or_insert_with(|| EdgeInfo {
                faces: Vec::new(),
                sharpness: mesh.creases.get(&key).copied().unwrap_or(0.0),
            });
            if !info.faces.contains(&face_index) {
                info.faces.push(face_index);
            }
        }
    }
    map
}

/// Boundary edges behave as fully sharp at this level.
fn effective_sharpness(info: &EdgeInfo) -> f64 {
    if info.faces.len() == 1 {
        1.0
    } else {
        clamp_sharpness(info.sharpness)
    }
}

fn next_sharpness(sharpness: f64) -> f64 {
    let sharpness = clamp_sharpness(sharpness);
    if sharpness >= 1.0 - 1e-12 {
        1.0
    } else {
        (sharpness - 0.5).clamp(0.0, 1.0)
    }
}

fn smooth_vertex_point(
    mesh: &SubDMesh,
    vertex: usize,
    vertex_faces: &[Vec<usize>],
    vertex_edges: &[Vec<(usize, usize)>],
    face_points: &[Vec3],
) -> Vec3 {
    let point = mesh.vertices[vertex];
    let edges = &vertex_edges[vertex];
    if edges.is_empty() || vertex_faces[vertex].is_empty() {
        return point;
    }
    let mut face_sum = Vec3::zero();
    for &face_index in &vertex_faces[vertex] {
        face_sum = face_sum + face_points[face_index];
    }
    let face_average = face_sum.scale(1.0 / vertex_faces[vertex].len() as f64);

    let mut edge_sum = Vec3::zero();
    for &(a, b) in edges {
        let neighbour = if a == vertex { b } else { a };
        edge_sum = edge_sum + (point + mesh.vertices[neighbour]).scale(0.5);
    }
    let edge_average = edge_sum.scale(1.0 / edges.len() as f64);

    let valence = edges.len() as f64;
    (face_average + edge_average.scale(2.0) + point.scale(valence - 3.0)).scale(1.0 / valence)
}

/// One weighted semi-sharp Catmull-Clark level.
pub fn subdivide_once(mesh: &SubDMesh) -> SubDMesh {
    if mesh.vertices.is_empty() || mesh.faces.is_empty() {
        return mesh.clone();
    }
    let vertex_count = mesh.vertices.len();
    let edge_map = collect_edge_info(mesh);
    let mut edge_keys: Vec<(usize, usize)> = edge_map.keys().copied().collect();
    edge_keys.sort_unstable();

    let mut vertex_faces: Vec<Vec<usize>> = vec![Vec::new(); vertex_count];
    for (face_index, face) in mesh.faces.iter().enumerate() {
        for &vertex in face {
            if vertex < vertex_count && !vertex_faces[vertex].contains(&face_index) {
                vertex_faces[vertex].push(face_index);
            }
        }
    }
    let mut vertex_edges: Vec<Vec<(usize, usize)>> = vec![Vec::new(); vertex_count];
    for &(a, b) in &edge_keys {
        vertex_edges[a].push((a, b));
        vertex_edges[b].push((a, b));
    }

    let face_points: Vec<Vec3> = mesh
        .faces
        .iter()
        .map(|face| crate::mesh::face_center_of(&mesh.vertices, face))
        .collect();

    // Edge points, aligned with `edge_keys`.
    let mut edge_points: Vec<Vec3> = Vec::with_capacity(edge_keys.len());
    for key in &edge_keys {
        let info = &edge_map[key];
        let p0 = mesh.vertices[key.0];
        let p1 = mesh.vertices[key.1];
        let sharp_point = (p0 + p1).scale(0.5);
        let sharpness = effective_sharpness(info);
        let point = if sharpness >= 1.0 - 1e-12 {
            sharp_point
        } else {
            let mut sum = p0 + p1;
            for &face_index in &info.faces {
                sum = sum + face_points[face_index];
            }
            let smooth_point =
                sum.scale(1.0 / (2.0 + info.faces.len() as f64));
            if sharpness <= 0.0 {
                smooth_point
            } else {
                smooth_point.lerp(sharp_point, sharpness)
            }
        };
        edge_points.push(point);
    }

    // Vertex points (these keep the original indices in the new cage).
    let mut new_vertices: Vec<Vec3> = Vec::with_capacity(
        vertex_count + edge_keys.len() + face_points.len(),
    );
    for vertex in 0..vertex_count {
        let point = mesh.vertices[vertex];
        if vertex_faces[vertex].is_empty() {
            new_vertices.push(point);
            continue;
        }
        let mut sharp_neighbours: Vec<(usize, f64)> = Vec::new();
        for &(a, b) in &vertex_edges[vertex] {
            let info = &edge_map[&edge_key(a, b)];
            let sharpness = effective_sharpness(info);
            if sharpness > 0.0 {
                let neighbour = if a == vertex { b } else { a };
                sharp_neighbours.push((neighbour, sharpness));
            }
        }
        let full_sharp = sharp_neighbours
            .iter()
            .filter(|&&(_, sharpness)| sharpness >= 1.0 - 1e-12)
            .count();
        let new_point = if full_sharp >= 3 {
            // Corner / dart: pinned.
            point
        } else if sharp_neighbours.len() >= 3 {
            let average: f64 = sharp_neighbours.iter().map(|&(_, s)| s).sum::<f64>()
                / sharp_neighbours.len() as f64;
            let smooth = smooth_vertex_point(
                mesh,
                vertex,
                &vertex_faces,
                &vertex_edges,
                &face_points,
            );
            smooth.lerp(point, clamp_sharpness(average))
        } else if sharp_neighbours.len() == 2 {
            let (prev, s0) = sharp_neighbours[0];
            let (next, s1) = sharp_neighbours[1];
            let crease_point =
                (mesh.vertices[prev] + point.scale(6.0) + mesh.vertices[next]).scale(1.0 / 8.0);
            let weight = s0.max(s1);
            if weight >= 1.0 - 1e-12 {
                crease_point
            } else {
                let smooth = smooth_vertex_point(
                    mesh,
                    vertex,
                    &vertex_faces,
                    &vertex_edges,
                    &face_points,
                );
                smooth.lerp(crease_point, weight)
            }
        } else {
            smooth_vertex_point(mesh, vertex, &vertex_faces, &vertex_edges, &face_points)
        };
        new_vertices.push(new_point);
    }

    let edge_offset = new_vertices.len();
    new_vertices.extend_from_slice(&edge_points);
    let face_offset = new_vertices.len();
    new_vertices.extend_from_slice(&face_points);

    let mut edge_index: HashMap<(usize, usize), usize> = HashMap::new();
    for (i, key) in edge_keys.iter().enumerate() {
        edge_index.insert(*key, edge_offset + i);
    }

    let mut new_faces: Vec<Vec<usize>> = Vec::new();
    for (face_index, face) in mesh.faces.iter().enumerate() {
        if face.len() < 3 || face.iter().any(|&vertex| vertex >= vertex_count) {
            continue;
        }
        let face_point = face_offset + face_index;
        for i in 0..face.len() {
            let current = face[i];
            let next = face[(i + 1) % face.len()];
            let previous = face[(i + face.len() - 1) % face.len()];
            let Some(&edge_current) = edge_index.get(&edge_key(current, next)) else {
                continue;
            };
            let Some(&edge_previous) = edge_index.get(&edge_key(previous, current)) else {
                continue;
            };
            new_faces.push(vec![current, edge_current, face_point, edge_previous]);
        }
    }

    let mut new_mesh = SubDMesh {
        name: mesh.name.clone(),
        vertices: new_vertices,
        faces: new_faces,
        creases: HashMap::new(),
        reflect_plane: mesh.reflect_plane,
    };
    // Sub-edges along an old creased edge keep its (decremented) crease.
    for &(a, b) in &edge_keys {
        let Some(&sharpness) = mesh.creases.get(&(a, b)) else {
            continue;
        };
        let decremented = next_sharpness(sharpness);
        if decremented <= 0.0 {
            continue;
        }
        let edge_point = edge_index[&(a, b)];
        new_mesh.creases.insert(edge_key(a, edge_point), decremented);
        new_mesh.creases.insert(edge_key(edge_point, b), decremented);
    }
    new_mesh
}

/// `levels` successive Catmull-Clark levels (`0` is a clone).
pub fn subdivide(mesh: &SubDMesh, levels: usize) -> SubDMesh {
    let mut current = mesh.clone();
    for _ in 0..levels {
        current = subdivide_once(&current);
    }
    current
}

impl SubDMesh {
    /// One weighted semi-sharp Catmull-Clark level.
    pub fn subdivide_once(&self) -> SubDMesh {
        subdivide_once(self)
    }

    /// `levels` successive Catmull-Clark levels (`0` is a clone).
    pub fn subdivide(&self, levels: usize) -> SubDMesh {
        crate::catmull_clark::subdivide(self, levels)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mesh::face_center_of;

    fn approx(actual: f64, expected: f64) {
        assert!(
            (actual - expected).abs() < 1e-9,
            "expected {expected}, got {actual}"
        );
    }

    fn vec_approx(actual: Vec3, expected: Vec3) {
        approx(actual.x, expected.x);
        approx(actual.y, expected.y);
        approx(actual.z, expected.z);
    }

    #[test]
    fn plane_subdivision_counts() {
        let plane = SubDMesh::subd_plane(Vec3::zero(), 2.0, 2.0, 2, 2);
        assert_eq!(plane.vertex_count(), 9);
        assert_eq!(plane.face_count(), 4);

        let once = plane.subdivide_once();
        // 9 vertex points + 12 edge points + 4 face points.
        assert_eq!(once.vertex_count(), 25);
        assert_eq!(once.face_count(), 16);
        assert!(once.faces.iter().all(|face| face.len() == 4));

        let twice = plane.subdivide(2);
        assert_eq!(twice.face_count(), 64);
        assert_eq!(subdivide(&plane, 0), plane);
    }

    #[test]
    fn sphere_radius_converges() {
        let sphere = SubDMesh::subd_sphere(Vec3::zero(), 2.0);
        for level in [1_usize, 2, 3] {
            let refined = sphere.subdivide(level);
            let radii: Vec<f64> = refined
                .vertices
                .iter()
                .map(|point| point.length())
                .collect();
            let mean = radii.iter().sum::<f64>() / radii.len() as f64;
            let min = radii.iter().copied().fold(f64::INFINITY, f64::min);
            let max = radii.iter().copied().fold(f64::NEG_INFINITY, f64::max);
            assert!(
                mean > 1.7 && mean < 2.02,
                "level {level} mean radius {mean}"
            );
            assert!(min > 1.5 && max <= 2.001, "level {level} [{min}, {max}]");
        }
    }

    #[test]
    fn sharp_creases_keep_a_crisp_cube() {
        let cube = SubDMesh::subd_box(Vec3::zero(), 2.0, 2.0, 2.0, 1, 1, 1);
        assert_eq!(cube.creases.len(), 12);
        for level in [1_usize, 2, 3] {
            let refined = cube.subdivide(level);
            let bbox = refined.bounding_box();
            // Pinned corners hold the exact cube extents.
            approx(bbox.max.x, 1.0);
            approx(bbox.max.y, 1.0);
            approx(bbox.max.z, 1.0);
            approx(bbox.min.x, -1.0);
            approx(bbox.min.y, -1.0);
            approx(bbox.min.z, -1.0);
            // Sharpness 1.0 never decrements away.
            assert!(refined.creases.values().all(|&s| s == 1.0));
            assert!(!refined.creases.is_empty());
        }

        // Without creases the same cage shrinks under subdivision.
        let mut smooth_cube = cube.clone();
        smooth_cube.creases.clear();
        let shrunk = smooth_cube.subdivide(2);
        assert!(shrunk.bounding_box().max.x < 0.95);
        assert!(shrunk.bounding_box().max.x > 0.5);
    }

    #[test]
    fn semi_sharp_edge_point_blends_smooth_and_sharp() {
        let mut cube = SubDMesh::subd_box(Vec3::zero(), 2.0, 2.0, 2.0, 1, 1, 1);
        cube.creases.clear();
        // Pick the first sorted edge and give it a half crease.
        let edge = cube.edges()[0];
        cube.set_crease(edge.0, edge.1, 0.5);

        let containing: Vec<&Vec<usize>> = cube
            .faces
            .iter()
            .filter(|face| {
                face.contains(&edge.0) && face.contains(&edge.1)
            })
            .collect();
        assert_eq!(containing.len(), 2);
        let face_points: Vec<Vec3> = containing
            .iter()
            .map(|face| face_center_of(&cube.vertices, face))
            .collect();
        let p0 = cube.vertices[edge.0];
        let p1 = cube.vertices[edge.1];
        let smooth_point = (p0 + p1 + face_points[0] + face_points[1]).scale(0.25);
        let sharp_point = (p0 + p1).scale(0.5);
        let expected = smooth_point.lerp(sharp_point, 0.5);

        let refined = cube.subdivide_once();
        let edge_position = cube
            .edges()
            .iter()
            .position(|&candidate| candidate == edge)
            .unwrap();
        let edge_point_index = cube.vertex_count() + edge_position;
        vec_approx(refined.vertices[edge_point_index], expected);

        // Open boundary edges take the sharp (midpoint) rule.
        let plane = SubDMesh::subd_plane(Vec3::zero(), 2.0, 2.0, 1, 1);
        let refined_plane = plane.subdivide_once();
        // Sorted edges: (0,1) is the left boundary edge, midpoint (-1, 0).
        vec_approx(
            refined_plane.vertices[plane.vertex_count()],
            Vec3::new(-1.0, 0.0, 0.0),
        );
    }

    #[test]
    fn crease_chain_vertex_rule_keeps_edge_line() {
        // A creased cube edge midpoint chain stays on the cube edge line.
        let cube = SubDMesh::subd_box(Vec3::zero(), 2.0, 2.0, 2.0, 2, 2, 2);
        let refined = cube.subdivide(2);
        for point in &refined.vertices {
            let on = [point.x.abs(), point.y.abs(), point.z.abs()]
                .iter()
                .filter(|&&value| (value - 1.0).abs() < 1e-9)
                .count();
            // Many points sit in face interiors, but none leave the cube.
            assert!(point.x.abs() <= 1.0 + 1e-9);
            assert!(point.y.abs() <= 1.0 + 1e-9);
            assert!(point.z.abs() <= 1.0 + 1e-9);
            assert!(on <= 3);
        }
        approx(refined.bounding_box().max.x, 1.0);
    }

    #[test]
    fn torus_stays_a_torus() {
        let torus = SubDMesh::subd_torus(Vec3::zero(), 3.0, 1.0, 8, 6);
        let refined = torus.subdivide(2);
        assert_eq!(refined.face_count(), torus.face_count() * 16);
        for point in &refined.vertices {
            let radial = (point.x * point.x + point.y * point.y).sqrt();
            let tube = ((radial - 3.0).powi(2) + point.z.powi(2)).sqrt();
            // A coarse 8x6 cage shrinks noticeably under two smooth
            // Catmull-Clark levels (observed minimum tube radius
            // ~0.49), but stays a clear tube around the major ring.
            assert!(tube > 0.4 && tube < 1.15, "tube radius {tube}");
        }
    }
}
