//! Fabrication and mesh-repair kernels (Q-18A): 2D shelf nesting for
//! CNC / laser-cut sheets, topological watertight diagnostics, planar
//! hole closing, volume-preserving Taubin smoothing and solid offset
//! (outer shell + reversed inner shell + boundary skirt).
//!
//! Mesh topology is derived from *spatially coincident* vertices
//! (positions quantized to `1e-4`, matching `mesh_ops_r6`), so
//! flat-shaded triangle soup whose corners are duplicated at shared
//! vertices behaves like a welded mesh.  Degenerate or out-of-range
//! triangles never panic: they are counted by the diagnostics and
//! excluded from the topological kernels.

use std::collections::{HashMap, HashSet};

use crate::math::Vec3;
use crate::mesh::TriMesh;
use crate::solid::mesh_volume_and_area;

const SPATIAL_EPSILON: f64 = 1e-4;
const AREA_EPSILON: f64 = 1e-12;
const PLACE_EPSILON: f64 = 1e-9;

// ---------------------------------------------------------------------
// Shared welded-topology helpers
// ---------------------------------------------------------------------

type SpatialKey = (i64, i64, i64);

fn spatial_key(point: Vec3) -> SpatialKey {
    (
        (point.x / SPATIAL_EPSILON).round() as i64,
        (point.y / SPATIAL_EPSILON).round() as i64,
        (point.z / SPATIAL_EPSILON).round() as i64,
    )
}

fn finite(point: Vec3) -> bool {
    point.x.is_finite() && point.y.is_finite() && point.z.is_finite()
}

/// A mesh cloned with the source's metadata (id, name, layer, material)
/// but no geometry.
fn empty_like(mesh: &TriMesh) -> TriMesh {
    let mut result = mesh.clone();
    result.positions.clear();
    result.normals.clear();
    result.indices.clear();
    result.edges.clear();
    result
}

fn refresh_normals(mesh: &mut TriMesh) {
    if mesh.indices.is_empty() {
        mesh.normals.clear();
    } else {
        mesh.compute_smooth_normals();
    }
}

/// Welded view of a mesh: coincident positions share one welded vertex.
struct Welded {
    /// Welded vertex positions (first representative per group).
    positions: Vec<Vec3>,
    /// Original vertex index -> welded index.
    remap: Vec<usize>,
    /// Valid triangles in welded indices (in range, distinct corners).
    tris: Vec<[usize; 3]>,
}

fn weld(mesh: &TriMesh) -> Welded {
    let mut ids: HashMap<SpatialKey, usize> = HashMap::new();
    let mut positions: Vec<Vec3> = Vec::new();
    let mut remap = Vec::with_capacity(mesh.positions.len());
    for raw in &mesh.positions {
        let point = Vec3::from_f32(*raw);
        // Non-finite points get their own welded vertex so they can
        // never silently weld onto the origin.
        let id = if finite(point) {
            let key = spatial_key(point);
            let next = positions.len();
            let entry = ids.entry(key).or_insert(next);
            if *entry == next {
                positions.push(point);
            }
            *entry
        } else {
            positions.push(point);
            positions.len() - 1
        };
        remap.push(id);
    }

    let mut tris = Vec::new();
    for tri in mesh.indices.chunks_exact(3) {
        let mapped = |i: u32| remap.get(i as usize).copied();
        if let (Some(a), Some(b), Some(c)) = (mapped(tri[0]), mapped(tri[1]), mapped(tri[2])) {
            if a != b && b != c && a != c {
                tris.push([a, b, c]);
            }
        }
    }
    Welded { positions, remap, tris }
}

fn tri_points(positions: &[Vec3], tri: [usize; 3]) -> [Vec3; 3] {
    [positions[tri[0]], positions[tri[1]], positions[tri[2]]]
}

fn canonical_edge(a: usize, b: usize) -> (usize, usize) {
    if a <= b { (a, b) } else { (b, a) }
}

/// Boundary loops traced along directed boundary edges (each boundary
/// edge taken in its triangle's winding, so following outgoing edges
/// walks the loop consistently).  Only closed loops of >= 3 vertices
/// are returned.
fn trace_boundary_loops(boundary_directed: &[(usize, usize)]) -> Vec<Vec<usize>> {
    let mut outgoing: HashMap<usize, Vec<usize>> = HashMap::new();
    for &(from, to) in boundary_directed {
        outgoing.entry(from).or_default().push(to);
    }
    let mut used: HashSet<(usize, usize)> = HashSet::new();
    let mut loops = Vec::new();
    for &start_edge in boundary_directed {
        if !used.insert(start_edge) {
            continue;
        }
        let start = start_edge.0;
        let mut current = start_edge.1;
        let mut loop_vertices = vec![start];
        let mut closed = current == start;
        while !closed {
            loop_vertices.push(current);
            let next = outgoing.get(&current).and_then(|candidates| {
                candidates
                    .iter()
                    .copied()
                    .find(|&candidate| candidate == start && !used.contains(&(current, candidate)))
                    .or_else(|| {
                        candidates
                            .iter()
                            .copied()
                            .find(|&candidate| !used.contains(&(current, candidate)))
                    })
            });
            match next {
                Some(candidate) => {
                    used.insert((current, candidate));
                    current = candidate;
                    closed = current == start;
                }
                None => break,
            }
        }
        if closed && loop_vertices.len() >= 3 {
            loops.push(loop_vertices);
        }
    }
    loops
}

struct Topology {
    welded: Welded,
    edge_count: usize,
    boundary_edges: Vec<(usize, usize)>,
    nonmanifold_edges: usize,
    degenerate_triangles: usize,
    invalid_triangles: usize,
    loops: Vec<Vec<usize>>,
    referenced: HashSet<usize>,
    components: usize,
}

fn find_root(parent: &mut [usize], mut x: usize) -> usize {
    while parent[x] != x {
        let next = parent[x];
        parent[x] = parent[next];
        x = next;
    }
    x
}

fn analyze_topology(mesh: &TriMesh) -> Topology {
    let welded = weld(mesh);

    // Degenerate / invalid accounting over the raw index list.
    let mut degenerate_triangles = 0usize;
    let mut invalid_triangles = 0usize;
    for tri in mesh.indices.chunks_exact(3) {
        let mapped = |i: u32| welded.remap.get(i as usize).copied();
        match (mapped(tri[0]), mapped(tri[1]), mapped(tri[2])) {
            (Some(a), Some(b), Some(c)) => {
                let pts = tri_points(&welded.positions, [a, b, c]);
                let cross = (pts[1] - pts[0]).cross(pts[2] - pts[0]).length();
                if a == b || b == c || a == c || !(cross > AREA_EPSILON) {
                    degenerate_triangles += 1;
                }
            }
            _ => invalid_triangles += 1,
        }
    }
    invalid_triangles += mesh.indices.len() % 3;

    let mut counts: HashMap<(usize, usize), usize> = HashMap::new();
    let mut directed: Vec<(usize, usize)> = Vec::new();
    let mut referenced: HashSet<usize> = HashSet::new();
    for tri in &welded.tris {
        for &v in tri {
            referenced.insert(v);
        }
        for e in 0..3 {
            let (u, v) = (tri[e], tri[(e + 1) % 3]);
            directed.push((u, v));
            *counts.entry(canonical_edge(u, v)).or_insert(0) += 1;
        }
    }
    let edge_count = counts.len();
    let nonmanifold_edges = counts.values().filter(|&&c| c > 2).count();
    let boundary_edges: Vec<(usize, usize)> = directed
        .into_iter()
        .filter(|&(u, v)| counts.get(&canonical_edge(u, v)).copied().unwrap_or(0) == 1)
        .collect();
    let loops = trace_boundary_loops(&boundary_edges);

    // Connected components over referenced welded vertices.
    let mut parent: Vec<usize> = (0..welded.positions.len()).collect();
    for tri in &welded.tris {
        for (a, b) in [(tri[0], tri[1]), (tri[1], tri[2])] {
            let (ra, rb) = (find_root(&mut parent, a), find_root(&mut parent, b));
            if ra != rb {
                parent[rb] = ra;
            }
        }
    }
    let roots: HashSet<usize> = referenced
        .iter()
        .map(|&v| find_root(&mut parent, v))
        .collect();

    Topology {
        welded,
        edge_count,
        boundary_edges,
        nonmanifold_edges,
        degenerate_triangles,
        invalid_triangles,
        loops,
        referenced,
        components: roots.len(),
    }
}

/// Area-weighted (cross-sum) vertex normals per welded vertex;
/// isolated / zero normals fall back to +Z.
fn vertex_normals(welded: &Welded) -> Vec<Vec3> {
    let mut sums = vec![Vec3::zero(); welded.positions.len()];
    for tri in &welded.tris {
        let pts = tri_points(&welded.positions, *tri);
        let face = (pts[1] - pts[0]).cross(pts[2] - pts[0]);
        for &v in tri {
            sums[v] = sums[v] + face;
        }
    }
    sums.into_iter()
        .map(|sum| {
            let n = sum.normalize();
            if n == Vec3::zero() {
                Vec3::unit_z()
            } else {
                n
            }
        })
        .collect()
}

// ---------------------------------------------------------------------
// 1. 2D shelf nesting
// ---------------------------------------------------------------------

/// One polygon placed (or attempted) on the sheet.
#[derive(Debug, Clone, PartialEq)]
pub struct NestedPart {
    /// Index of the source polygon.
    pub index: usize,
    /// Same as `index` (source polygon position).
    pub polygon_index: usize,
    /// Placed lower-left corner on the sheet.
    pub x: f64,
    /// Placed lower-left corner on the sheet.
    pub y: f64,
    /// Placed lower-left corner as `[x, y]`.
    pub offset: [f64; 2],
    /// Same as `offset`.
    pub origin: [f64; 2],
    /// True when the part was rotated 90 degrees to fit.
    pub rotated: bool,
    /// Rotation applied, in degrees (0 or 90).
    pub rotation_degrees: f64,
    /// Same as `rotation_degrees`.
    pub rotation: f64,
    /// Placed width (after rotation).
    pub width: f64,
    /// Placed height (after rotation).
    pub height: f64,
    /// Same as `width`.
    pub placed_width: f64,
    /// Same as `height`.
    pub placed_height: f64,
    /// Width before rotation.
    pub original_width: f64,
    /// Height before rotation.
    pub original_height: f64,
    /// Exact polygon area (shoelace, rotation-invariant).
    pub area: f64,
    /// The part polygon translated (and possibly rotated) onto the sheet.
    pub polygon: Vec<[f64; 2]>,
    /// Same points as `polygon`.
    pub placed_polygon: Vec<[f64; 2]>,
}

/// Result of [`nest_2d_polygons_sheet`].
#[derive(Debug, Clone, PartialEq)]
pub struct NestingResult {
    /// Successfully placed parts, in input order.
    pub parts: Vec<NestedPart>,
    /// Same placements as `parts`.
    pub placed: Vec<NestedPart>,
    /// Indices of polygons that could not be placed.
    pub unplaced_indices: Vec<usize>,
    /// Same as `unplaced_indices`.
    pub unplaced: Vec<usize>,
    /// Exact used-area ratio: placed area / full sheet area.
    pub utilization: f64,
    /// Same as `utilization`.
    pub utilization_ratio: f64,
    /// Placed area / usable area (sheet minus margins); 0 when unusable.
    pub usable_utilization: f64,
    /// Sum of placed polygon areas.
    pub used_area: f64,
    /// Same as `used_area`.
    pub placed_area: f64,
    /// `sheet_width * sheet_height`.
    pub sheet_area: f64,
    /// Usable area after margins (`0` when margins consume the sheet).
    pub usable_area: f64,
    /// Sheet area not covered by any placed part.
    pub waste_area: f64,
    pub sheet_width: f64,
    pub sheet_height: f64,
    pub margin: f64,
    pub placed_count: usize,
    pub unplaced_count: usize,
    /// Total input polygons considered.
    pub count: usize,
}

impl NestingResult {
    /// True when every input polygon was placed.
    pub fn is_complete(&self) -> bool {
        self.unplaced_count == 0
    }
}

fn polygon_area(polygon: &[[f64; 2]]) -> f64 {
    if polygon.len() < 3 {
        return 0.0;
    }
    let mut twice = 0.0;
    for i in 0..polygon.len() {
        let (x1, y1) = (polygon[i][0], polygon[i][1]);
        let (x2, y2) = (
            polygon[(i + 1) % polygon.len()][0],
            polygon[(i + 1) % polygon.len()][1],
        );
        twice += x1 * y2 - x2 * y1;
    }
    (twice * 0.5).abs()
}

/// Drops consecutive duplicate points and a repeated closing point.
fn normalize_polygon(polygon: &[[f64; 2]]) -> Vec<[f64; 2]> {
    let mut points: Vec<[f64; 2]> = Vec::new();
    for point in polygon {
        if points.last() != Some(point) {
            points.push(*point);
        }
    }
    if points.len() > 1 && points.first() == points.last() {
        points.pop();
    }
    points
}

struct PreparedPart {
    index: usize,
    polygon: Vec<[f64; 2]>,
    min: [f64; 2],
    width: f64,
    height: f64,
    area: f64,
    valid: bool,
}

fn prepare(index: usize, raw: &[[f64; 2]]) -> PreparedPart {
    let polygon = normalize_polygon(raw);
    let all_finite = polygon.iter().all(|p| p[0].is_finite() && p[1].is_finite());
    let mut min = [f64::INFINITY, f64::INFINITY];
    let mut max = [f64::NEG_INFINITY, f64::NEG_INFINITY];
    for p in &polygon {
        min[0] = min[0].min(p[0]);
        min[1] = min[1].min(p[1]);
        max[0] = max[0].max(p[0]);
        max[1] = max[1].max(p[1]);
    }
    let width = if polygon.is_empty() { 0.0 } else { max[0] - min[0] };
    let height = if polygon.is_empty() { 0.0 } else { max[1] - min[1] };
    let area = polygon_area(&polygon);
    let valid = all_finite
        && polygon.len() >= 3
        && width > 0.0
        && height > 0.0
        && area > AREA_EPSILON;
    PreparedPart {
        index,
        polygon,
        min,
        width,
        height,
        area,
        valid,
    }
}

/// Places an already-validated part at (`place_x`, `place_y`).
fn place_part(
    part: &PreparedPart,
    rotated: bool,
    placed_width: f64,
    placed_height: f64,
    place_x: f64,
    place_y: f64,
) -> NestedPart {
    let placed: Vec<[f64; 2]> = part
        .polygon
        .iter()
        .map(|p| {
            let rel = [p[0] - part.min[0], p[1] - part.min[1]];
            let local = if rotated {
                // 90 degrees counter-clockwise, renormalized to the
                // origin: (x, y) -> (height - y, x).
                [part.height - rel[1], rel[0]]
            } else {
                rel
            };
            [local[0] + place_x, local[1] + place_y]
        })
        .collect();
    let degrees = if rotated { 90.0 } else { 0.0 };
    NestedPart {
        index: part.index,
        polygon_index: part.index,
        x: place_x,
        y: place_y,
        offset: [place_x, place_y],
        origin: [place_x, place_y],
        rotated,
        rotation_degrees: degrees,
        rotation: degrees,
        width: placed_width,
        height: placed_height,
        placed_width,
        placed_height,
        original_width: part.width,
        original_height: part.height,
        area: part.area,
        placed_polygon: placed.clone(),
        polygon: placed,
    }
}

/// Nests 2D polygons onto one sheet with a shelf (skyline-row) packer.
///
/// Parts are placed in input order.  Each part keeps its polygon shape;
/// shelf packing reserves its axis-aligned bounding box, so placed
/// parts never overlap.  For every part both orientations are checked:
/// the unrotated orientation is preferred when it fits the current
/// shelf, otherwise (and on a fresh shelf) the orientation with the
/// smaller height wins, so a tall part may be rotated 90 degrees.
/// Parts that fit nowhere (including degenerate polygons) are reported
/// in `unplaced_indices`.  `margin` keeps every part inside
/// `[margin, sheet - margin]`; a negative or non-finite margin is
/// treated as `0`.  `utilization` is the exact ratio
/// `placed_area / (sheet_width * sheet_height)`.
pub fn nest_2d_polygons_sheet(
    polygons: &[Vec<[f64; 2]>],
    sheet_width: f64,
    sheet_height: f64,
    margin: f64,
) -> NestingResult {
    let margin = if margin.is_finite() && margin > 0.0 { margin } else { 0.0 };
    let sheet_area = if sheet_width.is_finite() && sheet_height.is_finite() && sheet_width > 0.0 && sheet_height > 0.0 {
        sheet_width * sheet_height
    } else {
        0.0
    };
    let usable_width = sheet_width - 2.0 * margin;
    let usable_height = sheet_height - 2.0 * margin;
    let usable_area = if usable_width > 0.0 && usable_height > 0.0 {
        usable_width * usable_height
    } else {
        0.0
    };
    let sheet_usable = sheet_area > 0.0 && usable_width > 0.0 && usable_height > 0.0;

    let prepared: Vec<PreparedPart> = polygons
        .iter()
        .enumerate()
        .map(|(index, polygon)| prepare(index, polygon))
        .collect();

    let mut placed_parts: Vec<NestedPart> = Vec::new();
    let mut unplaced: Vec<usize> = Vec::new();

    // Shelf state, in usable coordinates (origin at the margin corner).
    let mut shelf_x = 0.0f64;
    let mut shelf_y = 0.0f64;
    let mut shelf_height = 0.0f64;
    let mut shelf_empty = true;

    for part in &prepared {
        if !sheet_usable || !part.valid {
            unplaced.push(part.index);
            continue;
        }
        // Orientation candidates: (rotated, width, height).
        let mut candidates = vec![(false, part.width, part.height)];
        if (part.width - part.height).abs() > PLACE_EPSILON {
            candidates.push((true, part.height, part.width));
        }

        let fits_current = |&(_rotated, w, h): &(bool, f64, f64)| {
            !shelf_empty
                && w <= usable_width - shelf_x + PLACE_EPSILON
                && h <= shelf_height + PLACE_EPSILON
        };
        let fits_new_shelf = |&(_rotated, w, h): &(bool, f64, f64)| {
            let next_y = if shelf_empty { shelf_y } else { shelf_y + shelf_height };
            w <= usable_width + PLACE_EPSILON && next_y + h <= usable_height + PLACE_EPSILON
        };

        // Prefer fitting the current shelf (unrotated first); otherwise
        // open a new shelf with the lowest-height fitting orientation.
        let current_choice = candidates.iter().copied().find(|c| fits_current(c));
        let choice = match current_choice {
            Some(choice) => Some((choice, true)),
            None => candidates
                .iter()
                .copied()
                .filter(|c| fits_new_shelf(c))
                .min_by(|a, b| {
                    a.2.partial_cmp(&b.2)
                        .unwrap_or(std::cmp::Ordering::Equal)
                        .then_with(|| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal))
                        .then_with(|| a.0.cmp(&b.0))
                })
                .map(|c| (c, false)),
        };

        let Some((orientation, in_current_shelf)) = choice else {
            unplaced.push(part.index);
            continue;
        };
        let (rotated, placed_width, placed_height) = orientation;
        let (place_x, place_y) = if in_current_shelf {
            let at = (margin + shelf_x, margin + shelf_y);
            shelf_x += placed_width;
            at
        } else {
            if !shelf_empty {
                shelf_y += shelf_height;
                shelf_x = 0.0;
            }
            shelf_empty = false;
            shelf_height = placed_height;
            let at = (margin + shelf_x, margin + shelf_y);
            shelf_x += placed_width;
            at
        };
        placed_parts.push(place_part(
            part,
            rotated,
            placed_width,
            placed_height,
            place_x,
            place_y,
        ));
    }

    let used_area: f64 = placed_parts.iter().map(|p| p.area).sum();
    let utilization = if sheet_area > 0.0 {
        (used_area / sheet_area).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let usable_utilization = if usable_area > 0.0 {
        (used_area / usable_area).clamp(0.0, 1.0)
    } else {
        0.0
    };
    NestingResult {
        placed: placed_parts.clone(),
        unplaced: unplaced.clone(),
        unplaced_count: unplaced.len(),
        placed_count: placed_parts.len(),
        waste_area: (sheet_area - used_area).max(0.0),
        utilization_ratio: utilization,
        utilization,
        usable_utilization,
        used_area,
        placed_area: used_area,
        sheet_area,
        usable_area,
        sheet_width,
        sheet_height,
        margin,
        count: polygons.len(),
        parts: placed_parts,
        unplaced_indices: unplaced,
    }
}

// ---------------------------------------------------------------------
// 2. Watertight diagnostics
// ---------------------------------------------------------------------

/// Topological health audit of a triangle mesh.
///
/// Edge counts use welded (spatially coincident) vertices, so a
/// flat-shaded box with duplicated corners audits as the closed solid
/// it geometrically is.  `vertex_count` / `triangle_count` describe the
/// stored arrays; `welded_vertex_count` is the topological vertex
/// count used for the Euler characteristic.
#[derive(Debug, Clone, PartialEq)]
pub struct MeshHealthReport {
    /// Stored vertex count (`positions.len()`).
    pub vertex_count: usize,
    /// Welded (spatially coincident) vertex count.
    pub welded_vertex_count: usize,
    /// Stored triangle count (`indices.len() / 3`).
    pub triangle_count: usize,
    /// Unique undirected topological edges.
    pub edge_count: usize,
    /// Edges used by exactly one triangle.
    pub boundary_edges: usize,
    /// Same as `boundary_edges`.
    pub boundary_edge_count: usize,
    /// Edges used by more than two triangles.
    pub nonmanifold_edges: usize,
    /// Same as `nonmanifold_edges`.
    pub nonmanifold_edge_count: usize,
    /// Triangles with repeated corners or (near-)zero area.
    pub degenerate_triangles: usize,
    /// Same as `degenerate_triangles`.
    pub degenerate_triangle_count: usize,
    /// Triangles referencing out-of-range vertices (or a partial tail).
    pub invalid_triangles: usize,
    /// Welded vertices not referenced by any valid triangle.
    pub unused_vertices: usize,
    /// Same as `unused_vertices`.
    pub isolated_vertices: usize,
    /// Closed boundary loops (holes).
    pub holes: usize,
    /// Same as `holes`.
    pub hole_count: usize,
    /// Same as `holes`.
    pub boundary_loops: usize,
    /// Vertex counts of each closed boundary loop, in tracing order.
    pub boundary_loop_lengths: Vec<usize>,
    /// Boundary edges as welded vertex pairs, in tracing order.
    pub boundary_edge_list: Vec<(u32, u32)>,
    /// Connected components among referenced welded vertices.
    pub connected_components: usize,
    /// `V_welded_referenced - E + F` over valid triangles.
    pub euler_characteristic: i64,
    /// Absolute enclosed volume.
    pub volume: f64,
    /// Same absolute value as `volume`.
    pub abs_volume: f64,
    /// Signed enclosed volume (sign follows the winding).
    pub signed_volume: f64,
    pub surface_area: f64,
    /// Same as `surface_area`.
    pub area: f64,
    /// No boundary edges, no non-manifold edges, no degenerate or
    /// invalid triangles, and at least one triangle.
    pub is_watertight: bool,
    /// Same as `is_watertight`.
    pub watertight: bool,
    /// Same as `is_watertight`.
    pub is_closed: bool,
}

impl MeshHealthReport {
    /// Watertight and free of degenerate triangles (printable shell).
    pub fn is_printable(&self) -> bool {
        self.is_watertight
    }

    /// One-line human summary used by the CLI report command.
    pub fn summary(&self) -> String {
        format!(
            "vertices={} triangles={} edges={} boundary_edges={} nonmanifold_edges={} \
             degenerate_triangles={} holes={} watertight={} volume={} area={}",
            self.vertex_count,
            self.triangle_count,
            self.edge_count,
            self.boundary_edges,
            self.nonmanifold_edges,
            self.degenerate_triangles,
            self.holes,
            self.is_watertight,
            self.volume,
            self.surface_area,
        )
    }
}

/// Audits the topological edge health of `mesh` (see [`MeshHealthReport`]).
pub fn mesh_watertight_diagnostics(mesh: &TriMesh) -> MeshHealthReport {
    let topology = analyze_topology(mesh);
    let (abs_volume, surface_area) = mesh_volume_and_area(mesh);

    let mut signed_volume = 0.0;
    for tri in &topology.welded.tris {
        let pts = tri_points(&topology.welded.positions, *tri);
        signed_volume += pts[0].dot(pts[1].cross(pts[2])) / 6.0;
    }

    let welded_vertex_count = topology.welded.positions.len();
    let unused_vertices = welded_vertex_count.saturating_sub(topology.referenced.len());
    let euler = topology.referenced.len() as i64 - topology.edge_count as i64
        + topology.welded.tris.len() as i64;
    let watertight = mesh.triangle_count() > 0
        && topology.boundary_edges.is_empty()
        && topology.nonmanifold_edges == 0
        && topology.degenerate_triangles == 0
        && topology.invalid_triangles == 0
        && !topology.welded.tris.is_empty();
    let holes = topology.loops.len();

    MeshHealthReport {
        vertex_count: mesh.vertex_count(),
        welded_vertex_count,
        triangle_count: mesh.triangle_count(),
        edge_count: topology.edge_count,
        boundary_edges: topology.boundary_edges.len(),
        boundary_edge_count: topology.boundary_edges.len(),
        nonmanifold_edges: topology.nonmanifold_edges,
        nonmanifold_edge_count: topology.nonmanifold_edges,
        degenerate_triangles: topology.degenerate_triangles,
        degenerate_triangle_count: topology.degenerate_triangles,
        invalid_triangles: topology.invalid_triangles,
        unused_vertices,
        isolated_vertices: unused_vertices,
        holes,
        hole_count: holes,
        boundary_loops: holes,
        boundary_loop_lengths: topology.loops.iter().map(|l| l.len()).collect(),
        boundary_edge_list: topology
            .boundary_edges
            .iter()
            .map(|&(a, b)| (a as u32, b as u32))
            .collect(),
        connected_components: topology.components,
        euler_characteristic: euler,
        volume: abs_volume,
        abs_volume,
        signed_volume,
        surface_area,
        area: surface_area,
        is_watertight: watertight,
        watertight,
        is_closed: watertight,
    }
}

// ---------------------------------------------------------------------
// 3. Planar hole closing by boundary-loop fan triangulation
// ---------------------------------------------------------------------

/// Closes every closed naked boundary loop with a fan triangulation.
///
/// Loops are traced along directed boundary edges; each fan uses the
/// reversed loop order `(v0, vn-1, vn-2, ...)` so every fan edge runs
/// opposite to the existing triangle that owns the boundary edge,
/// keeping the surface consistently oriented (and watertight).  The
/// result is stored welded: coincident corners share one vertex.
/// Meshes without valid triangles are returned unchanged.
pub fn mesh_close_planar_holes(mesh: &TriMesh) -> TriMesh {
    let topology = analyze_topology(mesh);
    if topology.welded.tris.is_empty() {
        return mesh.clone();
    }

    let mut result = empty_like(mesh);
    result.edges.clone_from(&mesh.edges);
    result.positions = topology
        .welded
        .positions
        .iter()
        .map(|p| p.to_f32())
        .collect();
    for tri in &topology.welded.tris {
        result
            .indices
            .extend_from_slice(&[tri[0] as u32, tri[1] as u32, tri[2] as u32]);
    }

    for loop_vertices in &topology.loops {
        // Reversed loop: [v0, vn-1, vn-2, ..., v1].
        let mut reversed: Vec<usize> = Vec::with_capacity(loop_vertices.len());
        reversed.push(loop_vertices[0]);
        for i in (1..loop_vertices.len()).rev() {
            reversed.push(loop_vertices[i]);
        }
        for i in 1..reversed.len() - 1 {
            let tri = [reversed[0], reversed[i], reversed[i + 1]];
            if tri[0] != tri[1] && tri[1] != tri[2] && tri[0] != tri[2] {
                result.indices.extend_from_slice(&[
                    tri[0] as u32,
                    tri[1] as u32,
                    tri[2] as u32,
                ]);
            }
        }
    }

    refresh_normals(&mut result);
    result
}

// ---------------------------------------------------------------------
// 4. Taubin (volume-preserving Laplacian) smoothing
// ---------------------------------------------------------------------

/// Taubin smoothing: each iteration applies a Laplacian step of
/// `lambda` (shrinking pass-band) followed by a step of `mu`
/// (inflating stop-band, conventionally negative, e.g. `-0.53`), which
/// cancels the volume loss of plain Laplacian smoothing.  Neighbours
/// are the welded topological neighbourhood, so coincident corners of
/// flat-shaded soup move together.  Both factors are clamped to
/// `[-1, 1]`; non-finite factors are treated as `0`.  Isolated
/// vertices are left in place and zero iterations clone the mesh.
pub fn mesh_laplacian_taubin_smooth(
    mesh: &TriMesh,
    iterations: usize,
    lambda: f64,
    mu: f64,
) -> TriMesh {
    let mut result = mesh.clone();
    if iterations == 0 || result.indices.is_empty() {
        return result;
    }
    let sanitize = |value: f64| {
        if value.is_finite() {
            value.clamp(-1.0, 1.0)
        } else {
            0.0
        }
    };
    let lambda = sanitize(lambda);
    let mu = sanitize(mu);
    if lambda == 0.0 && mu == 0.0 {
        return result;
    }

    let welded = weld(mesh);
    if welded.tris.is_empty() {
        refresh_normals(&mut result);
        return result;
    }
    let mut neighbours: Vec<HashSet<usize>> = vec![HashSet::new(); welded.positions.len()];
    for tri in &welded.tris {
        for e in 0..3 {
            let (a, b) = (tri[e], tri[(e + 1) % 3]);
            neighbours[a].insert(b);
            neighbours[b].insert(a);
        }
    }

    let mut points = welded.positions.clone();
    for _ in 0..iterations {
        for factor in [lambda, mu] {
            if factor == 0.0 {
                continue;
            }
            let previous = points.clone();
            for (vertex, nbrs) in neighbours.iter().enumerate() {
                if nbrs.is_empty() {
                    continue;
                }
                let mut sum = Vec3::zero();
                for &n in nbrs {
                    sum = sum + previous[n];
                }
                let average = sum.scale(1.0 / nbrs.len() as f64);
                points[vertex] = previous[vertex] + (average - previous[vertex]).scale(factor);
            }
        }
    }

    for (original, &welded_id) in welded.remap.iter().enumerate() {
        result.positions[original] = points[welded_id].to_f32();
    }
    refresh_normals(&mut result);
    result
}

// ---------------------------------------------------------------------
// 5. Solid offset: outer shell + reversed inner shell + skirt
// ---------------------------------------------------------------------

/// Builds a printable solid from a surface by offsetting it along its
/// averaged vertex normals by `thickness`.
///
/// The result stitches three parts into one welded-index solid:
/// an *outer* shell (the surface offset by `+thickness` along the
/// averaged normals, original winding), an *inner* shell (the original
/// surface with reversed winding) and a *boundary skirt* closing every
/// naked edge between the corresponding outer and inner edges.  A flat
/// sheet therefore becomes a slab of the given thickness, and a closed
/// mesh becomes a hollow thin-walled solid whose enclosed volume is
/// the wall material.  A negative thickness offsets inward.  Zero,
/// non-finite thickness or a mesh without valid triangles returns a
/// clone of the input.
pub fn mesh_offset_solid(mesh: &TriMesh, thickness: f64) -> TriMesh {
    if !thickness.is_finite() || thickness == 0.0 {
        return mesh.clone();
    }
    let topology = analyze_topology(mesh);
    if topology.welded.tris.is_empty() {
        return mesh.clone();
    }
    let welded = &topology.welded;
    let normals = vertex_normals(welded);
    let count = welded.positions.len() as u32;

    let mut result = empty_like(mesh);
    // Outer shell vertices first, then the inner (original) vertices.
    for (point, normal) in welded.positions.iter().zip(&normals) {
        result
            .positions
            .push((*point + normal.scale(thickness)).to_f32());
    }
    for point in &welded.positions {
        result.positions.push(point.to_f32());
    }
    // Outer shell, original winding.
    for tri in &welded.tris {
        result
            .indices
            .extend_from_slice(&[tri[0] as u32, tri[1] as u32, tri[2] as u32]);
    }
    // Inner shell, reversed winding.
    for tri in &welded.tris {
        result.indices.extend_from_slice(&[
            tri[0] as u32 + count,
            tri[2] as u32 + count,
            tri[1] as u32 + count,
        ]);
    }
    // Boundary skirt: for a directed boundary edge u->v (original
    // winding) the quad (u_inner, v_inner, v_outer, u_outer) runs
    // opposite to both shells along the shared edges.
    for &(u, v) in &topology.boundary_edges {
        let (ui, vi) = (u as u32 + count, v as u32 + count);
        let (uo, vo) = (u as u32, v as u32);
        result.indices.extend_from_slice(&[ui, vi, vo]);
        result.indices.extend_from_slice(&[ui, vo, uo]);
    }

    refresh_normals(&mut result);
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::solid::make_box;
    use crate::solid::make_plane_surface;
    use crate::solid::make_sphere;

    fn rect(x: f64, y: f64, w: f64, h: f64) -> Vec<[f64; 2]> {
        vec![[x, y], [x + w, y], [x + w, y + h], [x, y + h]]
    }

    /// Closed cube, half-size 2, shared (welded) corners, outward winding.
    fn shared_cube(half: f64) -> TriMesh {
        let h = half;
        let corners = [
            [-h, -h, -h],
            [h, -h, -h],
            [h, h, -h],
            [-h, h, -h],
            [-h, -h, h],
            [h, -h, h],
            [h, h, h],
            [-h, h, h],
        ];
        let tris: [[u32; 3]; 12] = [
            [0, 2, 1],
            [0, 3, 2],
            [4, 5, 6],
            [4, 6, 7],
            [0, 1, 5],
            [0, 5, 4],
            [3, 7, 6],
            [3, 6, 2],
            [0, 4, 7],
            [0, 7, 3],
            [1, 2, 6],
            [1, 6, 5],
        ];
        let mut mesh = TriMesh::new("Cube");
        for c in corners {
            mesh.positions.push(c.map(|v| v as f32));
        }
        for tri in tris {
            mesh.indices.extend_from_slice(&tri);
        }
        mesh.compute_smooth_normals();
        mesh
    }

    #[test]
    fn nest_places_rectangles_and_exact_utilization() {
        let polys = vec![rect(0.0, 0.0, 5.0, 5.0), rect(0.0, 0.0, 5.0, 5.0)];
        let result = nest_2d_polygons_sheet(&polys, 10.0, 10.0, 0.0);
        assert_eq!(result.placed_count, 2);
        assert_eq!(result.parts.len(), 2);
        assert!(result.unplaced_indices.is_empty());
        assert!(result.is_complete());
        assert!((result.utilization - 0.5).abs() < 1e-12);
        assert!((result.utilization_ratio - 0.5).abs() < 1e-12);
        assert!((result.used_area - 50.0).abs() < 1e-12);
        assert!((result.waste_area - 50.0).abs() < 1e-12);
        assert_eq!(result.parts[0].offset, [0.0, 0.0]);
        assert_eq!(result.parts[1].offset, [5.0, 0.0]);
        assert!(!result.parts[0].rotated);
    }

    #[test]
    fn nest_applies_margin_to_every_part() {
        let polys = vec![rect(0.0, 0.0, 8.0, 8.0)];
        let result = nest_2d_polygons_sheet(&polys, 10.0, 10.0, 1.0);
        assert_eq!(result.placed_count, 1);
        let part = &result.parts[0];
        assert_eq!(part.offset, [1.0, 1.0]);
        assert!((result.utilization - 0.64).abs() < 1e-12);
        assert!((result.usable_utilization - 1.0).abs() < 1e-12);
    }

    #[test]
    fn nest_rotates_tall_part_ninety_degrees() {
        let polys = vec![rect(0.0, 0.0, 2.0, 9.0)];
        let result = nest_2d_polygons_sheet(&polys, 10.0, 10.0, 0.0);
        assert_eq!(result.placed_count, 1);
        let part = &result.parts[0];
        assert!(part.rotated);
        assert_eq!(part.rotation_degrees, 90.0);
        assert_eq!(part.width, 9.0);
        assert_eq!(part.height, 2.0);
        assert_eq!(part.original_width, 2.0);
        assert_eq!(part.original_height, 9.0);
        assert!((result.utilization - 0.18).abs() < 1e-12);
    }

    #[test]
    fn nest_leaves_oversized_part_unplaced() {
        let polys = vec![rect(0.0, 0.0, 4.0, 4.0), rect(0.0, 0.0, 20.0, 5.0)];
        let result = nest_2d_polygons_sheet(&polys, 10.0, 10.0, 0.0);
        assert_eq!(result.placed_count, 1);
        assert_eq!(result.unplaced_indices, vec![1]);
        assert_eq!(result.unplaced, vec![1]);
        assert!(!result.is_complete());
    }

    #[test]
    fn nest_empty_input_and_invalid_sheet() {
        let result = nest_2d_polygons_sheet(&[], 10.0, 10.0, 0.0);
        assert_eq!(result.placed_count, 0);
        assert_eq!(result.utilization, 0.0);
        assert!(result.is_complete());

        let polys = vec![rect(0.0, 0.0, 2.0, 2.0)];
        let result = nest_2d_polygons_sheet(&polys, 0.0, 10.0, 0.0);
        assert_eq!(result.placed_count, 0);
        assert_eq!(result.unplaced_indices, vec![0]);
        assert_eq!(result.utilization, 0.0);
    }

    #[test]
    fn nest_parts_stay_inside_sheet_without_overlap() {
        let polys = vec![
            rect(0.0, 0.0, 6.0, 3.0),
            rect(0.0, 0.0, 4.0, 4.0),
            rect(0.0, 0.0, 5.0, 2.0),
            rect(0.0, 0.0, 3.0, 5.0),
        ];
        let result = nest_2d_polygons_sheet(&polys, 12.0, 12.0, 0.5);
        assert_eq!(result.placed_count, 4);
        for part in &result.parts {
            assert!(part.x >= 0.5 && part.y >= 0.5);
            assert!(part.x + part.width <= 11.5 + 1e-9);
            assert!(part.y + part.height <= 11.5 + 1e-9);
            assert_eq!(part.polygon.len(), 4);
            assert_eq!(part.polygon, part.placed_polygon);
        }
        for i in 0..result.parts.len() {
            for j in i + 1..result.parts.len() {
                let (a, b) = (&result.parts[i], &result.parts[j]);
                let overlap_x = (a.x + a.width - b.x).min(b.x + b.width - a.x);
                let overlap_y = (a.y + a.height - b.y).min(b.y + b.height - a.y);
                assert!(
                    overlap_x <= 1e-9 || overlap_y <= 1e-9,
                    "parts {i} and {j} overlap"
                );
            }
        }
    }

    #[test]
    fn nest_triangle_uses_exact_polygon_area() {
        let polys = vec![vec![[0.0, 0.0], [4.0, 0.0], [0.0, 4.0]]];
        let result = nest_2d_polygons_sheet(&polys, 10.0, 10.0, 0.0);
        assert_eq!(result.placed_count, 1);
        assert!((result.parts[0].area - 8.0).abs() < 1e-12);
        assert!((result.utilization - 0.08).abs() < 1e-12);
        assert_eq!(result.parts[0].polygon[0], [0.0, 0.0]);
    }

    #[test]
    fn nest_degenerate_polygon_unplaced_and_closing_point_ok() {
        let collinear = vec![vec![[0.0, 0.0], [1.0, 0.0], [2.0, 0.0]]];
        let result = nest_2d_polygons_sheet(&collinear, 10.0, 10.0, 0.0);
        assert_eq!(result.placed_count, 0);
        assert_eq!(result.unplaced_indices, vec![0]);

        let mut closed = rect(0.0, 0.0, 3.0, 3.0);
        let first = closed[0];
        closed.push(first);
        let result = nest_2d_polygons_sheet(&[closed], 10.0, 10.0, 0.0);
        assert_eq!(result.placed_count, 1);
        assert!((result.parts[0].area - 9.0).abs() < 1e-12);
    }

    #[test]
    fn diagnostics_closed_box_is_watertight() {
        let mesh = make_box(2.0, 3.0, 4.0, Vec3::zero());
        let report = mesh_watertight_diagnostics(&mesh);
        assert!(report.is_watertight, "{report:?}");
        assert!(report.watertight);
        assert_eq!(report.boundary_edges, 0);
        assert_eq!(report.nonmanifold_edges, 0);
        assert_eq!(report.holes, 0);
        assert_eq!(report.euler_characteristic, 2);
        assert_eq!(report.connected_components, 1);
        assert!((report.volume - 24.0).abs() < 1e-4);
        assert!((report.signed_volume - 24.0).abs() < 1e-4);
        assert!((report.surface_area - 52.0).abs() < 1e-4);
        assert!(report.summary().contains("watertight=true"));
    }

    #[test]
    fn diagnostics_open_plane_reports_boundary_loop() {
        let mesh = make_plane_surface(4.0, 2.0, Vec3::zero());
        let report = mesh_watertight_diagnostics(&mesh);
        assert!(!report.is_watertight);
        assert_eq!(report.boundary_edges, 4);
        assert_eq!(report.boundary_edge_count, 4);
        assert_eq!(report.holes, 1);
        assert_eq!(report.boundary_loops, 1);
        assert_eq!(report.boundary_loop_lengths, vec![4]);
        assert_eq!(report.boundary_edge_list.len(), 4);
    }

    #[test]
    fn diagnostics_single_triangle_and_empty_mesh() {
        let mut mesh = TriMesh::new("Tri");
        mesh.add_triangle(Vec3::zero(), Vec3::unit_x(), Vec3::unit_y());
        let report = mesh_watertight_diagnostics(&mesh);
        assert!(!report.is_watertight);
        assert_eq!(report.boundary_edges, 3);
        assert_eq!(report.holes, 1);
        assert_eq!(report.boundary_loop_lengths, vec![3]);

        let empty = TriMesh::new("Empty");
        let report = mesh_watertight_diagnostics(&empty);
        assert!(!report.is_watertight);
        assert_eq!(report.vertex_count, 0);
        assert_eq!(report.triangle_count, 0);
        assert_eq!(report.boundary_edges, 0);
        assert_eq!(report.volume, 0.0);
    }

    #[test]
    fn diagnostics_nonmanifold_edge_detected() {
        let mut mesh = TriMesh::new("NM");
        mesh.add_vertex(Vec3::zero());
        mesh.add_vertex(Vec3::unit_x());
        mesh.add_vertex(Vec3::unit_y());
        mesh.add_vertex(Vec3::unit_z());
        mesh.add_vertex(Vec3::new(0.0, -1.0, 0.0));
        mesh.add_triangle_indices(0, 1, 2);
        mesh.add_triangle_indices(1, 0, 3);
        mesh.add_triangle_indices(0, 1, 4);
        let report = mesh_watertight_diagnostics(&mesh);
        assert!(!report.is_watertight);
        assert_eq!(report.nonmanifold_edges, 1);
        assert_eq!(report.nonmanifold_edge_count, 1);
    }

    #[test]
    fn diagnostics_degenerate_triangles_and_unused_vertices() {
        let mut mesh = shared_cube(2.0);
        mesh.add_vertex(Vec3::new(10.0, 0.0, 0.0));
        let a = mesh.add_vertex(Vec3::new(20.0, 0.0, 0.0));
        let b = mesh.add_vertex(Vec3::new(21.0, 0.0, 0.0));
        let c = mesh.add_vertex(Vec3::new(22.0, 0.0, 0.0));
        mesh.add_triangle_indices(a, b, c);
        let report = mesh_watertight_diagnostics(&mesh);
        assert_eq!(report.degenerate_triangles, 1);
        assert!(!report.is_watertight);
        assert_eq!(report.unused_vertices, 1);
        assert_eq!(report.isolated_vertices, 1);
        assert_eq!(report.connected_components, 2);
    }

    #[test]
    fn close_holes_open_box_becomes_watertight() {
        let mut open = shared_cube(2.0);
        // Drop the two top triangles (indices 2..6 of the index list).
        open.indices.drain(6..12);
        assert_eq!(open.triangle_count(), 10);
        let before = mesh_watertight_diagnostics(&open);
        assert!(!before.is_watertight);
        assert_eq!(before.holes, 1);
        assert_eq!(before.boundary_loop_lengths, vec![4]);

        let closed = mesh_close_planar_holes(&open);
        assert_eq!(closed.triangle_count(), 12);
        let after = mesh_watertight_diagnostics(&closed);
        assert!(after.is_watertight, "{after:?}");
        assert_eq!(after.boundary_edges, 0);
        assert!((after.volume - 64.0).abs() < 1e-4);
        assert!((after.signed_volume - 64.0).abs() < 1e-4);
        assert_eq!(closed.normals.len(), closed.positions.len());
    }

    #[test]
    fn close_holes_single_missing_triangle_of_square() {
        let mut mesh = TriMesh::new("Square");
        mesh.add_vertex(Vec3::zero());
        mesh.add_vertex(Vec3::new(2.0, 0.0, 0.0));
        mesh.add_vertex(Vec3::new(2.0, 2.0, 0.0));
        mesh.add_vertex(Vec3::new(0.0, 2.0, 0.0));
        mesh.add_triangle_indices(0, 1, 2);
        let closed = mesh_close_planar_holes(&mesh);
        assert_eq!(closed.triangle_count(), 2);
        let report = mesh_watertight_diagnostics(&closed);
        assert!(report.is_watertight, "{report:?}");
        assert_eq!(report.boundary_edges, 0);
    }

    #[test]
    fn close_holes_already_closed_mesh_unchanged_geometry() {
        let cube = shared_cube(2.0);
        let closed = mesh_close_planar_holes(&cube);
        assert_eq!(closed.triangle_count(), cube.triangle_count());
        let (vol, area) = mesh_volume_and_area(&closed);
        assert!((vol - 64.0).abs() < 1e-4);
        assert!((area - 96.0).abs() < 1e-3);
        assert_eq!(closed.name, cube.name);
    }

    #[test]
    fn taubin_zero_iterations_is_identity() {
        let mesh = shared_cube(2.0);
        let smoothed = mesh_laplacian_taubin_smooth(&mesh, 0, 0.5, -0.53);
        assert_eq!(smoothed.positions, mesh.positions);
        assert_eq!(smoothed.indices, mesh.indices);
    }

    #[test]
    fn taubin_smooths_a_spike() {
        let mut mesh = TriMesh::new("Pyramid");
        mesh.add_vertex(Vec3::new(-1.0, -1.0, 0.0));
        mesh.add_vertex(Vec3::new(1.0, -1.0, 0.0));
        mesh.add_vertex(Vec3::new(1.0, 1.0, 0.0));
        mesh.add_vertex(Vec3::new(-1.0, 1.0, 0.0));
        mesh.add_vertex(Vec3::new(0.0, 0.0, 2.0));
        for tri in [[0, 1, 4], [1, 2, 4], [2, 3, 4], [3, 0, 4], [0, 2, 1], [0, 3, 2]] {
            mesh.indices.extend_from_slice(&tri);
        }
        let smoothed = mesh_laplacian_taubin_smooth(&mesh, 1, 0.5, -0.53);
        let apex = Vec3::from_f32(smoothed.positions[4]);
        assert!(apex.z < 1.9, "apex should sink toward base plane: {apex:?}");
        assert!(apex.z > 0.0);
        assert_eq!(smoothed.triangle_count(), mesh.triangle_count());
    }

    #[test]
    fn taubin_preserves_noisy_sphere_volume() {
        let smooth = make_sphere(2.0, 16, 8, Vec3::zero());
        let (ideal, _) = mesh_volume_and_area(&smooth);
        let mut noisy = smooth.clone();
        for (i, raw) in noisy.positions.iter_mut().enumerate() {
            let point = Vec3::from_f32(*raw);
            let jitter = 1.0 + 0.08 * ((i as f64) * 12.9898).sin();
            *raw = point.scale(jitter).to_f32();
        }
        let (noisy_volume, _) = mesh_volume_and_area(&noisy);
        let restored = mesh_laplacian_taubin_smooth(&noisy, 10, 0.5, -0.53);
        let (restored_volume, _) = mesh_volume_and_area(&restored);
        assert!(
            (restored_volume - ideal).abs() < (noisy_volume - ideal).abs(),
            "taubin volume {restored_volume} should be closer to {ideal} than {noisy_volume}"
        );
        assert!(
            restored.positions.iter().all(|p| {
                let v = Vec3::from_f32(*p);
                v.x.is_finite() && v.y.is_finite() && v.z.is_finite()
            })
        );
    }

    #[test]
    fn taubin_nonfinite_factors_produce_no_nan() {
        let mesh = shared_cube(2.0);
        let smoothed = mesh_laplacian_taubin_smooth(&mesh, 3, f64::NAN, f64::INFINITY);
        assert_eq!(smoothed.positions, mesh.positions);
        assert!(smoothed
            .positions
            .iter()
            .all(|p| p.iter().all(|v| v.is_finite())));
    }

    #[test]
    fn offset_plane_becomes_watertight_slab() {
        let sheet = make_plane_surface(10.0, 10.0, Vec3::zero());
        let solid = mesh_offset_solid(&sheet, 0.5);
        let report = mesh_watertight_diagnostics(&solid);
        assert!(report.is_watertight, "{report:?}");
        assert!((report.volume - 50.0).abs() < 1e-3, "volume {}", report.volume);
        assert_eq!(solid.triangle_count(), 12);
        let zs: Vec<f32> = solid.positions.iter().map(|p| p[2]).collect();
        let min_z = zs.iter().copied().fold(f32::INFINITY, f32::min);
        let max_z = zs.iter().copied().fold(f32::NEG_INFINITY, f32::max);
        assert!((min_z - 0.0).abs() < 1e-6);
        assert!((max_z - 0.5).abs() < 1e-6);
    }

    #[test]
    fn offset_closed_box_is_two_shell_watertight_solid() {
        let cube = shared_cube(2.0);
        let solid = mesh_offset_solid(&cube, 0.5);
        assert_eq!(solid.triangle_count(), 24);
        assert_eq!(solid.vertex_count(), 16);
        let report = mesh_watertight_diagnostics(&solid);
        assert!(report.is_watertight, "{report:?}");
        // Material volume = outer volume - inner (original, 64) volume.
        assert!(
            report.volume > 20.0 && report.volume < 45.0,
            "expanded shell volume {}",
            report.volume
        );
        assert!((report.signed_volume - report.volume).abs() < 1e-3);
    }

    #[test]
    fn offset_zero_and_negative_thickness() {
        let sheet = make_plane_surface(10.0, 10.0, Vec3::zero());
        let cloned = mesh_offset_solid(&sheet, 0.0);
        assert_eq!(cloned.positions, sheet.positions);
        assert_eq!(cloned.indices, sheet.indices);

        let solid = mesh_offset_solid(&sheet, -0.5);
        let report = mesh_watertight_diagnostics(&solid);
        assert!(report.is_watertight, "{report:?}");
        assert!((report.volume - 50.0).abs() < 1e-3);
    }

    #[test]
    fn offset_soup_box_stays_connected() {
        // make_box is flat-shaded soup with duplicated corners: the
        // welded offset must still produce a watertight solid whose
        // outer shell is larger than the original.
        let cube = make_box(2.0, 2.0, 2.0, Vec3::zero());
        let solid = mesh_offset_solid(&cube, 0.25);
        let report = mesh_watertight_diagnostics(&solid);
        assert!(report.is_watertight, "{report:?}");
        // Wall material between the offset outer shell (~12) and the
        // original 2x2x2 box (8).
        assert!(
            report.volume > 2.0 && report.volume < 8.0,
            "volume {}",
            report.volume
        );
        assert_eq!(solid.normals.len(), solid.positions.len());
    }
}
