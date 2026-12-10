//! Solid editing operations and resilient boolean helpers (Wave R6-2b).
//!
//! This module builds on the BSP CSG core in [`crate::boolean`],
//! the plane splitter, and the sub-object face surgery in
//! [`crate::subobject`]. The operations are deliberately forgiving
//! about imperfect input: empty operands, degenerate triangles,
//! out-of-range selections and non-finite parameters degrade to a
//! clone / empty result instead of panicking, matching the style of
//! the rest of the geometry kernel.
//!
//! The mesh-surgery operations (`fillet_mesh_edges`,
//! `chamfer_mesh_edges`, `shell_mesh`, `merge_all_coplanar_faces`,
//! `cap_planar_mesh_holes`) rebuild the surface as triangle soup
//! keyed by *spatially coincident* vertices (positions quantized to
//! `1e-4`), so flat-shaded inputs whose vertices are duplicated at
//! shared corners still connect correctly.

use std::collections::{HashMap, HashSet};

use crate::boolean::{csg_difference, csg_intersection, csg_union};
use crate::curve::Curve;
use crate::math::{Plane, Vec3};
use crate::mesh::TriMesh;
use crate::subobject::move_face_region;

const SPATIAL_EPSILON: f64 = 1e-4;
const PLANE_TOL: f64 = 1e-3;

/// Quantized spatial identity of a point (see module docs).
type SpatialKey = (i64, i64, i64);
/// Canonical (sorted) undirected spatial edge key.
type EdgeKey = (SpatialKey, SpatialKey);

fn spatial_key(point: Vec3) -> SpatialKey {
    (
        (point.x / SPATIAL_EPSILON).round() as i64,
        (point.y / SPATIAL_EPSILON).round() as i64,
        (point.z / SPATIAL_EPSILON).round() as i64,
    )
}

fn vertex_position(mesh: &TriMesh, index: usize) -> Option<Vec3> {
    mesh.positions.get(index).map(|p| Vec3::from_f32(*p))
}

/// The three positions of triangle `triangle`, or `None` when any
/// vertex index is out of range.
fn triangle_positions(mesh: &TriMesh, triangle: usize) -> Option<[Vec3; 3]> {
    let base = triangle.checked_mul(3)?;
    let a = *mesh.indices.get(base)? as usize;
    let b = *mesh.indices.get(base + 1)? as usize;
    let c = *mesh.indices.get(base + 2)? as usize;
    Some([
        vertex_position(mesh, a)?,
        vertex_position(mesh, b)?,
        vertex_position(mesh, c)?,
    ])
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

/// Adds a triangle unless it is degenerate or non-finite.
fn add_tri_checked(mesh: &mut TriMesh, a: Vec3, b: Vec3, c: Vec3) {
    let cross = (b - a).cross(c - a);
    if cross.length() > 1e-12 && cross.length().is_finite() {
        mesh.add_triangle(a, b, c);
    }
}

/// Unnormalized Newell normal of a polygon loop (zero for < 3 points).
fn newell_normal(points: &[Vec3]) -> Vec3 {
    let mut normal = Vec3::zero();
    if points.len() < 3 {
        return normal;
    }
    for i in 0..points.len() {
        normal = normal + points[i].cross(points[(i + 1) % points.len()]);
    }
    normal
}

/// Chains directed spatial edges into loops, following
/// `start -> ... -> start` whenever possible. Open chains are kept
/// as-is. Each returned loop lists every vertex once (no closing
/// duplicate).
fn chain_directed_edges(
    edges: &[(SpatialKey, SpatialKey)],
    pos_by_key: &HashMap<SpatialKey, Vec3>,
) -> Vec<Vec<Vec3>> {
    let mut remaining: Vec<(SpatialKey, SpatialKey)> = edges.to_vec();
    let mut loops = Vec::new();
    while let Some((start, first)) = remaining.first().copied() {
        remaining.remove(0);
        let mut keys: Vec<SpatialKey> = vec![start, first];
        loop {
            let tail = *keys.last().unwrap();
            if tail == start && keys.len() > 2 {
                keys.pop();
                break;
            }
            match remaining.iter().position(|&(a, _)| a == tail) {
                Some(pos) => {
                    let (_, next) = remaining.remove(pos);
                    if next == start {
                        break;
                    }
                    keys.push(next);
                }
                None => break,
            }
        }
        let points: Vec<Vec3> = keys
            .iter()
            .filter_map(|k| pos_by_key.get(k).copied())
            .collect();
        if points.len() >= 3 {
            loops.push(points);
        }
    }
    loops
}

/// Ear-clipping triangulation of a planar simple polygon.
///
/// Triangles are returned counter-clockwise in the `(u, v)` frame
/// built from `normal`, i.e. their geometric normal is `+normal`.
/// Degenerate loops (zero area, < 3 points) yield no triangles. If
/// ear clipping stalls (self-intersecting input) the remainder falls
/// back to a fan, mirroring the cap triangulator in `boolean.rs`.
fn triangulate_planar_polygon(points: &[Vec3], normal: Vec3) -> Vec<[Vec3; 3]> {
    let count = points.len();
    if count < 3 {
        return Vec::new();
    }
    let mut centroid = Vec3::zero();
    for p in points {
        centroid = centroid + *p;
    }
    centroid = centroid.scale(1.0 / count as f64);
    let frame = Plane::from_origin_normal(centroid, normal);

    let projected: Vec<[f64; 2]> = points
        .iter()
        .map(|p| {
            let rel = *p - frame.origin;
            [rel.dot(frame.x_axis), rel.dot(frame.y_axis)]
        })
        .collect();

    let mut twice_area = 0.0;
    for i in 0..count {
        let a = projected[i];
        let b = projected[(i + 1) % count];
        twice_area += a[0] * b[1] - b[0] * a[1];
    }
    if !twice_area.is_finite() || twice_area.abs() <= 1e-12 {
        return Vec::new();
    }

    let point_in_triangle = |point: [f64; 2], a: [f64; 2], b: [f64; 2], c: [f64; 2]| -> bool {
        let d1 = (b[0] - a[0]) * (point[1] - a[1]) - (b[1] - a[1]) * (point[0] - a[0]);
        let d2 = (c[0] - b[0]) * (point[1] - b[1]) - (c[1] - b[1]) * (point[0] - a[0]);
        let d3 = (a[0] - c[0]) * (point[1] - c[1]) - (a[1] - c[1]) * (point[0] - c[0]);
        d1 > 1e-12 && d2 > 1e-12 && d3 > 1e-12
    };

    let mut remaining: Vec<usize> = (0..count).collect();
    if twice_area < 0.0 {
        remaining.reverse();
    }

    let mut triangles: Vec<[Vec3; 3]> = Vec::with_capacity(count - 2);
    while remaining.len() > 3 {
        let mut clipped = false;
        for position in 0..remaining.len() {
            let len = remaining.len();
            let previous = remaining[(position + len - 1) % len];
            let current = remaining[position];
            let next = remaining[(position + 1) % len];
            let (a, b, c) = (projected[previous], projected[current], projected[next]);
            let turn = (b[0] - a[0]) * (c[1] - b[1]) - (b[1] - a[1]) * (c[0] - b[0]);
            if turn <= 1e-12 {
                continue;
            }
            let mut is_ear = true;
            for &other in &remaining {
                if other == previous || other == current || other == next {
                    continue;
                }
                if point_in_triangle(projected[other], a, b, c) {
                    is_ear = false;
                    break;
                }
            }
            if is_ear {
                triangles.push([
                    points[previous],
                    points[current],
                    points[next],
                ]);
                remaining.remove(position);
                clipped = true;
                break;
            }
        }
        if !clipped {
            break;
        }
    }

    if remaining.len() == 3 {
        triangles.push([
            points[remaining[0]],
            points[remaining[1]],
            points[remaining[2]],
        ]);
    } else if remaining.len() > 3 {
        for i in 1..remaining.len() - 1 {
            triangles.push([
                points[remaining[0]],
                points[remaining[i]],
                points[remaining[i + 1]],
            ]);
        }
    }
    triangles
}

// ---------------------------------------------------------------------
// Resilient booleans
// ---------------------------------------------------------------------

/// Splits solid `a` by solid `b`, returning `(a - b, a &cap; b)`: the
/// part of `a` outside `b` and the part inside it. The two pieces
/// partition `a`, so their volumes add up to `a`'s volume (for
/// watertight inputs).
///
/// Degenerate cases degrade gracefully: an empty `b` yields
/// `(a.clone(), empty)`, an empty `a` yields two empty meshes with
/// `a`'s metadata, and disjoint solids yield `(a.clone(), empty)`
/// via the BSP fast paths in [`csg_difference`] /
/// [`csg_intersection`].
pub fn boolean_split(a: &TriMesh, b: &TriMesh) -> (TriMesh, TriMesh) {
    if a.triangle_count() == 0 {
        return (empty_like(a), empty_like(a));
    }
    if b.triangle_count() == 0 {
        return (a.clone(), empty_like(a));
    }
    let outside = csg_difference(a, b);
    let inside = csg_intersection(a, b);
    (outside, inside)
}

/// Boolean union of any number of solids, folded left-to-right with
/// [`csg_union`]. Empty slices yield an empty mesh named
/// `"BooleanUnionMany"`; empty entries are skipped. The result
/// carries the metadata of the first non-empty entry.
pub fn boolean_union_many(meshes: &[TriMesh]) -> TriMesh {
    let mut iter = meshes.iter().filter(|m| m.triangle_count() > 0);
    let Some(first) = iter.next() else {
        return TriMesh::new("BooleanUnionMany");
    };
    let mut result = first.clone();
    for mesh in iter {
        result = csg_union(&result, mesh);
    }
    result
}

/// Cuts `mesh` with a closed planar wire (loop) by extruding the loop
/// along its plane normal into a long prism solid and splitting the
/// mesh into `(inside, outside)` with [`boolean_split`]: `inside` is
/// the part of the mesh within the wire's prism, `outside` the rest.
///
/// The wire is expected to be a simple planar polygon (its Newell
/// normal defines the cut plane; caps are triangulated in the fitted
/// plane, so mildly non-planar wires still produce a usable cut).
/// Wires with fewer than 3 distinct points cut nothing and return
/// `(empty, mesh.clone())`.
pub fn wire_cut(mesh: &TriMesh, wire: &Curve) -> (TriMesh, TriMesh) {
    // Distinct loop points, closing duplicate removed.
    let mut loop_points: Vec<Vec3> = Vec::new();
    for p in &wire.points {
        if loop_points
            .last()
            .is_none_or(|last: &Vec3| last.distance(*p) > 1e-9)
        {
            loop_points.push(*p);
        }
    }
    if loop_points.len() > 1 {
        let first = loop_points[0];
        let last = *loop_points.last().unwrap();
        if first.distance(last) <= 1e-9 {
            loop_points.pop();
        }
    }
    if loop_points.len() < 3 || mesh.triangle_count() == 0 {
        return (empty_like(mesh), mesh.clone());
    }

    let mut centroid = Vec3::zero();
    for p in &loop_points {
        centroid = centroid + *p;
    }
    centroid = centroid.scale(1.0 / loop_points.len() as f64);

    let normal = newell_normal(&loop_points).normalize();
    let normal = if normal == Vec3::zero() {
        Vec3::unit_z()
    } else {
        normal
    };
    let frame = Plane::from_origin_normal(centroid, normal);

    // Orient the loop counter-clockwise in the frame so the prism
    // side walls wind outward.
    let mut twice_area = 0.0;
    for i in 0..loop_points.len() {
        let a = loop_points[i] - centroid;
        let b = loop_points[(i + 1) % loop_points.len()] - centroid;
        twice_area += a.dot(frame.x_axis) * b.dot(frame.y_axis)
            - b.dot(frame.x_axis) * a.dot(frame.y_axis);
    }
    if twice_area < 0.0 {
        loop_points.reverse();
    }

    // Prism half-length: comfortably past the mesh along the normal.
    let mut half_len = 1.0f64;
    for p in &mesh.positions {
        let d = (Vec3::from_f32(*p) - centroid).dot(frame.normal).abs();
        if d.is_finite() {
            half_len = half_len.max(d + 1.0);
        }
    }

    let offset = |p: Vec3, sign: f64| p + frame.normal.scale(sign * half_len);
    let minus: Vec<Vec3> = loop_points.iter().map(|p| offset(*p, -1.0)).collect();
    let plus: Vec<Vec3> = loop_points.iter().map(|p| offset(*p, 1.0)).collect();

    let mut prism = TriMesh::new("WireCutPrism");
    for tri in triangulate_planar_polygon(&plus, frame.normal) {
        add_tri_checked(&mut prism, tri[0], tri[1], tri[2]);
    }
    for tri in triangulate_planar_polygon(&minus, frame.normal) {
        add_tri_checked(&mut prism, tri[0], tri[2], tri[1]);
    }
    for i in 0..loop_points.len() {
        let j = (i + 1) % loop_points.len();
        prism.add_quad(minus[i], minus[j], plus[j], plus[i]);
    }
    prism.compute_flat_normals();
    if prism.triangle_count() == 0 {
        return (empty_like(mesh), mesh.clone());
    }

    // `boolean_split` yields `(outside, inside)`; this API returns
    // `(inside, outside)` (see the doc comment and the early returns).
    let (outside, inside) = boolean_split(mesh, &prism);
    (inside, outside)
}

// ---------------------------------------------------------------------
// Edge fillet / chamfer
// ---------------------------------------------------------------------

#[derive(Clone, Copy)]
enum BevelMode {
    Chamfer(f64),
    Fillet { radius: f64, segments: usize },
}

/// A valid (non-degenerate) source triangle.
struct TriRec {
    pts: [Vec3; 3],
    keys: [SpatialKey; 3],
    normal: Vec3,
    area: f64,
}

fn canonical_edge(a: SpatialKey, b: SpatialKey) -> EdgeKey {
    if a <= b {
        (a, b)
    } else {
        (b, a)
    }
}

/// Sutherland–Hodgman clip of a convex polygon against the half-plane
/// `dot(p - origin, inward) >= distance`.
fn clip_halfplane(polygon: &[Vec3], origin: Vec3, inward: Vec3, distance: f64) -> Vec<Vec3> {
    if polygon.is_empty() {
        return Vec::new();
    }
    let mut out: Vec<Vec3> = Vec::with_capacity(polygon.len() + 1);
    let value = |p: Vec3| (p - origin).dot(inward) - distance;
    for i in 0..polygon.len() {
        let curr = polygon[i];
        let prev = polygon[(i + polygon.len() - 1) % polygon.len()];
        let (vc, vp) = (value(curr), value(prev));
        let (curr_in, prev_in) = (vc >= 0.0, vp >= 0.0);
        let intersect = |a: Vec3, b: Vec3, da: f64, db: f64| {
            let denom = da - db;
            if denom.abs() <= 1e-18 {
                a
            } else {
                a.lerp(b, da / denom)
            }
        };
        if curr_in {
            if !prev_in {
                out.push(intersect(prev, curr, vp, vc));
            }
            out.push(curr);
        } else if prev_in {
            out.push(intersect(prev, curr, vp, vc));
        }
    }
    // Drop consecutive duplicates introduced at clip boundaries.
    let mut cleaned: Vec<Vec3> = Vec::with_capacity(out.len());
    for p in out {
        if cleaned.last().is_some_and(|last: &Vec3| last.distance(p) <= 1e-9) {
            continue;
        }
        cleaned.push(p);
    }
    if cleaned.len() > 1 {
        let first = cleaned[0];
        let last = *cleaned.last().unwrap();
        if first.distance(last) <= 1e-9 {
            cleaned.pop();
        }
    }
    cleaned
}

/// Shared core of [`fillet_mesh_edges`] / [`chamfer_mesh_edges`].
///
/// Every manifold edge whose neighbouring face normals deviate by
/// more than ~1 degree is beveled: each adjacent triangle is clipped
/// by a line parallel to the edge at the bevel's tangent distance,
/// and a strip (flat for chamfer, arc-segmented for fillet) bridges
/// the two offset segments. Where several beveled edges meet at a
/// vertex, a small fan patch around the vertex normal closes the
/// corner gap. Boundary and non-manifold (> 2 faces) edges and
/// nearly flat edges are left alone. Invalid parameters return a
/// clone of the input.
fn bevel_mesh_edges(mesh: &TriMesh, mode: BevelMode) -> TriMesh {
    let (segments, radius_or_dist, is_fillet) = match mode {
        BevelMode::Chamfer(d) => (1usize, d, false),
        BevelMode::Fillet { radius, segments } => (segments.clamp(1, 16), radius, true),
    };
    if !radius_or_dist.is_finite() || radius_or_dist <= 0.0 {
        return mesh.clone();
    }

    // --- collect valid triangles -------------------------------------
    let mut tris: Vec<TriRec> = Vec::new();
    let mut pos_by_key: HashMap<SpatialKey, Vec3> = HashMap::new();
    for i in 0..mesh.triangle_count() {
        let Some(pts) = triangle_positions(mesh, i) else {
            continue;
        };
        let cross = (pts[1] - pts[0]).cross(pts[2] - pts[0]);
        let area = cross.length() * 0.5;
        if !(area > 1e-12 && area.is_finite()) {
            continue;
        }
        let keys = [
            spatial_key(pts[0]),
            spatial_key(pts[1]),
            spatial_key(pts[2]),
        ];
        if keys[0] == keys[1] || keys[1] == keys[2] || keys[0] == keys[2] {
            continue;
        }
        for (k, p) in keys.iter().zip(pts.iter()) {
            pos_by_key.entry(*k).or_insert(*p);
        }
        tris.push(TriRec {
            pts,
            keys,
            normal: cross.normalize(),
            area,
        });
    }
    if tris.is_empty() {
        return mesh.clone();
    }

    // Incident triangles per undirected spatial edge.
    let mut edge_tris: HashMap<EdgeKey, Vec<usize>> = HashMap::new();
    for (i, tri) in tris.iter().enumerate() {
        for e in 0..3 {
            let key = canonical_edge(tri.keys[e], tri.keys[(e + 1) % 3]);
            let entry = edge_tris.entry(key).or_default();
            if !entry.contains(&i) {
                entry.push(i);
            }
        }
    }

    // --- candidate bevels: raw tangent distance + convexity ----------
    struct EdgeInfo {
        raw_t: f64,
        convex: bool,
    }
    let mut candidates: HashMap<EdgeKey, EdgeInfo> = HashMap::new();
    for (key, incident) in &edge_tris {
        if incident.len() != 2 {
            continue;
        }
        let (t1, t2) = (&tris[incident[0]], &tris[incident[1]]);
        let dot = t1.normal.dot(t2.normal).clamp(-1.0, 1.0);
        let deviation = dot.acos();
        if deviation < 1.0f64.to_radians() {
            continue; // essentially flat
        }
        let raw_t = if is_fillet {
            radius_or_dist * (deviation * 0.5).tan()
        } else {
            radius_or_dist
        };
        if raw_t.is_nan() {
            continue;
        }
        // Convex when each face's opposite vertex lies behind the
        // other face's plane; concave when both lie in front.
        let opp = |tri: &TriRec, key: &EdgeKey| -> Vec3 {
            for v in 0..3 {
                if tri.keys[v] != key.0 && tri.keys[v] != key.1 {
                    return tri.pts[v];
                }
            }
            tri.pts[0]
        };
        let a_pos = pos_by_key[&key.0];
        let b_pos = pos_by_key[&key.1];
        let mid = (a_pos + b_pos).scale(0.5);
        let behind1 = (opp(t2, key) - mid).dot(t1.normal) < 0.0;
        let behind2 = (opp(t1, key) - mid).dot(t2.normal) < 0.0;
        let convex = if behind1 && behind2 {
            true
        } else if !behind1 && !behind2 {
            false
        } else {
            // Mixed evidence (ragged mesh): use the signed dihedral.
            let dir = (b_pos - a_pos).normalize();
            let directed = {
                let mut sign = 1.0;
                for e in 0..3 {
                    if t1.keys[e] == key.0 && t1.keys[(e + 1) % 3] == key.1 {
                        sign = 1.0;
                    } else if t1.keys[e] == key.1 && t1.keys[(e + 1) % 3] == key.0 {
                        sign = -1.0;
                    }
                }
                dir.scale(sign)
            };
            t1.normal.cross(t2.normal).dot(directed) > 0.0
        };
        candidates.insert(
            *key,
            EdgeInfo {
                raw_t,
                convex,
            },
        );
    }
    if candidates.is_empty() {
        return mesh.clone();
    }

    // --- per-(edge, triangle) tangent distances, clamped by altitude -
    // (edge, triangle) -> (tangent distance, A, B, inward normal)
    let mut per_tri: HashMap<(EdgeKey, usize), (f64, Vec3, Vec3, Vec3)> = HashMap::new();
    for (key, info) in &candidates {
        let Some(incident) = edge_tris.get(key) else {
            continue;
        };
        for &ti in incident {
            let tri = &tris[ti];
            let point_of = |k: SpatialKey| -> Option<Vec3> {
                tri.keys
                    .iter()
                    .position(|&kk| kk == k)
                    .map(|v| tri.pts[v])
            };
            let (Some(a), Some(b)) = (point_of(key.0), point_of(key.1)) else {
                continue;
            };
            let Some(opp_pt) = (0..3)
                .find(|&v| tri.keys[v] != key.0 && tri.keys[v] != key.1)
                .map(|v| tri.pts[v])
            else {
                continue;
            };
            let dir = (b - a).normalize();
            if dir == Vec3::zero() {
                continue;
            }
            let rel = opp_pt - a;
            let inward = (rel - dir.scale(rel.dot(dir))).normalize();
            if inward == Vec3::zero() {
                continue;
            }
            let altitude = rel.length();
            let t = info.raw_t.min(0.45 * altitude);
            if t.is_finite() && t > 1e-9 {
                per_tri.insert((*key, ti), (t, a, b, inward));
            }
        }
    }
    // An edge is active only when *both* faces could be clipped.
    let mut active: HashSet<EdgeKey> = HashSet::new();
    for (key, incident) in &edge_tris {
        if incident.len() == 2
            && per_tri.contains_key(&(*key, incident[0]))
            && per_tri.contains_key(&(*key, incident[1]))
        {
            active.insert(*key);
        }
    }
    if active.is_empty() {
        return mesh.clone();
    }

    // --- clip every triangle by its active edges ---------------------
    let mut clipped: Vec<Vec<Vec3>> = Vec::with_capacity(tris.len());
    for (i, tri) in tris.iter().enumerate() {
        let mut poly: Vec<Vec3> = tri.pts.to_vec();
        for e in 0..3 {
            let key = canonical_edge(tri.keys[e], tri.keys[(e + 1) % 3]);
            if !active.contains(&key) {
                continue;
            }
            if let Some(&(t, a, _b, inward)) = per_tri.get(&(key, i)) {
                poly = clip_halfplane(&poly, a, inward, t);
                if poly.len() < 3 {
                    break;
                }
            }
        }
        clipped.push(poly);
    }

    // --- offset segment per (edge, triangle), ordered A -> B ---------
    let mut segments_map: HashMap<(EdgeKey, usize), [Vec3; 2]> = HashMap::new();
    for (key, incident) in &edge_tris {
        if !active.contains(key) {
            continue;
        }
        let a_pos = pos_by_key[&key.0];
        let b_pos = pos_by_key[&key.1];
        let dir = (b_pos - a_pos).normalize();
        for &ti in incident {
            let Some(&(t, a, _b, inward)) = per_tri.get(&(*key, ti)) else {
                continue;
            };
            let poly = &clipped[ti];
            let tol = 1e-5f64.min(t * 0.25).max(1e-9);
            let mut best: Option<(Vec3, Vec3, f64)> = None;
            for i in 0..poly.len() {
                let p = poly[i];
                let q = poly[(i + 1) % poly.len()];
                let dp = ((p - a).dot(inward) - t).abs();
                let dq = ((q - a).dot(inward) - t).abs();
                if dp <= tol && dq <= tol {
                    let len = p.distance(q);
                    if best.as_ref().is_none_or(|(_, _, l)| len > *l) {
                        best = Some((p, q, len));
                    }
                }
            }
            if let Some((p, q, len)) = best {
                if len > 1e-7 {
                    let (lo, hi) = if (p - a_pos).dot(dir) <= (q - a_pos).dot(dir) {
                        (p, q)
                    } else {
                        (q, p)
                    };
                    segments_map.insert((*key, ti), [lo, hi]);
                }
            }
        }
    }

    // --- rebuild ------------------------------------------------------
    let mut result = empty_like(mesh);
    // Original wireframe edges, minus edges that were beveled away.
    for pair in mesh.edges.chunks_exact(2) {
        let (p, q) = (Vec3::from_f32(pair[0]), Vec3::from_f32(pair[1]));
        let key = canonical_edge(spatial_key(p), spatial_key(q));
        if !active.contains(&key) {
            result.add_edge(p, q);
        }
    }

    // Clipped faces (fan; clipped polygons stay convex).
    for poly in &clipped {
        if poly.len() < 3 {
            continue;
        }
        for i in 1..poly.len() - 1 {
            add_tri_checked(&mut result, poly[0], poly[i], poly[i + 1]);
        }
    }

    // Corner-patch points collected from strips and clipped faces.
    let mut corner_points: HashMap<SpatialKey, Vec<Vec3>> = HashMap::new();
    let mut add_corner = |map: &mut HashMap<SpatialKey, Vec<Vec3>>, key: SpatialKey, p: Vec3| {
        map.entry(key).or_default().push(p);
    };
    for (i, tri) in tris.iter().enumerate() {
        for v in 0..3 {
            let incident_active = [((v + 2) % 3, v), (v, (v + 1) % 3)]
                .iter()
                .any(|&(e, _)| {
                    active.contains(&canonical_edge(tri.keys[e], tri.keys[(e + 1) % 3]))
                });
            if !incident_active || clipped[i].len() < 3 {
                continue;
            }
            let target = tri.pts[v];
            let nearest = clipped[i]
                .iter()
                .min_by(|p, q| {
                    p.distance(target)
                        .partial_cmp(&q.distance(target))
                        .unwrap_or(std::cmp::Ordering::Equal)
                })
                .copied();
            if let Some(p) = nearest {
                if p.distance(target) > 1e-6 {
                    add_corner(&mut corner_points, tri.keys[v], p);
                }
            }
        }
    }

    // Strips bridging the two offset segments of each active edge.
    for key in &active {
        let Some(incident) = edge_tris.get(key) else {
            continue;
        };
        let (Some(seg1), Some(seg2)) = (
            segments_map.get(&(*key, incident[0])),
            segments_map.get(&(*key, incident[1])),
        ) else {
            continue;
        };
        let seg1 = *seg1;
        let seg2 = *seg2;
        let info = &candidates[key];
        let n1 = tris[incident[0]].normal;
        let n2 = tris[incident[1]].normal;
        let mut desired = (n1 + n2).normalize();
        if desired == Vec3::zero() {
            let m1 = (seg1[0] + seg1[1]).scale(0.5);
            let m2 = (seg2[0] + seg2[1]).scale(0.5);
            desired = (m1 + m2).normalize();
        }

        let arc_point = |u: f64, s: f64, seg1: [Vec3; 2], seg2: [Vec3; 2]| -> Vec3 {
            let ta = seg1[0].lerp(seg1[1], u);
            let tb = seg2[0].lerp(seg2[1], u);
            if s <= 0.0 {
                return ta;
            }
            if s >= 1.0 {
                return tb;
            }
            if !is_fillet {
                return ta.lerp(tb, s);
            }
            let sign = if info.convex { -1.0 } else { 1.0 };
            let c1 = ta + n1.scale(sign * radius_or_dist);
            let c2 = tb + n2.scale(sign * radius_or_dist);
            let center = (c1 + c2).scale(0.5);
            let da = ta - center;
            let db = tb - center;
            let (la, lb) = (da.length(), db.length());
            if la <= 1e-12 || lb <= 1e-12 {
                return ta.lerp(tb, s);
            }
            let dir = (da.scale(1.0 / la)).lerp(db.scale(1.0 / lb), s);
            let dir_len = dir.length();
            if dir_len <= 1e-12 {
                return ta.lerp(tb, s);
            }
            let r = la + (lb - la) * s;
            center + dir.scale(r / dir_len)
        };

        // Rows across the strip; each row has an A-end and B-end point.
        let mut rows: Vec<[Vec3; 2]> = Vec::with_capacity(segments + 1);
        for k in 0..=segments {
            let s = k as f64 / segments as f64;
            rows.push([
                arc_point(0.0, s, seg1, seg2),
                arc_point(1.0, s, seg1, seg2),
            ]);
        }
        for row in &rows {
            add_corner(&mut corner_points, key.0, row[0]);
            add_corner(&mut corner_points, key.1, row[1]);
        }
        result.add_edge(seg1[0], seg1[1]);
        result.add_edge(seg2[0], seg2[1]);
        for k in 0..segments {
            let (r0, r1) = (rows[k], rows[k + 1]);
            result.add_edge(r0[0], r1[0]);
            result.add_edge(r0[1], r1[1]);
            // Quad (r0A, r0B, r1B, r1A); flip when facing inward.
            let normal = (r0[1] - r0[0]).cross(r1[0] - r0[0]);
            if normal.dot(desired) < 0.0 {
                result.add_quad(r0[0], r1[0], r1[1], r0[1]);
            } else {
                result.add_quad(r0[0], r0[1], r1[1], r1[0]);
            }
        }
    }

    // Corner patches: fan around each beveled vertex.
    let mut vertex_normal: HashMap<SpatialKey, Vec3> = HashMap::new();
    for tri in &tris {
        for v in 0..3 {
            let entry = vertex_normal.entry(tri.keys[v]).or_insert(Vec3::zero());
            *entry = *entry + tri.normal.scale(tri.area);
        }
    }
    for (key, points) in &corner_points {
        let Some(&origin) = pos_by_key.get(key) else {
            continue;
        };
        // Dedupe.
        let mut pts: Vec<Vec3> = Vec::new();
        for &p in points {
            if p.distance(origin) <= 1e-6 {
                continue;
            }
            if pts.iter().all(|q: &Vec3| q.distance(p) > 1e-6) {
                pts.push(p);
            }
        }
        if pts.len() < 3 {
            continue;
        }
        let normal = vertex_normal
            .get(key)
            .copied()
            .unwrap_or(Vec3::zero())
            .normalize();
        if normal == Vec3::zero() {
            continue;
        }
        let helper = if normal.x.abs() < 0.9 {
            Vec3::unit_x()
        } else {
            Vec3::unit_y()
        };
        let u_axis = helper.cross(normal).normalize();
        let v_axis = normal.cross(u_axis);
        pts.sort_by(|p, q| {
            let ap = (*p - origin).dot(v_axis).atan2((*p - origin).dot(u_axis));
            let aq = (*q - origin).dot(v_axis).atan2((*q - origin).dot(u_axis));
            ap.partial_cmp(&aq).unwrap_or(std::cmp::Ordering::Equal)
        });
        let mut centroid = Vec3::zero();
        for p in &pts {
            centroid = centroid + *p;
        }
        centroid = centroid.scale(1.0 / pts.len() as f64);
        for i in 0..pts.len() {
            let (p, q) = (pts[i], pts[(i + 1) % pts.len()]);
            let tri_normal = (p - centroid).cross(q - centroid);
            if tri_normal.dot(normal) < 0.0 {
                add_tri_checked(&mut result, centroid, q, p);
            } else {
                add_tri_checked(&mut result, centroid, p, q);
            }
        }
    }

    result.compute_flat_normals();
    result
}

/// Fillets every sharp manifold mesh edge with a circular arc of the
/// given `radius`, split into `segments` strips (`0` clamps to 1 —
/// a single strip is a chamfer — and values above 16 clamp to 16).
///
/// Edges shared by exactly two faces whose normals deviate by more
/// than ~1 degree are beveled; each adjacent face is trimmed at the
/// tangent distance `radius * tan(deviation / 2)` (clamped to 45% of
/// the face altitude so thin faces survive), strips bridge the
/// trimmed faces, and small patches close the corners. Concave
/// (groove) edges are filleted as well, adding material. Boundary,
/// non-manifold and near-flat edges are untouched, and a
/// non-positive/non-finite radius returns the mesh unchanged.
pub fn fillet_mesh_edges(mesh: &TriMesh, radius: f64, segments: usize) -> TriMesh {
    bevel_mesh_edges(mesh, BevelMode::Fillet { radius, segments })
}

/// Chamfers every sharp manifold mesh edge: like
/// [`fillet_mesh_edges`] with a single flat strip, where `distance`
/// is the tangent distance trimmed from each adjacent face along the
/// edge (clamped per face, see there). A non-positive/non-finite
/// distance returns the mesh unchanged.
pub fn chamfer_mesh_edges(mesh: &TriMesh, distance: f64) -> TriMesh {
    bevel_mesh_edges(mesh, BevelMode::Chamfer(distance))
}

// ---------------------------------------------------------------------
// Shell
// ---------------------------------------------------------------------

/// Builds a hollow shell of the given `thickness`: the original
/// outer surface, an inner surface offset inward with reversed
/// winding, and rim walls stitching every boundary edge to its
/// inner counterpart. Closed meshes produce a closed inner cavity;
/// open meshes (sheets) gain proper rims, so a flat sheet becomes a
/// thin solid slab.
///
/// Vertices move along their angle-weighted vertex normal, scaled
/// (miter) so the offset distance to each incident face plane is
/// `thickness`: a box corner thus moves diagonally to the exact
/// inner-box corner instead of leaving the per-face offsets to
/// cross each other.
///
/// The thickness is clamped to 49% of the smallest positive bounding
/// box dimension when there is one (so a box keeps a sane cavity);
/// open sheets with a zero-thickness dimension are not clamped.
/// A non-positive/non-finite thickness returns the mesh unchanged.
pub fn shell_mesh(mesh: &TriMesh, thickness: f64) -> TriMesh {
    if !thickness.is_finite() || thickness <= 0.0 || mesh.triangle_count() == 0 {
        return mesh.clone();
    }
    let bbox = mesh.bounding_box();
    let mut t = thickness;
    if bbox.is_valid() {
        let size = bbox.size();
        let min_positive = [size.x, size.y, size.z]
            .into_iter()
            .filter(|d| *d > 0.0)
            .fold(f64::INFINITY, f64::min);
        if min_positive.is_finite() {
            t = t.min(0.49 * min_positive);
        }
    }
    if !(t > 0.0) {
        return mesh.clone();
    }

    // Undirected spatial edge counts identify boundary edges.
    let mut undirected: HashMap<EdgeKey, usize> = HashMap::new();
    let mut tris: Vec<[Vec3; 3]> = Vec::new();
    for i in 0..mesh.triangle_count() {
        let Some(pts) = triangle_positions(mesh, i) else {
            continue;
        };
        let keys = [
            spatial_key(pts[0]),
            spatial_key(pts[1]),
            spatial_key(pts[2]),
        ];
        for e in 0..3 {
            *undirected
                .entry(canonical_edge(keys[e], keys[(e + 1) % 3]))
                .or_insert(0) += 1;
        }
        tris.push(pts);
    }

    // Per-vertex inward displacement. Angle-weighted vertex normals
    // make the result independent of how a face is triangulated;
    // the miter scale then satisfies, in least squares over the
    // incident face normals `n_i`, `scale * (n_v . n_i) ~= t`, i.e.
    // every incident plane moves inward by `t`. For a box corner
    // this gives the diagonal move to the inner-box corner; for a
    // planar vertex it is exactly `t` along the face normal.
    let mut normal_sum: HashMap<SpatialKey, Vec3> = HashMap::new();
    let mut incident_normals: HashMap<SpatialKey, Vec<Vec3>> = HashMap::new();
    for pts in &tris {
        let cross = (pts[1] - pts[0]).cross(pts[2] - pts[0]);
        let cross_len = cross.length();
        if !(cross_len > 1e-12) || !cross_len.is_finite() {
            continue;
        }
        let normal = cross.normalize();
        for v in 0..3 {
            let key = spatial_key(pts[v]);
            let edge_a = (pts[(v + 1) % 3] - pts[v]).normalize();
            let edge_b = (pts[(v + 2) % 3] - pts[v]).normalize();
            let angle = edge_a.dot(edge_b).clamp(-1.0, 1.0).acos();
            let entry = normal_sum.entry(key).or_insert_with(Vec3::zero);
            *entry = *entry + normal.scale(angle);
            incident_normals.entry(key).or_default().push(normal);
        }
    }
    let mut displacement: HashMap<SpatialKey, Vec3> = HashMap::new();
    for (key, sum) in &normal_sum {
        let vertex_normal = sum.normalize();
        if vertex_normal == Vec3::zero() {
            continue;
        }
        let (mut sum_dn, mut sum_dn2, mut min_dn) = (0.0f64, 0.0f64, f64::INFINITY);
        if let Some(normals) = incident_normals.get(key) {
            for n in normals {
                let dn = vertex_normal.dot(*n);
                sum_dn += dn;
                sum_dn2 += dn * dn;
                min_dn = min_dn.min(dn);
            }
        }
        // `min_dn` near/below zero means the offset planes meet at a
        // near-degenerate angle; fall back to a plain `t` step along
        // the vertex normal rather than an exploding miter.
        let mut scale = if sum_dn2 > 1e-12 && min_dn > 1e-3 {
            t * sum_dn / sum_dn2
        } else {
            t
        };
        if !scale.is_finite() || scale <= 0.0 {
            scale = t;
        }
        displacement.insert(*key, vertex_normal.scale(-scale));
    }

    let mut result = empty_like(mesh);
    result.edges.clone_from(&mesh.edges);
    for pts in &tris {
        let keys = [
            spatial_key(pts[0]),
            spatial_key(pts[1]),
            spatial_key(pts[2]),
        ];
        let inner = [
            pts[0] + displacement.get(&keys[0]).copied().unwrap_or(Vec3::zero()),
            pts[1] + displacement.get(&keys[1]).copied().unwrap_or(Vec3::zero()),
            pts[2] + displacement.get(&keys[2]).copied().unwrap_or(Vec3::zero()),
        ];
        // Outer surface (original winding).
        add_tri_checked(&mut result, pts[0], pts[1], pts[2]);
        // Inner surface (reversed winding).
        add_tri_checked(&mut result, inner[0], inner[2], inner[1]);
        // Rim walls on this triangle's boundary edges.
        for e in 0..3 {
            let j = (e + 1) % 3;
            let key = canonical_edge(keys[e], keys[j]);
            if undirected.get(&key).copied().unwrap_or(0) == 1 {
                result.add_quad(pts[e], inner[e], inner[j], pts[j]);
            }
        }
    }
    result.compute_flat_normals();
    result
}

// ---------------------------------------------------------------------
// Coplanar face merging and hole capping
// ---------------------------------------------------------------------

/// Directed boundary edges of a mesh (spatial): undirected edges used
/// by exactly one triangle, in that triangle's winding.
fn boundary_directed_edges(mesh: &TriMesh) -> (Vec<(SpatialKey, SpatialKey)>, HashMap<SpatialKey, Vec3>) {
    let mut undirected: HashMap<EdgeKey, usize> = HashMap::new();
    let mut pos_by_key: HashMap<SpatialKey, Vec3> = HashMap::new();
    let mut directed: Vec<(SpatialKey, SpatialKey)> = Vec::new();
    for i in 0..mesh.triangle_count() {
        let Some(pts) = triangle_positions(mesh, i) else {
            continue;
        };
        let keys = [
            spatial_key(pts[0]),
            spatial_key(pts[1]),
            spatial_key(pts[2]),
        ];
        for (k, p) in keys.iter().zip(pts.iter()) {
            pos_by_key.entry(*k).or_insert(*p);
        }
        for e in 0..3 {
            directed.push((keys[e], keys[(e + 1) % 3]));
            *undirected
                .entry(canonical_edge(keys[e], keys[(e + 1) % 3]))
                .or_insert(0) += 1;
        }
    }
    let boundary: Vec<(SpatialKey, SpatialKey)> = directed
        .into_iter()
        .filter(|(a, b)| undirected.get(&canonical_edge(*a, *b)).copied().unwrap_or(0) == 1)
        .collect();
    (boundary, pos_by_key)
}

/// Merges adjacent coplanar triangles into single faces: triangles
/// connected through shared spatial edges whose normals agree within
/// ~1 degree and whose planes match are grouped, internal diagonals
/// disappear, and each group is re-triangulated from its boundary
/// loop. Surface area and volume are preserved; the wireframe is
/// rebuilt from the merged face outlines. Groups whose boundary has
/// holes retriangulate their largest loop only (documented limit).
pub fn merge_all_coplanar_faces(mesh: &TriMesh) -> TriMesh {
    if mesh.triangle_count() == 0 {
        return mesh.clone();
    }
    struct TriInfo {
        pts: [Vec3; 3],
        keys: [SpatialKey; 3],
        normal: Vec3,
        area: f64,
    }
    let mut infos: Vec<TriInfo> = Vec::new();
    let mut pos_by_key: HashMap<SpatialKey, Vec3> = HashMap::new();
    for i in 0..mesh.triangle_count() {
        let Some(pts) = triangle_positions(mesh, i) else {
            continue;
        };
        let cross = (pts[1] - pts[0]).cross(pts[2] - pts[0]);
        let area = cross.length() * 0.5;
        let keys = [
            spatial_key(pts[0]),
            spatial_key(pts[1]),
            spatial_key(pts[2]),
        ];
        for (k, p) in keys.iter().zip(pts.iter()) {
            pos_by_key.entry(*k).or_insert(*p);
        }
        infos.push(TriInfo {
            pts,
            keys,
            normal: cross.normalize(),
            area,
        });
    }
    if infos.is_empty() {
        return empty_like(mesh);
    }

    // Adjacency across shared spatial edges used by exactly 2 triangles.
    let mut edge_tris: HashMap<EdgeKey, Vec<usize>> = HashMap::new();
    for (i, info) in infos.iter().enumerate() {
        for e in 0..3 {
            let key = canonical_edge(info.keys[e], info.keys[(e + 1) % 3]);
            let entry = edge_tris.entry(key).or_default();
            if !entry.contains(&i) {
                entry.push(i);
            }
        }
    }
    let cos_tol = 1.0f64.to_radians().cos();
    let mut adjacency: Vec<Vec<usize>> = vec![Vec::new(); infos.len()];
    for incident in edge_tris.values() {
        if incident.len() != 2 {
            continue;
        }
        let (a, b) = (&infos[incident[0]], &infos[incident[1]]);
        if a.normal.dot(b.normal) < cos_tol {
            continue;
        }
        // Opposite vertices must lie on the shared plane.
        let on_plane = |tri: &TriInfo, plane_tri: &TriInfo| -> bool {
            tri.pts
                .iter()
                .all(|p| (*p - plane_tri.pts[0]).dot(plane_tri.normal).abs() <= PLANE_TOL)
        };
        if on_plane(a, b) && on_plane(b, a) {
            adjacency[incident[0]].push(incident[1]);
            adjacency[incident[1]].push(incident[0]);
        }
    }

    // Connected groups by flood fill.
    let mut visited = vec![false; infos.len()];
    let mut result = empty_like(mesh);
    for seed in 0..infos.len() {
        if visited[seed] {
            continue;
        }
        visited[seed] = true;
        let mut group: Vec<usize> = vec![seed];
        let mut stack = vec![seed];
        while let Some(cur) = stack.pop() {
            for &next in &adjacency[cur] {
                if !visited[next] {
                    visited[next] = true;
                    group.push(next);
                    stack.push(next);
                }
            }
        }

        // Area-weighted group normal.
        let mut cross_sum = Vec3::zero();
        for &ti in &group {
            cross_sum = cross_sum + infos[ti].normal.scale(infos[ti].area);
        }
        let group_normal = cross_sum.normalize();

        // Directed edges internal to the group cancel out; the rest
        // form the group's boundary loops.
        let mut directed_set: HashSet<(SpatialKey, SpatialKey)> = HashSet::new();
        for &ti in &group {
            let info = &infos[ti];
            for e in 0..3 {
                directed_set.insert((info.keys[e], info.keys[(e + 1) % 3]));
            }
        }
        let boundary: Vec<(SpatialKey, SpatialKey)> = directed_set
            .iter()
            .copied()
            .filter(|(a, b)| !directed_set.contains(&(*b, *a)))
            .collect();
        let loops = chain_directed_edges(&boundary, &pos_by_key);

        if loops.is_empty() || group_normal == Vec3::zero() {
            for &ti in &group {
                let p = infos[ti].pts;
                add_tri_checked(&mut result, p[0], p[1], p[2]);
            }
            continue;
        }
        // Largest loop wins (holes are not re-cut; see doc comment).
        let frame_origin = loops[0][0];
        let frame = Plane::from_origin_normal(frame_origin, group_normal);
        let loop_area = |loop_pts: &[Vec3]| -> f64 {
            let mut acc = 0.0;
            for i in 0..loop_pts.len() {
                let a = loop_pts[i] - frame.origin;
                let b = loop_pts[(i + 1) % loop_pts.len()] - frame.origin;
                acc += a.dot(frame.x_axis) * b.dot(frame.y_axis)
                    - b.dot(frame.x_axis) * a.dot(frame.y_axis);
            }
            acc.abs()
        };
        let largest = loops
            .iter()
            .max_by(|a, b| {
                loop_area(a)
                    .partial_cmp(&loop_area(b))
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .unwrap();
        for tri in triangulate_planar_polygon(largest, group_normal) {
            add_tri_checked(&mut result, tri[0], tri[1], tri[2]);
        }
        for i in 0..largest.len() {
            result.add_edge(largest[i], largest[(i + 1) % largest.len()]);
        }
    }
    result.compute_flat_normals();
    result
}

/// Caps every planar hole in the mesh: boundary loops (directed edges
/// used by exactly one triangle) are chained, checked for planarity
/// against their Newell plane, and filled with ear-clipped triangles
/// facing opposite the loop's directed winding — the outward side of
/// the surrounding surface. Non-planar loops are left open. Loops
/// whose vertices stray more than ~`1e-3` (scaled by mesh size) from
/// the fitted plane do not qualify. A closed mesh is returned with
/// identical geometry (rebuilt as soup).
pub fn cap_planar_mesh_holes(mesh: &TriMesh) -> TriMesh {
    if mesh.triangle_count() == 0 {
        return mesh.clone();
    }
    let (boundary, pos_by_key) = boundary_directed_edges(mesh);
    let loops = chain_directed_edges(&boundary, &pos_by_key);

    let bbox = mesh.bounding_box();
    let diag = if bbox.is_valid() {
        bbox.size().length()
    } else {
        0.0
    };
    let tol = PLANE_TOL.max(diag * 1e-6);

    let mut result = empty_like(mesh);
    result.edges.clone_from(&mesh.edges);
    for i in 0..mesh.triangle_count() {
        if let Some(pts) = triangle_positions(mesh, i) {
            add_tri_checked(&mut result, pts[0], pts[1], pts[2]);
        }
    }
    for loop_pts in &loops {
        let newell = newell_normal(loop_pts);
        let len = newell.length();
        if !(len > 1e-12) || !len.is_finite() {
            continue;
        }
        let loop_normal = newell.scale(1.0 / len);
        let mut centroid = Vec3::zero();
        for p in loop_pts {
            centroid = centroid + *p;
        }
        centroid = centroid.scale(1.0 / loop_pts.len() as f64);
        let planar = loop_pts
            .iter()
            .all(|p| (*p - centroid).dot(loop_normal).abs() <= tol);
        if !planar {
            continue;
        }
        // Cap faces away from the directed loop's Newell normal:
        // directed boundary edges run counter-clockwise seen from
        // the existing surface, so the closing face looks the other
        // way (outward through the hole).
        for tri in triangulate_planar_polygon(loop_pts, -loop_normal) {
            add_tri_checked(&mut result, tri[0], tri[1], tri[2]);
        }
    }
    result.compute_flat_normals();
    result
}

// ---------------------------------------------------------------------
// Face-region editing along a custom direction / axis
// ---------------------------------------------------------------------

/// Moves the selected face region along its own area-weighted normal
/// by `distance` (positive = outward). This is the "Extend" mode of
/// [`push_pull_face_region`](crate::subobject::push_pull_face_region):
/// every vertex spatially coincident with a selected vertex moves,
/// so neighbouring faces stretch and the mesh stays watertight.
/// Empty/invalid selections and non-finite distances are no-ops.
pub fn move_face_along_normal(
    mesh: &TriMesh,
    triangle_indices: &[usize],
    distance: f64,
) -> TriMesh {
    if !distance.is_finite() || distance == 0.0 || triangle_indices.is_empty() {
        return mesh.clone();
    }
    let mut selected: Vec<usize> = triangle_indices
        .iter()
        .copied()
        .filter(|&t| t < mesh.triangle_count())
        .collect();
    selected.sort_unstable();
    selected.dedup();
    if selected.is_empty() {
        return mesh.clone();
    }
    let mut cross_sum = Vec3::zero();
    for &ti in &selected {
        if let Some(pts) = triangle_positions(mesh, ti) {
            cross_sum = cross_sum + (pts[1] - pts[0]).cross(pts[2] - pts[0]);
        }
    }
    let normal = cross_sum.normalize();
    if normal == Vec3::zero() {
        return mesh.clone();
    }
    move_face_region(mesh, &selected, normal.scale(distance))
}

/// Rotates every vertex of the selected face region (spatially, so
/// duplicated corners move together) around the axis through
/// `pivot` along `axis` by `angle_deg` degrees. Neighbouring faces
/// stretch to follow, keeping the mesh connected; normals are
/// recomputed. A zero axis, non-finite angle, or empty/invalid
/// selection is a no-op.
pub fn rotate_face_region(
    mesh: &TriMesh,
    triangle_indices: &[usize],
    pivot: Vec3,
    axis: Vec3,
    angle_deg: f64,
) -> TriMesh {
    if !angle_deg.is_finite() || angle_deg == 0.0 {
        return mesh.clone();
    }
    let axis_len = axis.length();
    if !axis_len.is_finite() || axis_len < 1e-12 {
        return mesh.clone();
    }
    let mut selected: Vec<usize> = triangle_indices
        .iter()
        .copied()
        .filter(|&t| t < mesh.triangle_count())
        .collect();
    selected.sort_unstable();
    selected.dedup();
    if selected.is_empty() {
        return mesh.clone();
    }
    let mut keys: HashSet<SpatialKey> = HashSet::new();
    for &ti in &selected {
        if let Some(pts) = triangle_positions(mesh, ti) {
            for p in pts {
                keys.insert(spatial_key(p));
            }
        }
    }
    if keys.is_empty() {
        return mesh.clone();
    }
    let radians = angle_deg.to_radians();
    let rotate = |p: Vec3| pivot + (p - pivot).rotate_axis(axis, radians);

    let mut result = mesh.clone();
    for p in result.positions.iter_mut() {
        let point = Vec3::from_f32(*p);
        if keys.contains(&spatial_key(point)) {
            *p = rotate(point).to_f32();
        }
    }
    for p in result.edges.iter_mut() {
        let point = Vec3::from_f32(*p);
        if keys.contains(&spatial_key(point)) {
            *p = rotate(point).to_f32();
        }
    }
    if result.positions.len() == result.indices.len() && !result.indices.is_empty() {
        result.compute_flat_normals();
    } else if !result.indices.is_empty() {
        result.compute_smooth_normals();
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::solid::{make_box, make_plane_surface, mesh_volume_and_area};

    fn approx(actual: f64, expected: f64, tol: f64) {
        assert!(
            (actual - expected).abs() <= tol,
            "expected {actual} ~= {expected} (tol {tol})"
        );
    }

    fn signed_volume(mesh: &TriMesh) -> f64 {
        let mut volume = 0.0;
        for tri in mesh.indices.chunks_exact(3) {
            let (ia, ib, ic) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
            if ia >= mesh.positions.len()
                || ib >= mesh.positions.len()
                || ic >= mesh.positions.len()
            {
                continue;
            }
            let a = Vec3::from_f32(mesh.positions[ia]);
            let b = Vec3::from_f32(mesh.positions[ib]);
            let c = Vec3::from_f32(mesh.positions[ic]);
            volume += a.dot(b.cross(c)) / 6.0;
        }
        volume
    }

    fn assert_unit_normals(mesh: &TriMesh) {
        if mesh.positions.is_empty() {
            return;
        }
        assert_eq!(mesh.normals.len(), mesh.positions.len());
        for n in &mesh.normals {
            let len = Vec3::from_f32(*n).length();
            assert!((len - 1.0).abs() < 1e-5, "normal length {len}");
            assert!(len.is_finite());
        }
    }

    fn has_vertex(mesh: &TriMesh, target: Vec3) -> bool {
        mesh.positions
            .iter()
            .any(|p| Vec3::from_f32(*p).distance(target) < 1e-5)
    }

    /// Open-topped box: bottom + 4 walls, no top face (volume 64 when capped).
    fn open_top_box() -> TriMesh {
        let mut m = TriMesh::new("OpenBox");
        // bottom (-Z), outward -Z winding as in make_box
        m.add_quad(
            Vec3::new(-2.0, -2.0, -2.0),
            Vec3::new(-2.0, 2.0, -2.0),
            Vec3::new(2.0, 2.0, -2.0),
            Vec3::new(2.0, -2.0, -2.0),
        );
        // front (-Y) without its top counterpart change: make_box front
        m.add_quad(
            Vec3::new(-2.0, -2.0, -2.0),
            Vec3::new(2.0, -2.0, -2.0),
            Vec3::new(2.0, -2.0, 2.0),
            Vec3::new(-2.0, -2.0, 2.0),
        );
        // back (+Y)
        m.add_quad(
            Vec3::new(2.0, 2.0, -2.0),
            Vec3::new(-2.0, 2.0, -2.0),
            Vec3::new(-2.0, 2.0, 2.0),
            Vec3::new(2.0, 2.0, 2.0),
        );
        // left (-X)
        m.add_quad(
            Vec3::new(-2.0, -2.0, -2.0),
            Vec3::new(-2.0, -2.0, 2.0),
            Vec3::new(-2.0, 2.0, 2.0),
            Vec3::new(-2.0, 2.0, -2.0),
        );
        // right (+X)
        m.add_quad(
            Vec3::new(2.0, 2.0, -2.0),
            Vec3::new(2.0, 2.0, 2.0),
            Vec3::new(2.0, -2.0, 2.0),
            Vec3::new(2.0, -2.0, -2.0),
        );
        m.compute_flat_normals();
        m
    }

    // --- boolean_split / union_many / wire_cut ------------------------

    #[test]
    fn boolean_split_partitions_volume() {
        let outer = make_box(4.0, 4.0, 4.0, Vec3::zero());
        let shaft = make_box(2.0, 2.0, 6.0, Vec3::zero());
        let (outside, inside) = boolean_split(&outer, &shaft);
        approx(signed_volume(&outside), 48.0, 0.1);
        approx(signed_volume(&inside), 16.0, 0.1);
        approx(
            signed_volume(&outside) + signed_volume(&inside),
            64.0,
            0.1,
        );
        assert_unit_normals(&outside);
        assert_unit_normals(&inside);
    }

    #[test]
    fn boolean_split_disjoint_and_empty() {
        let a = make_box(2.0, 2.0, 2.0, Vec3::new(-5.0, 0.0, 0.0));
        let b = make_box(2.0, 2.0, 2.0, Vec3::new(5.0, 0.0, 0.0));
        let (outside, inside) = boolean_split(&a, &b);
        approx(signed_volume(&outside), 8.0, 0.1);
        assert_eq!(inside.triangle_count(), 0);

        let empty = TriMesh::new("Empty");
        let (out2, in2) = boolean_split(&a, &empty);
        approx(signed_volume(&out2), 8.0, 1e-6);
        assert_eq!(in2.triangle_count(), 0);
        let (out3, in3) = boolean_split(&empty, &b);
        assert_eq!(out3.triangle_count(), 0);
        assert_eq!(in3.triangle_count(), 0);
    }

    #[test]
    fn boolean_union_many_three_boxes() {
        let boxes = vec![
            make_box(2.0, 2.0, 2.0, Vec3::new(-0.5, 0.0, 0.0)),
            make_box(2.0, 2.0, 2.0, Vec3::new(0.5, 0.0, 0.0)),
            make_box(2.0, 2.0, 2.0, Vec3::new(1.5, 0.0, 0.0)),
        ];
        // Union spans x in [-1.5, 2.5]: 4 * 2 * 2 = 16.
        let united = boolean_union_many(&boxes);
        approx(signed_volume(&united), 16.0, 0.1);
        assert_unit_normals(&united);
    }

    #[test]
    fn boolean_union_many_empty_and_single() {
        let empty_result = boolean_union_many(&[]);
        assert_eq!(empty_result.triangle_count(), 0);
        assert_eq!(empty_result.name, "BooleanUnionMany");

        let single = make_box(2.0, 3.0, 4.0, Vec3::zero());
        let only = boolean_union_many(&[TriMesh::new("E"), single.clone()]);
        assert_eq!(only.triangle_count(), single.triangle_count());
        approx(signed_volume(&only), 24.0, 1e-6);
    }

    #[test]
    fn wire_cut_square_wire_splits_box() {
        let mesh = make_box(4.0, 4.0, 4.0, Vec3::zero());
        let wire = Curve {
            points: vec![
                Vec3::new(-1.0, -1.0, 0.0),
                Vec3::new(1.0, -1.0, 0.0),
                Vec3::new(1.0, 1.0, 0.0),
                Vec3::new(-1.0, 1.0, 0.0),
            ],
            closed: true,
            kind: crate::CurveKind::Polygon,
        };
        let (inside, outside) = wire_cut(&mesh, &wire);
        // Central 2x2 column through the 4-high box has volume 16.
        approx(signed_volume(&inside), 16.0, 0.1);
        approx(signed_volume(&outside), 48.0, 0.1);
        assert_unit_normals(&inside);
        assert_unit_normals(&outside);
    }

    #[test]
    fn wire_cut_degenerate_wire_is_noop() {
        let mesh = make_box(2.0, 2.0, 2.0, Vec3::zero());
        let wire = Curve::line(Vec3::zero(), Vec3::unit_x());
        let (inside, outside) = wire_cut(&mesh, &wire);
        assert_eq!(inside.triangle_count(), 0);
        assert_eq!(outside.triangle_count(), mesh.triangle_count());
        approx(signed_volume(&outside), 8.0, 1e-6);
    }

    // --- fillet / chamfer ---------------------------------------------

    #[test]
    fn chamfer_box_reduces_volume_keeps_bbox() {
        let mesh = make_box(4.0, 4.0, 4.0, Vec3::zero());
        let chamfered = chamfer_mesh_edges(&mesh, 0.5);
        let vol = signed_volume(&chamfered);
        assert!(vol > 30.0 && vol < 64.0, "chamfer volume {vol}");
        assert!(chamfered.triangle_count() > mesh.triangle_count());
        let bbox = chamfered.bounding_box();
        approx(bbox.min.x, -2.0, 1e-5);
        approx(bbox.max.x, 2.0, 1e-5);
        approx(bbox.max.z, 2.0, 1e-5);
        assert_unit_normals(&chamfered);
        for p in &chamfered.positions {
            let v = Vec3::from_f32(*p);
            assert!(v.x.is_finite() && v.y.is_finite() && v.z.is_finite());
        }
    }

    #[test]
    fn fillet_box_beats_chamfer_on_volume() {
        let mesh = make_box(4.0, 4.0, 4.0, Vec3::zero());
        // 90-degree edges: radius 0.5 fillet and 0.5 chamfer share the
        // same tangent distance, but the arc bulges past the chord.
        let filleted = fillet_mesh_edges(&mesh, 0.5, 4);
        let chamfered = chamfer_mesh_edges(&mesh, 0.5);
        let vf = signed_volume(&filleted).abs();
        let vc = signed_volume(&chamfered).abs();
        assert!(vf < 64.0, "fillet volume {vf} must drop material");
        assert!(vf > vc, "fillet {vf} should exceed chamfer {vc}");
        assert!(filleted.triangle_count() > chamfered.triangle_count());
        assert_unit_normals(&filleted);
    }

    #[test]
    fn fillet_invalid_radius_is_noop() {
        let mesh = make_box(2.0, 2.0, 2.0, Vec3::zero());
        for radius in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            let out = fillet_mesh_edges(&mesh, radius, 4);
            assert_eq!(out.triangle_count(), mesh.triangle_count());
            approx(signed_volume(&out), 8.0, 1e-5);
        }
        let out = chamfer_mesh_edges(&mesh, 0.0);
        assert_eq!(out.triangle_count(), mesh.triangle_count());
    }

    // --- shell ----------------------------------------------------------

    #[test]
    fn shell_closed_box_has_cavity() {
        let mesh = make_box(4.0, 4.0, 4.0, Vec3::zero());
        let shelled = shell_mesh(&mesh, 0.5);
        // Outer 64 minus inner 3x3x3 cavity (27) = 37.
        approx(signed_volume(&shelled), 37.0, 0.1);
        assert_eq!(shelled.triangle_count(), 24);
        let bbox = shelled.bounding_box();
        approx(bbox.max.z, 2.0, 1e-5);
        assert_unit_normals(&shelled);
    }

    #[test]
    fn shell_open_plane_becomes_slab() {
        let sheet = make_plane_surface(4.0, 2.0, Vec3::new(10.0, 20.0, 30.0));
        let shelled = shell_mesh(&sheet, 0.2);
        // Area 8 x thickness 0.2 = 1.6, plus 4 rim walls (8 triangles).
        approx(signed_volume(&shelled).abs(), 1.6, 1e-4);
        assert_eq!(shelled.triangle_count(), 12);
        let bbox = shelled.bounding_box();
        approx(bbox.size().z, 0.2, 1e-5);
        assert_unit_normals(&shelled);
    }

    #[test]
    fn shell_invalid_thickness_is_noop() {
        let mesh = make_box(2.0, 2.0, 2.0, Vec3::zero());
        for t in [0.0, -0.5, f64::NAN] {
            let out = shell_mesh(&mesh, t);
            assert_eq!(out.triangle_count(), mesh.triangle_count());
        }
    }

    // --- merge coplanar / cap holes -------------------------------------

    #[test]
    fn merge_coplanar_grid_plane_collapses_triangles() {
        // 2x2 grid of unit quads in the z=0 plane: 8 triangles, area 4.
        let mut m = TriMesh::new("Grid");
        for gx in [0.0, 1.0] {
            for gy in [0.0, 1.0] {
                m.add_quad(
                    Vec3::new(gx, gy, 0.0),
                    Vec3::new(gx + 1.0, gy, 0.0),
                    Vec3::new(gx + 1.0, gy + 1.0, 0.0),
                    Vec3::new(gx, gy + 1.0, 0.0),
                );
            }
        }
        m.compute_flat_normals();
        assert_eq!(m.triangle_count(), 8);
        let merged = merge_all_coplanar_faces(&m);
        assert!(merged.triangle_count() < 8, "merged {}", merged.triangle_count());
        let (_, area) = mesh_volume_and_area(&merged);
        approx(area, 4.0, 1e-5);
        assert_unit_normals(&merged);
    }

    #[test]
    fn merge_coplanar_box_keeps_volume() {
        let mesh = make_box(2.0, 3.0, 4.0, Vec3::zero());
        let merged = merge_all_coplanar_faces(&mesh);
        approx(signed_volume(&merged), 24.0, 1e-4);
        let (_, area) = mesh_volume_and_area(&merged);
        approx(area, 52.0, 1e-4);
        assert_eq!(merged.triangle_count(), 12);
    }

    #[test]
    fn cap_planar_holes_closes_open_box() {
        let open = open_top_box();
        assert_eq!(open.triangle_count(), 10);
        let capped = cap_planar_mesh_holes(&open);
        assert!(capped.triangle_count() > open.triangle_count());
        approx(signed_volume(&capped), 64.0, 1e-4);
        assert_unit_normals(&capped);
        // Capping again adds nothing.
        let again = cap_planar_mesh_holes(&capped);
        assert_eq!(again.triangle_count(), capped.triangle_count());
    }

    #[test]
    fn cap_planar_holes_skips_nonplanar_loops() {
        // Tube between two saddle (non-planar) square loops.
        let top = [
            Vec3::new(0.0, 0.0, 1.0),
            Vec3::new(1.0, 0.0, 2.0),
            Vec3::new(1.0, 1.0, 1.0),
            Vec3::new(0.0, 1.0, 2.0),
        ];
        let bottom = top.map(|p| p - Vec3::new(0.0, 0.0, 2.0));
        let mut m = TriMesh::new("SaddleTube");
        for i in 0..4 {
            let j = (i + 1) % 4;
            m.add_quad(top[i], top[j], bottom[j], bottom[i]);
        }
        m.compute_flat_normals();
        let before = m.triangle_count();
        let capped = cap_planar_mesh_holes(&m);
        assert_eq!(capped.triangle_count(), before);
    }

    // --- face along normal / rotate face --------------------------------

    #[test]
    fn move_face_along_normal_grows_box() {
        let mesh = make_box(4.0, 6.0, 8.0, Vec3::zero());
        // Top face = triangles 2 and 3 (+Z).
        let moved = move_face_along_normal(&mesh, &[2, 3], 2.0);
        approx(signed_volume(&moved), 240.0, 1e-4);
        approx(moved.bounding_box().max.z, 6.0, 1e-5);
        assert_eq!(moved.triangle_count(), mesh.triangle_count());
        assert_unit_normals(&moved);

        let lowered = move_face_along_normal(&mesh, &[2, 3], -1.0);
        approx(signed_volume(&lowered), 168.0, 1e-4);
    }

    #[test]
    fn move_face_along_normal_invalid_is_noop() {
        let mesh = make_box(2.0, 2.0, 2.0, Vec3::zero());
        let out = move_face_along_normal(&mesh, &[999], 5.0);
        assert_eq!(out.positions, mesh.positions);
        let out = move_face_along_normal(&mesh, &[2], f64::NAN);
        assert_eq!(out.positions, mesh.positions);
    }

    #[test]
    fn rotate_face_region_quarter_turn() {
        let mesh = make_box(4.0, 6.0, 8.0, Vec3::zero());
        let rotated = rotate_face_region(
            &mesh,
            &[2, 3],
            Vec3::new(0.0, 0.0, 4.0),
            Vec3::unit_z(),
            90.0,
        );
        assert_eq!(rotated.triangle_count(), mesh.triangle_count());
        // Corner (2, 3, 4) rotated 90 degrees about Z through the
        // face centroid lands at (-3, 2, 4).
        assert!(has_vertex(&rotated, Vec3::new(-3.0, 2.0, 4.0)));
        assert_unit_normals(&rotated);
    }

    #[test]
    fn rotate_face_region_zero_axis_is_noop() {
        let mesh = make_box(2.0, 2.0, 2.0, Vec3::zero());
        let out = rotate_face_region(&mesh, &[2, 3], Vec3::zero(), Vec3::zero(), 90.0);
        assert_eq!(out.positions, mesh.positions);
        let out = rotate_face_region(&mesh, &[], Vec3::zero(), Vec3::unit_z(), 90.0);
        assert_eq!(out.positions, mesh.positions);
    }
}
