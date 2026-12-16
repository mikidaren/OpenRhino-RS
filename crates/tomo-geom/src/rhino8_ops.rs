//! Rhino 8 features (Wave R8-1A): `ShrinkWrap`, clipping
//! sections/drawings (`ClippingSections` / `ClippingDrawings`) and
//! `AutoCPlane`.
//!
//! * [`shrink_wrap_meshes`] builds a true 3D signed-distance field
//!   (unsigned distance to the input triangles, signed by the
//!   generalized winding number for closed inputs) on a voxel grid
//!   whose spacing is `target_edge_len`, then extracts the
//!   `offset` isosurface with surface nets: one vertex per sign-
//!   crossing cell (at the average of its edge crossings) joined
//!   into quads around every crossing grid edge. The result is a
//!   watertight, closed, outward-oriented manifold mesh, finished
//!   with Taubin smoothing (`smooth_iters` iterations). Open inputs
//!   have no interior, so they are wrapped with the unsigned
//!   distance field at
//!   `max(offset, 0.75 * target_edge_len)`, which still yields a
//!   closed wrapper enclosing the sheet.
//! * [`extract_clipping_drawing`] cuts the meshes with a
//!   [`ClippingSectionPlane`]: exact triangle/plane intersection
//!   curves lying in the section plane, hatch fill lines inside the
//!   closed cut loops (plane-local 2D coordinates, skipped when
//!   `show_fill` is false) and a background [`Make2DResult`] of the
//!   crease/silhouette/wireframe edges behind the plane within
//!   `depth` (the viewer sits on the `+normal` side looking along
//!   `-normal`; a negative `depth` keeps the slab on the `+normal`
//!   side instead), projected onto the plane axes.
//! * [`export_clipping_drawing_svg`] renders that drawing with a
//!   heavy cut-line stroke, medium hatch lines and thin background
//!   elevation lines. Cut curves live in 3D on the section plane,
//!   so they are mapped to 2D by dropping the axis of least spread
//!   (the section normal direction for planar cuts); hatch and
//!   background coordinates are already plane-local 2D.
//! * [`auto_cplane_from_face`] returns the construction plane of
//!   one mesh triangle: origin at the triangle centroid, normal
//!   along its face normal, in the canonical
//!   [`Plane::from_origin_normal`] frame.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::curve::Curve;
use crate::drafting_r6::{
    generate_hatch_lines, section_meshes, silhouette_edges, HatchPattern, HatchRegion,
    Make2DResult, ProjectedSegment2D,
};
use crate::math::{Plane, Vec3};
use crate::mesh::TriMesh;
use crate::GeomError;

const EPS: f64 = 1e-9;

/// Upper bound on voxel-grid nodes for [`shrink_wrap_meshes`]; the
/// effective cell size grows past `target_edge_len` only when the
/// requested resolution would exceed this budget.
const MAX_GRID_NODES: usize = 1_500_000;

// ---------------------------------------------------------------------
// ShrinkWrap
// ---------------------------------------------------------------------

fn closest_point_on_segment(p: Vec3, a: Vec3, b: Vec3) -> Vec3 {
    let ab = b - a;
    let denom = ab.dot(ab);
    if denom <= EPS * EPS {
        return a;
    }
    let t = ((p - a).dot(ab) / denom).clamp(0.0, 1.0);
    a.lerp(b, t)
}

/// Closest point on a triangle (Ericson's barycentric region test),
/// with a segment fallback for degenerate triangles.
fn closest_point_on_triangle(p: Vec3, tri: &[Vec3; 3]) -> Vec3 {
    let [a, b, c] = *tri;
    let ab = b - a;
    let ac = c - a;
    if ab.cross(ac).length() <= EPS {
        let mut best = closest_point_on_segment(p, a, b);
        let mut best_d = p.distance(best);
        for cand in [closest_point_on_segment(p, b, c), closest_point_on_segment(p, c, a)] {
            let d = p.distance(cand);
            if d < best_d {
                best = cand;
                best_d = d;
            }
        }
        return best;
    }
    let ap = p - a;
    let d1 = ab.dot(ap);
    let d2 = ac.dot(ap);
    if d1 <= 0.0 && d2 <= 0.0 {
        return a;
    }
    let bp = p - b;
    let d3 = ab.dot(bp);
    let d4 = ac.dot(bp);
    if d3 >= 0.0 && d4 <= d3 {
        return b;
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        let v = if d1 - d3 != 0.0 { d1 / (d1 - d3) } else { 0.0 };
        return a.lerp(b, v);
    }
    let cp = p - c;
    let d5 = ab.dot(cp);
    let d6 = ac.dot(cp);
    if d6 >= 0.0 && d5 <= d6 {
        return c;
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        let w = if d2 - d6 != 0.0 { d2 / (d2 - d6) } else { 0.0 };
        return a.lerp(c, w);
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        let denom = (d4 - d3) + (d5 - d6);
        let w = if denom != 0.0 { (d4 - d3) / denom } else { 0.0 };
        return b.lerp(c, w);
    }
    let denom = va + vb + vc;
    if denom.abs() <= EPS {
        return closest_point_on_segment(p, a, b);
    }
    let v = vb / denom;
    let w = vc / denom;
    a + ab.scale(v) + ac.scale(w)
}

/// Interior classification of every voxel node for a closed input
/// mesh, by parity of `+Z` ray crossings.
///
/// Every triangle is rasterized over the `(x, y)` grid columns of its
/// projected bounding box: when the perturbed column sample lies
/// inside the projected triangle, the exact barycentric height is
/// appended to that column as a crossing.  A crossing at height `z`
/// toggles the parity of every node above it, so a per-column
/// difference array plus one prefix scan yields the whole solid
/// classification in `O(columns + crossings)`.
fn interior_parity(
    tris: &[[Vec3; 3]],
    origin: Vec3,
    cell: f64,
    nx: usize,
    ny: usize,
    nz: usize,
) -> Vec<bool> {
    let stride = nz + 1;
    let mut crossings = vec![0u32; nx * ny * stride];
    // Incommensurate offsets so rays never hit a shared edge or
    // vertex exactly (equal offsets would sit on 45-degree face
    // diagonals, double-counting both triangles); parity is constant
    // between crossings so the shifted sample classifies the same
    // column.
    const SAMPLE_EPS_X: f64 = 1e-7;
    const SAMPLE_EPS_Y: f64 = 3.141_592_653_589_793e-7;
    for tri in tris {
        let gx = [
            (tri[0].x - origin.x) / cell,
            (tri[1].x - origin.x) / cell,
            (tri[2].x - origin.x) / cell,
        ];
        let gy = [
            (tri[0].y - origin.y) / cell,
            (tri[1].y - origin.y) / cell,
            (tri[2].y - origin.y) / cell,
        ];
        let gz = [
            (tri[0].z - origin.z) / cell,
            (tri[1].z - origin.z) / cell,
            (tri[2].z - origin.z) / cell,
        ];
        let min_x = gx.iter().cloned().fold(f64::INFINITY, f64::min);
        let max_x = gx.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
        let min_y = gy.iter().cloned().fold(f64::INFINITY, f64::min);
        let max_y = gy.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
        if !(min_x.is_finite() && max_x.is_finite() && min_y.is_finite() && max_y.is_finite()) {
            continue;
        }
        let i0 = min_x.floor().max(0.0) as usize;
        let i1 = (max_x.ceil().max(0.0) as usize).min(nx - 1);
        let j0 = min_y.floor().max(0.0) as usize;
        let j1 = (max_y.ceil().max(0.0) as usize).min(ny - 1);
        if i0 > i1 || j0 > j1 {
            continue;
        }
        let (x0, y0) = (gx[0], gy[0]);
        let (x1, y1) = (gx[1], gy[1]);
        let (x2, y2) = (gx[2], gy[2]);
        let denom = (y1 - y2) * (x0 - x2) + (x2 - x1) * (y0 - y2);
        if denom.abs() < 1e-30 {
            continue;
        }
        for j in j0..=j1 {
            let py = j as f64 + SAMPLE_EPS_Y;
            for i in i0..=i1 {
                let px = i as f64 + SAMPLE_EPS_X;
                let l0 = ((y1 - y2) * (px - x2) + (x2 - x1) * (py - y2)) / denom;
                let l1 = ((y2 - y0) * (px - x2) + (x0 - x2) * (py - y2)) / denom;
                let l2 = 1.0 - l0 - l1;
                if l0 < 0.0 || l1 < 0.0 || l2 < 0.0 {
                    continue;
                }
                let z = l0 * gz[0] + l1 * gz[1] + l2 * gz[2];
                if !z.is_finite() {
                    continue;
                }
                let first_above = if z <= 0.0 {
                    0
                } else {
                    ((z.floor() as usize) + 1).min(nz)
                };
                crossings[(j * nx + i) * stride + first_above] += 1;
            }
        }
    }
    let mut inside = vec![false; nx * ny * nz];
    for col in 0..(nx * ny) {
        let mut count = 0u32;
        for k in 0..nz {
            count += crossings[col * stride + k];
            inside[k * nx * ny + col] = count % 2 == 1;
        }
    }
    inside
}

/// True when every welded (quantized-position) undirected triangle
/// edge is shared by exactly two triangles.
fn is_welded_closed(tris: &[[Vec3; 3]], diag: f64) -> bool {
    if tris.len() < 4 {
        return false;
    }
    let tol = (diag * 1e-6).clamp(1e-9, 1e-3);
    let key_of = |p: Vec3| {
        (
            (p.x / tol).round() as i64,
            (p.y / tol).round() as i64,
            (p.z / tol).round() as i64,
        )
    };
    let mut ids: HashMap<(i64, i64, i64), u32> = HashMap::new();
    let id_of = |p: Vec3, ids: &mut HashMap<(i64, i64, i64), u32>| {
        let key = key_of(p);
        let next = ids.len() as u32;
        *ids.entry(key).or_insert(next)
    };
    let mut edge_counts: HashMap<(u32, u32), usize> = HashMap::new();
    for tri in tris {
        let v = [
            id_of(tri[0], &mut ids),
            id_of(tri[1], &mut ids),
            id_of(tri[2], &mut ids),
        ];
        if v[0] == v[1] || v[1] == v[2] || v[2] == v[0] {
            continue;
        }
        for &(a, b) in &[(v[0], v[1]), (v[1], v[2]), (v[2], v[0])] {
            let key = if a < b { (a, b) } else { (b, a) };
            *edge_counts.entry(key).or_insert(0) += 1;
        }
    }
    !edge_counts.is_empty() && edge_counts.values().all(|&count| count == 2)
}

fn collect_triangles(meshes: &[TriMesh]) -> Vec<[Vec3; 3]> {
    let mut tris = Vec::new();
    for mesh in meshes {
        for tri in mesh.indices.chunks_exact(3) {
            let (ia, ib, ic) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
            if ia >= mesh.positions.len() || ib >= mesh.positions.len() || ic >= mesh.positions.len()
            {
                continue;
            }
            let tri = [
                Vec3::from_f32(mesh.positions[ia]),
                Vec3::from_f32(mesh.positions[ib]),
                Vec3::from_f32(mesh.positions[ic]),
            ];
            if tri.iter().any(|p| !(p.x.is_finite() && p.y.is_finite() && p.z.is_finite())) {
                continue;
            }
            tris.push(tri);
        }
    }
    tris
}

fn signed_volume_of(positions: &[Vec3], indices: &[u32]) -> f64 {
    let mut volume = 0.0;
    for tri in indices.chunks_exact(3) {
        let (ia, ib, ic) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
        if ia >= positions.len() || ib >= positions.len() || ic >= positions.len() {
            continue;
        }
        volume += positions[ia].dot(positions[ib].cross(positions[ic])) / 6.0;
    }
    volume
}

/// Taubin smoothing: a `lambda` shrink pass followed by a `mu`
/// (negative) inflate pass per iteration, which removes the
/// volume loss and corner pulling of plain Laplacian smoothing.
fn taubin_smooth(positions: &mut [Vec3], indices: &[u32], iters: usize) {
    if iters == 0 || positions.is_empty() {
        return;
    }
    let mut neighbor_sets: Vec<HashSet<u32>> = vec![HashSet::new(); positions.len()];
    for tri in indices.chunks_exact(3) {
        let idx = [tri[0], tri[1], tri[2]];
        for i in 0..3 {
            let (a, b) = (idx[i] as usize, idx[(i + 1) % 3] as usize);
            if a < positions.len() && b < positions.len() && a != b {
                neighbor_sets[a].insert(idx[(i + 1) % 3]);
                neighbor_sets[b].insert(idx[i]);
            }
        }
    }
    let neighbors: Vec<Vec<u32>> = neighbor_sets
        .into_iter()
        .map(|set| set.into_iter().collect())
        .collect();
    for _ in 0..iters {
        for factor in [0.5f64, -0.53f64] {
            let old = positions.to_vec();
            for (i, p) in positions.iter_mut().enumerate() {
                let nbrs = &neighbors[i];
                if nbrs.is_empty() {
                    continue;
                }
                let mut avg = Vec3::zero();
                for &n in nbrs {
                    avg = avg + old[n as usize];
                }
                avg = avg.scale(1.0 / nbrs.len() as f64);
                *p = old[i] + (avg - old[i]).scale(factor);
            }
        }
    }
}

/// Rhino 8 `ShrinkWrap`: wraps `meshes` in a single watertight
/// closed manifold mesh approximating the input shapes offset by
/// `offset` (positive grows outward, negative shrinks), with
/// surface-nets vertices roughly `target_edge_len` apart, smoothed
/// by `smooth_iters` Taubin iterations.
///
/// Implementation: a signed-distance voxel grid (spacing
/// `target_edge_len`; unsigned triangle distance signed by the
/// generalized winding number for welded-closed inputs, unsigned
/// distance at `max(offset, 0.75 * target_edge_len)` for open
/// inputs) plus surface-nets isosurface extraction of the `offset`
/// level set. Errors on empty/degenerate input, a non-positive or
/// non-finite `target_edge_len`, a non-finite `offset`, or an
/// offset so negative that nothing of the shape remains.
pub fn shrink_wrap_meshes(
    meshes: &[TriMesh],
    target_edge_len: f64,
    offset: f64,
    smooth_iters: usize,
) -> Result<TriMesh, GeomError> {
    if !target_edge_len.is_finite() || target_edge_len <= 0.0 {
        return Err(GeomError::InvalidGeometry(format!(
            "shrink_wrap_meshes: target_edge_len must be positive and finite, got {target_edge_len}"
        )));
    }
    if !offset.is_finite() {
        return Err(GeomError::InvalidGeometry(format!(
            "shrink_wrap_meshes: offset must be finite, got {offset}"
        )));
    }
    let tris = collect_triangles(meshes);
    if tris.is_empty() {
        return Err(GeomError::InvalidGeometry(
            "shrink_wrap_meshes: input meshes contain no valid triangles".to_string(),
        ));
    }

    let mut min = Vec3::new(f64::INFINITY, f64::INFINITY, f64::INFINITY);
    let mut max = Vec3::new(f64::NEG_INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    for tri in &tris {
        for p in tri {
            min = Vec3::new(min.x.min(p.x), min.y.min(p.y), min.z.min(p.z));
            max = Vec3::new(max.x.max(p.x), max.y.max(p.y), max.z.max(p.z));
        }
    }
    let size = max - min;
    let diag = size.length();
    let closed = is_welded_closed(&tris, diag);

    // Grid resolution: cell = target_edge_len unless the node
    // budget forces a coarser grid.
    let mut cell = target_edge_len;
    let (mut nx, mut ny, mut nz, mut pad, mut iso);
    loop {
        iso = if closed {
            offset
        } else {
            offset.max(0.75 * cell)
        };
        pad = iso.abs() + 2.5 * cell;
        nx = (((size.x + 2.0 * pad) / cell).ceil() as usize).max(3) + 1;
        ny = (((size.y + 2.0 * pad) / cell).ceil() as usize).max(3) + 1;
        nz = (((size.z + 2.0 * pad) / cell).ceil() as usize).max(3) + 1;
        if nx.saturating_mul(ny).saturating_mul(nz) <= MAX_GRID_NODES {
            break;
        }
        cell *= 1.3;
    }
    let origin = min - Vec3::new(pad, pad, pad);
    let node_pos = |i: usize, j: usize, k: usize| {
        Vec3::new(
            origin.x + i as f64 * cell,
            origin.y + j as f64 * cell,
            origin.z + k as f64 * cell,
        )
    };
    let node_index = |i: usize, j: usize, k: usize| (k * ny + j) * nx + i;

    // Narrow-band radius: the isosurface sits at `|offset|` from the
    // input, a cell interpolates across `sqrt(3) * cell`, and the
    // parity classification needs one more cell of margin.
    let band = (offset.abs() + 2.5 * cell).max(3.0 * cell);

    // 3D narrow-band triangle rasterizer: each triangle writes its
    // exact point distance only into the voxels of its inflated AABB,
    // so the cost is O(triangles * band volume) instead of
    // O(nodes * triangles).
    let mut dist = vec![f64::INFINITY; nx * ny * nz];
    for tri in &tris {
        let mut tmin = tri[0];
        let mut tmax = tri[0];
        for p in &tri[1..] {
            tmin = Vec3::new(tmin.x.min(p.x), tmin.y.min(p.y), tmin.z.min(p.z));
            tmax = Vec3::new(tmax.x.max(p.x), tmax.y.max(p.y), tmax.z.max(p.z));
        }
        let lo = tmin - Vec3::new(band, band, band);
        let hi = tmax + Vec3::new(band, band, band);
        let i0 = ((lo.x - origin.x) / cell).floor().clamp(0.0, (nx - 1) as f64) as usize;
        let i1 = ((hi.x - origin.x) / cell).ceil().clamp(0.0, (nx - 1) as f64) as usize;
        let j0 = ((lo.y - origin.y) / cell).floor().clamp(0.0, (ny - 1) as f64) as usize;
        let j1 = ((hi.y - origin.y) / cell).ceil().clamp(0.0, (ny - 1) as f64) as usize;
        let k0 = ((lo.z - origin.z) / cell).floor().clamp(0.0, (nz - 1) as f64) as usize;
        let k1 = ((hi.z - origin.z) / cell).ceil().clamp(0.0, (nz - 1) as f64) as usize;
        for k in k0..=k1 {
            for j in j0..=j1 {
                for i in i0..=i1 {
                    let p = node_pos(i, j, k);
                    let d = p.distance(closest_point_on_triangle(p, tri));
                    let slot = &mut dist[node_index(i, j, k)];
                    if d < *slot {
                        *slot = d;
                    }
                }
            }
        }
    }

    // Interior classification: parity of +Z ray crossings for closed
    // inputs (orientation independent), unused for open sheets.
    let inside = if closed {
        interior_parity(&tris, origin, cell, nx, ny, nz)
    } else {
        Vec::new()
    };

    // Signed-distance field: exact inside the narrow band, clamped to
    // the band outside it.  The clamp is safe because every node
    // adjacent to a far node is farther from the surface than
    // `|offset|`, so it never creates a spurious isosurface crossing.
    let mut sdf = vec![0.0f64; nx * ny * nz];
    for k in 0..nz {
        for j in 0..ny {
            for i in 0..nx {
                let idx = node_index(i, j, k);
                let d = dist[idx];
                if d < 1e-12 {
                    sdf[idx] = 0.0;
                } else if closed && inside[idx] {
                    sdf[idx] = -d.min(band);
                } else {
                    sdf[idx] = d.min(band);
                }
            }
        }
    }

    // Surface nets: one vertex per crossing cell.
    let (ncx, ncy, ncz) = (nx - 1, ny - 1, nz - 1);
    let cell_index = |cx: usize, cy: usize, cz: usize| (cz * ncy + cy) * ncx + cx;
    const CORNERS: [(usize, usize, usize); 8] = [
        (0, 0, 0),
        (1, 0, 0),
        (0, 1, 0),
        (1, 1, 0),
        (0, 0, 1),
        (1, 0, 1),
        (0, 1, 1),
        (1, 1, 1),
    ];
    const CELL_EDGES: [(usize, usize); 12] = [
        (0, 1),
        (2, 3),
        (4, 5),
        (6, 7), // x edges
        (0, 2),
        (1, 3),
        (4, 6),
        (5, 7), // y edges
        (0, 4),
        (1, 5),
        (2, 6),
        (3, 7), // z edges
    ];
    let mut cell_vertices: Vec<Option<u32>> = vec![None; ncx * ncy * ncz];
    let mut positions: Vec<Vec3> = Vec::new();
    for cz in 0..ncz {
        for cy in 0..ncy {
            for cx in 0..ncx {
                let mut sum = Vec3::zero();
                let mut count = 0usize;
                for &(ca, cb) in &CELL_EDGES {
                    let (dxa, dya, dza) = CORNERS[ca];
                    let (dxb, dyb, dzb) = CORNERS[cb];
                    let pa = node_pos(cx + dxa, cy + dya, cz + dza);
                    let pb = node_pos(cx + dxb, cy + dyb, cz + dzb);
                    let va = sdf[node_index(cx + dxa, cy + dya, cz + dza)];
                    let vb = sdf[node_index(cx + dxb, cy + dyb, cz + dzb)];
                    if (va < iso) == (vb < iso) || va == vb {
                        continue;
                    }
                    let t = ((iso - va) / (vb - va)).clamp(0.0, 1.0);
                    sum = sum + pa.lerp(pb, t);
                    count += 1;
                }
                if count > 0 {
                    cell_vertices[cell_index(cx, cy, cz)] =
                        Some(positions.len() as u32);
                    positions.push(sum.scale(1.0 / count as f64));
                }
            }
        }
    }
    if positions.is_empty() {
        return Err(GeomError::InvalidGeometry(
            "shrink_wrap_meshes: no isosurface at the requested offset \
             (a large negative offset erodes the wrap to nothing)"
                .to_string(),
        ));
    }

    // Surface nets connectivity: the vertices of the four cells
    // around each crossing grid edge form a quad (cyclically
    // ordered so its normal follows the inside->outside direction).
    let mut indices: Vec<u32> = Vec::new();
    let push_quad = |quad: [u32; 4], flip: bool, indices: &mut Vec<u32>| {
        if flip {
            indices.extend_from_slice(&[quad[0], quad[3], quad[2]]);
            indices.extend_from_slice(&[quad[0], quad[2], quad[1]]);
        } else {
            indices.extend_from_slice(&[quad[0], quad[1], quad[2]]);
            indices.extend_from_slice(&[quad[0], quad[2], quad[3]]);
        }
    };
    let quad_at = |cell_vertices: &[Option<u32>],
                   cells: [(i64, i64, i64); 4]|
     -> Option<[u32; 4]> {
        let mut quad = [0u32; 4];
        for (slot, &(cx, cy, cz)) in cells.iter().enumerate() {
            if cx < 0 || cy < 0 || cz < 0 || cx as usize >= ncx || cy as usize >= ncy || cz as usize >= ncz {
                return None;
            }
            quad[slot] = cell_vertices[cell_index(cx as usize, cy as usize, cz as usize)]?;
        }
        Some(quad)
    };

    // X edges (axis +X, in-plane axes Y then Z).
    for k in 0..nz {
        for j in 0..ny {
            for i in 0..nx - 1 {
                let va = sdf[node_index(i, j, k)];
                let vb = sdf[node_index(i + 1, j, k)];
                let (ina, inb) = (va < iso, vb < iso);
                if ina == inb {
                    continue;
                }
                let (i64i, i64j, i64k) = (i as i64, j as i64, k as i64);
                let cells = [
                    (i64i, i64j, i64k),
                    (i64i, i64j - 1, i64k),
                    (i64i, i64j - 1, i64k - 1),
                    (i64i, i64j, i64k - 1),
                ];
                if let Some(quad) = quad_at(&cell_vertices, cells) {
                    push_quad(quad, !ina, &mut indices);
                }
            }
        }
    }
    // Y edges (axis +Y, in-plane axes Z then X).
    for k in 0..nz {
        for j in 0..ny - 1 {
            for i in 0..nx {
                let va = sdf[node_index(i, j, k)];
                let vb = sdf[node_index(i, j + 1, k)];
                let (ina, inb) = (va < iso, vb < iso);
                if ina == inb {
                    continue;
                }
                let (i64i, i64j, i64k) = (i as i64, j as i64, k as i64);
                let cells = [
                    (i64i, i64j, i64k),
                    (i64i, i64j, i64k - 1),
                    (i64i - 1, i64j, i64k - 1),
                    (i64i - 1, i64j, i64k),
                ];
                if let Some(quad) = quad_at(&cell_vertices, cells) {
                    push_quad(quad, !ina, &mut indices);
                }
            }
        }
    }
    // Z edges (axis +Z, in-plane axes X then Y).
    for k in 0..nz - 1 {
        for j in 0..ny {
            for i in 0..nx {
                let va = sdf[node_index(i, j, k)];
                let vb = sdf[node_index(i, j, k + 1)];
                let (ina, inb) = (va < iso, vb < iso);
                if ina == inb {
                    continue;
                }
                let (i64i, i64j, i64k) = (i as i64, j as i64, k as i64);
                let cells = [
                    (i64i, i64j, i64k),
                    (i64i - 1, i64j, i64k),
                    (i64i - 1, i64j - 1, i64k),
                    (i64i, i64j - 1, i64k),
                ];
                if let Some(quad) = quad_at(&cell_vertices, cells) {
                    push_quad(quad, !ina, &mut indices);
                }
            }
        }
    }
    if indices.is_empty() {
        return Err(GeomError::InvalidGeometry(
            "shrink_wrap_meshes: surface-nets extraction produced no triangles".to_string(),
        ));
    }

    // Guarantee outward orientation regardless of any local
    // winding mistake above.
    if signed_volume_of(&positions, &indices) < 0.0 {
        for tri in indices.chunks_exact_mut(3) {
            tri.swap(1, 2);
        }
    }

    taubin_smooth(&mut positions, &indices, smooth_iters);

    let mut out = TriMesh::new("ShrinkWrap");
    for p in &positions {
        out.add_vertex(*p);
    }
    out.indices = indices;
    out.compute_smooth_normals();
    Ok(out)
}

// ---------------------------------------------------------------------
// Clipping sections / drawings
// ---------------------------------------------------------------------

/// A Rhino 8 clipping section plane: `plane` cuts the model,
/// geometry behind it within `depth` (on the `-normal` side)
/// appears as background in the drawing, and the cut area is
/// filled with `hatch_pattern` when `show_fill` is set.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ClippingSectionPlane {
    pub id: String,
    pub name: String,
    pub plane: Plane,
    pub depth: f64,
    pub hatch_pattern: HatchPattern,
    pub show_fill: bool,
}

/// A 2D clipping drawing extracted from a [`ClippingSectionPlane`]:
/// the 3D cut curves lying in the section plane, plane-local 2D
/// hatch segments, and the background Make2D projection.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ClippingDrawing2D {
    pub section_name: String,
    pub cut_curves: Vec<Curve>,
    pub hatch_segments: Vec<([f64; 2], [f64; 2])>,
    pub background_make2d: Make2DResult,
}

/// Orthonormal right-handed frame `(x_axis, y_axis, normal)` for a
/// section plane, re-derived from its normal and X axis so slightly
/// skewed input frames still project consistently.
fn section_frame(plane: &Plane) -> (Vec3, Vec3, Vec3) {
    let mut n = plane.normal.normalize();
    if n == Vec3::zero() {
        n = Vec3::unit_z();
    }
    let any_perp = |dir: Vec3| {
        let helper = if dir.z.abs() < 0.9 {
            Vec3::unit_z()
        } else {
            Vec3::unit_x()
        };
        helper.cross(dir).normalize()
    };
    let mut x = plane.x_axis.normalize();
    if x == Vec3::zero() {
        x = any_perp(n);
    }
    x = (x - n.scale(x.dot(n))).normalize();
    if x == Vec3::zero() {
        x = any_perp(n);
    }
    let y = n.cross(x);
    (x, y, n)
}

fn plane_local_2d(plane: &Plane, frame: (Vec3, Vec3, Vec3), p: Vec3) -> [f64; 2] {
    let rel = p - plane.origin;
    [rel.dot(frame.0), rel.dot(frame.1)]
}

fn hatch_from_cut_curves(
    cut_curves: &[Curve],
    plane: &Plane,
    pattern: HatchPattern,
) -> Vec<([f64; 2], [f64; 2])> {
    let frame = section_frame(plane);
    let mut rings: Vec<Vec<[f64; 2]>> = Vec::new();
    for curve in cut_curves {
        if !curve.closed || curve.points.len() < 3 {
            continue;
        }
        let mut ring: Vec<[f64; 2]> = Vec::new();
        for &p in &curve.points {
            let q = plane_local_2d(plane, frame, p);
            let duplicate = match ring.last() {
                Some(&last) => (last[0] - q[0]).powi(2) + (last[1] - q[1]).powi(2) <= EPS * EPS,
                None => false,
            };
            if !duplicate {
                ring.push(q);
            }
        }
        if ring.len() >= 3 {
            if let (Some(&first), Some(&last)) = (ring.first(), ring.last()) {
                if (first[0] - last[0]).powi(2) + (first[1] - last[1]).powi(2) <= EPS * EPS {
                    ring.pop();
                }
            }
        }
        if ring.len() >= 3 {
            rings.push(ring);
        }
    }
    if rings.is_empty() {
        return Vec::new();
    }
    // The hatch generator intersections are even-odd across outer
    // plus hole rings, so disjoint cut loops and nested holes are
    // both filled correctly by passing every additional loop as a
    // "hole" ring.
    let mut ring_iter = rings.into_iter();
    let outer = ring_iter.next().unwrap_or_default();
    let region = HatchRegion {
        outer,
        holes: ring_iter.collect(),
        pattern,
        base_point: [0.0, 0.0],
        scale: 1.0,
    };
    generate_hatch_lines(&region)
}

fn quantize_key(p: Vec3) -> (i64, i64, i64) {
    const TOL: f64 = 1e-4;
    (
        (p.x / TOL).round() as i64,
        (p.y / TOL).round() as i64,
        (p.z / TOL).round() as i64,
    )
}

fn background_projection(
    meshes: &[TriMesh],
    section: &ClippingSectionPlane,
) -> Make2DResult {
    let empty = Make2DResult {
        segments: Vec::new(),
        bounds_min: [0.0, 0.0],
        bounds_max: [0.0, 0.0],
    };
    let depth = section.depth;
    if !depth.is_finite() || depth == 0.0 {
        return empty;
    }
    let plane = &section.plane;
    let frame = section_frame(plane);
    let n = frame.2;
    // Slab kept behind the plane: signed distances between
    // `-depth` and `0` (or mirrored for a negative depth).
    let (lo, hi) = if depth > 0.0 {
        (-depth, 0.0)
    } else {
        (0.0, -depth)
    };
    let signed = |p: Vec3| (p - plane.origin).dot(n);

    let mut candidates: Vec<(Vec3, Vec3)> = silhouette_edges(meshes, n);
    for mesh in meshes {
        for pair in mesh.edges.chunks_exact(2) {
            candidates.push((
                Vec3::from_f32(pair[0]),
                Vec3::from_f32(pair[1]),
            ));
        }
    }

    let mut seen: HashSet<((i64, i64, i64), (i64, i64, i64))> = HashSet::new();
    let mut segments: Vec<ProjectedSegment2D> = Vec::new();
    for (a, b) in candidates {
        let (ka, kb) = (quantize_key(a), quantize_key(b));
        let key = if ka <= kb { (ka, kb) } else { (kb, ka) };
        if !seen.insert(key) {
            continue;
        }
        // Clip the segment to the slab in signed-distance space.
        let (sa, sb) = (signed(a), signed(b));
        let mut t0 = 0.0f64;
        let mut t1 = 1.0f64;
        let ds = sb - sa;
        if ds.abs() <= EPS {
            if sa < lo - EPS || sa > hi + EPS {
                continue;
            }
        } else {
            let ta = (lo - sa) / ds;
            let tb = (hi - sa) / ds;
            t0 = t0.max(ta.min(tb));
            t1 = t1.min(ta.max(tb));
            if t1 < t0 {
                continue;
            }
        }
        let pa = a.lerp(b, t0.clamp(0.0, 1.0));
        let pb = a.lerp(b, t1.clamp(0.0, 1.0));
        let start = plane_local_2d(plane, frame, pa);
        let end = plane_local_2d(plane, frame, pb);
        let dx = end[0] - start[0];
        let dy = end[1] - start[1];
        if dx * dx + dy * dy <= EPS * EPS {
            continue; // edge along the view direction: a point
        }
        segments.push(ProjectedSegment2D {
            start,
            end,
            hidden: false,
            layer: "ClippingBackground".to_string(),
            view_name: section.name.clone(),
        });
    }

    let (bounds_min, bounds_max) = if segments.is_empty() {
        ([0.0, 0.0], [0.0, 0.0])
    } else {
        let mut min = [f64::INFINITY, f64::INFINITY];
        let mut max = [f64::NEG_INFINITY, f64::NEG_INFINITY];
        for segment in &segments {
            for point in [segment.start, segment.end] {
                min[0] = min[0].min(point[0]);
                min[1] = min[1].min(point[1]);
                max[0] = max[0].max(point[0]);
                max[1] = max[1].max(point[1]);
            }
        }
        (min, max)
    };
    Make2DResult {
        segments,
        bounds_min,
        bounds_max,
    }
}

/// Extracts a clipping drawing: exact cut curves where `meshes`
/// cross `section.plane`, hatch fill inside the closed cut loops
/// (empty when `section.show_fill` is false), and the background
/// elevation lines behind the plane within `section.depth`.
pub fn extract_clipping_drawing(
    meshes: &[TriMesh],
    section: &ClippingSectionPlane,
) -> ClippingDrawing2D {
    let cut_curves = section_meshes(meshes, &section.plane);
    let hatch_segments = if section.show_fill {
        hatch_from_cut_curves(&cut_curves, &section.plane, section.hatch_pattern)
    } else {
        Vec::new()
    };
    let background_make2d = background_projection(meshes, section);
    ClippingDrawing2D {
        section_name: if section.name.is_empty() {
            section.id.clone()
        } else {
            section.name.clone()
        },
        cut_curves,
        hatch_segments,
        background_make2d,
    }
}

fn fmt_num(value: f64) -> String {
    if !value.is_finite() {
        return "0".to_string();
    }
    let text = format!("{value:.6}");
    let trimmed = text.trim_end_matches('0').trim_end_matches('.');
    if trimmed.is_empty() || trimmed == "-0" {
        "0".to_string()
    } else {
        trimmed.to_string()
    }
}

fn escape_xml(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
    out
}

/// Maps 3D cut-curve points to drawing 2D by dropping the axis of
/// least spread (the section normal for planar cuts, Z for curves
/// already embedded as `(u, v, 0)`).
fn cut_curves_2d(cut_curves: &[Curve]) -> Vec<Vec<[f64; 2]>> {
    let mut min = Vec3::new(f64::INFINITY, f64::INFINITY, f64::INFINITY);
    let mut max = Vec3::new(f64::NEG_INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    let mut any = false;
    for curve in cut_curves {
        for p in &curve.points {
            any = true;
            min = Vec3::new(min.x.min(p.x), min.y.min(p.y), min.z.min(p.z));
            max = Vec3::new(max.x.max(p.x), max.y.max(p.y), max.z.max(p.z));
        }
    }
    // 0 = drop X (use y,z), 1 = drop Y (use x,z), 2 = drop Z (use x,y)
    let drop = if !any {
        2
    } else {
        let spreads = [max.x - min.x, max.y - min.y, max.z - min.z];
        let mut best = 2usize;
        if spreads[0] <= spreads[best] && spreads[0] < spreads[1] {
            best = 0;
        } else if spreads[1] < spreads[best] {
            best = 1;
        }
        best
    };
    cut_curves
        .iter()
        .map(|curve| {
            curve
                .points
                .iter()
                .map(|p| match drop {
                    0 => [p.y, p.z],
                    1 => [p.x, p.z],
                    _ => [p.x, p.y],
                })
                .collect()
        })
        .collect()
}

/// Exports a clipping drawing as a standalone SVG sized
/// `width_mm` x `height_mm` (falling back to the drawing bounds,
/// then 100mm, per axis): background elevation lines thin
/// (`ClippingBackground`, stroke-width 0.25), hatch fill medium
/// (`ClippingHatch`, stroke-width 0.5) and cut lines heavy
/// (`ClippingCut`, stroke-width 2.5). Hidden background segments
/// are dashed.
pub fn export_clipping_drawing_svg(
    drawing: &ClippingDrawing2D,
    width_mm: f64,
    height_mm: f64,
) -> String {
    let cut_2d = cut_curves_2d(&drawing.cut_curves);

    let mut min = [f64::INFINITY, f64::INFINITY];
    let mut max = [f64::NEG_INFINITY, f64::NEG_INFINITY];
    let mut include = |point: [f64; 2]| {
        if point[0].is_finite() && point[1].is_finite() {
            min[0] = min[0].min(point[0]);
            min[1] = min[1].min(point[1]);
            max[0] = max[0].max(point[0]);
            max[1] = max[1].max(point[1]);
        }
    };
    for polyline in &cut_2d {
        for point in polyline {
            include(*point);
        }
    }
    for &(a, b) in &drawing.hatch_segments {
        include(a);
        include(b);
    }
    for segment in &drawing.background_make2d.segments {
        include(segment.start);
        include(segment.end);
    }
    let has_bounds = min[0].is_finite() && min[1].is_finite();
    let (bounds_min, bounds_max) = if has_bounds {
        (min, max)
    } else {
        ([0.0, 0.0], [1.0, 1.0])
    };
    let bounds_width = (bounds_max[0] - bounds_min[0]).max(0.0);
    let bounds_height = (bounds_max[1] - bounds_min[1]).max(0.0);
    let width = if width_mm.is_finite() && width_mm > 0.0 {
        width_mm
    } else if has_bounds && bounds_width > 0.0 {
        bounds_width
    } else {
        100.0
    };
    let height = if height_mm.is_finite() && height_mm > 0.0 {
        height_mm
    } else if has_bounds && bounds_height > 0.0 {
        bounds_height
    } else {
        100.0
    };
    let view_width = if bounds_width > 0.0 { bounds_width } else { 1.0 };
    let view_height = if bounds_height > 0.0 { bounds_height } else { 1.0 };

    let mut svg = String::new();
    svg.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    svg.push_str(&format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{}mm\" height=\"{}mm\" viewBox=\"{} {} {} {}\">\n",
        fmt_num(width),
        fmt_num(height),
        fmt_num(bounds_min[0]),
        fmt_num(bounds_min[1]),
        fmt_num(view_width),
        fmt_num(view_height)
    ));
    svg.push_str(&format!(
        "<title>{}</title>\n",
        escape_xml(&drawing.section_name)
    ));

    svg.push_str("<g id=\"ClippingBackground\" stroke=\"#808080\" stroke-width=\"0.25\" fill=\"none\">\n");
    for segment in &drawing.background_make2d.segments {
        let dash = if segment.hidden {
            " stroke-dasharray=\"4 3\""
        } else {
            ""
        };
        svg.push_str(&format!(
            "<line x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\" stroke=\"#808080\" stroke-width=\"0.25\"{dash}/>\n",
            fmt_num(segment.start[0]),
            fmt_num(segment.start[1]),
            fmt_num(segment.end[0]),
            fmt_num(segment.end[1])
        ));
    }
    svg.push_str("</g>\n");

    svg.push_str("<g id=\"ClippingHatch\" stroke=\"black\" stroke-width=\"0.5\" fill=\"none\">\n");
    for &(a, b) in &drawing.hatch_segments {
        svg.push_str(&format!(
            "<line x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\" stroke=\"black\" stroke-width=\"0.5\"/>\n",
            fmt_num(a[0]),
            fmt_num(a[1]),
            fmt_num(b[0]),
            fmt_num(b[1])
        ));
    }
    svg.push_str("</g>\n");

    svg.push_str("<g id=\"ClippingCut\" stroke=\"black\" stroke-width=\"2.5\" fill=\"none\" stroke-linejoin=\"round\">\n");
    for (curve, polyline) in drawing.cut_curves.iter().zip(cut_2d.iter()) {
        if polyline.len() < 2 {
            continue;
        }
        let mut points: Vec<String> = polyline
            .iter()
            .map(|p| format!("{},{}", fmt_num(p[0]), fmt_num(p[1])))
            .collect();
        if curve.closed {
            if let Some(first) = polyline.first() {
                points.push(format!("{},{}", fmt_num(first[0]), fmt_num(first[1])));
            }
        }
        svg.push_str(&format!(
            "<polyline points=\"{}\" stroke=\"black\" stroke-width=\"2.5\" fill=\"none\"/>\n",
            points.join(" ")
        ));
    }
    svg.push_str("</g>\n");
    svg.push_str("</svg>\n");
    svg
}

// ---------------------------------------------------------------------
// AutoCPlane
// ---------------------------------------------------------------------

/// Rhino `AutoCPlane` from one mesh face: the construction plane
/// of triangle `tri_index` (0-based), with origin at the triangle
/// centroid and normal along the (normalized) face normal
/// `(b - a) x (c - a)`, in the canonical
/// [`Plane::from_origin_normal`] frame. Errors when the triangle
/// index is out of range, references missing vertices, or the
/// triangle is degenerate (zero area).
pub fn auto_cplane_from_face(mesh: &TriMesh, tri_index: usize) -> Result<Plane, GeomError> {
    let start = tri_index
        .checked_mul(3)
        .ok_or_else(|| GeomError::InvalidGeometry("auto_cplane_from_face: index overflow".to_string()))?;
    if start + 2 >= mesh.indices.len() || mesh.indices.len() < 3 {
        return Err(GeomError::InvalidGeometry(format!(
            "auto_cplane_from_face: triangle index {tri_index} out of range \
             (mesh has {} triangles)",
            mesh.triangle_count()
        )));
    }
    let (ia, ib, ic) = (
        mesh.indices[start] as usize,
        mesh.indices[start + 1] as usize,
        mesh.indices[start + 2] as usize,
    );
    if ia >= mesh.positions.len() || ib >= mesh.positions.len() || ic >= mesh.positions.len() {
        return Err(GeomError::InvalidGeometry(format!(
            "auto_cplane_from_face: triangle {tri_index} references a missing vertex"
        )));
    }
    let a = Vec3::from_f32(mesh.positions[ia]);
    let b = Vec3::from_f32(mesh.positions[ib]);
    let c = Vec3::from_f32(mesh.positions[ic]);
    let raw = (b - a).cross(c - a);
    let len = raw.length();
    if !len.is_finite() || len <= 1e-12 {
        return Err(GeomError::InvalidGeometry(format!(
            "auto_cplane_from_face: triangle {tri_index} is degenerate (zero area)"
        )));
    }
    let normal = raw.scale(1.0 / len);
    let centroid = (a + b + c).scale(1.0 / 3.0);
    Ok(Plane::from_origin_normal(centroid, normal))
}

// ---------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::curve::CurveKind;
    use crate::drafting_r6::ProjectedSegment2D;
    use crate::{make_box, make_plane_surface, make_sphere};

    fn approx(a: f64, b: f64, tol: f64) {
        assert!((a - b).abs() <= tol, "expected {a} ~= {b} (tol {tol})");
    }

    fn vec_approx(actual: Vec3, expected: Vec3, tol: f64) {
        approx(actual.x, expected.x, tol);
        approx(actual.y, expected.y, tol);
        approx(actual.z, expected.z, tol);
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

    /// Watertight closed manifold: every undirected edge shared by
    /// exactly two triangles, once in each direction.
    fn assert_watertight(mesh: &TriMesh) {
        assert!(mesh.triangle_count() > 0, "no triangles");
        let mut undirected: HashMap<(u32, u32), usize> = HashMap::new();
        let mut directed: HashMap<(u32, u32), usize> = HashMap::new();
        for tri in mesh.indices.chunks_exact(3) {
            for i in 0..3 {
                let (a, b) = (tri[i], tri[(i + 1) % 3]);
                let key = if a < b { (a, b) } else { (b, a) };
                *undirected.entry(key).or_insert(0) += 1;
                *directed.entry((a, b)).or_insert(0) += 1;
            }
        }
        for (&key, &count) in &undirected {
            assert_eq!(count, 2, "edge {key:?} shared by {count} triangles");
            assert_eq!(directed[&(key.0, key.1)], 1, "directed edge {key:?}");
            assert_eq!(directed[&(key.1, key.0)], 1, "directed edge {key:?}");
        }
    }

    fn assert_unit_normals(mesh: &TriMesh) {
        assert_eq!(mesh.normals.len(), mesh.positions.len());
        for n in &mesh.normals {
            let len = Vec3::from_f32(*n).length();
            assert!((len - 1.0).abs() < 1e-5, "normal length {len}");
        }
    }

    fn xy_section(depth: f64, pattern: HatchPattern, show_fill: bool) -> ClippingSectionPlane {
        ClippingSectionPlane {
            id: "sec-1".to_string(),
            name: "Section A".to_string(),
            plane: Plane::xy(),
            depth,
            hatch_pattern: pattern,
            show_fill,
        }
    }

    #[test]
    fn interior_parity_matches_box_interior() {
        let input = make_box(2.0, 2.0, 2.0, Vec3::zero());
        let tris = collect_triangles(&[input]);
        let cell = 0.5;
        let pad = 1.5;
        let origin = Vec3::new(-1.0 - pad, -1.0 - pad, -1.0 - pad);
        let n = (((2.0 + 2.0 * pad) / cell).ceil() as usize).max(3) + 1;
        let inside = interior_parity(&tris, origin, cell, n, n, n);
        for k in 0..n {
            for j in 0..n {
                for i in 0..n {
                    let p = Vec3::new(
                        origin.x + i as f64 * cell,
                        origin.y + j as f64 * cell,
                        origin.z + k as f64 * cell,
                    );
                    let analytic = p.x > -1.0 + 1e-9
                        && p.x < 1.0 - 1e-9
                        && p.y > -1.0 + 1e-9
                        && p.y < 1.0 - 1e-9
                        && p.z > -1.0 + 1e-9
                        && p.z < 1.0 - 1e-9;
                    let got = inside[(k * n + j) * n + i];
                    let d = tris
                        .iter()
                        .map(|t| p.distance(closest_point_on_triangle(p, t)))
                        .fold(f64::INFINITY, f64::min);
                    if d > 1e-9 && analytic != got {
                        panic!("mismatch at {i},{j},{k} p={p:?} d={d} analytic={analytic} got={got}");
                    }
                }
            }
        }
    }

    #[test]
    fn shrink_wrap_box_is_watertight_and_expanded_by_offset() {
        let input = make_box(2.0, 2.0, 2.0, Vec3::zero());
        let wrapped = shrink_wrap_meshes(&[input], 0.5, 0.2, 2).unwrap();
        assert_eq!(wrapped.name, "ShrinkWrap");
        assert_watertight(&wrapped);
        assert_unit_normals(&wrapped);
        let vol = signed_volume(&wrapped);
        assert!(vol > 8.0 && vol < 14.0, "volume {vol}");
        let bbox = wrapped.bounding_box();
        assert!(bbox.min.x < -1.05 && bbox.min.x > -1.7, "min.x {}", bbox.min.x);
        assert!(bbox.max.x > 1.05 && bbox.max.x < 1.7, "max.x {}", bbox.max.x);
        assert!(bbox.min.z < -1.05 && bbox.max.z > 1.05);
    }

    #[test]
    fn shrink_wrap_zero_offset_box_approximates_original_volume() {
        let input = make_box(2.0, 2.0, 2.0, Vec3::zero());
        let wrapped = shrink_wrap_meshes(&[input], 0.5, 0.0, 0).unwrap();
        assert_watertight(&wrapped);
        let vol = signed_volume(&wrapped);
        assert!(vol > 5.0 && vol < 9.0, "volume {vol}");
        // Average edge length stays near the requested resolution.
        let mut total = 0.0;
        let mut count = 0usize;
        let mut seen: HashSet<(u32, u32)> = HashSet::new();
        for tri in wrapped.indices.chunks_exact(3) {
            for i in 0..3 {
                let (a, b) = (tri[i], tri[(i + 1) % 3]);
                let key = if a < b { (a, b) } else { (b, a) };
                if seen.insert(key) {
                    total += Vec3::from_f32(wrapped.positions[a as usize])
                        .distance(Vec3::from_f32(wrapped.positions[b as usize]));
                    count += 1;
                }
            }
        }
        let mean = total / count as f64;
        assert!(mean > 0.2 && mean < 1.0, "mean edge {mean}");
    }

    #[test]
    fn shrink_wrap_sphere_approximates_volume() {
        let input = make_sphere(1.5, 16, 8, Vec3::zero());
        let wrapped = shrink_wrap_meshes(&[input], 0.75, 0.0, 2).unwrap();
        assert_watertight(&wrapped);
        assert_unit_normals(&wrapped);
        let vol = signed_volume(&wrapped);
        let exact = 4.0 / 3.0 * std::f64::consts::PI * 1.5f64.powi(3);
        assert!(
            vol > exact * 0.65 && vol < exact * 1.3,
            "volume {vol} vs exact {exact}"
        );
    }

    #[test]
    fn shrink_wrap_two_disjoint_boxes() {
        let a = make_box(2.0, 2.0, 2.0, Vec3::new(-3.0, 0.0, 0.0));
        let b = make_box(2.0, 2.0, 2.0, Vec3::new(3.0, 0.0, 0.0));
        let wrapped = shrink_wrap_meshes(&[a, b], 0.5, 0.0, 1).unwrap();
        assert_watertight(&wrapped);
        let vol = signed_volume(&wrapped);
        assert!(vol > 10.0 && vol < 18.0, "volume {vol}");
    }

    #[test]
    fn shrink_wrap_negative_offset_shrinks() {
        let input = make_box(2.0, 2.0, 2.0, Vec3::zero());
        let wrapped = shrink_wrap_meshes(&[input], 0.5, -0.3, 0).unwrap();
        assert_watertight(&wrapped);
        let vol = signed_volume(&wrapped);
        assert!(vol > 1.0 && vol < 5.5, "volume {vol}");
        let bbox = wrapped.bounding_box();
        assert!(bbox.max.x < 1.0 && bbox.min.x > -1.0, "bbox {bbox:?}");
    }

    #[test]
    fn shrink_wrap_open_sheet_still_wraps_watertight() {
        let sheet = make_plane_surface(2.0, 2.0, Vec3::zero());
        let wrapped = shrink_wrap_meshes(&[sheet], 0.5, 0.0, 1).unwrap();
        assert_watertight(&wrapped);
        assert!(signed_volume(&wrapped) > 0.5);
        let bbox = wrapped.bounding_box();
        assert!(bbox.min.z < -0.1 && bbox.max.z > 0.1, "bbox {bbox:?}");
        assert!(bbox.min.x < -0.9 && bbox.max.x > 0.9, "bbox {bbox:?}");
    }

    #[test]
    fn shrink_wrap_smoothing_preserves_manifold_and_volume() {
        let input = make_box(2.0, 2.0, 2.0, Vec3::zero());
        let raw = shrink_wrap_meshes(&[input.clone()], 0.5, 0.0, 0).unwrap();
        let smoothed = shrink_wrap_meshes(&[input], 0.5, 0.0, 10).unwrap();
        assert_watertight(&smoothed);
        assert_eq!(raw.vertex_count(), smoothed.vertex_count());
        let (v0, v1) = (signed_volume(&raw), signed_volume(&smoothed));
        assert!(v0 > 0.0 && (v1 / v0 - 1.0).abs() < 0.35, "volumes {v0} -> {v1}");
    }

    #[test]
    fn shrink_wrap_errors() {
        let input = make_box(2.0, 2.0, 2.0, Vec3::zero());
        assert!(shrink_wrap_meshes(&[], 0.5, 0.0, 0).is_err());
        assert!(shrink_wrap_meshes(&[TriMesh::new("Empty")], 0.5, 0.0, 0).is_err());
        assert!(shrink_wrap_meshes(&[input.clone()], 0.0, 0.0, 0).is_err());
        assert!(shrink_wrap_meshes(&[input.clone()], -1.0, 0.0, 0).is_err());
        assert!(shrink_wrap_meshes(&[input.clone()], f64::NAN, 0.0, 0).is_err());
        assert!(shrink_wrap_meshes(&[input.clone()], 0.5, f64::INFINITY, 0).is_err());
        // Offset erodes the whole 2-unit box away.
        assert!(shrink_wrap_meshes(&[input], 0.5, -5.0, 0).is_err());
    }

    #[test]
    fn auto_cplane_from_face_xy_triangle() {
        let mut mesh = TriMesh::new("Tri");
        mesh.add_triangle(
            Vec3::new(0.0, 0.0, 5.0),
            Vec3::new(2.0, 0.0, 5.0),
            Vec3::new(0.0, 3.0, 5.0),
        );
        let plane = auto_cplane_from_face(&mesh, 0).unwrap();
        vec_approx(plane.origin, Vec3::new(2.0 / 3.0, 1.0, 5.0), 1e-9);
        vec_approx(plane.normal, Vec3::unit_z(), 1e-9);
        approx(plane.x_axis.dot(plane.y_axis), 0.0, 1e-9);
        approx(plane.x_axis.dot(plane.normal), 0.0, 1e-9);
        approx(plane.y_axis.dot(plane.normal), 0.0, 1e-9);
        vec_approx(plane.x_axis.cross(plane.y_axis), plane.normal, 1e-9);
        vec_approx(plane.point_at(0.0, 0.0), plane.origin, 1e-12);
        assert_eq!(plane, Plane::from_origin_normal(plane.origin, Vec3::unit_z()));
    }

    #[test]
    fn auto_cplane_from_face_xz_triangle_and_errors() {
        let mut mesh = TriMesh::new("Tri");
        mesh.add_triangle(
            Vec3::zero(),
            Vec3::unit_x(),
            Vec3::new(0.0, 0.0, 2.0),
        );
        // X cross Z = -Y.
        let plane = auto_cplane_from_face(&mesh, 0).unwrap();
        vec_approx(plane.normal, Vec3::new(0.0, -1.0, 0.0), 1e-9);
        vec_approx(
            plane.origin,
            Vec3::new(1.0 / 3.0, 0.0, 2.0 / 3.0),
            1e-9,
        );

        assert!(auto_cplane_from_face(&mesh, 1).is_err());
        assert!(auto_cplane_from_face(&TriMesh::new("Empty"), 0).is_err());

        let mut degenerate = TriMesh::new("Deg");
        degenerate.add_triangle(
            Vec3::zero(),
            Vec3::unit_x(),
            Vec3::new(2.0, 0.0, 0.0),
        );
        let err = auto_cplane_from_face(&degenerate, 0).unwrap_err();
        assert!(err.to_string().contains("degenerate"), "{err}");
    }

    #[test]
    fn clipping_xy_box_cut_hatch_and_background() {
        let meshes = vec![make_box(2.0, 3.0, 4.0, Vec3::zero())];
        let section = xy_section(
            5.0,
            HatchPattern::Parallel {
                spacing: 0.5,
                angle_deg: 0.0,
            },
            true,
        );
        let drawing = extract_clipping_drawing(&meshes, &section);
        assert_eq!(drawing.section_name, "Section A");

        assert_eq!(drawing.cut_curves.len(), 1);
        let cut = &drawing.cut_curves[0];
        assert!(cut.closed);
        approx(cut.length(), 10.0, 1e-6);
        for p in &cut.points {
            approx(p.z, 0.0, 1e-9);
            assert!(p.x.abs() <= 1.0 + 1e-9 && p.y.abs() <= 1.5 + 1e-9, "{p:?}");
        }

        assert!(!drawing.hatch_segments.is_empty());
        for &(a, b) in &drawing.hatch_segments {
            approx(a[1], b[1], 1e-9); // 0-degree hatch is horizontal
            for q in [a, b] {
                assert!(q[0].abs() <= 1.0 + 1e-6, "{q:?}");
                assert!(q[1].abs() <= 1.5 + 1e-6, "{q:?}");
            }
        }

        assert!(!drawing.background_make2d.segments.is_empty());
        approx(drawing.background_make2d.bounds_min[0], -1.0, 1e-6);
        approx(drawing.background_make2d.bounds_min[1], -1.5, 1e-6);
        approx(drawing.background_make2d.bounds_max[0], 1.0, 1e-6);
        approx(drawing.background_make2d.bounds_max[1], 1.5, 1e-6);
    }

    #[test]
    fn clipping_show_fill_false_and_missed_plane() {
        let meshes = vec![make_box(2.0, 3.0, 4.0, Vec3::zero())];
        let section = xy_section(5.0, HatchPattern::Ansi31, false);
        let drawing = extract_clipping_drawing(&meshes, &section);
        assert_eq!(drawing.cut_curves.len(), 1);
        assert!(drawing.hatch_segments.is_empty());

        let far = ClippingSectionPlane {
            plane: Plane::from_origin_normal(Vec3::new(0.0, 0.0, 100.0), Vec3::unit_z()),
            ..xy_section(5.0, HatchPattern::Ansi31, true)
        };
        let missed = extract_clipping_drawing(&meshes, &far);
        assert!(missed.cut_curves.is_empty());
        assert!(missed.hatch_segments.is_empty());
        assert!(missed.background_make2d.segments.is_empty());
        assert_eq!(missed.background_make2d.bounds_min, [0.0, 0.0]);
        assert_eq!(missed.background_make2d.bounds_max, [0.0, 0.0]);
    }

    #[test]
    fn clipping_xz_section_uses_plane_axes() {
        let meshes = vec![make_box(2.0, 3.0, 4.0, Vec3::zero())];
        let section = ClippingSectionPlane {
            id: "sec-xz".to_string(),
            name: "XZ".to_string(),
            plane: Plane::xz(),
            depth: 5.0,
            hatch_pattern: HatchPattern::Parallel {
                spacing: 0.75,
                angle_deg: 90.0,
            },
            show_fill: true,
        };
        let drawing = extract_clipping_drawing(&meshes, &section);
        assert_eq!(drawing.cut_curves.len(), 1);
        let cut = &drawing.cut_curves[0];
        assert!(cut.closed);
        approx(cut.length(), 12.0, 1e-6);
        for p in &cut.points {
            approx(p.y, 0.0, 1e-9);
            assert!(p.x.abs() <= 1.0 + 1e-9 && p.z.abs() <= 2.0 + 1e-9, "{p:?}");
        }
        assert!(!drawing.hatch_segments.is_empty());
        for &(a, b) in &drawing.hatch_segments {
            // Plane-local (u = x, v = z); 90-degree hatch is vertical.
            approx(a[0], b[0], 1e-9);
            for q in [a, b] {
                assert!(q[0].abs() <= 1.0 + 1e-6, "{q:?}");
                assert!(q[1].abs() <= 2.0 + 1e-6, "{q:?}");
            }
        }
        assert!(!drawing.background_make2d.segments.is_empty());
    }

    #[test]
    fn clipping_solid_pattern_hatch_is_the_cut_boundary() {
        let meshes = vec![make_box(2.0, 3.0, 4.0, Vec3::zero())];
        let section = xy_section(5.0, HatchPattern::Solid, true);
        let drawing = extract_clipping_drawing(&meshes, &section);
        // Simplified rectangular cut loop: four boundary segments.
        assert_eq!(drawing.hatch_segments.len(), 4);
    }

    #[test]
    fn clipping_depth_limits_background_slab() {
        let meshes = vec![make_box(2.0, 2.0, 2.0, Vec3::zero())];
        let shallow = xy_section(0.5, HatchPattern::Ansi31, true);
        let shallow_drawing = extract_clipping_drawing(&meshes, &shallow);
        assert_eq!(shallow_drawing.cut_curves.len(), 1);
        // Bottom face at z = -1 lies beyond the 0.5-deep slab and
        // the side edges project to points from above.
        assert!(shallow_drawing.background_make2d.segments.is_empty());

        let deep = xy_section(2.0, HatchPattern::Ansi31, true);
        let deep_drawing = extract_clipping_drawing(&meshes, &deep);
        assert!(!deep_drawing.background_make2d.segments.is_empty());
    }

    #[test]
    fn clipping_svg_has_heavy_cut_hatch_and_thin_background() {
        let meshes = vec![make_box(2.0, 3.0, 4.0, Vec3::zero())];
        let section = xy_section(
            5.0,
            HatchPattern::Parallel {
                spacing: 0.5,
                angle_deg: 45.0,
            },
            true,
        );
        let drawing = extract_clipping_drawing(&meshes, &section);
        let svg = export_clipping_drawing_svg(&drawing, 200.0, 100.0);
        assert!(svg.starts_with("<?xml"));
        assert!(svg.contains("width=\"200mm\""), "{svg}");
        assert!(svg.contains("height=\"100mm\""), "{svg}");
        assert!(svg.contains("viewBox=\"-1 -1.5 2 3\""), "{svg}");
        assert!(svg.contains("<title>Section A</title>"), "{svg}");
        assert!(svg.contains("id=\"ClippingCut\""), "{svg}");
        assert!(svg.contains("id=\"ClippingHatch\""), "{svg}");
        assert!(svg.contains("id=\"ClippingBackground\""), "{svg}");
        assert!(svg.contains("stroke-width=\"2.5\""), "{svg}");
        assert!(svg.contains("stroke-width=\"0.5\""), "{svg}");
        assert!(svg.contains("stroke-width=\"0.25\""), "{svg}");
        assert!(svg.contains("<polyline"), "{svg}");
        assert!(svg.contains("<line"), "{svg}");
    }

    #[test]
    fn clipping_svg_empty_drawing_and_fallback_size() {
        let drawing = ClippingDrawing2D {
            section_name: "Empty & <Section>".to_string(),
            cut_curves: Vec::new(),
            hatch_segments: Vec::new(),
            background_make2d: Make2DResult {
                segments: Vec::new(),
                bounds_min: [0.0, 0.0],
                bounds_max: [0.0, 0.0],
            },
        };
        let svg = export_clipping_drawing_svg(&drawing, f64::NAN, 0.0);
        assert!(svg.contains("<svg"), "{svg}");
        assert!(svg.contains("width=\"100mm\""), "{svg}");
        assert!(svg.contains("viewBox=\"0 0 1 1\""), "{svg}");
        assert!(svg.contains("Empty &amp; &lt;Section&gt;"), "{svg}");
    }

    #[test]
    fn clipping_svg_drops_least_spread_axis_for_cut_curves() {
        // Cut curve in the XZ plane (y = 0): the SVG must use
        // (x, z) as drawing coordinates.
        let drawing = ClippingDrawing2D {
            section_name: "XZ manual".to_string(),
            cut_curves: vec![Curve {
                points: vec![
                    Vec3::new(-1.0, 0.0, -2.0),
                    Vec3::new(1.0, 0.0, -2.0),
                    Vec3::new(1.0, 0.0, 2.0),
                ],
                closed: true,
                kind: CurveKind::Polyline,
            }],
            hatch_segments: vec![([-1.0, -2.0], [1.0, 2.0])],
            background_make2d: Make2DResult {
                segments: vec![ProjectedSegment2D {
                    start: [-1.0, -2.0],
                    end: [1.0, -2.0],
                    hidden: false,
                    layer: "ClippingBackground".to_string(),
                    view_name: "XZ manual".to_string(),
                }],
                bounds_min: [-1.0, -2.0],
                bounds_max: [1.0, 2.0],
            },
        };
        let svg = export_clipping_drawing_svg(&drawing, 50.0, 50.0);
        assert!(svg.contains("points=\"-1,-2 1,-2 1,2 -1,-2\""), "{svg}");
        assert!(svg.contains("viewBox=\"-1 -2 2 4\""), "{svg}");
    }
}
