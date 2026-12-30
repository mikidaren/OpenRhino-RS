//! Rhino 9 SubD extra kernels (Wave R9-2A): ellipsoid and truncated
//! cone primitives, two-rail sweep, radial radiate, edge spin /
//! expand, face packing, repair, hole fill, symmetry removal, a
//! single-edge crease helper and SubD-edge to NURBS-curve conversion.
//!
//! All operations work on the control cage (`SubDMesh`) in the same
//! style as `ops.rs` / `ops_v9.rs`: inputs are validated, faces stay
//! simple ordered loops, and creases are pruned to edges that still
//! exist in the result. Function names in this module are prefixed
//! `subd_*_v9x`-style distinct from the earlier modules except where
//! the task specification names them exactly; there is no collision
//! with `ops.rs` / `ops_v9.rs` symbols (the public names below are
//! `subd_ellipsoid`, `subd_truncated_cone`, `subd_sweep2`,
//! `subd_radiate`, `subd_spin_edge`, `subd_expand_edges`,
//! `subd_pack_faces`, `subd_repair`, `subd_fill_hole`,
//! `subd_remove_symmetry`, `subd_crease_edge` and
//! `subd_to_nurbs_curves`, plus the `subd_radiate_find` alias).

use crate::mesh::{clamp_sharpness, face_center_of, face_normal_of};
use crate::{edge_key, SubDError, SubDMesh, SubDResult};
use tomo_geom::Vec3;
use std::collections::{HashMap, HashSet};

// ---------------------------------------------------------------------
// Shared helpers (x_-prefixed to stay clear of the other modules)
// ---------------------------------------------------------------------

fn x_invalid(msg: impl Into<String>) -> SubDError {
    SubDError::InvalidParameter(msg.into())
}

fn x_finite(p: Vec3) -> bool {
    p.x.is_finite() && p.y.is_finite() && p.z.is_finite()
}

fn x_directed_edges(face: &[usize]) -> Vec<(usize, usize)> {
    if face.len() < 2 {
        return Vec::new();
    }
    (0..face.len())
        .map(|i| (face[i], face[(i + 1) % face.len()]))
        .collect()
}

fn x_clean_loop(input: &[usize]) -> Option<Vec<usize>> {
    let mut out: Vec<usize> = Vec::with_capacity(input.len());
    for &v in input {
        if out.last() != Some(&v) {
            out.push(v);
        }
    }
    while out.len() > 1 && out.first() == out.last() {
        out.pop();
    }
    if out.len() < 3 {
        return None;
    }
    let unique: HashSet<usize> = out.iter().copied().collect();
    if unique.len() != out.len() {
        return None;
    }
    Some(out)
}

fn x_edge_set(faces: &[Vec<usize>]) -> HashSet<(usize, usize)> {
    let mut set = HashSet::new();
    for face in faces {
        for (a, b) in x_directed_edges(face) {
            if a != b {
                set.insert(edge_key(a, b));
            }
        }
    }
    set
}

fn x_centroid(points: &[Vec3]) -> Vec3 {
    if points.is_empty() {
        Vec3::zero()
    } else {
        points
            .iter()
            .fold(Vec3::zero(), |acc, p| acc + *p)
            .scale(1.0 / points.len() as f64)
    }
}

/// Orthonormal basis `(u, v)` perpendicular to `axis`, `u x v = axis`.
fn x_perp_basis(axis: Vec3) -> (Vec3, Vec3) {
    let axis = axis.normalize();
    let axis = if axis == Vec3::zero() {
        Vec3::unit_z()
    } else {
        axis
    };
    let helper = if axis.x.abs() <= axis.y.abs() && axis.x.abs() <= axis.z.abs() {
        Vec3::unit_x()
    } else if axis.y.abs() <= axis.z.abs() {
        Vec3::unit_y()
    } else {
        Vec3::unit_z()
    };
    let u = helper.cross(axis).normalize();
    let u = if u == Vec3::zero() {
        Vec3::unit_x()
    } else {
        u
    };
    let v = axis.cross(u);
    (u, v)
}

fn x_newell_len(vertices: &[Vec3], face: &[usize]) -> f64 {
    let mut sum = Vec3::zero();
    for (a, b) in x_directed_edges(face) {
        if a < vertices.len() && b < vertices.len() {
            sum = sum + vertices[a].cross(vertices[b]);
        }
    }
    sum.length()
}

/// Resamples an open polyline to `target` points by arc length.
fn x_resample_open(points: &[Vec3], target: usize) -> Vec<Vec3> {
    if points.is_empty() || target == 0 {
        return Vec::new();
    }
    if target == 1 || points.len() == 1 {
        return vec![points[0]; target];
    }
    if points.len() == target {
        return points.to_vec();
    }
    let mut cumulative = vec![0.0_f64];
    let mut total = 0.0;
    for w in points.windows(2) {
        total += w[0].distance(w[1]);
        cumulative.push(total);
    }
    if total <= 0.0 {
        return vec![points[0]; target];
    }
    let mut out = Vec::with_capacity(target);
    let mut seg = 0_usize;
    for k in 0..target {
        let dist = total * k as f64 / (target - 1) as f64;
        while seg + 1 < points.len() - 1 && cumulative[seg + 1] < dist {
            seg += 1;
        }
        let seg_len = cumulative[seg + 1] - cumulative[seg];
        let t = if seg_len > 0.0 {
            ((dist - cumulative[seg]) / seg_len).clamp(0.0, 1.0)
        } else {
            0.0
        };
        out.push(points[seg].lerp(points[seg + 1], t));
    }
    out
}

fn x_check_vertex(mesh: &SubDMesh, v: usize) -> SubDResult<()> {
    if v >= mesh.vertices.len() {
        Err(SubDError::InvalidVertexIndex(v))
    } else {
        Ok(())
    }
}

fn x_check_edge(mesh: &SubDMesh, a: usize, b: usize) -> SubDResult<()> {
    if a == b {
        return Err(SubDError::InvalidEdge(a, b));
    }
    x_check_vertex(mesh, a)?;
    x_check_vertex(mesh, b)?;
    if !x_edge_set(&mesh.faces).contains(&edge_key(a, b)) {
        return Err(SubDError::InvalidEdge(a, b));
    }
    Ok(())
}

// ---------------------------------------------------------------------
// 1. Ellipsoid primitive (Rhino `SubDEllipsoid`)
// ---------------------------------------------------------------------

/// Rhino `SubDEllipsoid`: a closed quad-cube ellipsoid centred at
/// `center` with the given (positive, finite) semi-axis radii.
/// Built by scaling the unit quad-cube sphere component-wise, so the
/// result is closed and every vertex satisfies
/// `((x-cx)/rx)^2 + ((y-cy)/ry)^2 + ((z-cz)/rz)^2 == 1`.
pub fn subd_ellipsoid(center: Vec3, radii: Vec3) -> SubDResult<SubDMesh> {
    if !x_finite(center) || !x_finite(radii) {
        return Err(x_invalid("ellipsoid centre and radii must be finite"));
    }
    if radii.x <= 0.0 || radii.y <= 0.0 || radii.z <= 0.0 {
        return Err(x_invalid("ellipsoid radii must be positive"));
    }
    let mut mesh = SubDMesh::subd_sphere(center, 1.0);
    mesh.name = "SubD Ellipsoid".to_string();
    for p in &mut mesh.vertices {
        let d = *p - center;
        *p = center
            + Vec3::new(d.x * radii.x, d.y * radii.y, d.z * radii.z);
    }
    mesh.validate()?;
    Ok(mesh)
}

// ---------------------------------------------------------------------
// 2. Truncated cone primitive (Rhino `SubDTruncatedCone`)
// ---------------------------------------------------------------------

/// Rhino `SubDTruncatedCone`: a closed quad cage frustum rising
/// `height` along +Z from `base` (the bottom centre), with
/// `radius_bottom` at the base ring linearly interpolated to
/// `radius_top` at the top ring. Both radii must be positive and
/// finite, `height` finite and non-zero, `sides >= 3` and
/// `height_segs >= 1`. Bottom and top rims are sharp creases,
/// mirroring the SubD cylinder primitive.
pub fn subd_truncated_cone(
    base: Vec3,
    radius_bottom: f64,
    radius_top: f64,
    height: f64,
    sides: usize,
    height_segs: usize,
) -> SubDResult<SubDMesh> {
    if !x_finite(base) {
        return Err(x_invalid("truncated cone base must be finite"));
    }
    if !radius_bottom.is_finite() || radius_bottom <= 0.0 {
        return Err(x_invalid("truncated cone bottom radius must be finite and positive"));
    }
    if !radius_top.is_finite() || radius_top <= 0.0 {
        return Err(x_invalid("truncated cone top radius must be finite and positive"));
    }
    if !height.is_finite() || height == 0.0 {
        return Err(x_invalid("truncated cone height must be finite and non-zero"));
    }
    if sides < 3 {
        return Err(x_invalid("truncated cone needs at least 3 sides"));
    }
    if height_segs == 0 {
        return Err(x_invalid("truncated cone needs at least 1 height segment"));
    }
    let count_error = || x_invalid("truncated cone output count is not representable");
    let capacity_error = || x_invalid("truncated cone output cannot be allocated");
    let vertices = height_segs.checked_add(1).and_then(|n| n.checked_mul(sides))
        .ok_or_else(count_error)?;
    let faces = height_segs.checked_mul(sides).and_then(|n| n.checked_add(2))
        .ok_or_else(count_error)?;
    let mut mesh = SubDMesh::new("SubD Truncated Cone");
    mesh.vertices.try_reserve_exact(vertices).map_err(|_| capacity_error())?;
    mesh.faces.try_reserve_exact(faces).map_err(|_| capacity_error())?;
    mesh.creases.try_reserve(2 * sides).map_err(|_| capacity_error())?;
    for level in 0..=height_segs {
        let t = level as f64 / height_segs as f64;
        let radius = radius_bottom + (radius_top - radius_bottom) * t;
        let z = height * t;
        for side in 0..sides {
            let angle = 2.0 * std::f64::consts::PI * side as f64 / sides as f64;
            let (sin, cos) = angle.sin_cos();
            mesh.add_vertex(base + Vec3::new(radius * cos, radius * sin, z));
        }
    }
    for level in 0..height_segs {
        let bottom = level * sides;
        let top = bottom + sides;
        for side in 0..sides {
            let next = (side + 1) % sides;
            let mut quad = Vec::new();
            quad.try_reserve_exact(4).map_err(|_| capacity_error())?;
            quad.extend([bottom + side, bottom + next, top + next, top + side]);
            mesh.faces.push(quad);
        }
    }
    let last = vertices - sides;
    for start in [0, last] {
        let mut cap = Vec::new();
        cap.try_reserve_exact(sides).map_err(|_| capacity_error())?;
        cap.extend(start..start + sides);
        if start == 0 {
            cap.reverse();
        }
        mesh.faces.push(cap);
        for side in 0..sides {
            let a = start + side;
            let b = start + (side + 1) % sides;
            mesh.creases.insert(edge_key(a, b), 1.0);
        }
    }
    mesh.validate()?;
    Ok(mesh)
}

// ---------------------------------------------------------------------
// 3. Two-rail sweep (Rhino `Sweep2SubD`)
// ---------------------------------------------------------------------

/// Rhino `Sweep2SubD`: sweeps the closed `profile` ring along `rail`
/// while `guide_rail` (resampled by arc length to the rail station
/// count) controls the ring orientation: at each station the local
/// "up" direction is the projected `guide - rail` offset. The
/// profile is treated as offsets about its own centroid, so a
/// profile placed at the rail start is reproduced exactly at the
/// first station. Parallel-transport style projection of the
/// previous up vector is used when a guide offset degenerates.
pub fn subd_sweep2(
    rail: &[Vec3],
    guide_rail: &[Vec3],
    profile: &[Vec3],
) -> SubDResult<SubDMesh> {
    if rail.iter().any(|p| !x_finite(*p))
        || guide_rail.iter().any(|p| !x_finite(*p))
        || profile.iter().any(|p| !x_finite(*p))
    {
        return Err(x_invalid("sweep2 points must be finite"));
    }
    let mut stations: Vec<Vec3> = Vec::new();
    for &p in rail {
        if stations
            .last()
            .map(|q: &Vec3| q.distance(p) > 1e-12)
            .unwrap_or(true)
        {
            stations.push(p);
        }
    }
    if stations.len() < 2 {
        return Err(x_invalid("sweep2 needs a rail with at least 2 distinct points"));
    }
    if guide_rail.len() < 2 {
        return Err(x_invalid("sweep2 needs a guide rail with at least 2 points"));
    }
    let mut prof: Vec<Vec3> = profile.to_vec();
    if prof.len() >= 4
        && prof.first().unwrap().distance(*prof.last().unwrap()) <= 1e-7
    {
        prof.pop();
    }
    if prof.len() < 3 {
        return Err(x_invalid("sweep2 profile needs at least 3 points"));
    }
    let centroid = x_centroid(&prof);
    let prof_radius = prof
        .iter()
        .map(|p| p.distance(centroid))
        .fold(0.0_f64, f64::max);
    if prof_radius <= 0.0 {
        return Err(x_invalid("sweep2 profile is degenerate (zero radius)"));
    }
    let guide = x_resample_open(guide_rail, stations.len());

    let tangent_at = |i: usize, pts: &[Vec3]| -> Vec3 {
        if i == 0 {
            (pts[1] - pts[0]).normalize()
        } else if i + 1 == pts.len() {
            (pts[pts.len() - 1] - pts[pts.len() - 2]).normalize()
        } else {
            (pts[i + 1] - pts[i - 1]).normalize()
        }
    };

    let t0 = tangent_at(0, &stations);
    let t0 = if t0 == Vec3::zero() {
        Vec3::unit_z()
    } else {
        t0
    };
    let (_, v0) = x_perp_basis(t0);
    let guide0 = guide[0] - stations[0];
    let mut up = (guide0 - t0.scale(guide0.dot(t0))).normalize();
    if up == Vec3::zero() {
        up = v0;
    }
    let side0 = up.cross(t0);
    let components: Vec<(f64, f64, f64)> = prof
        .iter()
        .map(|&p| {
            let rel = p - centroid;
            (rel.dot(side0), rel.dot(up), rel.dot(t0))
        })
        .collect();

    let mut mesh = SubDMesh::new("SubD Sweep2");
    let mut rows: Vec<Vec<usize>> = Vec::with_capacity(stations.len());
    let mut prev_up = up;
    for (i, &station) in stations.iter().enumerate() {
        let tangent = tangent_at(i, &stations);
        let tangent = if tangent == Vec3::zero() { t0 } else { tangent };
        let guide_dir = guide[i] - station;
        let mut station_up =
            (guide_dir - tangent.scale(guide_dir.dot(tangent))).normalize();
        if station_up == Vec3::zero() {
            station_up = (prev_up - tangent.scale(prev_up.dot(tangent))).normalize();
        }
        if station_up == Vec3::zero() {
            let (_, bv) = x_perp_basis(tangent);
            station_up = bv;
        }
        prev_up = station_up;
        let side = station_up.cross(tangent);
        let mut row = Vec::with_capacity(components.len());
        for &(cu, cv, ct) in &components {
            let point = station
                + side.scale(cu)
                + station_up.scale(cv)
                + tangent.scale(ct);
            row.push(mesh.add_vertex(point));
        }
        rows.push(row);
    }
    let n = components.len();
    for band in 0..rows.len() - 1 {
        for j in 0..n {
            let jn = (j + 1) % n;
            mesh.faces.push(vec![
                rows[band][j],
                rows[band][jn],
                rows[band + 1][jn],
                rows[band + 1][j],
            ]);
        }
    }
    mesh.validate()?;
    Ok(mesh)
}

// ---------------------------------------------------------------------
// 4. Radiate (Rhino `Radiate` / `RadiateFind`)
// ---------------------------------------------------------------------

/// Rhino `Radiate`: creates `copies` rotated copies of the whole
/// cage (including the original at angle 0) about `axis` through
/// `center`, merged into one (disjoint) cage with creases remapped
/// per copy. For a full turn (`|total_angle| >= 2*pi`, within
/// tolerance) successive copies are spaced `total_angle / copies`
/// apart so the last copy does not duplicate the first; for a
/// partial fan the copies span `total_angle` inclusively, spaced
/// `total_angle / (copies - 1)`. `copies == 1` returns a clone.
pub fn subd_radiate(
    mesh: &SubDMesh,
    center: Vec3,
    axis: Vec3,
    copies: usize,
    total_angle: f64,
) -> SubDResult<SubDMesh> {
    mesh.validate()?;
    if mesh.is_empty() {
        return Err(SubDError::EmptyMesh);
    }
    if !x_finite(center) || !x_finite(axis) {
        return Err(x_invalid("radiate centre and axis must be finite"));
    }
    if axis.length() <= 1e-12 {
        return Err(x_invalid("radiate axis must be non-zero"));
    }
    if copies == 0 {
        return Err(x_invalid("radiate needs at least 1 copy"));
    }
    if copies > 1024 {
        return Err(x_invalid("radiate copy count is unreasonably large"));
    }
    if !total_angle.is_finite() {
        return Err(x_invalid("radiate total angle must be finite"));
    }
    if copies == 1 {
        return Ok(mesh.clone());
    }
    let two_pi = 2.0 * std::f64::consts::PI;
    let full_turn = total_angle.abs() >= two_pi - 1e-9;
    let step = if full_turn {
        total_angle / copies as f64
    } else {
        total_angle / (copies - 1) as f64
    };
    let n = mesh.vertices.len();
    let mut result = SubDMesh {
        name: format!("{} Radiate", mesh.name),
        vertices: Vec::with_capacity(n * copies),
        faces: Vec::with_capacity(mesh.faces.len() * copies),
        creases: HashMap::new(),
        reflect_plane: None,
    };
    for k in 0..copies {
        let theta = step * k as f64;
        let offset = result.vertices.len();
        for &p in &mesh.vertices {
            let rotated = (p - center).rotate_axis(axis, theta) + center;
            result.vertices.push(rotated);
        }
        for face in &mesh.faces {
            result
                .faces
                .push(face.iter().map(|&v| v + offset).collect());
        }
        for (&(a, b), &sharpness) in &mesh.creases {
            result.creases.insert(edge_key(a + offset, b + offset), sharpness);
        }
        let _ = n;
    }
    result.validate()?;
    Ok(result)
}

/// Alias for [`subd_radiate`] under Rhino's `RadiateFind` name.
pub fn subd_radiate_find(
    mesh: &SubDMesh,
    center: Vec3,
    axis: Vec3,
    copies: usize,
    total_angle: f64,
) -> SubDResult<SubDMesh> {
    subd_radiate(mesh, center, axis, copies, total_angle)
}

// ---------------------------------------------------------------------
// 5. Spin edge (Rhino `SpinSubDEdge`)
// ---------------------------------------------------------------------

/// Rhino `SpinSubDEdge`: spins edge `(a, b)` across its first
/// incident face to that face's opposite edge. The endpoints `a`
/// and `b` exchange positions with the two opposite-edge vertices
/// (`a` takes the position of the vertex following `b` in the
/// face, `b` takes the position of the vertex preceding `a`), so
/// topology, face count and creases are unchanged while the edge
/// itself lands on the opposite side of the face. Faces with
/// fewer than 4 vertices have no distinct opposite edge and are
/// rejected.
pub fn subd_spin_edge(
    mesh: &SubDMesh,
    a: usize,
    b: usize,
) -> SubDResult<SubDMesh> {
    mesh.validate()?;
    if mesh.is_empty() {
        return Err(SubDError::EmptyMesh);
    }
    if a == b {
        return Err(SubDError::InvalidEdge(a, b));
    }
    x_check_vertex(mesh, a)?;
    x_check_vertex(mesh, b)?;
    let (face_index, edge_start, forward) = mesh
        .faces
        .iter()
        .enumerate()
        .find_map(|(i, face)| {
            let n = face.len();
            (0..n).find_map(|k| match (face[k], face[(k + 1) % n]) {
                pair if pair == (a, b) => Some((i, k, true)),
                pair if pair == (b, a) => Some((i, k, false)),
                _ => None,
            })
        })
        .ok_or(SubDError::InvalidEdge(a, b))?;
    let face = &mesh.faces[face_index];
    let n = face.len();
    if n < 4 {
        return Err(SubDError::DegenerateFace(face_index));
    }
    // Keep the actual matched edge occurrence, including a wrap across the face start.
    let after = face[(edge_start + 2) % n];
    let before = face[(edge_start + n - 1) % n];
    let (succ, pred) = if forward { (after, before) } else { (before, after) };
    if succ == pred || succ == b || pred == a {
        return Err(SubDError::DegenerateFace(face_index));
    }
    let mut result = mesh.clone();
    let pa = mesh.vertices[a];
    let pb = mesh.vertices[b];
    let p_succ = mesh.vertices[succ];
    let p_pred = mesh.vertices[pred];
    result.vertices[a] = p_succ;
    result.vertices[succ] = pa;
    result.vertices[b] = p_pred;
    result.vertices[pred] = pb;
    // Note: a/succ and b/pred positions are swapped pairwise, which
    // preserves the multiset of cage points; only the edge moves.
    let _ = (pa, pb, p_succ, p_pred);
    Ok(result)
}

// ---------------------------------------------------------------------
// 6. Expand edges (Rhino `ExpandSubDEdges`)
// ---------------------------------------------------------------------

/// Rhino `ExpandSubDEdges`: lengthens (positive `distance`) or
/// shortens (negative `distance`) every listed edge by moving each
/// endpoint away from / toward the edge midpoint along the edge
/// direction by `distance`. A vertex touched by several listed
/// edges receives the average of its per-edge displacements.
/// An empty edge list returns a clone; every listed edge must be
/// a real cage edge.
pub fn subd_expand_edges(
    mesh: &SubDMesh,
    edges: &[(usize, usize)],
    distance: f64,
) -> SubDResult<SubDMesh> {
    mesh.validate()?;
    if mesh.is_empty() {
        return Err(SubDError::EmptyMesh);
    }
    if !distance.is_finite() {
        return Err(x_invalid("expand distance must be finite"));
    }
    if edges.is_empty() {
        return Ok(mesh.clone());
    }
    let live = x_edge_set(&mesh.faces);
    for &(a, b) in edges {
        if a == b {
            return Err(SubDError::InvalidEdge(a, b));
        }
        x_check_vertex(mesh, a)?;
        x_check_vertex(mesh, b)?;
        if !live.contains(&edge_key(a, b)) {
            return Err(SubDError::InvalidEdge(a, b));
        }
    }
    let mut displacement = vec![Vec3::zero(); mesh.vertices.len()];
    let mut hits = vec![0_usize; mesh.vertices.len()];
    for &(a, b) in edges {
        let pa = mesh.vertices[a];
        let pb = mesh.vertices[b];
        let dir = (pb - pa).normalize();
        if dir == Vec3::zero() {
            continue;
        }
        displacement[a] = displacement[a] - dir.scale(distance);
        displacement[b] = displacement[b] + dir.scale(distance);
        hits[a] += 1;
        hits[b] += 1;
    }
    let mut result = mesh.clone();
    for v in 0..result.vertices.len() {
        if hits[v] > 0 {
            let avg = displacement[v].scale(1.0 / hits[v] as f64);
            result.vertices[v] = result.vertices[v] + avg;
        }
    }
    Ok(result)
}

// ---------------------------------------------------------------------
// 7. Pack faces (Rhino `PackSubDFaces`)
// ---------------------------------------------------------------------

/// Rhino `PackSubDFaces`: extracts the listed faces (duplicated,
/// unwelded) and shelf-packs their flattened shapes onto the XY
/// plane (`z = 0`) in the given order, preserving each face's
/// local shape via projection onto its own face plane. Shelf width
/// is `sqrt(total packed area)` (at least the widest face) with a
/// small gap derived from that width between faces, so packed
/// face bounding boxes do not overlap. Creases on packed face
/// perimeters are carried over. Duplicate face indices are
/// ignored after their first occurrence.
pub fn subd_pack_faces(
    mesh: &SubDMesh,
    face_indices: &[usize],
) -> SubDResult<SubDMesh> {
    mesh.validate()?;
    if mesh.is_empty() {
        return Err(SubDError::EmptyMesh);
    }
    if face_indices.is_empty() {
        return Err(x_invalid("pack faces needs at least one face"));
    }
    let mut seen = HashSet::new();
    let mut selected: Vec<usize> = Vec::new();
    for &fi in face_indices {
        if fi >= mesh.faces.len() {
            return Err(SubDError::InvalidFaceIndex(fi));
        }
        if seen.insert(fi) {
            selected.push(fi);
        }
    }

    // Flatten each face into local 2D coordinates + bounding box.
    struct FlatFace {
        local: Vec<(f64, f64)>,
        width: f64,
        height: f64,
        min_x: f64,
        min_y: f64,
    }
    let mut flats: Vec<FlatFace> = Vec::with_capacity(selected.len());
    let mut total_area = 0.0_f64;
    let mut max_w = 0.0_f64;
    for &fi in &selected {
        let face = &mesh.faces[fi];
        if face.len() < 3 {
            return Err(SubDError::DegenerateFace(fi));
        }
        let center = face_center_of(&mesh.vertices, face);
        // u: first non-degenerate edge direction of the face.
        let mut u = Vec3::zero();
        for (x, y) in x_directed_edges(face) {
            let d = mesh.vertices[y] - mesh.vertices[x];
            if d.length() > 0.0 {
                u = d.normalize();
                break;
            }
        }
        if u == Vec3::zero() {
            return Err(SubDError::DegenerateFace(fi));
        }
        let normal = face_normal_of(&mesh.vertices, face);
        let v_axis = if normal == Vec3::zero() {
            x_perp_basis(u).1
        } else {
            normal.normalize().cross(u).normalize()
        };
        let v_axis = if v_axis == Vec3::zero() {
            x_perp_basis(u).1
        } else {
            v_axis
        };
        let mut local: Vec<(f64, f64)> = Vec::with_capacity(face.len());
        let (mut min_x, mut max_x, mut min_y, mut max_y) =
            (f64::INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::NEG_INFINITY);
        for &vi in face {
            let d = mesh.vertices[vi] - center;
            let (lx, ly) = (d.dot(u), d.dot(v_axis));
            min_x = min_x.min(lx);
            max_x = max_x.max(lx);
            min_y = min_y.min(ly);
            max_y = max_y.max(ly);
            local.push((lx, ly));
        }
        let width = (max_x - min_x).max(0.0);
        let height = (max_y - min_y).max(0.0);
        total_area += width * height;
        max_w = max_w.max(width);
        flats.push(FlatFace {
            local,
            width,
            height,
            min_x,
            min_y,
        });
    }

    let row_target = total_area.sqrt().max(max_w).max(1e-9);
    let gap = row_target * 0.05;
    let mut result = SubDMesh::new(format!("{} Packed", mesh.name));
    let (mut cursor_x, mut cursor_y, mut row_h) = (0.0_f64, 0.0_f64, 0.0_f64);
    for (slot, &fi) in selected.iter().enumerate() {
        let flat = &flats[slot];
        if cursor_x > 0.0 && cursor_x + flat.width > row_target {
            cursor_y += row_h + gap;
            cursor_x = 0.0;
            row_h = 0.0;
        }
        let ox = cursor_x;
        let oy = cursor_y;
        let face = &mesh.faces[fi];
        let mut new_face: Vec<usize> = Vec::with_capacity(face.len());
        for &(lx, ly) in &flat.local {
            let idx = result.add_vertex(Vec3::new(
                ox + (lx - flat.min_x),
                oy + (ly - flat.min_y),
                0.0,
            ));
            new_face.push(idx);
        }
        for (x, y) in x_directed_edges(face) {
            let sharpness = mesh.crease_sharpness(x, y);
            if sharpness > 0.0 {
                let nx = new_face[face.iter().position(|&v| v == x).unwrap()];
                let ny = new_face[face.iter().position(|&v| v == y).unwrap()];
                if nx != ny {
                    result.creases.insert(edge_key(nx, ny), sharpness);
                }
            }
        }
        result.faces.push(new_face);
        cursor_x += flat.width + gap;
        row_h = row_h.max(flat.height);
    }
    result.validate()?;
    Ok(result)
}

// ---------------------------------------------------------------------
// 8. Repair (Rhino `RepairSubD`)
// ---------------------------------------------------------------------

/// Rhino `RepairSubD`: repairs a dirty cage without requiring it to
/// validate first. Vertices coincident within `tolerance` are
/// welded to their (averaged) cluster centre; faces that become
/// degenerate (too few distinct vertices, repeated vertices,
/// out-of-range indices, or zero area at tolerance scale) and
/// exact duplicate faces are dropped; unused vertices are
/// compacted out and creases are remapped and pruned to surviving
/// edges. `tolerance` must be finite and non-negative (`0.0` welds
/// only exactly coincident vertices).
pub fn subd_repair(mesh: &SubDMesh, tolerance: f64) -> SubDResult<SubDMesh> {
    if !tolerance.is_finite() || tolerance < 0.0 {
        return Err(x_invalid("repair tolerance must be finite and non-negative"));
    }
    if mesh.vertices.is_empty() && mesh.faces.is_empty() {
        return Ok(mesh.clone());
    }
    // Greedy weld clusters in vertex order.
    let mut rep_sum: Vec<Vec3> = Vec::new();
    let mut rep_count: Vec<usize> = Vec::new();
    let mut old_to_rep: Vec<usize> = vec![0; mesh.vertices.len()];
    for (i, &p) in mesh.vertices.iter().enumerate() {
        let mut found: Option<usize> = None;
        if x_finite(p) {
            for r in 0..rep_sum.len() {
                let avg = rep_sum[r].scale(1.0 / rep_count[r] as f64);
                if avg.distance(p) <= tolerance {
                    found = Some(r);
                    break;
                }
            }
        }
        match found {
            Some(r) => {
                rep_sum[r] = rep_sum[r] + p;
                rep_count[r] += 1;
                old_to_rep[i] = r;
            }
            None => {
                old_to_rep[i] = rep_sum.len();
                rep_sum.push(p);
                rep_count.push(1);
            }
        }
    }
    let rep_positions: Vec<Vec3> = rep_sum
        .iter()
        .zip(rep_count.iter())
        .map(|(s, &c)| s.scale(1.0 / c as f64))
        .collect();

    let area_threshold = tolerance * tolerance;
    let mut cleaned_faces: Vec<Vec<usize>> = Vec::new();
    let mut seen_faces: HashSet<Vec<usize>> = HashSet::new();
    for face in &mesh.faces {
        if face.is_empty() || face.iter().any(|&v| v >= mesh.vertices.len()) {
            continue;
        }
        let mapped: Vec<usize> = face.iter().map(|&v| old_to_rep[v]).collect();
        let Some(loop_face) = x_clean_loop(&mapped) else {
            continue;
        };
        if x_newell_len(&rep_positions, &loop_face) <= area_threshold {
            continue;
        }
        let mut key = loop_face.clone();
        key.sort_unstable();
        if !seen_faces.insert(key) {
            continue;
        }
        cleaned_faces.push(loop_face);
    }

    // Compact to used representatives, in representative order.
    let mut used: Vec<usize> = Vec::new();
    let mut used_set: HashSet<usize> = HashSet::new();
    for face in &cleaned_faces {
        for &r in face {
            if used_set.insert(r) {
                used.push(r);
            }
        }
    }
    used.sort_unstable();
    let remap: HashMap<usize, usize> = used
        .iter()
        .enumerate()
        .map(|(new_i, &r)| (r, new_i))
        .collect();
    let vertices: Vec<Vec3> = used.iter().map(|&r| rep_positions[r]).collect();
    let faces: Vec<Vec<usize>> = cleaned_faces
        .iter()
        .map(|f| f.iter().map(|&r| remap[&r]).collect())
        .collect();

    let mut result = SubDMesh {
        name: mesh.name.clone(),
        vertices,
        faces,
        creases: HashMap::new(),
        reflect_plane: mesh.reflect_plane,
    };
    let live = x_edge_set(&result.faces);
    for (&(a, b), &sharpness) in &mesh.creases {
        if a >= mesh.vertices.len() || b >= mesh.vertices.len() {
            continue;
        }
        let (ra, rb) = (old_to_rep[a], old_to_rep[b]);
        if ra == rb {
            continue;
        }
        let (Some(&na), Some(&nb)) = (remap.get(&ra), remap.get(&rb)) else {
            continue;
        };
        let key = edge_key(na, nb);
        if live.contains(&key) {
            let entry = result.creases.entry(key).or_insert(sharpness);
            *entry = entry.max(clamp_sharpness(sharpness));
        }
    }
    Ok(result)
}

// ---------------------------------------------------------------------
// 9. Fill hole (Rhino `Fill`)
// ---------------------------------------------------------------------

fn x_boundary_loops(mesh: &SubDMesh) -> Vec<Vec<usize>> {
    let mut counts: HashMap<(usize, usize), usize> = HashMap::new();
    for face in &mesh.faces {
        for (a, b) in x_directed_edges(face) {
            if a != b {
                *counts.entry(edge_key(a, b)).or_insert(0) += 1;
            }
        }
    }
    let mut directed: Vec<(usize, usize)> = Vec::new();
    for face in &mesh.faces {
        for (a, b) in x_directed_edges(face) {
            if a != b && counts.get(&edge_key(a, b)).copied().unwrap_or(0) == 1 {
                directed.push((a, b));
            }
        }
    }
    let next_of: HashMap<usize, Vec<usize>> = {
        let mut m: HashMap<usize, Vec<usize>> = HashMap::new();
        for &(a, b) in &directed {
            m.entry(a).or_default().push(b);
        }
        m
    };
    let mut visited: HashSet<(usize, usize)> = HashSet::new();
    let mut loops: Vec<Vec<usize>> = Vec::new();
    for &(start_a, start_b) in &directed {
        if visited.contains(&(start_a, start_b)) {
            continue;
        }
        let start = start_a;
        let mut current = start;
        let mut loop_verts: Vec<usize> = Vec::new();
        let mut ok = true;
        loop {
            loop_verts.push(current);
            // Advance along the first unused outgoing boundary edge.
            let outs = match next_of.get(&current) {
                Some(v) => v.clone(),
                None => {
                    ok = false;
                    break;
                }
            };
            let mut advanced = false;
            for nb in outs {
                if visited.insert(edge_key(current, nb)) || true {
                    // Mark the directed edge as consumed as we take it.
                    visited.insert((current, nb));
                    current = nb;
                    advanced = true;
                    break;
                }
            }
            if !advanced {
                ok = false;
                break;
            }
            if current == start {
                break;
            }
            if loop_verts.len() > directed.len() + 1 {
                ok = false;
                break;
            }
        }
        let _ = start_b;
        if ok && current == start && loop_verts.len() >= 3 {
            if let Some(clean) = x_clean_loop(&loop_verts) {
                loops.push(clean);
            }
        }
    }
    loops
}

/// Rhino `Fill`: fills a boundary hole with a single n-gon face.
/// Pass the hole's ordered boundary loop (a repeated closing
/// vertex is tolerated), or an empty slice to auto-detect the
/// largest boundary loop, traced in mesh orientation. Every loop
/// edge must be a boundary edge of the cage (shared by exactly
/// one face); a closed cage has no hole to fill.
pub fn subd_fill_hole(
    mesh: &SubDMesh,
    boundary_loop: &[usize],
) -> SubDResult<SubDMesh> {
    mesh.validate()?;
    if mesh.is_empty() {
        return Err(SubDError::EmptyMesh);
    }
    let mut counts: HashMap<(usize, usize), usize> = HashMap::new();
    for face in &mesh.faces {
        for (a, b) in x_directed_edges(face) {
            if a != b {
                *counts.entry(edge_key(a, b)).or_insert(0) += 1;
            }
        }
    }

    let hole: Vec<usize> = if boundary_loop.is_empty() {
        let loops = x_boundary_loops(mesh);
        match loops.into_iter().max_by_key(|l| l.len()) {
            Some(l) => l,
            None => {
                return Err(SubDError::Unsupported(
                    "no boundary hole to fill".to_string(),
                ))
            }
        }
    } else {
        let mut raw = boundary_loop.to_vec();
        if raw.len() > 1 && raw.first() == raw.last() {
            raw.pop();
        }
        for &v in &raw {
            x_check_vertex(mesh, v)?;
        }
        let Some(clean) = x_clean_loop(&raw) else {
            return Err(x_invalid("fill hole loop must be a simple loop of at least 3 vertices"));
        };
        clean
    };

    for (a, b) in x_directed_edges(&hole) {
        match counts.get(&edge_key(a, b)) {
            None => return Err(SubDError::InvalidEdge(a, b)),
            Some(&c) if c != 1 => {
                return Err(SubDError::Unsupported(format!(
                    "fill hole edge ({a}, {b}) is not a boundary edge"
                )))
            }
            _ => {}
        }
    }

    let mut result = mesh.clone();
    result.faces.push(hole);
    result.validate()?;
    Ok(result)
}

// ---------------------------------------------------------------------
// 10. Remove symmetry (Rhino `RemoveSymmetry`)
// ---------------------------------------------------------------------

/// Rhino `RemoveSymmetry`: bakes live symmetry into an ordinary
/// cage by clearing the symmetry (`reflect_plane`) flag. Geometry,
/// faces and creases are unchanged -- the formerly mirrored half
/// simply becomes independently editable. Removing symmetry from
/// a cage that has none is a no-op clone.
pub fn subd_remove_symmetry(mesh: &SubDMesh) -> SubDResult<SubDMesh> {
    mesh.validate()?;
    let mut result = mesh.clone();
    result.reflect_plane = None;
    Ok(result)
}

// ---------------------------------------------------------------------
// 11. Crease a single edge (Rhino `CreaseSubDEdge`)
// ---------------------------------------------------------------------

/// Rhino `CreaseSubDEdge`: returns a cage with the crease on edge
/// `(a, b)` set to `sharpness` (clamped to `0.0..=1.0`; a clamped
/// value of `0.0` clears the crease). The edge must exist in the
/// cage. Naming is distinct from `ops.rs`' `crease_edges`.
pub fn subd_crease_edge(
    mesh: &SubDMesh,
    a: usize,
    b: usize,
    sharpness: f64,
) -> SubDResult<SubDMesh> {
    mesh.validate()?;
    if mesh.is_empty() {
        return Err(SubDError::EmptyMesh);
    }
    if !sharpness.is_finite() {
        return Err(x_invalid("crease sharpness must be finite"));
    }
    x_check_edge(mesh, a, b)?;
    let mut result = mesh.clone();
    let clamped = clamp_sharpness(sharpness);
    if clamped <= 0.0 {
        result.creases.remove(&edge_key(a, b));
    } else {
        result.creases.insert(edge_key(a, b), clamped);
    }
    Ok(result)
}

// ---------------------------------------------------------------------
// 12. SubD edges to NURBS curves (Rhino `ToNurbsCrv` / `ToSubDCrv`)
// ---------------------------------------------------------------------

fn x_adjacent_average(mesh: &SubDMesh, v: usize, exclude: usize) -> Vec3 {
    let mut sum = Vec3::zero();
    let mut count = 0.0_f64;
    let mut seen: HashSet<usize> = HashSet::new();
    for face in &mesh.faces {
        let n = face.len();
        for k in 0..n {
            if face[k] == v {
                for nb in [face[(k + n - 1) % n], face[(k + 1) % n]] {
                    if nb != exclude && nb != v && seen.insert(nb) {
                        sum = sum + mesh.vertices[nb];
                        count += 1.0;
                    }
                }
            }
        }
    }
    if count > 0.0 {
        sum.scale(1.0 / count)
    } else {
        mesh.vertices[v]
    }
}

/// Rhino `ToNurbsCrv`: converts each listed cage edge to a sampled
/// curve (Catmull-Rom through `a`, `b` with end tangents aimed at
/// the averaged neighbouring vertices on each side), returning
/// `subdivisions_per_edge + 1` points per curve including both
/// endpoints exactly. An empty edge list converts every creased
/// edge, falling back to every cage edge when nothing is creased.
/// Curve order follows the input order (or sorted edge order for
/// the fallback).
pub fn subd_to_nurbs_curves(
    mesh: &SubDMesh,
    edges: &[(usize, usize)],
    subdivisions_per_edge: usize,
) -> SubDResult<Vec<Vec<Vec3>>> {
    mesh.validate()?;
    if mesh.is_empty() {
        return Err(SubDError::EmptyMesh);
    }
    if subdivisions_per_edge == 0 {
        return Err(x_invalid("nurbs curve conversion needs at least 1 subdivision"));
    }
    let point_count = subdivisions_per_edge.checked_add(1)
        .ok_or_else(|| x_invalid("nurbs curve point count is not representable"))?;
    let capacity_error = || x_invalid("nurbs curve output cannot be allocated");
    let chosen: Vec<(usize, usize)> = if edges.is_empty() {
        let mut creased: Vec<(usize, usize)> = mesh
            .creases
            .iter()
            .filter(|(_, &s)| s > 0.0)
            .map(|(&e, _)| e)
            .collect();
        creased.sort_unstable();
        if creased.is_empty() {
            mesh.edges()
        } else {
            creased
        }
    } else {
        for &(a, b) in edges {
            x_check_edge(mesh, a, b)?;
        }
        edges.to_vec()
    };

    let mut curves = Vec::new();
    curves.try_reserve_exact(chosen.len()).map_err(|_| capacity_error())?;
    for &(a, b) in &chosen {
        let p1 = mesh.vertices[a];
        let p2 = mesh.vertices[b];
        let p0 = x_adjacent_average(mesh, a, b);
        let p3 = x_adjacent_average(mesh, b, a);
        let mut curve = Vec::new();
        curve.try_reserve_exact(point_count).map_err(|_| capacity_error())?;
        curve.push(p1);
        for i in 1..subdivisions_per_edge {
            let t = i as f64 / subdivisions_per_edge as f64;
            let t2 = t * t;
            let t3 = t2 * t;
            let point = (p1.scale(2.0)
                + (p2 - p0).scale(t)
                + (p0.scale(2.0) - p1.scale(5.0) + p2.scale(4.0) - p3).scale(t2)
                + (p1.scale(3.0) - p0 - p2.scale(3.0) + p3).scale(t3))
            .scale(0.5);
            curve.push(point);
        }
        curve.push(p2);
        curves.push(curve);
    }
    Ok(curves)
}

// ---------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{SubDMesh, subd_plane};
    use tomo_geom::{Plane, Vec3};

    fn approx(actual: f64, expected: f64) {
        assert!(
            (actual - expected).abs() < 1e-9,
            "expected {expected}, got {actual}"
        );
    }

    fn square_mesh() -> SubDMesh {
        let mut m = SubDMesh::new("Square");
        m.add_vertex(Vec3::new(0.0, 0.0, 0.0));
        m.add_vertex(Vec3::new(2.0, 0.0, 0.0));
        m.add_vertex(Vec3::new(2.0, 2.0, 0.0));
        m.add_vertex(Vec3::new(0.0, 2.0, 0.0));
        m.push_face(vec![0, 1, 2, 3]);
        m
    }

    fn has_vertex_near(mesh: &SubDMesh, target: Vec3, tol: f64) -> bool {
        mesh.vertices.iter().any(|p| p.distance(target) <= tol)
    }

    #[test]
    fn frustum_and_curve_counts_fail_only_at_runtime_representation_limits() {
        for (sides, height_segs) in [(usize::MAX, 1), (4, usize::MAX), (usize::MAX / 4, 1)] {
            assert!(matches!(
                subd_truncated_cone(Vec3::zero(), 2., 1., 3., sides, height_segs),
                Err(SubDError::InvalidParameter(_))
            ));
        }
        let mesh = square_mesh();
        for count in [usize::MAX, usize::MAX / std::mem::size_of::<Vec3>()] {
            assert!(matches!(subd_to_nurbs_curves(&mesh, &[(0, 1)], count), Err(SubDError::InvalidParameter(_))));
        }
        let endpoints = subd_to_nurbs_curves(&mesh, &[(1, 0)], 1).unwrap();
        assert_eq!(endpoints, vec![vec![mesh.vertices[1], mesh.vertices[0]]]);
    }

    // -- Ellipsoid ---------------------------------------------------

    #[test]
    fn ellipsoid_shape_bounds_and_closed() {
        let center = Vec3::new(1.0, 0.0, 0.0);
        let radii = Vec3::new(2.0, 3.0, 4.0);
        let mesh = subd_ellipsoid(center, radii).unwrap();
        assert!(mesh.is_closed());
        assert!(mesh.faces.iter().all(|f| f.len() == 4));
        mesh.validate().unwrap();
        let bbox = mesh.bounding_box();
        // The quad-cube cage has no vertex exactly on a coordinate
        // axis through the centre, so bounds stay inside the
        // ellipsoid radii but remain symmetric about the centre.
        approx(bbox.min.x + bbox.max.x, 2.0 * center.x);
        approx(bbox.min.y + bbox.max.y, 2.0 * center.y);
        approx(bbox.min.z + bbox.max.z, 2.0 * center.z);
        assert!(bbox.max.x - center.x <= radii.x + 1e-9);
        assert!(bbox.max.x - center.x > 0.5 * radii.x);
        assert!(bbox.max.y - center.y <= radii.y + 1e-9);
        assert!(bbox.max.y - center.y > 0.5 * radii.y);
        assert!(bbox.max.z - center.z <= radii.z + 1e-9);
        assert!(bbox.max.z - center.z > 0.5 * radii.z);
        for p in &mesh.vertices {
            let v = ((p.x - center.x) / radii.x).powi(2)
                + ((p.y - center.y) / radii.y).powi(2)
                + ((p.z - center.z) / radii.z).powi(2);
            assert!((v - 1.0).abs() < 1e-9, "ellipsoid value {v} at {p:?}");
        }
    }

    #[test]
    fn ellipsoid_rejects_bad_radii() {
        assert!(subd_ellipsoid(Vec3::zero(), Vec3::new(1.0, 0.0, 1.0)).is_err());
        assert!(subd_ellipsoid(Vec3::zero(), Vec3::new(1.0, -2.0, 1.0)).is_err());
        assert!(subd_ellipsoid(
            Vec3::new(f64::NAN, 0.0, 0.0),
            Vec3::new(1.0, 1.0, 1.0)
        )
        .is_err());
    }

    // -- Truncated cone ----------------------------------------------

    #[test]
    fn truncated_cone_shape_and_creases() {
        let mesh = subd_truncated_cone(Vec3::zero(), 2.0, 1.0, 3.0, 6, 2).unwrap();
        assert!(mesh.is_closed());
        assert_eq!(mesh.face_count(), 6 * 2 + 2);
        assert_eq!(mesh.creases.len(), 12);
        assert!(mesh.creases.values().all(|&s| s == 1.0));
        let bbox = mesh.bounding_box();
        approx(bbox.min.z, 0.0);
        approx(bbox.max.z, 3.0);
        approx(bbox.max.x, 2.0);
        // Top ring vertices sit at radius 1 at z = 3.
        let top: Vec<Vec3> = mesh
            .vertices
            .iter()
            .copied()
            .filter(|p| (p.z - 3.0).abs() < 1e-9)
            .collect();
        assert_eq!(top.len(), 6);
        for p in &top {
            approx(p.x.hypot(p.y), 1.0);
        }
        // Middle ring (z = 1.5) has interpolated radius 1.5.
        let mid: Vec<Vec3> = mesh
            .vertices
            .iter()
            .copied()
            .filter(|p| (p.z - 1.5).abs() < 1e-9)
            .collect();
        assert_eq!(mid.len(), 6);
        for p in &mid {
            approx(p.x.hypot(p.y), 1.5);
        }
        mesh.validate().unwrap();
    }

    #[test]
    fn truncated_cone_rejects_bad_params() {
        assert!(subd_truncated_cone(Vec3::zero(), 2.0, 0.0, 3.0, 6, 1).is_err());
        assert!(subd_truncated_cone(Vec3::zero(), 0.0, 1.0, 3.0, 6, 1).is_err());
        assert!(subd_truncated_cone(Vec3::zero(), 2.0, 1.0, 0.0, 6, 1).is_err());
        assert!(subd_truncated_cone(Vec3::zero(), 2.0, 1.0, 3.0, 2, 1).is_err());
        assert!(subd_truncated_cone(Vec3::zero(), 2.0, 1.0, 3.0, 6, 0).is_err());
    }

    // -- Sweep2 --------------------------------------------------------

    #[test]
    fn sweep2_straight_with_guide() {
        let rail: Vec<Vec3> = (0..=4).map(|i| Vec3::new(i as f64, 0.0, 0.0)).collect();
        let guide: Vec<Vec3> = (0..=4).map(|i| Vec3::new(i as f64, 2.0, 0.0)).collect();
        let profile = vec![
            Vec3::new(0.0, 1.0, 1.0),
            Vec3::new(0.0, 1.0, -1.0),
            Vec3::new(0.0, -1.0, -1.0),
            Vec3::new(0.0, -1.0, 1.0),
        ];
        let mesh = subd_sweep2(&rail, &guide, &profile).unwrap();
        assert_eq!(mesh.face_count(), 4 * 4);
        assert_eq!(mesh.vertex_count(), 5 * 4);
        let bbox = mesh.bounding_box();
        approx(bbox.min.x, 0.0);
        approx(bbox.max.x, 4.0);
        approx(bbox.min.y, -1.0);
        approx(bbox.max.y, 1.0);
        approx(bbox.min.z, -1.0);
        approx(bbox.max.z, 1.0);
        mesh.validate().unwrap();
    }

    #[test]
    fn sweep2_resamples_guide_and_rejects_bad_input() {
        let rail: Vec<Vec3> = (0..=4).map(|i| Vec3::new(i as f64, 0.0, 0.0)).collect();
        // Guide given with only its two endpoints: resampled to 5 stations.
        let guide = vec![Vec3::new(0.0, 2.0, 0.0), Vec3::new(4.0, 2.0, 0.0)];
        let profile = vec![
            Vec3::new(0.0, 1.0, 0.0),
            Vec3::new(0.0, 0.0, 1.0),
            Vec3::new(0.0, -1.0, 0.0),
            Vec3::new(0.0, 0.0, -1.0),
            Vec3::new(0.0, 1.0, 0.0), // repeated closing point is stripped
        ];
        let mesh = subd_sweep2(&rail, &guide, &profile).unwrap();
        assert_eq!(mesh.face_count(), 4 * 4);
        // Short profile / short guide / short rail are rejected.
        assert!(subd_sweep2(&rail, &guide, &profile[..2]).is_err());
        assert!(subd_sweep2(&rail, &guide[..1], &profile).is_err());
        assert!(subd_sweep2(&rail[..1], &guide, &profile).is_err());
    }

    // -- Radiate --------------------------------------------------------

    #[test]
    fn radiate_full_turn_counts_and_rotation() {
        let cube = SubDMesh::subd_box(Vec3::zero(), 2.0, 2.0, 2.0, 1, 1, 1);
        let out = subd_radiate(&cube, Vec3::zero(), Vec3::unit_z(), 4, 2.0 * std::f64::consts::PI).unwrap();
        assert_eq!(out.face_count(), cube.face_count() * 4);
        assert_eq!(out.vertex_count(), cube.vertex_count() * 4);
        // 90-degree copy of corner (1,1,1) is (-1,1,1).
        assert!(has_vertex_near(&out, Vec3::new(-1.0, 1.0, 1.0), 1e-9));
        // 180-degree copy of (1,1,1) is (-1,-1,1).
        assert!(has_vertex_near(&out, Vec3::new(-1.0, -1.0, 1.0), 1e-9));
        out.validate().unwrap();
        // Alias agrees.
        let alias = subd_radiate_find(&cube, Vec3::zero(), Vec3::unit_z(), 1, 0.0).unwrap();
        assert_eq!(alias, cube);
    }

    #[test]
    fn radiate_partial_fan_and_errors() {
        let cube = SubDMesh::subd_box(Vec3::zero(), 2.0, 2.0, 2.0, 1, 1, 1);
        let out = subd_radiate(&cube, Vec3::zero(), Vec3::unit_z(), 3, std::f64::consts::PI).unwrap();
        assert_eq!(out.face_count(), cube.face_count() * 3);
        // Inclusive fan: last copy is rotated by pi.
        assert!(has_vertex_near(&out, Vec3::new(-1.0, -1.0, 1.0), 1e-9));
        assert!(subd_radiate(&cube, Vec3::zero(), Vec3::unit_z(), 0, 1.0).is_err());
        assert!(subd_radiate(&cube, Vec3::zero(), Vec3::zero(), 2, 1.0).is_err());
        assert!(subd_radiate(&cube, Vec3::zero(), Vec3::unit_z(), 2, f64::NAN).is_err());
    }

    // -- Spin edge ------------------------------------------------------

    #[test]
    fn spin_edge_moves_to_opposite_edge() {
        // Plane ids: face 0 = [0, 2, 3, 1] over x in [-1,1], y in [-1,1]
        // (two columns of width 1). Edge (0,2) is its bottom edge and
        // the opposite edge is (1,3).
        let plane = subd_plane(Vec3::zero(), 2.0, 2.0, 1, 1);
        // Single quad (seg 1x1): vertices (-1,-1),( -1,1),(1,-1),(1,1)
        // in insertion order 0..3 with face [0,2,3,1].
        let p0 = plane.vertices[0];
        let p2 = plane.vertices[2];
        let p1 = plane.vertices[1];
        let p3 = plane.vertices[3];
        let out = subd_spin_edge(&plane, 0, 2).unwrap();
        // Topology unchanged, endpoints took opposite-edge positions.
        assert_eq!(out.faces, plane.faces);
        assert_eq!(out.vertex_count(), plane.vertex_count());
        assert_eq!(out.vertices[0], p3);
        assert_eq!(out.vertices[2], p1);
        assert_eq!(out.vertices[1], p2);
        assert_eq!(out.vertices[3], p0);
    }

    #[test]
    fn spin_edge_preserves_result_across_quad_start_and_edge_direction() {
        let mut plane = subd_plane(Vec3::zero(), 2.0, 2.0, 1, 1);
        plane.creases.insert(edge_key(0, 2), 1.25);
        let [p0, p1, p2, p3] = plane.vertices.as_slice() else {
            panic!("expected a single quad");
        };
        let expected = vec![*p3, *p2, *p1, *p0];

        for shift in 0..4 {
            let mut rotated = plane.clone();
            rotated.faces[0].rotate_left(shift);
            for (a, b) in [(0, 2), (2, 0)] {
                let out = subd_spin_edge(&rotated, a, b).unwrap();
                assert_eq!(out.vertices, expected);
                assert_eq!(out.faces, rotated.faces);
                assert_eq!(out.creases, rotated.creases);
                out.validate().unwrap();
            }
        }
    }

    #[test]
    fn spin_edge_rejects_triangle_and_missing_edge() {
        let mut tri = SubDMesh::new("Tri");
        tri.add_vertex(Vec3::zero());
        tri.add_vertex(Vec3::unit_x());
        tri.add_vertex(Vec3::unit_y());
        tri.push_face(vec![0, 1, 2]);
        assert!(subd_spin_edge(&tri, 0, 1).is_err());
        let plane = subd_plane(Vec3::zero(), 2.0, 2.0, 1, 1);
        assert!(subd_spin_edge(&plane, 0, 3).is_err()); // diagonal, not an edge
        assert!(subd_spin_edge(&plane, 0, 99).is_err());
        assert!(subd_spin_edge(&plane, 1, 1).is_err());
    }

    // -- Expand edges ---------------------------------------------------

    #[test]
    fn expand_edges_lengthens_edge() {
        let m = square_mesh();
        let out = subd_expand_edges(&m, &[(0, 1)], 0.5).unwrap();
        approx(out.vertices[0].x, -0.5);
        approx(out.vertices[1].x, 2.5);
        approx(out.vertices[0].distance(out.vertices[1]), 3.0);
        // Untouched vertices stay put.
        assert_eq!(out.vertices[2], m.vertices[2]);
        assert_eq!(out.vertices[3], m.vertices[3]);
        // Negative distance shrinks.
        let shrunk = subd_expand_edges(&m, &[(0, 1)], -0.5).unwrap();
        approx(shrunk.vertices[0].distance(shrunk.vertices[1]), 1.0);
    }

    #[test]
    fn expand_edges_rejects_non_edge_and_empty_is_clone() {
        let m = square_mesh();
        assert!(subd_expand_edges(&m, &[(0, 2)], 0.5).is_err());
        assert!(subd_expand_edges(&m, &[(0, 99)], 0.5).is_err());
        assert_eq!(subd_expand_edges(&m, &[], 0.5).unwrap(), m);
    }

    // -- Pack faces -----------------------------------------------------

    #[test]
    fn pack_faces_layout_on_plane() {
        let plane = subd_plane(Vec3::zero(), 2.0, 2.0, 2, 2);
        let out = subd_pack_faces(&plane, &[0, 1, 2, 3]).unwrap();
        assert_eq!(out.face_count(), 4);
        assert_eq!(out.vertex_count(), 16);
        for p in &out.vertices {
            approx(p.z, 0.0);
        }
        // Face bounding boxes must not overlap (with a tolerance).
        let boxes: Vec<(f64, f64, f64, f64)> = out
            .faces
            .iter()
            .map(|f| {
                let xs: Vec<f64> = f.iter().map(|&v| out.vertices[v].x).collect();
                let ys: Vec<f64> = f.iter().map(|&v| out.vertices[v].y).collect();
                (
                    xs.iter().copied().fold(f64::INFINITY, f64::min),
                    xs.iter().copied().fold(f64::NEG_INFINITY, f64::max),
                    ys.iter().copied().fold(f64::INFINITY, f64::min),
                    ys.iter().copied().fold(f64::NEG_INFINITY, f64::max),
                )
            })
            .collect();
        for i in 0..boxes.len() {
            for j in i + 1..boxes.len() {
                let (ax0, ax1, ay0, ay1) = boxes[i];
                let (bx0, bx1, by0, by1) = boxes[j];
                let overlap_x = ax0 < bx1 - 1e-9 && bx0 < ax1 - 1e-9;
                let overlap_y = ay0 < by1 - 1e-9 && by0 < ay1 - 1e-9;
                assert!(
                    !(overlap_x && overlap_y),
                    "packed faces {i} and {j} overlap: {boxes:?}"
                );
            }
        }
        out.validate().unwrap();
    }

    #[test]
    fn pack_faces_rejects_empty_and_bad_faces() {
        let plane = subd_plane(Vec3::zero(), 2.0, 2.0, 2, 2);
        assert!(subd_pack_faces(&plane, &[]).is_err());
        assert!(subd_pack_faces(&plane, &[99]).is_err());
        // Duplicate indices are packed once.
        let out = subd_pack_faces(&plane, &[1, 1, 1]).unwrap();
        assert_eq!(out.face_count(), 1);
    }

    // -- Repair ----------------------------------------------------------

    #[test]
    fn repair_welds_and_cleans_dirty_cage() {
        let mut dirty = square_mesh();
        // Duplicate of vertex 0, plus an unused far vertex.
        dirty.add_vertex(Vec3::new(0.0, 0.0, 0.0)); // index 4
        dirty.add_vertex(Vec3::new(9.0, 9.0, 9.0)); // index 5 (unused)
        dirty.faces.push(vec![4, 1, 2, 3]); // duplicate face after weld
        dirty.faces.push(vec![0, 1, 1]); // degenerate face
        dirty.faces.push(vec![0, 1, 99]); // out-of-range face
        dirty.creases.insert(edge_key(0, 1), 0.7);
        dirty.creases.insert(edge_key(0, 2), 0.5); // diagonal: pruned
        let out = subd_repair(&dirty, 1e-6).unwrap();
        assert_eq!(out.vertex_count(), 4);
        assert_eq!(out.face_count(), 1);
        assert_eq!(out.faces[0].len(), 4);
        approx(out.crease_sharpness(0, 1), 0.7);
        assert_eq!(out.creases.len(), 1);
        out.validate().unwrap();
        assert!(has_vertex_near(&out, Vec3::zero(), 1e-9));
        assert!(!has_vertex_near(&out, Vec3::new(9.0, 9.0, 9.0), 1e-9));
    }

    #[test]
    fn repair_rejects_negative_tolerance() {
        let m = square_mesh();
        assert!(subd_repair(&m, -1.0).is_err());
        assert!(subd_repair(&m, f64::NAN).is_err());
        // Zero tolerance still drops a zero-area degenerate face list copy.
        let ok = subd_repair(&m, 0.0).unwrap();
        assert_eq!(ok.face_count(), 1);
    }

    // -- Fill hole --------------------------------------------------------

    #[test]
    fn fill_hole_auto_and_provided() {
        let m = square_mesh();
        let auto = subd_fill_hole(&m, &[]).unwrap();
        assert_eq!(auto.face_count(), 2);
        assert!(auto.is_closed());
        let provided = subd_fill_hole(&m, &[0, 1, 2, 3, 0]).unwrap();
        assert_eq!(provided.face_count(), 2);
        assert!(provided.is_closed());
        provided.validate().unwrap();
    }

    #[test]
    fn fill_hole_rejects_closed_and_bad_loops() {
        let cube = SubDMesh::subd_box(Vec3::zero(), 2.0, 2.0, 2.0, 1, 1, 1);
        assert!(subd_fill_hole(&cube, &[]).is_err());
        let m = square_mesh();
        assert!(subd_fill_hole(&m, &[0, 2, 1]).is_err()); // diagonal edge
        assert!(subd_fill_hole(&m, &[0, 1]).is_err()); // too short
        assert!(subd_fill_hole(&m, &[0, 1, 99]).is_err());
    }

    // -- Remove symmetry --------------------------------------------------

    #[test]
    fn remove_symmetry_clears_flag_only() {
        let mut m = SubDMesh::subd_box(Vec3::zero(), 2.0, 2.0, 2.0, 1, 1, 1);
        m.reflect_plane = Some(Plane::xy());
        let out = subd_remove_symmetry(&m).unwrap();
        assert!(out.reflect_plane.is_none());
        assert_eq!(out.vertices, m.vertices);
        assert_eq!(out.faces, m.faces);
        assert_eq!(out.creases, m.creases);
        // Already-symmetric-free cage: no-op clone.
        let plain = square_mesh();
        assert_eq!(subd_remove_symmetry(&plain).unwrap(), plain);
    }

    // -- Crease single edge ------------------------------------------------

    #[test]
    fn crease_edge_sets_clears_and_clamps() {
        let m = square_mesh();
        let out = subd_crease_edge(&m, 0, 1, 0.5).unwrap();
        approx(out.crease_sharpness(0, 1), 0.5);
        let clamped = subd_crease_edge(&m, 1, 0, 7.5).unwrap();
        approx(clamped.crease_sharpness(0, 1), 1.0);
        let cleared = subd_crease_edge(&out, 0, 1, 0.0).unwrap();
        approx(cleared.crease_sharpness(0, 1), 0.0);
        assert!(!cleared.creases.contains_key(&edge_key(0, 1)));
        // Original is untouched (functional style).
        approx(m.crease_sharpness(0, 1), 0.0);
    }

    #[test]
    fn crease_edge_rejects_non_edge() {
        let m = square_mesh();
        assert!(subd_crease_edge(&m, 0, 2, 0.5).is_err());
        assert!(subd_crease_edge(&m, 1, 1, 0.5).is_err());
        assert!(subd_crease_edge(&m, 0, 99, 0.5).is_err());
        assert!(subd_crease_edge(&m, 0, 1, f64::NAN).is_err());
    }

    // -- To NURBS curves ----------------------------------------------------

    #[test]
    fn nurbs_curves_sampling_and_endpoints() {
        let m = square_mesh();
        let curves = subd_to_nurbs_curves(&m, &[(0, 1)], 4).unwrap();
        assert_eq!(curves.len(), 1);
        assert_eq!(curves[0].len(), 5);
        assert_eq!(curves[0][0], m.vertices[0]);
        assert_eq!(curves[0][4], m.vertices[1]);
        for p in &curves[0] {
            approx(p.z, 0.0);
        }
        // Sampled x progresses monotonically along the bottom edge.
        for w in curves[0].windows(2) {
            assert!(w[1].x > w[0].x, "curve x not increasing: {w:?}");
        }
    }

    #[test]
    fn nurbs_curves_fallback_and_errors() {
        let mut m = square_mesh();
        m.creases.insert(edge_key(0, 1), 0.8);
        m.creases.insert(edge_key(2, 3), 0.5);
        let curves = subd_to_nurbs_curves(&m, &[], 2).unwrap();
        assert_eq!(curves.len(), 2); // creased edges only
        let bare = square_mesh();
        let all = subd_to_nurbs_curves(&bare, &[], 1).unwrap();
        assert_eq!(all.len(), 4); // fallback: every cage edge
        assert!(subd_to_nurbs_curves(&bare, &[(0, 2)], 2).is_err());
        assert!(subd_to_nurbs_curves(&bare, &[(0, 1)], 0).is_err());
        assert!(subd_to_nurbs_curves(&bare, &[(0, 99)], 2).is_err());
    }
}
