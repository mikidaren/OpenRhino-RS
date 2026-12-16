//! Mesh repair and editing operations (Wave R6-4b).
//!
//! Connectivity is derived from *spatially coincident* vertices
//! (positions quantized to `1e-4`), so flat-shaded triangle soup whose
//! vertices are duplicated at shared corners behaves like a welded
//! mesh. The operations are forgiving about imperfect input: empty
//! meshes, degenerate triangles, out-of-range indices and non-finite
//! parameters degrade to a clone / empty result instead of panicking,
//! matching the style of the rest of the geometry kernel.

use std::collections::{HashMap, HashSet};

use crate::math::Vec3;
use crate::mesh::TriMesh;

const SPATIAL_EPSILON: f64 = 1e-4;
const AREA_EPSILON: f64 = 1e-12;

/// Quantized spatial identity of a point.
type SpatialKey = (i64, i64, i64);

fn quantize(point: Vec3, tolerance: f64) -> SpatialKey {
    (
        (point.x / tolerance).round() as i64,
        (point.y / tolerance).round() as i64,
        (point.z / tolerance).round() as i64,
    )
}

fn spatial_key(point: Vec3) -> SpatialKey {
    quantize(point, SPATIAL_EPSILON)
}

fn sanitize_tolerance(tolerance: f64) -> f64 {
    if tolerance.is_finite() && tolerance > 0.0 {
        tolerance
    } else {
        SPATIAL_EPSILON
    }
}

/// A mesh with the source's metadata but no geometry.
fn empty_like(mesh: &TriMesh) -> TriMesh {
    let mut result = mesh.clone();
    result.positions.clear();
    result.normals.clear();
    result.indices.clear();
    result.edges.clear();
    result
}

/// Recomputes normals from the current triangles (clears them when the
/// mesh has no faces).
fn refresh_normals(mesh: &mut TriMesh) {
    if mesh.indices.is_empty() {
        mesh.normals.clear();
    } else {
        mesh.compute_smooth_normals();
    }
}

fn vertex_position(mesh: &TriMesh, index: u32) -> Option<Vec3> {
    mesh.positions
        .get(index as usize)
        .map(|p| Vec3::from_f32(*p))
}

fn triangle_positions(mesh: &TriMesh, tri: &[u32]) -> Option<[Vec3; 3]> {
    Some([
        vertex_position(mesh, tri[0])?,
        vertex_position(mesh, tri[1])?,
        vertex_position(mesh, tri[2])?,
    ])
}

/// Looks up one value per triangle corner, `None` when any corner is
/// out of range or unmapped.
fn lookup_triangle<T: Copy>(values: &[Option<T>], tri: &[u32]) -> Option<[T; 3]> {
    let get = |i: u32| values.get(i as usize).copied().flatten();
    Some([get(tri[0])?, get(tri[1])?, get(tri[2])?])
}

fn vertex_spatial_keys(mesh: &TriMesh) -> Vec<Option<SpatialKey>> {
    mesh.positions
        .iter()
        .map(|p| Some(spatial_key(Vec3::from_f32(*p))))
        .collect()
}

fn find_root(parent: &mut [usize], mut x: usize) -> usize {
    while parent[x] != x {
        parent[x] = parent[parent[x]];
        x = parent[x];
    }
    x
}

fn union_sets(parent: &mut [usize], a: usize, b: usize) {
    let root_a = find_root(parent, a);
    let root_b = find_root(parent, b);
    if root_a != root_b {
        parent[root_b] = root_a;
    }
}

/// Merges vertices whose quantized positions coincide within
/// `tolerance` (non-positive / non-finite falls back to `1e-4`),
/// remaps triangle indices, drops triangles that collapse to repeated
/// indices, and recomputes normals.
pub fn weld_mesh(mesh: &TriMesh, tolerance: f64) -> TriMesh {
    let tolerance = sanitize_tolerance(tolerance);
    let mut result = empty_like(mesh);
    result.edges.clone_from(&mesh.edges);

    let mut remap = Vec::with_capacity(mesh.positions.len());
    let mut cells: HashMap<SpatialKey, u32> = HashMap::new();
    for position in &mesh.positions {
        let key = quantize(Vec3::from_f32(*position), tolerance);
        let next = result.positions.len() as u32;
        let target = *cells.entry(key).or_insert(next);
        if target == next {
            result.positions.push(*position);
        }
        remap.push(target);
    }

    for tri in mesh.indices.chunks_exact(3) {
        let (Some(&a), Some(&b), Some(&c)) = (
            remap.get(tri[0] as usize),
            remap.get(tri[1] as usize),
            remap.get(tri[2] as usize),
        ) else {
            continue;
        };
        if a != b && b != c && a != c {
            result.indices.extend_from_slice(&[a, b, c]);
        }
    }

    refresh_normals(&mut result);
    result
}

/// Splits every triangle into its own three vertices (flat-shaded
/// soup), copying per-vertex normals when the source has them.
pub fn unweld_mesh(mesh: &TriMesh) -> TriMesh {
    let mut result = empty_like(mesh);
    result.edges.clone_from(&mesh.edges);
    let has_normals = mesh.normals.len() == mesh.positions.len();

    for tri in mesh.indices.chunks_exact(3) {
        if triangle_positions(mesh, tri).is_none() {
            continue;
        }
        for &corner in tri {
            let index = result.positions.len() as u32;
            result.positions.push(mesh.positions[corner as usize]);
            if has_normals {
                result.normals.push(mesh.normals[corner as usize]);
            }
            result.indices.push(index);
        }
    }

    if !has_normals {
        result.compute_flat_normals();
    }
    result
}

/// Propagates a consistent winding across triangles that share
/// spatially coincident edges: a neighbor that traverses a shared edge
/// in the same direction as the current triangle is flipped. Normals
/// are recomputed afterwards.
pub fn unify_mesh_normals(mesh: &TriMesh) -> TriMesh {
    let triangle_count = mesh.indices.len() / 3;
    if triangle_count == 0 {
        return mesh.clone();
    }
    let keys = vertex_spatial_keys(mesh);

    // Undirected spatial edge -> incident (triangle, original direction).
    let mut edges: HashMap<(SpatialKey, SpatialKey), Vec<(usize, bool)>> = HashMap::new();
    let mut edge_order: Vec<(SpatialKey, SpatialKey)> = Vec::new();
    for t in 0..triangle_count {
        let tri = &mesh.indices[t * 3..t * 3 + 3];
        let Some([ka, kb, kc]) = lookup_triangle(&keys, tri) else {
            continue;
        };
        for (u, v) in [(ka, kb), (kb, kc), (kc, ka)] {
            let key = if u <= v { (u, v) } else { (v, u) };
            if !edges.contains_key(&key) {
                edge_order.push(key);
            }
            edges.entry(key).or_default().push((t, u <= v));
        }
    }

    let mut adjacency: Vec<Vec<(usize, bool)>> = vec![Vec::new(); triangle_count];
    for key in &edge_order {
        let entries = &edges[key];
        if entries.len() == 2 {
            let (t0, d0) = entries[0];
            let (t1, d1) = entries[1];
            let same_direction = d0 == d1;
            adjacency[t0].push((t1, same_direction));
            adjacency[t1].push((t0, same_direction));
        }
    }

    let mut flip = vec![false; triangle_count];
    let mut visited = vec![false; triangle_count];
    for seed in 0..triangle_count {
        if visited[seed] {
            continue;
        }
        visited[seed] = true;
        let mut stack = vec![seed];
        while let Some(t) = stack.pop() {
            for &(neighbor, same_direction) in &adjacency[t] {
                if visited[neighbor] {
                    continue;
                }
                visited[neighbor] = true;
                flip[neighbor] = flip[t] ^ same_direction;
                stack.push(neighbor);
            }
        }
    }

    let mut result = empty_like(mesh);
    result.edges.clone_from(&mesh.edges);
    result.positions.clone_from(&mesh.positions);
    for (t, tri) in mesh.indices.chunks_exact(3).enumerate() {
        if flip[t] {
            result.indices.extend_from_slice(&[tri[0], tri[2], tri[1]]);
        } else {
            result.indices.extend_from_slice(tri);
        }
    }
    refresh_normals(&mut result);
    result
}

/// Reverses the winding of every triangle and negates existing
/// normals (recomputing them when the source has none).
pub fn flip_mesh_normals(mesh: &TriMesh) -> TriMesh {
    let mut result = mesh.clone();
    for tri in result.indices.chunks_exact_mut(3) {
        tri.swap(1, 2);
    }
    if result.normals.len() == result.positions.len() && !result.normals.is_empty() {
        for normal in &mut result.normals {
            normal[0] = -normal[0];
            normal[1] = -normal[1];
            normal[2] = -normal[2];
        }
    } else if !result.indices.is_empty() {
        result.compute_smooth_normals();
    }
    result
}

/// Returns the boundary segments that belong to exactly one triangle,
/// as point pairs in first-seen order.
pub fn extract_mesh_naked_edges(mesh: &TriMesh) -> Vec<[Vec3; 2]> {
    let keys = vertex_spatial_keys(mesh);
    let mut order: Vec<(SpatialKey, SpatialKey)> = Vec::new();
    let mut counts: HashMap<(SpatialKey, SpatialKey), usize> = HashMap::new();
    let mut representative: HashMap<(SpatialKey, SpatialKey), [Vec3; 2]> = HashMap::new();

    for tri in mesh.indices.chunks_exact(3) {
        let Some([ka, kb, kc]) = lookup_triangle(&keys, tri) else {
            continue;
        };
        let Some(points) = triangle_positions(mesh, tri) else {
            continue;
        };
        for (u, v, pu, pv) in [
            (ka, kb, points[0], points[1]),
            (kb, kc, points[1], points[2]),
            (kc, ka, points[2], points[0]),
        ] {
            let key = if u <= v { (u, v) } else { (v, u) };
            if !counts.contains_key(&key) {
                order.push(key);
                representative.insert(key, [pu, pv]);
            }
            *counts.entry(key).or_insert(0) += 1;
        }
    }

    order
        .into_iter()
        .filter(|key| counts[key] == 1)
        .map(|key| representative[&key])
        .collect()
}

/// Caps closed boundary loops with a centroid fan. Only loops with at
/// most `max_edges` edges are filled.
pub fn fill_mesh_holes(mesh: &TriMesh, max_edges: usize) -> TriMesh {
    let mut result = mesh.clone();
    let keys = vertex_spatial_keys(mesh);

    let mut index_of: HashMap<SpatialKey, u32> = HashMap::new();
    let mut point_of: HashMap<SpatialKey, Vec3> = HashMap::new();
    let mut order: Vec<(SpatialKey, SpatialKey)> = Vec::new();
    let mut counts: HashMap<(SpatialKey, SpatialKey), usize> = HashMap::new();

    for tri in mesh.indices.chunks_exact(3) {
        let Some([ka, kb, kc]) = lookup_triangle(&keys, tri) else {
            continue;
        };
        if triangle_positions(mesh, tri).is_none() {
            continue;
        }
        for (i, key) in tri.iter().zip([ka, kb, kc]) {
            index_of.entry(key).or_insert(*i);
            point_of.entry(key).or_insert(Vec3::from_f32(mesh.positions[*i as usize]));
        }
        for (u, v) in [(ka, kb), (kb, kc), (kc, ka)] {
            if !counts.contains_key(&(u, v)) {
                order.push((u, v));
            }
            *counts.entry((u, v)).or_insert(0) += 1;
        }
    }

    let boundary: Vec<(SpatialKey, SpatialKey)> = order
        .into_iter()
        .filter(|(u, v)| !counts.contains_key(&(*v, *u)))
        .collect();

    let mut outgoing: HashMap<SpatialKey, Vec<SpatialKey>> = HashMap::new();
    for (u, v) in &boundary {
        outgoing.entry(*u).or_default().push(*v);
    }

    let mut used: HashSet<(SpatialKey, SpatialKey)> = HashSet::new();
    let mut filled_any = false;
    for &(start, first) in &boundary {
        if !used.insert((start, first)) {
            continue;
        }
        let mut loop_keys = vec![start];
        let mut current = first;
        let mut closed = current == start;
        while !closed {
            loop_keys.push(current);
            let next_edge = outgoing.get(&current).and_then(|candidates| {
                candidates
                    .iter()
                    .copied()
                    .find(|candidate| !used.contains(&(current, *candidate)))
            });
            match next_edge {
                Some(next) => {
                    used.insert((current, next));
                    current = next;
                    closed = current == start;
                }
                None => break,
            }
        }
        if !closed || loop_keys.len() < 3 || loop_keys.len() > max_edges {
            continue;
        }
        let center = loop_keys
            .iter()
            .fold(Vec3::zero(), |acc, key| acc + point_of[key])
            .scale(1.0 / loop_keys.len() as f64);
        let center_index = result.positions.len() as u32;
        result.positions.push(center.to_f32());
        for i in 0..loop_keys.len() {
            let u = loop_keys[i];
            let v = loop_keys[(i + 1) % loop_keys.len()];
            let (Some(&iu), Some(&iv)) = (index_of.get(&u), index_of.get(&v)) else {
                continue;
            };
            result.indices.extend_from_slice(&[iv, iu, center_index]);
        }
        filled_any = true;
    }

    if filled_any {
        refresh_normals(&mut result);
    }
    result
}

/// One vertex-clustering decimation pass: vertices in the same grid
/// cell are averaged together, then collapsed triangles are dropped.
fn cluster_mesh(mesh: &TriMesh, cell: f64) -> TriMesh {
    let cell = sanitize_tolerance(cell);
    let mut result = empty_like(mesh);
    result.edges.clone_from(&mesh.edges);

    let mut cells: HashMap<SpatialKey, u32> = HashMap::new();
    let mut sums: Vec<(Vec3, usize)> = Vec::new();
    let mut remap = Vec::with_capacity(mesh.positions.len());
    for position in &mesh.positions {
        let point = Vec3::from_f32(*position);
        let key = quantize(point, cell);
        match cells.get(&key) {
            Some(&index) => {
                sums[index as usize].0 = sums[index as usize].0 + point;
                sums[index as usize].1 += 1;
                remap.push(index);
            }
            None => {
                let index = sums.len() as u32;
                cells.insert(key, index);
                sums.push((point, 1));
                remap.push(index);
            }
        }
    }
    result.positions = sums
        .iter()
        .map(|(sum, count)| sum.scale(1.0 / *count as f64).to_f32())
        .collect();

    for tri in mesh.indices.chunks_exact(3) {
        let (Some(&a), Some(&b), Some(&c)) = (
            remap.get(tri[0] as usize),
            remap.get(tri[1] as usize),
            remap.get(tri[2] as usize),
        ) else {
            continue;
        };
        if a == b || b == c || a == c {
            continue;
        }
        let pa = Vec3::from_f32(result.positions[a as usize]);
        let pb = Vec3::from_f32(result.positions[b as usize]);
        let pc = Vec3::from_f32(result.positions[c as usize]);
        if (pb - pa).cross(pc - pa).length() > AREA_EPSILON {
            result.indices.extend_from_slice(&[a, b, c]);
        }
    }

    refresh_normals(&mut result);
    result
}

/// Vertex-clustering decimation. Tries a range of grid sizes and keeps
/// the finest clustering whose triangle count does not exceed
/// `target_ratio` of the original. A ratio of `1` (or more) returns a
/// clone; `0` returns an empty mesh.
pub fn reduce_mesh(mesh: &TriMesh, target_ratio: f64) -> TriMesh {
    let triangle_count = mesh.indices.len() / 3;
    if triangle_count == 0 || !target_ratio.is_finite() {
        return mesh.clone();
    }
    let ratio = target_ratio.clamp(0.0, 1.0);
    if ratio >= 1.0 {
        return mesh.clone();
    }
    let target = (triangle_count as f64 * ratio).floor() as usize;
    if target == 0 {
        return empty_like(mesh);
    }
    let diagonal = mesh.bounding_box().size().length();
    if !diagonal.is_finite() || diagonal <= 0.0 {
        return mesh.clone();
    }

    let mut best: Option<(usize, TriMesh)> = None;
    for step in 1..=24_u32 {
        let cell = diagonal / f64::from(1_u32 << step);
        let candidate = cluster_mesh(mesh, cell);
        let count = candidate.indices.len() / 3;
        if count <= target && best.as_ref().map_or(true, |(best_count, _)| count > *best_count) {
            best = Some((count, candidate));
        }
    }
    match best {
        Some((_, reduced)) => reduced,
        None => cluster_mesh(mesh, diagonal / f64::from(1_u32 << 24)),
    }
}

/// Laplacian smoothing: every vertex moves toward the average of its
/// spatially connected neighbors, `iterations` times. `factor` is
/// clamped to `0.0..=1.0`; a zero factor or zero iterations is a no-op.
pub fn smooth_mesh(mesh: &TriMesh, iterations: usize, factor: f64) -> TriMesh {
    let factor = if factor.is_finite() {
        factor.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let mut result = mesh.clone();
    if iterations == 0 || factor == 0.0 || result.indices.is_empty() {
        return result;
    }
    // Topology does not change while smoothing, so the spatial grouping
    // is computed once from the input positions.
    let keys: Vec<SpatialKey> = result
        .positions
        .iter()
        .map(|p| spatial_key(Vec3::from_f32(*p)))
        .collect();

    for _ in 0..iterations {
        let mut sums: HashMap<SpatialKey, (Vec3, usize)> = HashMap::new();
        for tri in result.indices.chunks_exact(3) {
            for (i, j) in [(0, 1), (1, 2), (2, 0)] {
                let a = tri[i] as usize;
                let b = tri[j] as usize;
                if a >= keys.len() || b >= keys.len() {
                    continue;
                }
                let pa = Vec3::from_f32(result.positions[a]);
                let pb = Vec3::from_f32(result.positions[b]);
                for (key, point) in [(keys[a], pb), (keys[b], pa)] {
                    let entry = sums.entry(key).or_insert((Vec3::zero(), 0));
                    entry.0 = entry.0 + point;
                    entry.1 += 1;
                }
            }
        }

        let mut current: HashMap<SpatialKey, Vec3> = HashMap::new();
        for (i, key) in keys.iter().enumerate() {
            current
                .entry(*key)
                .or_insert(Vec3::from_f32(result.positions[i]));
        }
        let mut moved: HashMap<SpatialKey, Vec3> = HashMap::new();
        for (key, (sum, count)) in &sums {
            let average = sum.scale(1.0 / *count as f64);
            let point = current[key];
            moved.insert(*key, point + (average - point).scale(factor));
        }
        for (i, key) in keys.iter().enumerate() {
            if let Some(point) = moved.get(key) {
                result.positions[i] = point.to_f32();
            }
        }
    }

    refresh_normals(&mut result);
    result
}

/// Moves every vertex along its area-weighted vertex normal by
/// `distance` (coincident vertices share the accumulated normal, so
/// flat-shaded soup stays connected).
pub fn offset_mesh(mesh: &TriMesh, distance: f64) -> TriMesh {
    let mut result = mesh.clone();
    if !distance.is_finite() || distance == 0.0 || result.positions.is_empty() {
        return result;
    }
    let keys = vertex_spatial_keys(mesh);

    let mut accumulated: HashMap<SpatialKey, Vec3> = HashMap::new();
    for tri in result.indices.chunks_exact(3) {
        let Some([pa, pb, pc]) = triangle_positions(&result, tri) else {
            continue;
        };
        let face = (pb - pa).cross(pc - pa);
        for &index in tri {
            let Some(Some(key)) = keys.get(index as usize) else {
                continue;
            };
            let entry = accumulated.entry(*key).or_insert(Vec3::zero());
            *entry = *entry + face;
        }
    }

    for (i, key) in keys.iter().enumerate() {
        let Some(key) = key else { continue };
        let normal = accumulated
            .get(key)
            .map(|n| n.normalize())
            .unwrap_or(Vec3::zero());
        let normal = if normal == Vec3::zero() {
            Vec3::unit_z()
        } else {
            normal
        };
        let point = Vec3::from_f32(result.positions[i]);
        result.positions[i] = (point + normal.scale(distance)).to_f32();
    }

    refresh_normals(&mut result);
    result
}

/// Splits the mesh into connected components that share no spatially
/// coincident vertices. Component metadata keeps the source's fields;
/// names get a `#n` suffix when there is more than one component.
pub fn split_disjoint_mesh(mesh: &TriMesh) -> Vec<TriMesh> {
    let triangle_count = mesh.indices.len() / 3;
    if triangle_count == 0 {
        return Vec::new();
    }

    let mut key_ids: HashMap<SpatialKey, usize> = HashMap::new();
    let mut ids: Vec<Option<usize>> = Vec::with_capacity(mesh.positions.len());
    for position in &mesh.positions {
        let key = spatial_key(Vec3::from_f32(*position));
        let next = key_ids.len();
        let id = *key_ids.entry(key).or_insert(next);
        ids.push(Some(id));
    }
    let mut parent: Vec<usize> = (0..key_ids.len()).collect();

    for tri in mesh.indices.chunks_exact(3) {
        let Some([a, b, c]) = lookup_triangle(&ids, tri) else {
            continue;
        };
        union_sets(&mut parent, a, b);
        union_sets(&mut parent, b, c);
    }

    let mut group_of_root: HashMap<usize, usize> = HashMap::new();
    let mut groups: Vec<Vec<usize>> = Vec::new();
    for t in 0..triangle_count {
        let tri = &mesh.indices[t * 3..t * 3 + 3];
        let Some([a, _, _]) = lookup_triangle(&ids, tri) else {
            continue;
        };
        let root = find_root(&mut parent, a);
        let group = match group_of_root.get(&root) {
            Some(&group) => group,
            None => {
                let group = groups.len();
                group_of_root.insert(root, group);
                groups.push(Vec::new());
                group
            }
        };
        groups[group].push(t);
    }

    let has_normals = mesh.normals.len() == mesh.positions.len();
    let mut result = Vec::with_capacity(groups.len());
    for (group_index, triangles) in groups.iter().enumerate() {
        let mut part = empty_like(mesh);
        if groups.len() > 1 {
            part.name = format!("{}#{}", mesh.name, group_index + 1);
        }
        let mut local: HashMap<u32, u32> = HashMap::new();
        for &t in triangles {
            let tri = &mesh.indices[t * 3..t * 3 + 3];
            for &index in tri {
                let next = part.positions.len() as u32;
                let local_index = *local.entry(index).or_insert(next);
                if local_index == next {
                    part.positions.push(mesh.positions[index as usize]);
                    if has_normals {
                        part.normals.push(mesh.normals[index as usize]);
                    }
                }
                part.indices.push(local_index);
            }
        }
        if part.normals.len() != part.positions.len() {
            refresh_normals(&mut part);
        }
        result.push(part);
    }
    result
}

/// Removes triangles with out-of-range indices, repeated indices, or
/// (numerically) zero area. Positions and normals are left untouched.
pub fn cull_degenerate_mesh_faces(mesh: &TriMesh) -> TriMesh {
    let mut result = empty_like(mesh);
    result.positions.clone_from(&mesh.positions);
    result.normals.clone_from(&mesh.normals);
    result.edges.clone_from(&mesh.edges);

    for tri in mesh.indices.chunks_exact(3) {
        let (a, b, c) = (tri[0], tri[1], tri[2]);
        if a == b || b == c || a == c {
            continue;
        }
        let Some([pa, pb, pc]) = triangle_positions(mesh, tri) else {
            continue;
        };
        let cross = (pb - pa).cross(pc - pa);
        if cross.length() > AREA_EPSILON && cross.length().is_finite() {
            result.indices.extend_from_slice(&[a, b, c]);
        }
    }
    result
}

/// Full repair pipeline: weld coincident vertices, cull degenerate
/// faces, unify the winding, then fill holes.
pub fn repair_mesh(mesh: &TriMesh, tolerance: f64) -> TriMesh {
    let welded = weld_mesh(mesh, tolerance);
    let culled = cull_degenerate_mesh_faces(&welded);
    let unified = unify_mesh_normals(&culled);
    fill_mesh_holes(&unified, 1024)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::solid::{make_box, make_plane_surface, make_sphere};

    fn approx(actual: f64, expected: f64) {
        assert!(
            (actual - expected).abs() < 1e-5,
            "expected {actual} ~= {expected}"
        );
    }

    #[test]
    fn weld_mesh_merges_coincident_vertices() {
        let mut soup = TriMesh::new("soup");
        soup.add_triangle(Vec3::zero(), Vec3::unit_x(), Vec3::unit_y());
        soup.add_triangle(
            Vec3::unit_x(),
            Vec3::new(1.0, 1.0, 0.0),
            Vec3::unit_y(),
        );
        assert_eq!(soup.vertex_count(), 6);
        let welded = weld_mesh(&soup, 1e-5);
        assert_eq!(welded.vertex_count(), 4);
        assert_eq!(welded.triangle_count(), 2);
        assert_eq!(welded.normals.len(), welded.positions.len());
    }

    #[test]
    fn weld_mesh_tolerance_and_collapsing() {
        let mut mesh = TriMesh::new("tol");
        mesh.add_vertex(Vec3::zero());
        mesh.add_vertex(Vec3::new(1e-5, 0.0, 0.0));
        let tight = weld_mesh(&mesh, 1e-6);
        assert_eq!(tight.vertex_count(), 2);
        let loose = weld_mesh(&mesh, 1e-3);
        assert_eq!(loose.vertex_count(), 1);

        let mut sliver = TriMesh::new("sliver");
        sliver.add_triangle(Vec3::zero(), Vec3::unit_x(), Vec3::new(1e-9, 0.0, 0.0));
        assert_eq!(weld_mesh(&sliver, 1e-4).triangle_count(), 0);
    }

    #[test]
    fn unweld_mesh_splits_shared_vertices() {
        let mut mesh = TriMesh::new("quad");
        let a = mesh.add_vertex(Vec3::zero());
        let b = mesh.add_vertex(Vec3::unit_x());
        let c = mesh.add_vertex(Vec3::new(1.0, 1.0, 0.0));
        let d = mesh.add_vertex(Vec3::unit_y());
        mesh.add_triangle_indices(a, b, c);
        mesh.add_triangle_indices(a, c, d);
        mesh.compute_smooth_normals();

        let split = unweld_mesh(&mesh);
        assert_eq!(split.vertex_count(), 6);
        assert_eq!(split.triangle_count(), 2);
        assert_eq!(split.indices, vec![0, 1, 2, 3, 4, 5]);
        assert_eq!(split.normals.len(), 6);
    }

    #[test]
    fn flip_mesh_normals_reverses_winding() {
        let mut mesh = TriMesh::new("tri");
        mesh.add_triangle(Vec3::zero(), Vec3::unit_x(), Vec3::unit_y());
        mesh.compute_flat_normals();
        assert_eq!(mesh.normals[0], [0.0, 0.0, 1.0]);

        let flipped = flip_mesh_normals(&mesh);
        assert_eq!(flipped.indices, vec![0, 2, 1]);
        assert_eq!(flipped.normals[0], [0.0, 0.0, -1.0]);
    }

    #[test]
    fn unify_mesh_normals_makes_winding_consistent() {
        let mut mesh = TriMesh::new("mixed");
        let a = mesh.add_vertex(Vec3::zero());
        let b = mesh.add_vertex(Vec3::unit_x());
        let c = mesh.add_vertex(Vec3::new(1.0, 1.0, 0.0));
        let d = mesh.add_vertex(Vec3::unit_y());
        mesh.add_triangle_indices(a, b, c);
        mesh.add_triangle_indices(a, d, c); // shares edge c-a in the same direction

        let unified = unify_mesh_normals(&mesh);
        for tri in unified.indices.chunks_exact(3) {
            let pa = Vec3::from_f32(unified.positions[tri[0] as usize]);
            let pb = Vec3::from_f32(unified.positions[tri[1] as usize]);
            let pc = Vec3::from_f32(unified.positions[tri[2] as usize]);
            assert!((pb - pa).cross(pc - pa).z > 0.0);
        }
    }

    #[test]
    fn extract_naked_edges_of_open_and_closed_meshes() {
        let plate = make_plane_surface(2.0, 2.0, Vec3::zero());
        let naked = extract_mesh_naked_edges(&plate);
        assert_eq!(naked.len(), 4);
        for [a, b] in &naked {
            approx(a.distance(*b), 2.0);
        }

        let cube = make_box(2.0, 2.0, 2.0, Vec3::zero());
        assert!(extract_mesh_naked_edges(&cube).is_empty());
    }

    #[test]
    fn split_disjoint_mesh_separates_components() {
        let mut mesh = TriMesh::new("two");
        mesh.add_triangle(Vec3::zero(), Vec3::unit_x(), Vec3::unit_y());
        mesh.add_triangle(
            Vec3::new(10.0, 0.0, 0.0),
            Vec3::new(11.0, 0.0, 0.0),
            Vec3::new(10.0, 1.0, 0.0),
        );
        let parts = split_disjoint_mesh(&mesh);
        assert_eq!(parts.len(), 2);
        assert!(parts
            .iter()
            .all(|part| part.triangle_count() == 1 && part.vertex_count() == 3));
        assert_eq!(parts[0].name, "two#1");
        assert_eq!(parts[1].name, "two#2");

        let cube = make_box(2.0, 2.0, 2.0, Vec3::zero());
        let parts = split_disjoint_mesh(&cube);
        assert_eq!(parts.len(), 1);
        assert_eq!(parts[0].triangle_count(), 12);
    }

    #[test]
    fn cull_degenerate_faces_removes_bad_triangles() {
        let mut mesh = TriMesh::new("dirty");
        mesh.add_triangle(Vec3::zero(), Vec3::unit_x(), Vec3::unit_y());
        let v0 = mesh.add_vertex(Vec3::zero());
        let v1 = mesh.add_vertex(Vec3::unit_x());
        mesh.add_triangle_indices(v0, v0, v1); // repeated index
        mesh.add_triangle(Vec3::zero(), Vec3::unit_x(), Vec3::new(0.5, 0.0, 0.0)); // collinear
        mesh.add_triangle_indices(0, 1, 99); // out of range

        let culled = cull_degenerate_mesh_faces(&mesh);
        assert_eq!(culled.triangle_count(), 1);
        assert_eq!(culled.indices, vec![0, 1, 2]);
    }

    #[test]
    fn fill_mesh_holes_closes_a_tetrahedron() {
        let a = Vec3::zero();
        let b = Vec3::unit_x();
        let c = Vec3::unit_y();
        let d = Vec3::unit_z();
        let mut tetra = TriMesh::new("tetra");
        tetra.add_triangle(a, b, c);
        tetra.add_triangle(a, c, d);
        tetra.add_triangle(a, d, b);
        assert_eq!(extract_mesh_naked_edges(&tetra).len(), 3);

        let filled = fill_mesh_holes(&tetra, 16);
        assert_eq!(filled.triangle_count(), 6);
        assert!(extract_mesh_naked_edges(&filled).is_empty());
        assert_eq!(filled.normals.len(), filled.positions.len());

        // A three-edge hole exceeds the cap and stays open.
        let capped = fill_mesh_holes(&tetra, 2);
        assert_eq!(capped.triangle_count(), 3);
    }

    #[test]
    fn reduce_mesh_meets_target_ratio() {
        let sphere = make_sphere(2.0, 16, 8, Vec3::zero());
        let original = sphere.triangle_count();
        let reduced = reduce_mesh(&sphere, 0.5);
        assert!(
            reduced.triangle_count() <= original / 2,
            "{} vs {original}",
            reduced.triangle_count()
        );
        assert!(reduced.triangle_count() > 0);
        assert_eq!(reduced.normals.len(), reduced.positions.len());
        assert!(reduced.bounding_box().is_valid());

        assert_eq!(reduce_mesh(&sphere, 1.0).triangle_count(), original);
        assert_eq!(reduce_mesh(&sphere, 0.0).triangle_count(), 0);
    }

    #[test]
    fn smooth_mesh_flattens_a_spike() {
        let mut mesh = TriMesh::new("spike");
        let center = mesh.add_vertex(Vec3::new(0.0, 0.0, 1.0));
        let ring = [
            mesh.add_vertex(Vec3::new(1.0, 0.0, 0.0)),
            mesh.add_vertex(Vec3::new(0.0, 1.0, 0.0)),
            mesh.add_vertex(Vec3::new(-1.0, 0.0, 0.0)),
            mesh.add_vertex(Vec3::new(0.0, -1.0, 0.0)),
        ];
        for i in 0..4 {
            mesh.add_triangle_indices(center, ring[i], ring[(i + 1) % 4]);
        }

        let smoothed = smooth_mesh(&mesh, 5, 0.5);
        assert!(smoothed.positions[center as usize][2] < 0.5);
        assert_eq!(smoothed.normals.len(), smoothed.positions.len());

        let unchanged = smooth_mesh(&mesh, 3, 0.0);
        assert_eq!(unchanged.positions, mesh.positions);
    }

    #[test]
    fn offset_mesh_moves_along_vertex_normals() {
        let plate = make_plane_surface(2.0, 2.0, Vec3::zero());
        let offset = offset_mesh(&plate, 3.0);
        let bbox = offset.bounding_box();
        approx(bbox.min.z, 3.0);
        approx(bbox.max.z, 3.0);

        let sphere = make_sphere(1.0, 12, 6, Vec3::zero());
        let grown = offset_mesh(&sphere, 0.5);
        assert!(grown.bounding_box().max.x > sphere.bounding_box().max.x + 0.3);
    }

    #[test]
    fn repair_mesh_welds_and_keeps_a_box_closed() {
        let cube = make_box(2.0, 2.0, 2.0, Vec3::zero());
        let repaired = repair_mesh(&cube, 1e-4);
        assert_eq!(repaired.vertex_count(), 8);
        assert_eq!(repaired.triangle_count(), 12);
        assert!(extract_mesh_naked_edges(&repaired).is_empty());
        assert_eq!(repaired.normals.len(), repaired.positions.len());
    }

    #[test]
    fn repair_mesh_removes_degenerate_and_duplicate_vertices() {
        let mut mesh = TriMesh::new("dirty");
        let a = mesh.add_vertex(Vec3::zero());
        let b = mesh.add_vertex(Vec3::unit_x());
        let c = mesh.add_vertex(Vec3::unit_y());
        mesh.add_triangle_indices(a, b, c);
        let a2 = mesh.add_vertex(Vec3::zero());
        let b2 = mesh.add_vertex(Vec3::unit_x());
        let c2 = mesh.add_vertex(Vec3::unit_y());
        mesh.add_triangle_indices(a2, c2, b2);
        mesh.add_triangle_indices(a, a2, b); // collapses after welding

        let repaired = repair_mesh(&mesh, 1e-4);
        assert_eq!(repaired.vertex_count(), 3);
        assert_eq!(repaired.triangle_count(), 2);
    }
}
