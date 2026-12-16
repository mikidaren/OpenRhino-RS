//! Rhino-style sub-object (Ctrl+Shift) face selection and PushPull surgery.
//!
//! A [`FaceRegion`] is a maximal set of coplanar, similarly oriented
//! triangles connected by a shared full edge. Flat-shaded meshes can
//! duplicate the two endpoints, so compare their represented coordinates
//! rather than vertex indices. A single touching corner is not adjacency.
//!
//! `move_face_region` ("Extend") moves the selected vertices in place and
//! stretches neighbouring faces. `push_pull_face_region` with
//! `extrude_walls == true` ("Extrude", Rhino 8 PushPull) instead keeps the
//! original boundary, adds an offset copy of the face and stitches side
//! walls between the two loops, producing a clean raised/lowered step.
//! `inset_face_region` shrinks the face toward its centroid and connects
//! the original boundary to the shrunken loop with bevel quads.

use std::collections::{HashMap, HashSet, VecDeque};

use serde::{Deserialize, Serialize};

use crate::math::Vec3;
use crate::mesh::TriMesh;

/// Two positions are considered spatially coincident when their quantized
/// keys agree; equivalently they differ by less than this epsilon.
const SPATIAL_EPSILON: f64 = 1e-4;
/// A vertex lies on the seed plane when its signed distance is within this.
const PLANE_EPSILON: f64 = 1e-3;
/// Angle tolerance used when the caller passes a non-positive value.
const DEFAULT_ANGLE_TOL_DEG: f64 = 5.0;

/// A connected coplanar face region extracted from a [`TriMesh`].
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FaceRegion {
    pub triangle_indices: Vec<usize>,
    pub vertex_indices: Vec<usize>,
    pub normal: Vec3,
    pub centroid: Vec3,
    pub area: f64,
}

/// Quantized spatial identity of a point: positions that differ by less
/// than `SPATIAL_EPSILON` (per component, up to rounding) share a key.
type SpatialKey = (i64, i64, i64);

fn spatial_key(point: Vec3) -> SpatialKey {
    (
        (point.x / SPATIAL_EPSILON).round() as i64,
        (point.y / SPATIAL_EPSILON).round() as i64,
        (point.z / SPATIAL_EPSILON).round() as i64,
    )
}

// Face adjacency uses represented f32 coordinates, not the coarser
// compatibility buckets used to stretch a face. Treat -0 as +0.
type PointKey = [u32; 3];

fn point_key(point: Vec3) -> PointKey {
    point.to_f32().map(|v| if v == 0.0 { 0 } else { v.to_bits() })
}

fn face_edges(points: [Vec3; 3]) -> [(PointKey, PointKey); 3] {
    let [a, b, c] = points.map(point_key);
    [(a, b), (b, c), (c, a)].map(|(u, v)| if u < v { (u, v) } else { (v, u) })
}

fn triangle_indices(mesh: &TriMesh, triangle: usize) -> Option<[usize; 3]> {
    let base = triangle.checked_mul(3)?;
    let a = *mesh.indices.get(base)? as usize;
    let b = *mesh.indices.get(base + 1)? as usize;
    let c = *mesh.indices.get(base + 2)? as usize;
    Some([a, b, c])
}

fn vertex_position(mesh: &TriMesh, index: usize) -> Option<Vec3> {
    mesh.positions.get(index).map(|p| Vec3::from_f32(*p))
}

fn triangle_positions(mesh: &TriMesh, triangle: usize) -> Option<[Vec3; 3]> {
    let [a, b, c] = triangle_indices(mesh, triangle)?;
    Some([
        vertex_position(mesh, a)?,
        vertex_position(mesh, b)?,
        vertex_position(mesh, c)?,
    ])
}

/// Unnormalized face normal `(b - a) x (c - a)` and triangle area.
fn triangle_cross_area(a: Vec3, b: Vec3, c: Vec3) -> (Vec3, f64) {
    let cross = (b - a).cross(c - a);
    (cross, cross.length() * 0.5)
}

struct RegionStats {
    normal: Vec3,
    centroid: Vec3,
    area: f64,
}

/// Area-weighted normal, centroid and total area over `triangle_indices`.
/// Invalid or degenerate triangles are skipped; `None` is returned when
/// no positive-area triangle remains.
fn region_stats(mesh: &TriMesh, triangle_indices: &[usize]) -> Option<RegionStats> {
    let mut cross_sum = Vec3::zero();
    let mut centroid_sum = Vec3::zero();
    let mut area = 0.0;
    for &triangle in triangle_indices {
        let Some([a, b, c]) = triangle_positions(mesh, triangle) else {
            continue;
        };
        let (cross, tri_area) = triangle_cross_area(a, b, c);
        if !(tri_area > 0.0) {
            continue;
        }
        cross_sum = cross_sum + cross;
        let centroid = (a + b + c).scale(1.0 / 3.0);
        centroid_sum = centroid_sum + centroid.scale(tri_area);
        area += tri_area;
    }
    if !(area > 0.0) {
        return None;
    }
    Some(RegionStats {
        normal: cross_sum.normalize(),
        centroid: centroid_sum.scale(1.0 / area),
        area,
    })
}

/// Valid, deduplicated, sorted triangle indices within `mesh`.
fn valid_selection(mesh: &TriMesh, triangle_indices: &[usize]) -> Vec<usize> {
    let count = mesh.triangle_count();
    let mut selected: Vec<usize> = triangle_indices
        .iter()
        .copied()
        .filter(|&t| t < count)
        .collect();
    selected.sort_unstable();
    selected.dedup();
    selected
}

/// Spatial keys of every vertex touched by the selection.
fn selected_spatial_keys(mesh: &TriMesh, selected: &[usize]) -> HashSet<SpatialKey> {
    let mut keys = HashSet::new();
    for &triangle in selected {
        if let Some(positions) = triangle_positions(mesh, triangle) {
            for p in positions {
                keys.insert(spatial_key(p));
            }
        }
    }
    keys
}

/// First position seen for each spatial key touched by the selection.
fn selected_key_positions(mesh: &TriMesh, selected: &[usize]) -> HashMap<SpatialKey, Vec3> {
    let mut map: HashMap<SpatialKey, Vec3> = HashMap::new();
    for &triangle in selected {
        if let Some(positions) = triangle_positions(mesh, triangle) {
            for p in positions {
                map.entry(spatial_key(p)).or_insert(p);
            }
        }
    }
    map
}

/// A directed boundary edge of the selection: an edge `(a, b)` (in the
/// selected triangles' winding) whose reverse `(b, a)` is not part of the
/// selection. Boundary edges traverse the region counter-clockwise seen
/// from the face-normal side.
struct BoundaryEdge {
    a_key: SpatialKey,
    b_key: SpatialKey,
    a: Vec3,
    b: Vec3,
}

fn boundary_edges(mesh: &TriMesh, selected: &[usize]) -> Vec<BoundaryEdge> {
    let mut directed: HashSet<(SpatialKey, SpatialKey)> = HashSet::new();
    let mut ordered: Vec<(SpatialKey, SpatialKey)> = Vec::new();
    for &triangle in selected {
        let Some(positions) = triangle_positions(mesh, triangle) else {
            continue;
        };
        let keys = [
            spatial_key(positions[0]),
            spatial_key(positions[1]),
            spatial_key(positions[2]),
        ];
        for (u, v) in [(keys[0], keys[1]), (keys[1], keys[2]), (keys[2], keys[0])] {
            if directed.insert((u, v)) {
                ordered.push((u, v));
            }
        }
    }
    let positions = selected_key_positions(mesh, selected);
    let mut boundary = Vec::new();
    for (a_key, b_key) in ordered {
        if directed.contains(&(b_key, a_key)) {
            continue;
        }
        if let (Some(&a), Some(&b)) = (positions.get(&a_key), positions.get(&b_key)) {
            boundary.push(BoundaryEdge {
                a_key,
                b_key,
                a,
                b,
            });
        }
    }
    boundary
}

/// Extracts the connected coplanar face region containing `seed_triangle`.
///
/// Adjacent triangles flood-fill across coincident whole edges when their
/// unit normal is within `angle_tol_deg` of the seed normal and all three
/// vertices lie within `1e-3` of the seed triangle's plane. A
/// non-positive tolerance falls back to the Rhino default of `5.0`
/// degrees. Returns `None` for an out-of-range or degenerate seed.
pub fn extract_coplanar_face_region(
    mesh: &TriMesh,
    seed_triangle: usize,
    angle_tol_deg: f64,
) -> Option<FaceRegion> {
    if seed_triangle >= mesh.triangle_count() {
        return None;
    }
    let seed_positions = triangle_positions(mesh, seed_triangle)?;
    let (seed_cross, seed_area) = triangle_cross_area(
        seed_positions[0],
        seed_positions[1],
        seed_positions[2],
    );
    if !(seed_area > 0.0) {
        return None;
    }
    let seed_normal = seed_cross.normalize();
    if seed_normal == Vec3::zero() {
        return None;
    }
    let tol_deg = if angle_tol_deg.is_finite() && angle_tol_deg > 0.0 {
        angle_tol_deg.min(180.0)
    } else {
        DEFAULT_ANGLE_TOL_DEG
    };
    let cos_tol = tol_deg.to_radians().cos();

    let mut by_edge: HashMap<_, Vec<usize>> = HashMap::new();
    for triangle in 0..mesh.triangle_count() {
        if let Some(positions) = triangle_positions(mesh, triangle) {
            for edge in face_edges(positions) {
                by_edge.entry(edge).or_default().push(triangle);
            }
        }
    }

    let accepts = |triangle: usize| -> bool {
        let Some(positions) = triangle_positions(mesh, triangle) else {
            return false;
        };
        let (cross, area) = triangle_cross_area(positions[0], positions[1], positions[2]);
        if !(area > 0.0) {
            return false;
        }
        let normal = cross.normalize();
        if normal.dot(seed_normal) < cos_tol - 1e-9 {
            return false;
        }
        positions
            .iter()
            .all(|p| (*p - seed_positions[0]).dot(seed_normal).abs() <= PLANE_EPSILON)
    };

    let mut seen: HashSet<usize> = HashSet::new();
    let mut accepted: Vec<usize> = Vec::new();
    let mut queue: VecDeque<usize> = VecDeque::new();
    seen.insert(seed_triangle);
    accepted.push(seed_triangle);
    queue.push_back(seed_triangle);
    while let Some(current) = queue.pop_front() {
        let Some(positions) = triangle_positions(mesh, current) else {
            continue;
        };
        for edge in face_edges(positions) {
            let Some(neighbours) = by_edge.remove(&edge) else {
                continue;
            };
            for neighbour in neighbours {
                if !seen.insert(neighbour) {
                    continue;
                }
                if accepts(neighbour) {
                    accepted.push(neighbour);
                    queue.push_back(neighbour);
                }
            }
        }
    }

    accepted.sort_unstable();
    let stats = region_stats(mesh, &accepted)?;
    let mut vertex_set: Vec<usize> = Vec::new();
    for &triangle in &accepted {
        if let Some(indices) = triangle_indices(mesh, triangle) {
            vertex_set.extend_from_slice(&indices);
        }
    }
    vertex_set.sort_unstable();
    vertex_set.dedup();

    Some(FaceRegion {
        triangle_indices: accepted,
        vertex_indices: vertex_set,
        normal: if stats.normal == Vec3::zero() {
            seed_normal
        } else {
            stats.normal
        },
        centroid: stats.centroid,
        area: stats.area,
    })
}

// Extend moves every render copy matching a quantized corner, including
// side walls. Its incident triangles must form one edge-connected fan.
// In a vertex link each triangle (o,a,b) contributes an exact edge a--b.
fn check_extend_fans(mesh: &TriMesh, selected: &[usize]) -> Result<(), &'static str> {
    let positions = selected_key_positions(mesh, selected);
    for &p in mesh.positions.iter().chain(&mesh.edges) {
        let point = Vec3::from_f32(p);
        if let Some(&expected) = positions.get(&spatial_key(point)) {
            if expected != point {
                return Err("Cannot extend across a small gap");
            }
        }
    }
    type Link = HashMap<PointKey, Vec<PointKey>>;
    let mut fans: HashMap<SpatialKey, Link> = HashMap::new();
    for t in 0..mesh.triangle_count() {
        let points = triangle_positions(mesh, t).ok_or("Invalid triangle")?;
        for i in 0..3 {
            let key = spatial_key(points[i]);
            if !positions.contains_key(&key) {
                continue;
            }
            let a = point_key(points[(i + 1) % 3]);
            let b = point_key(points[(i + 2) % 3]);
            let fan = fans.entry(key).or_default();
            fan.entry(a).or_default().push(b);
            fan.entry(b).or_default().push(a);
        }
    }
    for mut fan in fans.into_values() {
        let mut stack: Vec<_> = fan.keys().next().copied().into_iter().collect();
        while let Some(point) = stack.pop() {
            if let Some(neighbours) = fan.remove(&point) {
                stack.extend(neighbours);
            }
        }
        if !fan.is_empty() {
            return Err("Cannot extend across a point contact");
        }
    }
    Ok(())
}

/// Moves every vertex spatially coincident with a selected face vertex by
/// `delta` ("Extend" mode). Neighbouring faces share the moved positions,
/// so walls stretch and the mesh stays watertight. Wireframe `edges`
/// follow the same spatial match and normals are recomputed.
pub fn move_face_region(mesh: &TriMesh, triangle_indices: &[usize], delta: Vec3) -> TriMesh {
    let selected = valid_selection(mesh, triangle_indices);
    try_extend(mesh, &selected, delta).unwrap_or_else(|_| mesh.clone())
}

fn try_extend(mesh: &TriMesh, selected: &[usize], delta: Vec3) -> Result<TriMesh, &'static str> {
    if selected.is_empty() {
        return Err("No selected face");
    }
    check_extend_fans(mesh, selected)?;
    let keys = selected_spatial_keys(mesh, selected);
    let mut result = mesh.clone();
    for p in result.positions.iter_mut() {
        let point = Vec3::from_f32(*p);
        if keys.contains(&spatial_key(point)) {
            *p = (point + delta).to_f32();
        }
    }
    for p in result.edges.iter_mut() {
        let point = Vec3::from_f32(*p);
        if keys.contains(&spatial_key(point)) {
            *p = (point + delta).to_f32();
        }
    }
    if result.positions.len() == result.indices.len() {
        result.compute_flat_normals();
    } else {
        result.compute_smooth_normals();
    }
    Ok(result)
}

/// PushPulls the selected face region along its area-weighted normal.
///
/// With `extrude_walls == false` this delegates to [`move_face_region`]
/// ("Extend"). With `extrude_walls == true` ("Extrude") the selected
/// triangles are replaced by an offset copy, non-selected triangles are
/// kept untouched, and side quads `(a, b, b + offset, a + offset)` stitch
/// each directed boundary edge to its offset counterpart (the winding
/// reverses naturally when `distance` is negative). Fresh wireframe
/// edges are added on the new rim and the vertical corners, and flat
/// normals are recomputed. This compatibility API ignores out-of-range
/// triangle IDs and returns the input on rejection. Commands must use
/// [`try_push_pull_face_region`] instead.
pub fn push_pull_face_region(
    mesh: &TriMesh,
    triangle_indices: &[usize],
    distance: f64,
    extrude_walls: bool,
) -> TriMesh {
    push_pull_selected(mesh, valid_selection(mesh, triangle_indices), distance, extrude_walls)
        .unwrap_or_else(|_| mesh.clone())
}

/// Checked command entry: do not report a rejected edit as a successful no-op.
pub fn try_push_pull_face_region(
    mesh: &TriMesh,
    triangle_indices: &[usize],
    distance: f64,
    extrude_walls: bool,
) -> Result<TriMesh, &'static str> {
    for &t in triangle_indices {
        if t >= mesh.triangle_count() {
            return Err("Triangle index out of range");
        }
        let [a, b, c] = triangle_positions(mesh, t).ok_or("Invalid triangle")?;
        let (_, area) = triangle_cross_area(a, b, c);
        if !area.is_finite() || area == 0.0 {
            return Err("Invalid or degenerate triangle");
        }
    }
    push_pull_selected(mesh, valid_selection(mesh, triangle_indices), distance, extrude_walls)
}

fn push_pull_selected(
    mesh: &TriMesh,
    selected: Vec<usize>,
    distance: f64,
    extrude_walls: bool,
) -> Result<TriMesh, &'static str> {
    if !distance.is_finite() || distance == 0.0 {
        return Err("Expected a finite nonzero distance");
    }
    let stats = region_stats(mesh, &selected).ok_or("Missing or degenerate face")?;
    if stats.normal == Vec3::zero() {
        return Err("Invalid face normal");
    }
    let offset = stats.normal.scale(distance);
    for &t in &selected {
        for p in triangle_positions(mesh, t).ok_or("Invalid triangle")? {
            let moved = (p + offset).to_f32();
            if moved == p.to_f32() || !moved.iter().all(|v| v.is_finite()) {
                return Err("Displacement outside mesh precision");
            }
        }
    }
    if !extrude_walls {
        return try_extend(mesh, &selected, offset);
    }

    let selected_set: HashSet<usize> = selected.iter().copied().collect();
    let boundary = boundary_edges(mesh, &selected);

    // Rebuild as triangle soup (flat shading), preserving identity and
    // the original wireframe edges.
    let mut result = mesh.clone();
    result.positions.clear();
    result.normals.clear();
    result.indices.clear();

    for triangle in 0..mesh.triangle_count() {
        let Some([a, b, c]) = triangle_positions(mesh, triangle) else {
            continue;
        };
        if selected_set.contains(&triangle) {
            result.add_triangle(a + offset, b + offset, c + offset);
        } else {
            result.add_triangle(a, b, c);
        }
    }
    for edge in &boundary {
        result.add_quad(edge.a, edge.b, edge.b + offset, edge.a + offset);
    }

    let mut vertical_seen: HashSet<SpatialKey> = HashSet::new();
    for edge in &boundary {
        result.add_edge(edge.a + offset, edge.b + offset);
        if vertical_seen.insert(edge.a_key) {
            result.add_edge(edge.a, edge.a + offset);
        }
        if vertical_seen.insert(edge.b_key) {
            result.add_edge(edge.b, edge.b + offset);
        }
    }

    result.compute_flat_normals();
    Ok(result)
}

/// Shrinks the selected face region toward its area-weighted centroid by
/// `inset_ratio` (clamped to `0.05..=0.85`). The original boundary stays
/// in place so neighbouring faces remain attached; bevel quads connect it
/// to the shrunken face. Rim and connector wireframe edges are added and
/// flat normals are recomputed.
pub fn inset_face_region(
    mesh: &TriMesh,
    triangle_indices: &[usize],
    inset_ratio: f64,
) -> TriMesh {
    let selected = valid_selection(mesh, triangle_indices);
    if selected.is_empty() {
        return mesh.clone();
    }
    let Some(stats) = region_stats(mesh, &selected) else {
        return mesh.clone();
    };
    let ratio = if inset_ratio.is_finite() {
        inset_ratio.clamp(0.05, 0.85)
    } else {
        0.05
    };
    let centroid = stats.centroid;

    let mut inset_positions: HashMap<SpatialKey, Vec3> = HashMap::new();
    for (key, &p) in selected_key_positions(mesh, &selected).iter() {
        inset_positions.insert(*key, p + (centroid - p).scale(ratio));
    }

    let selected_set: HashSet<usize> = selected.iter().copied().collect();
    let boundary = boundary_edges(mesh, &selected);

    let mut result = mesh.clone();
    result.positions.clear();
    result.normals.clear();
    result.indices.clear();

    for triangle in 0..mesh.triangle_count() {
        let Some(positions) = triangle_positions(mesh, triangle) else {
            continue;
        };
        if selected_set.contains(&triangle) {
            let mapped = positions.map(|p| {
                inset_positions
                    .get(&spatial_key(p))
                    .copied()
                    .unwrap_or(p)
            });
            result.add_triangle(mapped[0], mapped[1], mapped[2]);
        } else {
            result.add_triangle(positions[0], positions[1], positions[2]);
        }
    }
    for edge in &boundary {
        let (Some(&a_inset), Some(&b_inset)) = (
            inset_positions.get(&edge.a_key),
            inset_positions.get(&edge.b_key),
        ) else {
            continue;
        };
        result.add_quad(edge.a, edge.b, b_inset, a_inset);
    }

    let mut connector_seen: HashSet<SpatialKey> = HashSet::new();
    for edge in &boundary {
        let (Some(&a_inset), Some(&b_inset)) = (
            inset_positions.get(&edge.a_key),
            inset_positions.get(&edge.b_key),
        ) else {
            continue;
        };
        result.add_edge(a_inset, b_inset);
        if connector_seen.insert(edge.a_key) {
            result.add_edge(edge.a, a_inset);
        }
        if connector_seen.insert(edge.b_key) {
            result.add_edge(edge.b, b_inset);
        }
    }

    result.compute_flat_normals();
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::solid::{make_box, mesh_volume_and_area};
    use std::collections::HashMap;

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

    fn signed_volume(mesh: &TriMesh) -> f64 {
        let mut volume = 0.0;
        for tri in mesh.indices.chunks_exact(3) {
            let a = Vec3::from_f32(mesh.positions[tri[0] as usize]);
            let b = Vec3::from_f32(mesh.positions[tri[1] as usize]);
            let c = Vec3::from_f32(mesh.positions[tri[2] as usize]);
            volume += a.dot(b.cross(c)) / 6.0;
        }
        volume
    }

    fn assert_unit_normals(mesh: &TriMesh) {
        assert_eq!(mesh.normals.len(), mesh.positions.len());
        assert!(!mesh.positions.is_empty());
        for n in &mesh.normals {
            let len = Vec3::from_f32(*n).length();
            assert!((len - 1.0).abs() < 1e-5, "normal length {len}");
        }
    }

    /// Every directed spatial edge must occur exactly once with its
    /// reverse also present exactly once (closed, manifold, watertight).
    fn assert_watertight(mesh: &TriMesh) {
        let mut directed: HashMap<(SpatialKey, SpatialKey), usize> = HashMap::new();
        for tri in mesh.indices.chunks_exact(3) {
            let points = [
                Vec3::from_f32(mesh.positions[tri[0] as usize]),
                Vec3::from_f32(mesh.positions[tri[1] as usize]),
                Vec3::from_f32(mesh.positions[tri[2] as usize]),
            ];
            let keys = [
                spatial_key(points[0]),
                spatial_key(points[1]),
                spatial_key(points[2]),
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
    }

    fn top_region(mesh: &TriMesh) -> FaceRegion {
        // `make_box` emits the top (+Z) quad as triangles 2 and 3.
        extract_coplanar_face_region(mesh, 2, 5.0).expect("top face region")
    }

    fn touching_panels() -> TriMesh {
        let mut m = TriMesh::new("Touching panels");
        m.positions = vec![
            [0., 0., 0.], [1., 0., 0.], [1., 1., 0.],
            [0., 0., 0.], [1., 1., 0.], [0., 1., 0.],
            [1., 1., 0.], [2., 1., 0.], [2., 2., 0.], [1., 2., 0.],
        ];
        m.indices = vec![0, 1, 2, 3, 4, 5, 6, 7, 8, 6, 8, 9];
        m
    }

    #[test]
    fn flood_crosses_a_split_diagonal_not_a_corner_or_near_edge() {
        let mut m = touching_panels();
        let picked = |mesh: &TriMesh, i| extract_coplanar_face_region(mesh, i, 5.).unwrap().triangle_indices;
        assert_eq!(picked(&m, 0), [0, 1]);
        assert_eq!(picked(&m, 3), [2, 3]);
        let extruded = push_pull_face_region(&m, &[0, 1], 1., true);
        assert_eq!(extruded.triangle_count(), 12);
        assert!(extruded.positions.iter().all(|p| p[2] == 0. || (p[0] <= 1. && p[1] <= 1.)));
        m.positions[3][0] = -0.0;
        assert_eq!(picked(&m, 0), [0, 1]);
        m.positions[3][0] = 0.00001;
        assert_eq!(picked(&m, 0), [0]);
    }

    #[test]
    fn checked_pushpull_never_filters_a_partial_selection() {
        let mut mesh = touching_panels();
        let expected = push_pull_face_region(&mesh, &[0, 1], 1., true);
        let legacy = push_pull_face_region(&mesh, &[0, 1, 999], 1., true);
        assert_eq!(legacy.positions, expected.positions);
        assert_eq!(legacy.indices, expected.indices);
        mesh.indices.extend([0, 0, 0]);
        for extrude in [true, false] {
            for bad in [999, 4] {
                assert!(try_push_pull_face_region(&mesh, &[0, 1, bad], 1., extrude).is_err());
            }
        }
    }

    #[test]
    fn extend_does_not_drag_an_independent_corner_fan() {
        let mut m = touching_panels();
        for gap in [0., 0.00001] {
            m.positions[6][0] = 1. + gap;
            let error = try_push_pull_face_region(&m, &[0, 1], 1., false).unwrap_err();
            assert!(error.contains(if gap == 0. { "point contact" } else { "small gap" }));
            let extended = push_pull_face_region(&m, &[0, 1], 1., false);
            assert_eq!(extended.positions, m.positions);
        }
        m.positions.truncate(6);
        m.indices.truncate(6);
        let extended = push_pull_face_region(&m, &[0, 1], 1., false);
        assert!(extended.positions.iter().all(|p| p[2] == 1.));
    }

    #[test]
    fn extract_top_face_of_box() {
        let mesh = make_box(4.0, 6.0, 8.0, Vec3::zero());
        let region = top_region(&mesh);

        assert_eq!(region.triangle_indices, vec![2, 3]);
        vec_approx(region.normal, Vec3::unit_z());
        approx(region.normal.length(), 1.0);
        approx(region.area, 24.0);
        vec_approx(region.centroid, Vec3::new(0.0, 0.0, 4.0));
        assert_eq!(region.vertex_indices.len(), 4);
        let mut sorted = region.vertex_indices.clone();
        sorted.sort_unstable();
        assert_eq!(sorted, region.vertex_indices, "vertex indices sorted/unique");
    }

    #[test]
    fn extract_side_face_and_reject_bad_seeds() {
        let mesh = make_box(4.0, 6.0, 8.0, Vec3::zero());

        // Front (-Y) quad: triangles 4 and 5, area width * height.
        let front = extract_coplanar_face_region(&mesh, 4, 5.0).expect("front face");
        assert_eq!(front.triangle_indices, vec![4, 5]);
        vec_approx(front.normal, Vec3::new(0.0, -1.0, 0.0));
        approx(front.area, 32.0);
        vec_approx(front.centroid, Vec3::new(0.0, -3.0, 0.0));

        // Out-of-range seed and degenerate seed both yield `None`.
        assert!(extract_coplanar_face_region(&mesh, 999, 5.0).is_none());
        let mut soup = TriMesh::new("Degenerate");
        soup.add_triangle(
            Vec3::zero(),
            Vec3::unit_x(),
            Vec3::new(2.0, 0.0, 0.0),
        );
        assert!(extract_coplanar_face_region(&soup, 0, 5.0).is_none());
    }

    #[test]
    fn move_face_region_grows_box_cleanly() {
        let mesh = make_box(4.0, 6.0, 8.0, Vec3::zero());
        let region = top_region(&mesh);

        let moved = move_face_region(&mesh, &region.triangle_indices, Vec3::new(0.0, 0.0, 2.0));

        assert_eq!(moved.triangle_count(), 12);
        let bbox = moved.bounding_box();
        approx(bbox.min.z, -4.0);
        approx(bbox.max.z, 6.0);
        approx(bbox.size().z, 10.0);
        approx(signed_volume(&moved), 240.0);
        let (volume, _) = mesh_volume_and_area(&moved);
        approx(volume, 240.0);
        assert_unit_normals(&moved);
        assert_watertight(&moved);

        // The source mesh is untouched.
        approx(signed_volume(&mesh), 192.0);
    }

    #[test]
    fn push_pull_extend_mode_matches_move() {
        let mesh = make_box(4.0, 6.0, 8.0, Vec3::zero());
        let region = top_region(&mesh);

        let extended =
            push_pull_face_region(&mesh, &region.triangle_indices, 2.0, false);

        assert_eq!(extended.triangle_count(), mesh.triangle_count());
        approx(extended.bounding_box().max.z, 6.0);
        approx(signed_volume(&extended), 240.0);
        assert_unit_normals(&extended);
        assert_watertight(&extended);
    }

    #[test]
    fn push_pull_extrude_mode_raises_watertight_step() {
        let mesh = make_box(4.0, 6.0, 8.0, Vec3::zero());
        let region = top_region(&mesh);

        let raised =
            push_pull_face_region(&mesh, &region.triangle_indices, 3.0, true);

        // 10 untouched triangles + 2 offset top triangles + 4 boundary
        // edges x 2 side-wall triangles.
        assert_eq!(raised.triangle_count(), 20);
        let bbox = raised.bounding_box();
        approx(bbox.min.z, -4.0);
        approx(bbox.max.z, 7.0);
        approx(bbox.size().z, 11.0);
        approx(signed_volume(&raised), 264.0);
        let (volume, _) = mesh_volume_and_area(&raised);
        approx(volume, 264.0);
        assert_unit_normals(&raised);
        assert_watertight(&raised);

        // Both the original rim plane and the raised top plane exist.
        assert!(raised
            .positions
            .iter()
            .any(|p| Vec3::from_f32(*p) == Vec3::new(2.0, 3.0, 4.0)));
        assert!(raised
            .positions
            .iter()
            .any(|p| Vec3::from_f32(*p) == Vec3::new(2.0, 3.0, 7.0)));
        // New rim and vertical-corner wireframe edges were added.
        assert!(raised.edges.len() > mesh.edges.len());
    }

    #[test]
    fn inset_face_region_shrinks_face_with_bevel() {
        let mesh = make_box(4.0, 6.0, 8.0, Vec3::zero());
        let region = top_region(&mesh);

        let inset = inset_face_region(&mesh, &region.triangle_indices, 0.25);

        // 10 untouched + 2 shrunken top triangles + 8 bevel triangles.
        assert_eq!(inset.triangle_count(), 20);
        // Bevel lies in the original top plane: footprint and volume hold.
        let bbox = inset.bounding_box();
        vec_approx(bbox.min, Vec3::new(-2.0, -3.0, -4.0));
        vec_approx(bbox.max, Vec3::new(2.0, 3.0, 4.0));
        approx(signed_volume(&inset), 192.0);
        assert_unit_normals(&inset);
        assert_watertight(&inset);

        // Corner (-2, -3, 4) pulled 25% toward centroid (0, 0, 4).
        assert!(inset
            .positions
            .iter()
            .any(|p| Vec3::from_f32(*p) == Vec3::new(-1.5, -2.25, 4.0)));
        assert!(inset.edges.len() > mesh.edges.len());
    }

    #[test]
    fn empty_or_invalid_selection_is_noop() {
        let mesh = make_box(4.0, 6.0, 8.0, Vec3::zero());

        let moved = move_face_region(&mesh, &[], Vec3::new(0.0, 0.0, 5.0));
        assert_eq!(moved.positions, mesh.positions);
        assert_eq!(moved.triangle_count(), mesh.triangle_count());

        let pulled = push_pull_face_region(&mesh, &[999], 3.0, true);
        assert_eq!(pulled.triangle_count(), mesh.triangle_count());
        approx(signed_volume(&pulled), 192.0);

        let inset = inset_face_region(&mesh, &[999], 0.5);
        assert_eq!(inset.triangle_count(), mesh.triangle_count());
        approx(signed_volume(&inset), 192.0);
        assert_unit_normals(&inset);
    }
}
