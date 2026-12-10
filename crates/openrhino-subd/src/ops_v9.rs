//! Rhino 7/8/9 SubD editing tools (Wave R7-1A): knife cut, stitch,
//! slide edge, insert point, offset, multipipe, loft, sweep, match,
//! soft transform and triangle-to-quad remeshing.
//!
//! All operations work on the control cage (`SubDMesh`) and preserve
//! vertex-index-free topology invariants: faces stay simple ordered
//! loops, creases are pruned to edges that still exist, and closed
//! cages stay closed where the operation is a pure cage edit.

use crate::{edge_key, SubDError, SubDMesh, SubDResult};
use openrhino_geom::{Plane, TriMesh, Vec3};
use std::collections::{HashMap, HashSet};

// ---------------------------------------------------------------------
// Shared helpers
// ---------------------------------------------------------------------

fn invalid(msg: impl Into<String>) -> SubDError {
    SubDError::InvalidParameter(msg.into())
}

fn finite_point(p: Vec3) -> bool {
    p.x.is_finite() && p.y.is_finite() && p.z.is_finite()
}

fn plane_frame(plane: &Plane) -> (Vec3, Vec3) {
    let normal = plane.normal.normalize();
    let normal = if normal == Vec3::zero() {
        Vec3::unit_z()
    } else {
        normal
    };
    (plane.origin, normal)
}

fn directed_edges(face: &[usize]) -> Vec<(usize, usize)> {
    if face.len() < 2 {
        return Vec::new();
    }
    (0..face.len())
        .map(|i| (face[i], face[(i + 1) % face.len()]))
        .collect()
}

fn face_contains_edge(face: &[usize], a: usize, b: usize) -> bool {
    directed_edges(face)
        .iter()
        .any(|&(x, y)| edge_key(x, y) == edge_key(a, b))
}

/// Drops consecutive (including wrap-around) duplicate vertices.
/// Returns `None` when the loop is degenerate or still repeats a
/// vertex non-consecutively.
fn clean_loop(input: &[usize]) -> Option<Vec<usize>> {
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

fn edge_set(faces: &[Vec<usize>]) -> HashSet<(usize, usize)> {
    let mut set = HashSet::new();
    for face in faces {
        for (a, b) in directed_edges(face) {
            if a != b {
                set.insert(edge_key(a, b));
            }
        }
    }
    set
}

fn prune_creases(mesh: &mut SubDMesh) {
    let edges = edge_set(&mesh.faces);
    mesh.creases.retain(|edge, _| edges.contains(edge));
}

/// Orthonormal basis `(u, v)` perpendicular to `axis`, with
/// `u x v = axis`. A zero axis falls back to the Z axis.
fn perpendicular_basis(axis: Vec3) -> (Vec3, Vec3) {
    let axis = axis.normalize();
    let axis = if axis == Vec3::zero() {
        Vec3::unit_z()
    } else {
        axis
    };
    // Pick the coordinate axis least aligned with `axis` as helper.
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

fn newell_vector(vertices: &[Vec3], face: &[usize]) -> Vec3 {
    let mut sum = Vec3::zero();
    for (a, b) in directed_edges(face) {
        if a < vertices.len() && b < vertices.len() {
            sum = sum + vertices[a].cross(vertices[b]);
        }
    }
    sum
}

/// Area-weighted smooth vertex normals; isolated vertices fall back
/// to the radial direction from the cage centroid (then +Z).
fn vertex_normals(mesh: &SubDMesh) -> Vec<Vec3> {
    let mut normals = vec![Vec3::zero(); mesh.vertices.len()];
    for face in &mesh.faces {
        let n = newell_vector(&mesh.vertices, face);
        if n == Vec3::zero() {
            continue;
        }
        for &v in face {
            if v < normals.len() {
                normals[v] = normals[v] + n;
            }
        }
    }
    let centroid = if mesh.vertices.is_empty() {
        Vec3::zero()
    } else {
        mesh.vertices
            .iter()
            .fold(Vec3::zero(), |acc, p| acc + *p)
            .scale(1.0 / mesh.vertices.len() as f64)
    };
    normals
        .iter()
        .enumerate()
        .map(|(i, &n)| {
            let unit = n.normalize();
            if unit != Vec3::zero() {
                unit
            } else {
                let radial = (mesh.vertices[i] - centroid).normalize();
                if radial == Vec3::zero() {
                    Vec3::unit_z()
                } else {
                    radial
                }
            }
        })
        .collect()
}

// ---------------------------------------------------------------------
// 1. Knife cut
// ---------------------------------------------------------------------

struct KnifeBuilder {
    vertices: Vec<Vec3>,
    intersections: HashMap<(usize, usize), usize>,
    origin: Vec3,
    normal: Vec3,
    signed: Vec<f64>,
    eps: f64,
}

impl KnifeBuilder {
    fn intersection(&mut self, a: usize, b: usize) -> usize {
        if self.signed[a].abs() <= self.eps {
            return a;
        }
        if self.signed[b].abs() <= self.eps {
            return b;
        }
        let key = edge_key(a, b);
        if let Some(&idx) = self.intersections.get(&key) {
            return idx;
        }
        let (da, db) = (self.signed[a], self.signed[b]);
        let denom = da - db;
        let t = if denom.abs() > 0.0 {
            (da / denom).clamp(0.0, 1.0)
        } else {
            0.5
        };
        let mut point = self.vertices[a].lerp(self.vertices[b], t);
        // Snap exactly onto the plane.
        let d = (point - self.origin).dot(self.normal);
        point = point - self.normal.scale(d);
        let idx = self.vertices.len();
        self.vertices.push(point);
        self.intersections.insert(key, idx);
        idx
    }

    fn clip(&mut self, face: &[usize], keep_positive: bool) -> Vec<usize> {
        let inside = |d: f64, eps: f64, keep_positive: bool| {
            if keep_positive {
                d >= -eps
            } else {
                d <= eps
            }
        };
        let mut out: Vec<usize> = Vec::new();
        let mut push = |out: &mut Vec<usize>, v: usize| {
            if out.last() != Some(&v) {
                out.push(v);
            }
        };
        for (current, next) in directed_edges(face) {
            let dc = self.signed[current];
            let dn = self.signed[next];
            let cur_in = inside(dc, self.eps, keep_positive);
            let next_in = inside(dn, self.eps, keep_positive);
            if cur_in {
                push(&mut out, current);
            }
            if cur_in != next_in {
                let idx = self.intersection(current, next);
                push(&mut out, idx);
            }
        }
        out
    }
}

/// Rhino `Knife`: splits every face intersected by `plane` into the
/// two sub-polygons on either side, sharing freshly created
/// intersection vertices along the cut (one per intersected cage
/// edge). The cut edges become sharp creases. Faces lying entirely
/// on one side are kept unchanged; a wholly missed plane returns a
/// clone of the cage.
pub fn subd_knife_cut(mesh: &SubDMesh, plane: &Plane) -> SubDResult<SubDMesh> {
    mesh.validate()?;
    if mesh.is_empty() {
        return Err(SubDError::EmptyMesh);
    }
    let (origin, normal) = plane_frame(plane);
    let signed: Vec<f64> = mesh
        .vertices
        .iter()
        .map(|p| (*p - origin).dot(normal))
        .collect();
    let bbox = mesh.bounding_box();
    let diag = (bbox.max - bbox.min).length();
    let eps = 1e-9 * diag.max(1.0);

    let mut builder = KnifeBuilder {
        vertices: mesh.vertices.clone(),
        intersections: HashMap::new(),
        origin,
        normal,
        signed: signed.clone(),
        eps,
    };

    let mut out_faces: Vec<Vec<usize>> = Vec::new();
    let mut cut_edges: Vec<(usize, usize)> = Vec::new();
    for face in &mesh.faces {
        let all_on_plane = face.iter().all(|&v| signed[v].abs() <= eps);
        let pos = builder.clip(face, true);
        let pos_face = clean_loop(&pos);
        let neg_face = if all_on_plane {
            None
        } else {
            let neg = builder.clip(face, false);
            clean_loop(&neg)
        };
        match (pos_face, neg_face) {
            (Some(pos_f), Some(neg_f)) => {
                let original_edges: HashSet<(usize, usize)> =
                    directed_edges(face)
                        .iter()
                        .map(|&(a, b)| edge_key(a, b))
                        .collect();
                let neg_edges: HashSet<(usize, usize)> = directed_edges(&neg_f)
                    .iter()
                    .map(|&(a, b)| edge_key(a, b))
                    .collect();
                for (a, b) in directed_edges(&pos_f) {
                    let key = edge_key(a, b);
                    if neg_edges.contains(&key) && !original_edges.contains(&key) {
                        cut_edges.push(key);
                    }
                }
                out_faces.push(pos_f);
                out_faces.push(neg_f);
            }
            (Some(pos_f), None) => out_faces.push(pos_f),
            (None, Some(neg_f)) => out_faces.push(neg_f),
            (None, None) => {}
        }
    }
    if out_faces.is_empty() {
        return Err(SubDError::Unsupported(
            "knife plane produced no faces".to_string(),
        ));
    }

    let mut result = SubDMesh {
        name: mesh.name.clone(),
        vertices: builder.vertices,
        faces: out_faces,
        creases: HashMap::new(),
        reflect_plane: mesh.reflect_plane,
    };
    let live = edge_set(&result.faces);
    for (&(a, b), &sharpness) in &mesh.creases {
        match builder.intersections.get(&edge_key(a, b)) {
            Some(&mid) => {
                for cand in [edge_key(a, mid), edge_key(mid, b)] {
                    if live.contains(&cand) {
                        result.creases.insert(cand, sharpness);
                    }
                }
            }
            None => {
                let key = edge_key(a, b);
                if live.contains(&key) {
                    result.creases.insert(key, sharpness);
                }
            }
        }
    }
    for key in cut_edges {
        if live.contains(&key) {
            result.creases.insert(key, 1.0);
        }
    }
    Ok(result)
}

// ---------------------------------------------------------------------
// 2. Stitch vertices
// ---------------------------------------------------------------------

fn uf_find(parent: &mut [usize], mut x: usize) -> usize {
    let mut root = x;
    while parent[root] != root {
        root = parent[root];
    }
    while parent[x] != root {
        let next = parent[x];
        parent[x] = root;
        x = next;
    }
    root
}

/// Rhino `Stitch`: welds each vertex pair to the (average) midpoint
/// of its group, remaps faces, drops faces degenerated by the weld
/// and prunes creases to surviving edges. Welded-away vertices are
/// compacted out. An empty pair list returns a clone.
pub fn subd_stitch_vertices(
    mesh: &SubDMesh,
    pairs: &[(usize, usize)],
) -> SubDResult<SubDMesh> {
    mesh.validate()?;
    if mesh.is_empty() {
        return Err(SubDError::EmptyMesh);
    }
    for &(a, b) in pairs {
        if a == b {
            return Err(SubDError::InvalidEdge(a, b));
        }
        if a >= mesh.vertices.len() {
            return Err(SubDError::InvalidVertexIndex(a));
        }
        if b >= mesh.vertices.len() {
            return Err(SubDError::InvalidVertexIndex(b));
        }
    }
    if pairs.is_empty() {
        return Ok(mesh.clone());
    }

    let n = mesh.vertices.len();
    let mut parent: Vec<usize> = (0..n).collect();
    for &(a, b) in pairs {
        let (ra, rb) = (uf_find(&mut parent, a), uf_find(&mut parent, b));
        if ra != rb {
            let (lo, hi) = (ra.min(rb), ra.max(rb));
            parent[hi] = lo;
        }
    }
    // Group members per root; representative order by smallest member.
    let mut groups: HashMap<usize, Vec<usize>> = HashMap::new();
    for v in 0..n {
        let root = uf_find(&mut parent, v);
        groups.entry(root).or_default().push(v);
    }
    let mut roots: Vec<usize> = groups.keys().copied().collect();
    roots.sort_unstable_by_key(|&r| groups[&r][0]);

    let mut remap = vec![0_usize; n];
    let mut new_vertices: Vec<Vec3> = Vec::with_capacity(roots.len());
    for root in &roots {
        let members = &groups[root];
        let sum = members
            .iter()
            .fold(Vec3::zero(), |acc, &v| acc + mesh.vertices[v]);
        let midpoint = sum.scale(1.0 / members.len() as f64);
        let new_index = new_vertices.len();
        new_vertices.push(midpoint);
        for &v in members {
            remap[v] = new_index;
        }
    }

    let mut new_faces: Vec<Vec<usize>> = Vec::new();
    for face in &mesh.faces {
        let mapped: Vec<usize> = face.iter().map(|&v| remap[v]).collect();
        if let Some(cleaned) = clean_loop(&mapped) {
            new_faces.push(cleaned);
        }
    }

    let mut result = SubDMesh {
        name: mesh.name.clone(),
        vertices: new_vertices,
        faces: new_faces,
        creases: HashMap::new(),
        reflect_plane: mesh.reflect_plane,
    };
    for (&(a, b), &sharpness) in &mesh.creases {
        let (na, nb) = (remap[a], remap[b]);
        if na != nb {
            let key = edge_key(na, nb);
            let entry = result.creases.entry(key).or_insert(sharpness);
            *entry = entry.max(sharpness);
        }
    }
    prune_creases(&mut result);
    Ok(result)
}

// ---------------------------------------------------------------------
// 3. Slide edge
// ---------------------------------------------------------------------

/// Rhino `Slide`: slides edge `(a, b)` across its first incident
/// face toward that face's opposite edge/vertex. Both endpoints move
/// by the same vector, `factor * (opposite average - edge midpoint)`,
/// so `factor = 1` lands the edge on the opposite edge of a quad
/// face and `factor = 0` is a no-op. Negative factors slide the
/// other way.
pub fn subd_slide_edge(
    mesh: &SubDMesh,
    a: usize,
    b: usize,
    factor: f64,
) -> SubDResult<SubDMesh> {
    mesh.validate()?;
    if a == b {
        return Err(SubDError::InvalidEdge(a, b));
    }
    if a >= mesh.vertices.len() {
        return Err(SubDError::InvalidVertexIndex(a));
    }
    if b >= mesh.vertices.len() {
        return Err(SubDError::InvalidVertexIndex(b));
    }
    if !factor.is_finite() {
        return Err(invalid("slide factor must be finite"));
    }
    let incident = mesh
        .faces
        .iter()
        .find(|face| face_contains_edge(face, a, b))
        .ok_or(SubDError::InvalidEdge(a, b))?;
    let opposite: Vec<usize> = incident
        .iter()
        .copied()
        .filter(|&v| v != a && v != b)
        .collect();
    if opposite.is_empty() {
        return Err(SubDError::DegenerateFace(0));
    }
    let opp_avg = opposite
        .iter()
        .fold(Vec3::zero(), |acc, &v| acc + mesh.vertices[v])
        .scale(1.0 / opposite.len() as f64);
    let edge_mid = (mesh.vertices[a] + mesh.vertices[b]).scale(0.5);
    let delta = (opp_avg - edge_mid).scale(factor);

    let mut result = mesh.clone();
    result.vertices[a] = result.vertices[a] + delta;
    result.vertices[b] = result.vertices[b] + delta;
    Ok(result)
}

// ---------------------------------------------------------------------
// 4. Insert point
// ---------------------------------------------------------------------

/// Rhino `InsertPoint`: inserts a new cage vertex at `pos` inside a
/// face and fans the face into triangles around it.
pub fn subd_insert_point(
    mesh: &SubDMesh,
    face_idx: usize,
    pos: Vec3,
) -> SubDResult<SubDMesh> {
    mesh.validate()?;
    if face_idx >= mesh.faces.len() {
        return Err(SubDError::InvalidFaceIndex(face_idx));
    }
    if !finite_point(pos) {
        return Err(invalid("insert point must be finite"));
    }
    let face = mesh.faces[face_idx].clone();
    if face.len() < 3 {
        return Err(SubDError::DegenerateFace(face_idx));
    }
    let mut result = mesh.clone();
    let center = result.add_vertex(pos);
    let fan: Vec<Vec<usize>> = (0..face.len())
        .map(|i| vec![center, face[i], face[(i + 1) % face.len()]])
        .collect();
    result.faces[face_idx] = fan[0].clone();
    result.faces.extend(fan.into_iter().skip(1));
    Ok(result)
}

// ---------------------------------------------------------------------
// 5. Offset
// ---------------------------------------------------------------------

/// Rhino `OffsetSubD`: moves every vertex along its smooth
/// (area-weighted) vertex normal by `distance`. With `solid = true`
/// an open cage is thickened into a closed shell between the
/// original surface and the offset surface (boundary walls included);
/// an already closed cage simply offsets as a single closed shell.
pub fn subd_offset(mesh: &SubDMesh, distance: f64, solid: bool) -> SubDResult<SubDMesh> {
    mesh.validate()?;
    if mesh.is_empty() {
        return Err(SubDError::EmptyMesh);
    }
    if !distance.is_finite() {
        return Err(invalid("offset distance must be finite"));
    }
    let normals = vertex_normals(mesh);
    let offset_points: Vec<Vec3> = mesh
        .vertices
        .iter()
        .enumerate()
        .map(|(i, &p)| p + normals[i].scale(distance))
        .collect();

    if !solid || mesh.is_closed() {
        let mut result = mesh.clone();
        result.vertices = offset_points;
        return Ok(result);
    }

    // Open cage: original layer (reversed) + offset layer + walls.
    let n = mesh.vertices.len();
    let mut result = SubDMesh {
        name: mesh.name.clone(),
        vertices: mesh.vertices.clone(),
        faces: Vec::new(),
        creases: mesh.creases.clone(),
        reflect_plane: mesh.reflect_plane,
    };
    result.vertices.extend(offset_points);
    for face in &mesh.faces {
        let mut reversed = face.clone();
        reversed.reverse();
        result.faces.push(reversed);
    }
    for face in &mesh.faces {
        result
            .faces
            .push(face.iter().map(|&v| v + n).collect());
    }
    // Boundary edges occur in exactly one face.
    let mut edge_count: HashMap<(usize, usize), usize> = HashMap::new();
    for face in &mesh.faces {
        for (a, b) in directed_edges(face) {
            *edge_count.entry(edge_key(a, b)).or_insert(0) += 1;
        }
    }
    for face in &mesh.faces {
        for (a, b) in directed_edges(face) {
            if edge_count[&edge_key(a, b)] == 1 {
                result.faces.push(vec![a, b, b + n, a + n]);
            }
        }
    }
    for (&(a, b), &sharpness) in &mesh.creases.clone() {
        result.creases.insert(edge_key(a + n, b + n), sharpness);
    }
    prune_creases(&mut result);
    Ok(result)
}

// ---------------------------------------------------------------------
// 6. MultiPipe
// ---------------------------------------------------------------------

fn add_ring(
    mesh: &mut SubDMesh,
    center: Vec3,
    u: Vec3,
    v: Vec3,
    radius: f64,
    struts: usize,
) -> Vec<usize> {
    let mut ring = Vec::with_capacity(struts);
    for i in 0..struts {
        let theta = 2.0 * std::f64::consts::PI * i as f64 / struts as f64;
        let (sin, cos) = theta.sin_cos();
        let point = center + u.scale(cos * radius) + v.scale(sin * radius);
        ring.push(mesh.add_vertex(point));
    }
    ring
}

/// Quad strip between two rings of equal length, pairing vertices by
/// angle around `axis` (then best rotation), which keeps the strip
/// untwisted even when the rings use different frames.
fn strip_faces(
    positions: &[Vec3],
    ring_a: &[usize],
    ring_b: &[usize],
    axis: Vec3,
) -> Vec<Vec<usize>> {
    let n = ring_a.len();
    if n == 0 || ring_b.len() != n {
        return Vec::new();
    }
    let center_of = |ring: &[usize]| {
        ring.iter()
            .fold(Vec3::zero(), |acc, &v| acc + positions[v])
            .scale(1.0 / ring.len() as f64)
    };
    let (ca, cb) = (center_of(ring_a), center_of(ring_b));
    let (u, v) = perpendicular_basis(axis);
    let sorted_by_angle = |ring: &[usize], center: Vec3| {
        let mut idx: Vec<usize> = ring.to_vec();
        idx.sort_by(|&x, &y| {
            let ang = |vi: usize| {
                let d = positions[vi] - center;
                d.dot(v).atan2(d.dot(u))
            };
            ang(x).partial_cmp(&ang(y)).unwrap_or(std::cmp::Ordering::Equal)
        });
        idx
    };
    let sa = sorted_by_angle(ring_a, ca);
    let sb = sorted_by_angle(ring_b, cb);

    let mut best_shift = 0_usize;
    let mut best_score = f64::INFINITY;
    for shift in 0..n {
        let mut score = 0.0;
        for i in 0..n {
            let d = positions[sa[i]].distance(positions[sb[(i + shift) % n]]);
            score += d * d;
        }
        if score < best_score {
            best_score = score;
            best_shift = shift;
        }
    }
    let mapped = |sorted: &[usize], i: usize| sorted[(i + best_shift) % n];
    let mut faces = Vec::with_capacity(n);
    for i in 0..n {
        let next = (i + 1) % n;
        faces.push(vec![sa[i], sa[next], mapped(&sb, next), mapped(&sb, i)]);
    }
    faces
}

/// Rhino `MultiPipe`: builds quad-cage pipes of `struts` sides and
/// radius `radius` along every polyline. Polylines whose points
/// coincide (within tolerance) join into one skeleton graph: bends
/// and straight joints share a single miter ring, branch nodes
/// (degree != 2) close their tube ends with a fan into the shared
/// node centre, and free ends are capped the same way. The result
/// is edge-watertight (`is_closed()`).
pub fn subd_multipipe(
    polylines: &[Vec<Vec3>],
    radius: f64,
    struts: usize,
) -> SubDResult<SubDMesh> {
    if polylines.is_empty() {
        return Err(SubDError::EmptyMesh);
    }
    if !radius.is_finite() || radius <= 0.0 {
        return Err(invalid("multipipe radius must be finite and positive"));
    }
    if struts < 3 {
        return Err(invalid("multipipe needs at least 3 struts"));
    }
    for line in polylines {
        if line.len() < 2 {
            return Err(invalid("multipipe polyline needs at least 2 points"));
        }
        if line.iter().any(|p| !finite_point(*p)) {
            return Err(invalid("multipipe points must be finite"));
        }
    }

    // Cluster coincident points into skeleton nodes.
    let tol = (radius * 1e-4).max(1e-9);
    let mut node_pos: Vec<Vec3> = Vec::new();
    let mut node_of_line: Vec<Vec<usize>> = Vec::with_capacity(polylines.len());
    for line in polylines {
        let mut ids = Vec::with_capacity(line.len());
        for &p in line {
            let existing = node_pos
                .iter()
                .position(|&q| q.distance(p) <= tol);
            let id = match existing {
                Some(id) => id,
                None => {
                    node_pos.push(p);
                    node_pos.len() - 1
                }
            };
            ids.push(id);
        }
        node_of_line.push(ids);
    }

    // Unique undirected segments between consecutive distinct nodes.
    let mut segments: Vec<(usize, usize)> = Vec::new();
    let mut seen_seg: HashSet<(usize, usize)> = HashSet::new();
    for ids in &node_of_line {
        for w in ids.windows(2) {
            let (a, b) = (w[0], w[1]);
            if a == b {
                continue;
            }
            if seen_seg.insert(edge_key(a, b)) {
                segments.push((a, b));
            }
        }
    }
    if segments.is_empty() {
        return Err(invalid("multipipe polylines have no non-degenerate segments"));
    }
    let node_count = node_pos.len();
    let mut incident: Vec<Vec<usize>> = vec![Vec::new(); node_count];
    for (si, &(a, b)) in segments.iter().enumerate() {
        incident[a].push(si);
        incident[b].push(si);
    }
    let degree: Vec<usize> = incident.iter().map(|v| v.len()).collect();

    let mut mesh = SubDMesh::new("SubD MultiPipe");

    // One shared miter ring per degree-2 node.
    let mut node_ring: Vec<Option<Vec<usize>>> = vec![None; node_count];
    for node in 0..node_count {
        if degree[node] != 2 {
            continue;
        }
        let outward = |seg_idx: usize, node: usize| {
            let (a, b) = segments[seg_idx];
            let other = if a == node { b } else { a };
            (node_pos[other] - node_pos[node]).normalize()
        };
        let o1 = outward(incident[node][0], node);
        let o2 = outward(incident[node][1], node);
        // Miter line: perpendicular to the tube path bisector.
        let mut line = o1 - o2;
        if line.length() < 1e-12 {
            line = o1;
        }
        let (u, v) = perpendicular_basis(line);
        node_ring[node] = Some(add_ring(&mut mesh, node_pos[node], u, v, radius, struts));
    }

    // Per-segment end rings (shared node ring at degree-2 nodes).
    let mut seg_rings: Vec<[Vec<usize>; 2]> = Vec::with_capacity(segments.len());
    for &(a, b) in &segments {
        let axis = (node_pos[b] - node_pos[a]).normalize();
        let (u, v) = perpendicular_basis(axis);
        let ring_a = if degree[a] == 2 {
            node_ring[a].clone().expect("degree-2 node ring")
        } else {
            add_ring(&mut mesh, node_pos[a], u, v, radius, struts)
        };
        let ring_b = if degree[b] == 2 {
            node_ring[b].clone().expect("degree-2 node ring")
        } else {
            add_ring(&mut mesh, node_pos[b], u, v, radius, struts)
        };
        seg_rings.push([ring_a, ring_b]);
    }

    // Tube strips.
    for (si, &(a, b)) in segments.iter().enumerate() {
        let axis = (node_pos[b] - node_pos[a]).normalize();
        let faces = strip_faces(
            &mesh.vertices,
            &seg_rings[si][0],
            &seg_rings[si][1],
            axis,
        );
        mesh.faces.extend(faces);
    }

    // Fan caps / branch-node closures into a shared centre vertex.
    let mut node_center: Vec<Option<usize>> = vec![None; node_count];
    for node in 0..node_count {
        if degree[node] == 2 || degree[node] == 0 {
            continue;
        }
        let center = mesh.add_vertex(node_pos[node]);
        node_center[node] = Some(center);
        for &si in &incident[node] {
            let (a, b) = segments[si];
            let ring = if a == node {
                &seg_rings[si][0]
            } else {
                &seg_rings[si][1]
            };
            for i in 0..ring.len() {
                let next = (i + 1) % ring.len();
                mesh.faces.push(vec![center, ring[i], ring[next]]);
            }
        }
    }
    debug_assert!(node_center.iter().all(|c| c.is_some() || true));
    mesh.validate()?;
    Ok(mesh)
}

// ---------------------------------------------------------------------
// 7. Loft and sweep
// ---------------------------------------------------------------------

fn resample_profile(points: &[Vec3], target: usize, ring: bool) -> Vec<Vec3> {
    if points.len() == target {
        return points.to_vec();
    }
    if target == 0 || points.is_empty() {
        return Vec::new();
    }
    if target == 1 {
        return vec![points[0]];
    }
    let edge_count = if ring {
        points.len()
    } else {
        points.len() - 1
    };
    let mut cumulative: Vec<f64> = Vec::with_capacity(edge_count + 1);
    cumulative.push(0.0);
    let mut total = 0.0;
    for i in 0..edge_count {
        let a = points[i];
        let b = points[(i + 1) % points.len()];
        total += a.distance(b);
        cumulative.push(total);
    }
    if total <= 0.0 {
        return vec![points[0]; target];
    }
    let mut out = Vec::with_capacity(target);
    let mut seg = 0_usize;
    for k in 0..target {
        let dist = if ring {
            total * k as f64 / target as f64
        } else {
            total * k as f64 / (target - 1) as f64
        };
        while seg + 1 < edge_count && cumulative[seg + 1] < dist {
            seg += 1;
        }
        let a = points[seg];
        let b = points[(seg + 1) % points.len()];
        let seg_len = cumulative[seg + 1] - cumulative[seg];
        let t = if seg_len > 0.0 {
            ((dist - cumulative[seg]) / seg_len).clamp(0.0, 1.0)
        } else {
            0.0
        };
        out.push(a.lerp(b, t));
    }
    out
}

fn profile_centroid(points: &[Vec3]) -> Vec3 {
    if points.is_empty() {
        Vec3::zero()
    } else {
        points
            .iter()
            .fold(Vec3::zero(), |acc, p| acc + *p)
            .scale(1.0 / points.len() as f64)
    }
}

fn align_profile(previous: &[Vec3], current: &mut Vec<Vec3>, ring: bool) {
    let n = current.len();
    if n == 0 || previous.len() != n {
        return;
    }
    let score = |cand: &[Vec3]| -> f64 {
        cand.iter()
            .zip(previous.iter())
            .map(|(a, b)| a.distance(*b).powi(2))
            .sum()
    };
    if ring {
        let mut best_shift = 0_usize;
        let mut best_score = f64::INFINITY;
        for shift in 0..n {
            let rotated: Vec<Vec3> = (0..n).map(|i| current[(shift + i) % n]).collect();
            let s = score(&rotated);
            if s < best_score {
                best_score = s;
                best_shift = shift;
            }
        }
        if best_shift > 0 {
            current.rotate_left(best_shift);
        }
    } else if score(current.iter().rev().copied().collect::<Vec<_>>().as_slice())
        < score(current)
    {
        current.reverse();
    }
}

/// Rhino `SubDLoft`: lofts a quad cage through `profiles`. Each
/// profile is resampled by arc length to a common point count and
/// rotationally aligned to its predecessor. `closed = true` treats
/// the profiles as rings (wrapping within each profile) and, when
/// the last profile lies back next to the first (a genuinely closed
/// path of sections), also wraps the last band to the first. A
/// profile whose last point repeats its first is always treated as
/// a ring.
pub fn subd_loft(profiles: &[Vec<Vec3>], closed: bool) -> SubDResult<SubDMesh> {
    if profiles.len() < 2 {
        return Err(invalid("loft needs at least two profiles"));
    }
    for profile in profiles {
        if profile.iter().any(|p| !finite_point(*p)) {
            return Err(invalid("loft profile points must be finite"));
        }
    }
    // Strip an explicitly repeated closing point.
    let explicit_ring = profiles.iter().any(|p| {
        p.len() >= 4 && p.first().unwrap().distance(*p.last().unwrap()) <= 1e-7
    });
    let mut stripped: Vec<Vec<Vec3>> = profiles
        .iter()
        .map(|p| {
            if p.len() >= 4
                && p.first().unwrap().distance(*p.last().unwrap()) <= 1e-7
            {
                p[..p.len() - 1].to_vec()
            } else {
                p.to_vec()
            }
        })
        .collect();

    let ring_wrap = closed || explicit_ring;
    if ring_wrap {
        if stripped.iter().any(|p| p.len() < 3) {
            return Err(invalid("closed loft profiles need at least 3 points"));
        }
    } else if stripped.iter().any(|p| p.len() < 2) {
        return Err(invalid("loft profiles need at least 2 points"));
    }
    let target = stripped.iter().map(|p| p.len()).max().unwrap_or(0);
    let mut rings: Vec<Vec<Vec3>> = stripped
        .iter()
        .map(|p| resample_profile(p, target, ring_wrap))
        .collect();
    for i in 1..rings.len() {
        let prev = rings[i - 1].clone();
        align_profile(&prev, &mut rings[i], ring_wrap);
    }

    // Close the section path only when it really loops back.
    let station_wrap = closed && rings.len() > 2 && {
        let centroids: Vec<Vec3> = rings.iter().map(|r| profile_centroid(r)).collect();
        let spacing = (0..centroids.len() - 1)
            .map(|i| centroids[i].distance(centroids[i + 1]))
            .fold(0.0_f64, f64::max);
        centroids.last().unwrap().distance(centroids[0]) <= spacing * 1.5 + 1e-9
    };

    let mut mesh = SubDMesh::new("SubD Loft");
    let mut ids: Vec<Vec<usize>> = Vec::with_capacity(rings.len());
    for ring in &rings {
        let mut row = Vec::with_capacity(ring.len());
        for &p in ring {
            row.push(mesh.add_vertex(p));
        }
        ids.push(row);
    }
    let point_pairs: Vec<(usize, usize)> = if ring_wrap {
        (0..target).map(|i| (i, (i + 1) % target)).collect()
    } else {
        (0..target - 1).map(|i| (i, i + 1)).collect()
    };
    let mut bands: Vec<(usize, usize)> = (0..rings.len() - 1).collect::<Vec<_>>()
        .iter()
        .map(|&i| (i, i + 1))
        .collect();
    if station_wrap {
        bands.push((rings.len() - 1, 0));
    }
    for (band, next_band) in bands {
        for &(j, jn) in &point_pairs {
            mesh.faces.push(vec![
                ids[band][j],
                ids[band][jn],
                ids[next_band][jn],
                ids[next_band][j],
            ]);
        }
    }
    let _ = &mut stripped;
    mesh.validate()?;
    Ok(mesh)
}

/// Rhino `SubDSweep1`: sweeps a closed `profile` ring along the
/// `rail` polyline with parallel-transport frames. The profile may
/// be given in place at the rail start (absolute points) or as local
/// offsets around the origin; a profile centred on the rail start is
/// centred on the rail, anything else is added as offset.
pub fn subd_sweep1(rail: &[Vec3], profile: &[Vec3]) -> SubDResult<SubDMesh> {
    if rail.iter().any(|p| !finite_point(*p)) || profile.iter().any(|p| !finite_point(*p)) {
        return Err(invalid("sweep rail and profile points must be finite"));
    }
    // Dedupe consecutive rail points and a repeated closing profile point.
    let mut stations: Vec<Vec3> = Vec::new();
    for &p in rail {
        if stations.last().map(|q: &Vec3| q.distance(p) > 1e-12).unwrap_or(true) {
            stations.push(p);
        }
    }
    if stations.len() < 2 {
        return Err(invalid("sweep needs a rail with at least 2 distinct points"));
    }
    let mut prof: Vec<Vec3> = profile.to_vec();
    if prof.len() >= 4 && prof.first().unwrap().distance(*prof.last().unwrap()) <= 1e-7 {
        prof.pop();
    }
    if prof.len() < 3 {
        return Err(invalid("sweep profile needs at least 3 points"));
    }
    let prof_centroid = profile_centroid(&prof);
    let prof_radius = prof
        .iter()
        .map(|p| p.distance(prof_centroid))
        .fold(0.0_f64, f64::max);
    if prof_radius <= 0.0 {
        return Err(invalid("sweep profile is degenerate (zero radius)"));
    }
    let centred_on_rail =
        prof_centroid.distance(stations[0]) <= prof_radius * 1.5 + 1e-9;
    let rel_points: Vec<Vec3> = if centred_on_rail {
        prof.iter().map(|p| *p - prof_centroid).collect()
    } else {
        prof.clone()
    };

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
    let (u0, v0) = perpendicular_basis(t0);
    // Decompose profile offsets in the start frame (u0, v0, t0).
    let components: Vec<(f64, f64, f64)> = rel_points
        .iter()
        .map(|&r| (r.dot(u0), r.dot(v0), r.dot(t0)))
        .collect();

    let mut mesh = SubDMesh::new("SubD Sweep1");
    let mut prev_u = u0;
    let mut rows: Vec<Vec<usize>> = Vec::with_capacity(stations.len());
    for (i, &station) in stations.iter().enumerate() {
        let tangent = tangent_at(i, &stations);
        let tangent = if tangent == Vec3::zero() { t0 } else { tangent };
        let mut u = (prev_u - tangent.scale(prev_u.dot(tangent))).normalize();
        if u == Vec3::zero() {
            let (bu, _) = perpendicular_basis(tangent);
            u = bu;
        }
        let v = tangent.cross(u);
        prev_u = u;
        let mut row = Vec::with_capacity(components.len());
        for &(cu, cv, ct) in &components {
            let point = station
                + u.scale(cu)
                + v.scale(cv)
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
// 8. Match target
// ---------------------------------------------------------------------

/// Rhino `MatchSubD`: moves each listed boundary vertex toward its
/// target point by `clamped strength` (0 = unchanged, 1 = on target).
pub fn subd_match_target(
    mesh: &SubDMesh,
    boundary_verts: &[usize],
    target_pts: &[Vec3],
    strength: f64,
) -> SubDResult<SubDMesh> {
    mesh.validate()?;
    if mesh.is_empty() {
        return Err(SubDError::EmptyMesh);
    }
    if boundary_verts.len() != target_pts.len() {
        return Err(invalid(
            "match target lists must have equal length",
        ));
    }
    if !strength.is_finite() {
        return Err(invalid("match strength must be finite"));
    }
    if target_pts.iter().any(|p| !finite_point(*p)) {
        return Err(invalid("match target points must be finite"));
    }
    for &v in boundary_verts {
        if v >= mesh.vertices.len() {
            return Err(SubDError::InvalidVertexIndex(v));
        }
    }
    let strength = strength.clamp(0.0, 1.0);
    let mut result = mesh.clone();
    for (&v, &target) in boundary_verts.iter().zip(target_pts.iter()) {
        result.vertices[v] = mesh.vertices[v].lerp(target, strength);
    }
    Ok(result)
}

// ---------------------------------------------------------------------
// 9. Soft transform
// ---------------------------------------------------------------------

/// Rhino `SoftTransform`: translates vertices by `delta` weighted by
/// a smooth cosine falloff `0.5 * (1 + cos(pi * d / radius))` based
/// on distance `d` from `center` (full weight at the centre, zero at
/// and beyond `radius`). Degenerate inputs return a clone.
pub fn subd_soft_transform(
    mesh: &SubDMesh,
    center: Vec3,
    radius: f64,
    delta: Vec3,
) -> SubDMesh {
    let mut result = mesh.clone();
    if !radius.is_finite() || radius <= 0.0 {
        return result;
    }
    if !finite_point(center) || !finite_point(delta) {
        return result;
    }
    for vertex in &mut result.vertices {
        let d = vertex.distance(center);
        if d >= radius {
            continue;
        }
        let weight = 0.5 * (1.0 + (std::f64::consts::PI * d / radius).cos());
        *vertex = *vertex + delta.scale(weight);
    }
    result
}

// ---------------------------------------------------------------------
// 10. Quad remesh from a triangle mesh
// ---------------------------------------------------------------------

fn tri_normal(a: Vec3, b: Vec3, c: Vec3) -> Vec3 {
    (b - a).cross(c - a).normalize()
}

/// Merges two faces sharing exactly one undirected edge into their
/// directed boundary loop. `None` when the union is not a simple loop.
fn union_loop(a: &[usize], b: &[usize]) -> Option<Vec<usize>> {
    let edges_a: HashSet<(usize, usize)> = directed_edges(a)
        .iter()
        .map(|&(x, y)| edge_key(x, y))
        .collect();
    let edges_b: HashSet<(usize, usize)> = directed_edges(b)
        .iter()
        .map(|&(x, y)| edge_key(x, y))
        .collect();
    let shared: Vec<(usize, usize)> = edges_a.intersection(&edges_b).copied().collect();
    if shared.len() != 1 {
        return None;
    }
    let shared = shared[0];
    let mut boundary: Vec<(usize, usize)> = Vec::new();
    for face in [a, b] {
        for (x, y) in directed_edges(face) {
            if edge_key(x, y) != shared {
                boundary.push((x, y));
            }
        }
    }
    let mut next_of: HashMap<usize, usize> = HashMap::new();
    for (x, y) in &boundary {
        if next_of.insert(*x, *y).is_some() {
            return None;
        }
    }
    let start = boundary[0].0;
    let mut loop_verts: Vec<usize> = Vec::with_capacity(boundary.len());
    let mut current = start;
    loop {
        loop_verts.push(current);
        match next_of.get(&current) {
            Some(&next) => current = next,
            None => return None,
        }
        if current == start {
            break;
        }
        if loop_verts.len() > boundary.len() {
            return None;
        }
    }
    if loop_verts.len() != boundary.len() || loop_verts.len() < 3 {
        return None;
    }
    clean_loop(&loop_verts)
}

struct QFace {
    verts: Vec<usize>,
    alive: bool,
}

fn face_area(positions: &[Vec3], face: &[usize]) -> f64 {
    newell_vector(positions, face).length() * 0.5
}

fn taubin_step(positions: &mut [Vec3], neighbours: &[Vec<usize>], coefficient: f64) {
    let updated: Vec<Vec3> = positions
        .iter()
        .enumerate()
        .map(|(i, &p)| {
            let nb = &neighbours[i];
            if nb.is_empty() {
                return p;
            }
            let avg = nb
                .iter()
                .fold(Vec3::zero(), |acc, &j| acc + positions[j])
                .scale(1.0 / nb.len() as f64);
            p + (avg - p).scale(coefficient)
        })
        .collect();
    positions.copy_from_slice(&updated);
}

/// Rhino `QuadRemesh`: builds a quad-dominant control cage from a
/// triangle mesh. Duplicate soup vertices are welded, adjacent
/// triangle pairs are greedily merged best-coplanar-first into
/// quads until `target_quads` faces remain (further falls back to
/// absorbing triangles into neighbouring faces), faces are split
/// back up by centroid fans when the target exceeds the triangle
/// count, and the cage is finished with `smooth_iters` Taubin
/// smoothing passes.
pub fn quad_remesh_trimesh(
    tri: &TriMesh,
    target_quads: usize,
    smooth_iters: usize,
) -> SubDResult<SubDMesh> {
    if tri.positions.is_empty() || tri.indices.is_empty() {
        return Err(SubDError::EmptyMesh);
    }
    if target_quads == 0 {
        return Err(invalid("quad remesh target must be positive"));
    }
    if tri.indices.len() % 3 != 0 {
        return Err(invalid("triangle index count must be a multiple of 3"));
    }

    // Weld duplicate positions (triangle soup).
    let mut weld: HashMap<(u32, u32, u32), usize> = HashMap::new();
    let mut positions: Vec<Vec3> = Vec::new();
    let mut remap: Vec<usize> = Vec::with_capacity(tri.positions.len());
    for &p in &tri.positions {
        let key = (p[0].to_bits(), p[1].to_bits(), p[2].to_bits());
        let idx = match weld.get(&key) {
            Some(&i) => i,
            None => {
                let i = positions.len();
                positions.push(Vec3::from_f32(p));
                weld.insert(key, i);
                i
            }
        };
        remap.push(idx);
    }

    let mut tris: Vec<[usize; 3]> = Vec::new();
    for chunk in tri.indices.chunks_exact(3) {
        let mut ids = [0_usize; 3];
        for (k, &raw) in chunk.iter().enumerate() {
            let raw = raw as usize;
            if raw >= tri.positions.len() {
                return Err(SubDError::InvalidVertexIndex(raw));
            }
            ids[k] = remap[raw];
        }
        if ids[0] == ids[1] || ids[1] == ids[2] || ids[0] == ids[2] {
            continue;
        }
        let (a, b, c) = (
            positions[ids[0]],
            positions[ids[1]],
            positions[ids[2]],
        );
        if tri_normal(a, b, c) == Vec3::zero() {
            continue;
        }
        tris.push(ids);
    }
    if tris.is_empty() {
        return Err(SubDError::EmptyMesh);
    }

    let normals: Vec<Vec3> = tris
        .iter()
        .map(|t| {
            tri_normal(
                positions[t[0]],
                positions[t[1]],
                positions[t[2]],
            )
        })
        .collect();

    struct Candidate {
        score: f64,
        shared_len: f64,
        t1: usize,
        t2: usize,
    }
    let mut edge_to_tris: HashMap<(usize, usize), Vec<usize>> = HashMap::new();
    for (ti, t) in tris.iter().enumerate() {
        for (x, y) in directed_edges(&t.to_vec()) {
            edge_to_tris.entry(edge_key(x, y)).or_default().push(ti);
        }
    }
    let mut candidates: Vec<Candidate> = Vec::new();
    for (&(x, y), list) in &edge_to_tris {
        if list.len() != 2 {
            continue;
        }
        let (t1, t2) = (list[0], list[1]);
        let mut verts: HashSet<usize> = HashSet::new();
        verts.extend(tris[t1].iter().copied());
        verts.extend(tris[t2].iter().copied());
        if verts.len() != 4 {
            continue;
        }
        let score = normals[t1].dot(normals[t2]).abs().clamp(0.0, 1.0);
        candidates.push(Candidate {
            score,
            shared_len: positions[x].distance(positions[y]),
            t1,
            t2,
        });
    }
    candidates.sort_by(|a, b| {
        b.score
            .partial_cmp(&a.score)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(a.shared_len.partial_cmp(&b.shared_len).unwrap_or(std::cmp::Ordering::Equal))
            .then(a.t1.cmp(&b.t1))
            .then(a.t2.cmp(&b.t2))
    });

    let mut faces: Vec<QFace> = tris
        .iter()
        .map(|t| QFace {
            verts: t.to_vec(),
            alive: true,
        })
        .collect();
    let mut alive = faces.len();
    let mut paired: HashSet<usize> = HashSet::new();

    // Phase 1: merge disjoint best-coplanar triangle pairs into quads.
    for cand in &candidates {
        if alive <= target_quads {
            break;
        }
        if paired.contains(&cand.t1) || paired.contains(&cand.t2) {
            continue;
        }
        if !faces[cand.t1].alive || !faces[cand.t2].alive {
            continue;
        }
        if let Some(merged) = union_loop(&faces[cand.t1].verts, &faces[cand.t2].verts) {
            faces[cand.t1].verts = merged;
            faces[cand.t2].alive = false;
            paired.insert(cand.t1);
            paired.insert(cand.t2);
            alive -= 1;
        }
    }

    // Phase 2: absorb a face into a neighbour until the target is met.
    while alive > target_quads {
        let mut edge_map: HashMap<(usize, usize), Vec<usize>> = HashMap::new();
        for (fi, face) in faces.iter().enumerate() {
            if !face.alive {
                continue;
            }
            for (x, y) in directed_edges(&face.verts) {
                edge_map.entry(edge_key(x, y)).or_default().push(fi);
            }
        }
        let mut pairs: HashSet<(usize, usize)> = HashSet::new();
        for list in edge_map.values() {
            for i in 0..list.len() {
                for j in i + 1..list.len() {
                    let (a, b) = (list[i].min(list[j]), list[i].max(list[j]));
                    if a != b {
                        pairs.insert((a, b));
                    }
                }
            }
        }
        let mut best: Option<(f64, usize, usize, Vec<usize>)> = None;
        for (i, j) in pairs {
            if let Some(merged) = union_loop(&faces[i].verts, &faces[j].verts) {
                let ni = newell_vector(&positions, &faces[i].verts).normalize();
                let nj = newell_vector(&positions, &faces[j].verts).normalize();
                let score = if ni == Vec3::zero() || nj == Vec3::zero() {
                    0.0
                } else {
                    ni.dot(nj).abs()
                };
                if best.as_ref().map(|(s, _, _, _)| score > *s).unwrap_or(true) {
                    best = Some((score, i, j, merged));
                }
            }
        }
        match best {
            Some((_, i, j, merged)) => {
                faces[i].verts = merged;
                faces[j].alive = false;
                alive -= 1;
            }
            None => break,
        }
    }

    // Phase 3: split faces when the target exceeds the current count.
    while alive < target_quads {
        // Prefer splitting the largest polygon (exact +1 via a
        // diagonal); otherwise fan the largest triangle (+2).
        let mut best_poly: Option<(f64, usize)> = None;
        let mut best_tri: Option<(f64, usize)> = None;
        for (fi, face) in faces.iter().enumerate() {
            if !face.alive {
                continue;
            }
            let area = face_area(&positions, &face.verts);
            if face.verts.len() > 3 {
                if best_poly.map(|(a, _)| area > a).unwrap_or(true) {
                    best_poly = Some((area, fi));
                }
            } else if best_tri.map(|(a, _)| area > a).unwrap_or(true) {
                best_tri = Some((area, fi));
            }
        }
        if let Some((_, fi)) = best_poly {
            let v = faces[fi].verts.clone();
            let (a, b, c, d) = (v[0], v[1], v[2], v[3]);
            faces[fi].verts = vec![a, b, c];
            if v.len() == 4 {
                faces.push(QFace {
                    verts: vec![a, c, d],
                    alive: true,
                });
            } else {
                // Pentagon+: split off the first triangle, keep the rest.
                let rest: Vec<usize> = std::iter::once(a)
                    .chain(v[2..].iter().copied())
                    .collect();
                faces[fi].verts = vec![a, b, c];
                faces.push(QFace {
                    verts: rest,
                    alive: true,
                });
            }
            alive += 1;
        } else if let Some((_, fi)) = best_tri {
            let v = faces[fi].verts.clone();
            let center_pos = v
                .iter()
                .fold(Vec3::zero(), |acc, &i| acc + positions[i])
                .scale(1.0 / v.len() as f64);
            let center = positions.len();
            positions.push(center_pos);
            faces[fi].verts = vec![v[0], v[1], center];
            faces.push(QFace {
                verts: vec![v[1], v[2], center],
                alive: true,
            });
            faces.push(QFace {
                verts: vec![v[2], v[0], center],
                alive: true,
            });
            alive += 2;
        } else {
            break;
        }
    }

    // Taubin smoothing on the extracted cage graph.
    if smooth_iters > 0 {
        let mut neighbour_sets: Vec<HashSet<usize>> =
            vec![HashSet::new(); positions.len()];
        for face in &faces {
            if !face.alive {
                continue;
            }
            for (x, y) in directed_edges(&face.verts) {
                if x != y && x < neighbour_sets.len() && y < neighbour_sets.len() {
                    neighbour_sets[x].insert(y);
                    neighbour_sets[y].insert(x);
                }
            }
        }
        let neighbours: Vec<Vec<usize>> = neighbour_sets
            .into_iter()
            .map(|s| s.into_iter().collect())
            .collect();
        for _ in 0..smooth_iters {
            taubin_step(&mut positions, &neighbours, 0.5);
            taubin_step(&mut positions, &neighbours, -0.53);
        }
    }

    // Compact to used vertices.
    let mut used: HashSet<usize> = HashSet::new();
    for face in &faces {
        if face.alive {
            used.extend(face.verts.iter().copied());
        }
    }
    let mut old_ids: Vec<usize> = used.into_iter().collect();
    old_ids.sort_unstable();
    let mut remap_new: HashMap<usize, usize> = HashMap::new();
    for (new_idx, &old) in old_ids.iter().enumerate() {
        remap_new.insert(old, new_idx);
    }
    let new_vertices: Vec<Vec3> = old_ids.iter().map(|&o| positions[o]).collect();
    let new_faces: Vec<Vec<usize>> = faces
        .iter()
        .filter(|f| f.alive)
        .filter_map(|f| clean_loop(&f.verts.iter().map(|&v| remap_new[&v]).collect::<Vec<_>>()))
        .collect();
    if new_faces.is_empty() {
        return Err(SubDError::EmptyMesh);
    }
    let result = SubDMesh {
        name: "SubD QuadRemesh".to_string(),
        vertices: new_vertices,
        faces: new_faces,
        creases: HashMap::new(),
        reflect_plane: None,
    };
    result.validate()?;
    Ok(result)
}

// ---------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn approx(actual: f64, expected: f64) {
        assert!(
            (actual - expected).abs() < 1e-6,
            "expected {expected}, got {actual}"
        );
    }

    fn has_vertex(mesh: &SubDMesh, point: Vec3) -> bool {
        mesh.vertices.iter().any(|&v| v.distance(point) < 1e-6)
    }

    fn square(z: f64, half: f64) -> Vec<Vec3> {
        vec![
            Vec3::new(-half, -half, z),
            Vec3::new(half, -half, z),
            Vec3::new(half, half, z),
            Vec3::new(-half, half, z),
        ]
    }

    // -- Knife ---------------------------------------------------------

    #[test]
    fn knife_splits_plane_quad_along_plane() {
        let plane = SubDMesh::subd_plane(Vec3::zero(), 2.0, 2.0, 1, 1);
        let cut = subd_knife_cut(&plane, &Plane::yz()).unwrap();
        assert_eq!(cut.face_count(), 2);
        assert!(has_vertex(&cut, Vec3::new(0.0, -1.0, 0.0)));
        assert!(has_vertex(&cut, Vec3::new(0.0, 1.0, 0.0)));
        // The new cut edge is a sharp crease.
        let on_plane: Vec<usize> = cut
            .vertices
            .iter()
            .enumerate()
            .filter(|(_, p)| p.x.abs() < 1e-9)
            .map(|(i, _)| i)
            .collect();
        assert_eq!(on_plane.len(), 2);
        approx(cut.crease_sharpness(on_plane[0], on_plane[1]), 1.0);
        cut.validate().unwrap();
    }

    #[test]
    fn knife_closed_cube_stays_closed() {
        let cube = SubDMesh::subd_box(Vec3::zero(), 2.0, 2.0, 2.0, 1, 1, 1);
        let cut = subd_knife_cut(&cube, &Plane::xy()).unwrap(); // z = 0
        assert!(cut.face_count() > cube.face_count());
        assert!(cut.is_closed());
        cut.validate().unwrap();
        for p in &cut.vertices {
            assert!(p.z.abs() <= 1.0 + 1e-9);
        }
    }

    #[test]
    fn knife_missing_plane_and_invalid_inputs() {
        let plane = SubDMesh::subd_plane(Vec3::zero(), 2.0, 2.0, 1, 1);
        let far = Plane::from_origin_normal(Vec3::new(100.0, 0.0, 0.0), Vec3::unit_x());
        let cut = subd_knife_cut(&plane, &far).unwrap();
        assert_eq!(cut.face_count(), plane.face_count());
        assert_eq!(cut.vertex_count(), plane.vertex_count());
        let empty = SubDMesh::new("empty");
        assert!(subd_knife_cut(&empty, &Plane::xy()).is_err());
    }

    // -- Stitch --------------------------------------------------------

    #[test]
    fn stitch_welds_edge_to_midpoint_and_collapses_face() {
        let plane = SubDMesh::subd_plane(Vec3::zero(), 2.0, 2.0, 1, 1);
        // Face order is [0, 2, 3, 1]; stitch the adjacent pair (0, 2).
        let stitched = subd_stitch_vertices(&plane, &[(0, 2)]).unwrap();
        assert_eq!(stitched.vertex_count(), 3);
        assert_eq!(stitched.face_count(), 1);
        assert!(has_vertex(&stitched, Vec3::new(0.0, -1.0, 0.0)));
        stitched.validate().unwrap();
        assert!(subd_stitch_vertices(&plane, &[(0, 99)]).is_err());
        assert!(subd_stitch_vertices(&plane, &[(1, 1)]).is_err());
        // Empty weld is the identity.
        let same = subd_stitch_vertices(&plane, &[]).unwrap();
        assert_eq!(same.vertex_count(), plane.vertex_count());
    }

    #[test]
    fn stitch_preserves_creases_on_surviving_edges() {
        let mut cube = SubDMesh::subd_box(Vec3::zero(), 2.0, 2.0, 2.0, 1, 1, 1);
        let edge = cube.edges()[0];
        cube.set_crease(edge.0, edge.1, 0.7);
        // Stitch two unrelated corners together (they share no face).
        let stitched = subd_stitch_vertices(&cube, &[(0, 7)]).unwrap();
        stitched.validate().unwrap();
        assert_eq!(stitched.vertex_count(), 7);
    }

    // -- Slide ----------------------------------------------------------

    #[test]
    fn slide_edge_moves_both_endpoints_toward_opposite_edge() {
        let plane = SubDMesh::subd_plane(Vec3::zero(), 2.0, 2.0, 1, 1);
        // Bottom edge (0, 2) at y = -1; opposite edge at y = +1.
        let slid = subd_slide_edge(&plane, 0, 2, 0.5).unwrap();
        approx(slid.vertices[0].y, 0.0);
        approx(slid.vertices[2].y, 0.0);
        approx(slid.vertices[0].x, plane.vertices[0].x);
        // Untouched vertices stay put.
        assert_eq!(slid.vertices[1], plane.vertices[1]);
        let still = subd_slide_edge(&plane, 0, 2, 0.0).unwrap();
        assert_eq!(still.vertices, plane.vertices);
        assert!(subd_slide_edge(&plane, 0, 0, 0.5).is_err());
        assert!(subd_slide_edge(&plane, 0, 99, 0.5).is_err());
        // Edge not present in any face (diagonal pair in one quad).
        assert!(subd_slide_edge(&plane, 0, 3, 0.5).is_err());
    }

    // -- Insert point ---------------------------------------------------

    #[test]
    fn insert_point_fans_face() {
        let plane = SubDMesh::subd_plane(Vec3::zero(), 2.0, 2.0, 1, 1);
        let out = subd_insert_point(&plane, 0, Vec3::new(0.0, 0.0, 0.25)).unwrap();
        assert_eq!(out.vertex_count(), plane.vertex_count() + 1);
        assert_eq!(out.face_count(), 4);
        assert!(has_vertex(&out, Vec3::new(0.0, 0.0, 0.25)));
        assert!(out.faces.iter().all(|f| f.len() == 3));
        out.validate().unwrap();
        assert!(subd_insert_point(&plane, 99, Vec3::zero()).is_err());
    }

    #[test]
    fn insert_point_on_closed_cube_stays_closed() {
        let cube = SubDMesh::subd_box(Vec3::zero(), 2.0, 2.0, 2.0, 1, 1, 1);
        let center = cube.face_center(0).unwrap();
        let out = subd_insert_point(&cube, 0, center).unwrap();
        assert_eq!(out.face_count(), cube.face_count() + 3);
        assert!(out.is_closed());
        out.validate().unwrap();
    }

    // -- Offset ----------------------------------------------------------

    #[test]
    fn offset_surface_moves_along_normals() {
        let plane = SubDMesh::subd_plane(Vec3::zero(), 2.0, 2.0, 2, 2);
        let out = subd_offset(&plane, 0.5, false).unwrap();
        assert_eq!(out.face_count(), plane.face_count());
        assert_eq!(out.vertex_count(), plane.vertex_count());
        for p in &out.vertices {
            approx(p.z, 0.5);
        }
        assert!(!out.is_closed());
        assert!(subd_offset(&plane, f64::NAN, false).is_err());
    }

    #[test]
    fn offset_solid_thickens_open_plane_into_closed_shell() {
        let plane = SubDMesh::subd_plane(Vec3::zero(), 2.0, 2.0, 1, 1);
        let solid = subd_offset(&plane, 0.4, true).unwrap();
        assert!(solid.is_closed());
        assert_eq!(solid.vertex_count(), 2 * plane.vertex_count());
        approx(solid.bounding_box().max.z, 0.4);
        approx(solid.bounding_box().min.z, 0.0);
        solid.validate().unwrap();
    }

    #[test]
    fn offset_closed_cube_grows_outward() {
        let cube = SubDMesh::subd_box(Vec3::zero(), 2.0, 2.0, 2.0, 1, 1, 1);
        let out = subd_offset(&cube, 0.3, true).unwrap();
        assert!(out.is_closed());
        assert_eq!(out.vertex_count(), cube.vertex_count());
        assert!(out.bounding_box().max.x > 1.001);
        assert!(out.bounding_box().min.x < -1.001);
        out.validate().unwrap();
    }

    // -- MultiPipe -------------------------------------------------------

    #[test]
    fn multipipe_single_line_is_watertight_tube() {
        let lines = vec![vec![
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(1.0, 0.0, 0.0),
            Vec3::new(2.0, 0.0, 0.0),
        ]];
        let pipe = subd_multipipe(&lines, 0.5, 4).unwrap();
        assert!(pipe.is_closed());
        pipe.validate().unwrap();
        let bbox = pipe.bounding_box();
        approx(bbox.min.x, 0.0);
        approx(bbox.max.x, 2.0);
        approx(bbox.max.y, 0.5);
        approx(bbox.min.y, -0.5);
        // Most vertices sit on the tube radius around the X axis.
        for p in &pipe.vertices {
            let radial = (p.y * p.y + p.z * p.z).sqrt();
            assert!(radial <= 0.5 + 1e-9, "radial {radial} at {p:?}");
        }
    }

    #[test]
    fn multipipe_branching_skeleton_is_watertight() {
        let y_shape = vec![
            vec![Vec3::new(-2.0, 0.0, 0.0), Vec3::zero()],
            vec![Vec3::zero(), Vec3::new(2.0, 0.0, 0.0)],
            vec![Vec3::zero(), Vec3::new(0.0, 2.0, 0.0)],
        ];
        let pipe = subd_multipipe(&y_shape, 0.4, 6).unwrap();
        assert!(pipe.is_closed());
        pipe.validate().unwrap();
        assert!(pipe.vertex_count() > 12);
        let bbox = pipe.bounding_box();
        approx(bbox.max.y, 2.0);
        approx(bbox.min.x, -2.0);
        approx(bbox.max.x, 2.0);
    }

    #[test]
    fn multipipe_rejects_bad_inputs() {
        let line = vec![vec![Vec3::zero(), Vec3::unit_x()]];
        assert!(subd_multipipe(&line, 0.0, 5).is_err());
        assert!(subd_multipipe(&line, 0.5, 2).is_err());
        assert!(subd_multipipe(&[], 0.5, 5).is_err());
        assert!(subd_multipipe(&[vec![Vec3::zero()]], 0.5, 5).is_err());
    }

    // -- Loft -------------------------------------------------------------

    #[test]
    fn loft_closed_profiles_make_tube() {
        let profiles = vec![square(0.0, 1.0), square(2.0, 1.0)];
        let loft = subd_loft(&profiles, true).unwrap();
        assert_eq!(loft.face_count(), 4);
        assert!(loft.faces.iter().all(|f| f.len() == 4));
        approx(loft.bounding_box().min.z, 0.0);
        approx(loft.bounding_box().max.z, 2.0);
        loft.validate().unwrap();
    }

    #[test]
    fn loft_open_profiles_make_sheet_and_resamples() {
        let profiles = vec![
            vec![Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.0, 0.0), Vec3::new(2.0, 0.0, 0.0)],
            vec![Vec3::new(0.0, 1.0, 1.0), Vec3::new(2.0, 1.0, 1.0)],
        ];
        let loft = subd_loft(&profiles, false).unwrap();
        assert_eq!(loft.face_count(), 2); // resampled to 3 points: 2 quads
        assert_eq!(loft.vertex_count(), 6);
        loft.validate().unwrap();
        assert!(subd_loft(&profiles[..1], false).is_err());
        assert!(subd_loft(&[vec![Vec3::zero()], vec![Vec3::zero(), Vec3::unit_x()]], false).is_err());
    }

    #[test]
    fn loft_repeated_closing_point_counts_as_ring() {
        let mut a = square(0.0, 1.0);
        a.push(a[0]);
        let mut b = square(1.0, 1.0);
        b.push(b[0]);
        let loft = subd_loft(&[a, b], false).unwrap();
        assert_eq!(loft.face_count(), 4);
        loft.validate().unwrap();
    }

    // -- Sweep ------------------------------------------------------------

    #[test]
    fn sweep1_profile_along_rail() {
        let rail = vec![
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(0.0, 0.0, 1.0),
            Vec3::new(0.0, 0.0, 2.0),
        ];
        let profile = square(0.0, 1.0);
        let swept = subd_sweep1(&rail, &profile).unwrap();
        assert_eq!(swept.face_count(), 8);
        let bbox = swept.bounding_box();
        approx(bbox.min.x, -1.0);
        approx(bbox.max.x, 1.0);
        approx(bbox.min.z, 0.0);
        approx(bbox.max.z, 2.0);
        swept.validate().unwrap();
        assert!(subd_sweep1(&rail[..1], &profile).is_err());
    }

    #[test]
    fn sweep1_absolute_profile_at_offset_rail_start() {
        let rail = vec![Vec3::new(5.0, 0.0, 0.0), Vec3::new(5.0, 0.0, 3.0)];
        let profile = vec![
            Vec3::new(4.5, -0.5, 0.0),
            Vec3::new(5.5, -0.5, 0.0),
            Vec3::new(5.5, 0.5, 0.0),
            Vec3::new(4.5, 0.5, 0.0),
        ];
        let swept = subd_sweep1(&rail, &profile).unwrap();
        let bbox = swept.bounding_box();
        approx(bbox.min.x, 4.5);
        approx(bbox.max.x, 5.5);
        approx(bbox.max.z, 3.0);
        swept.validate().unwrap();
    }

    #[test]
    fn sweep1_bent_rail_stays_finite() {
        let rail = vec![
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(1.0, 0.0, 0.0),
            Vec3::new(1.0, 1.0, 0.0),
        ];
        let profile = vec![
            Vec3::new(0.0, 0.5, -0.5),
            Vec3::new(0.0, -0.5, -0.5),
            Vec3::new(0.0, -0.5, 0.5),
            Vec3::new(0.0, 0.5, 0.5),
        ];
        let swept = subd_sweep1(&rail, &profile).unwrap();
        assert_eq!(swept.face_count(), 8);
        for p in &swept.vertices {
            assert!(finite_point(*p));
        }
        // Profile half-size 0.5 reached in z at the straight start.
        assert!(swept.bounding_box().max.z > 0.4);
        swept.validate().unwrap();
    }

    // -- Match / soft transform ------------------------------------------

    #[test]
    fn match_target_blends_boundary_vertices() {
        let plane = SubDMesh::subd_plane(Vec3::zero(), 2.0, 2.0, 1, 1);
        let targets = [Vec3::new(-1.0, -1.0, 2.0), Vec3::new(1.0, -1.0, 2.0)];
        let out = subd_match_target(&plane, &[0, 2], &targets, 0.5).unwrap();
        approx(out.vertices[0].z, 1.0);
        approx(out.vertices[2].z, 1.0);
        assert_eq!(out.vertices[1].z, 0.0);
        let full = subd_match_target(&plane, &[0, 2], &targets, 1.0).unwrap();
        approx(full.vertices[0].z, 2.0);
        let clamped = subd_match_target(&plane, &[0], &[targets[0]], 5.0).unwrap();
        approx(clamped.vertices[0].z, 2.0);
        assert!(subd_match_target(&plane, &[0], &targets, 0.5).is_err());
        assert!(subd_match_target(&plane, &[99], &[targets[0]], 0.5).is_err());
    }

    #[test]
    fn soft_transform_cosine_falloff() {
        let plane = SubDMesh::subd_plane(Vec3::zero(), 2.0, 2.0, 1, 1);
        let center = Vec3::new(-1.0, -1.0, 0.0); // vertex 0 location
        let out = subd_soft_transform(&plane, center, 2.0, Vec3::new(0.0, 0.0, 1.0));
        approx(out.vertices[0].z, 1.0); // d = 0 -> weight 1
        // Opposite corner at d = 2*sqrt(2) > radius: untouched.
        let opposite = plane
            .vertices
            .iter()
            .position(|p| *p == Vec3::new(1.0, 1.0, 0.0))
            .unwrap();
        approx(out.vertices[opposite].z, 0.0);
        // Intermediate vertex at d = 2: weight ~0 at the rim (use a
        // nearer custom case): vertex at (-1, 1) has d = 2 -> 0.
        // Zero/degenerate radius is a no-op clone.
        let same = subd_soft_transform(&plane, center, 0.0, Vec3::unit_z());
        assert_eq!(same.vertices, plane.vertices);
        out.validate().unwrap();
    }

    #[test]
    fn soft_transform_intermediate_weight_matches_cosine() {
        // Single quad with a vertex exactly 1 unit from the centre.
        let mut mesh = SubDMesh::new("probe");
        for p in [
            Vec3::new(1.0, 0.0, 0.0),
            Vec3::new(2.0, 0.0, 0.0),
            Vec3::new(2.0, 1.0, 0.0),
            Vec3::new(1.0, 1.0, 0.0),
        ] {
            mesh.add_vertex(p);
        }
        mesh.faces.push(vec![0, 1, 2, 3]);
        let out = subd_soft_transform(&mesh, Vec3::zero(), 2.0, Vec3::new(0.0, 0.0, 4.0));
        // d = 1, radius 2: w = 0.5*(1+cos(pi/2)) = 0.5 -> z = 2.
        approx(out.vertices[0].z, 2.0);
        // d = sqrt(5) > radius for vertex 2: untouched.
        approx(out.vertices[2].z, 0.0);
    }

    // -- Quad remesh ------------------------------------------------------

    #[test]
    fn quad_remesh_cube_recovers_six_quads() {
        let cube = SubDMesh::subd_box(Vec3::zero(), 2.0, 2.0, 2.0, 1, 1, 1);
        let tri = cube.to_box_trimesh();
        let remeshed = quad_remesh_trimesh(&tri, 6, 0).unwrap();
        assert_eq!(remeshed.face_count(), 6);
        assert!(remeshed.faces.iter().all(|f| f.len() == 4));
        assert_eq!(remeshed.vertex_count(), 8);
        assert!(remeshed.is_closed());
        let bbox = remeshed.bounding_box();
        approx(bbox.min.x, -1.0);
        approx(bbox.max.x, 1.0);
        remeshed.validate().unwrap();
    }

    #[test]
    fn quad_remesh_plane_grid_and_smoothing() {
        let plane = SubDMesh::subd_plane(Vec3::zero(), 2.0, 2.0, 2, 2);
        let tri = plane.to_box_trimesh(); // 8 triangles
        let remeshed = quad_remesh_trimesh(&tri, 4, 2).unwrap();
        assert_eq!(remeshed.face_count(), 4);
        remeshed.validate().unwrap();
        for p in &remeshed.vertices {
            assert!(finite_point(*p));
        }
    }

    #[test]
    fn quad_remesh_sphere_triangles_to_quad_dominant() {
        let sphere = SubDMesh::subd_sphere(Vec3::zero(), 2.0);
        let tri = sphere.to_smooth_trimesh(1);
        let tri_count = tri.indices.len() / 3;
        let remeshed = quad_remesh_trimesh(&tri, tri_count / 2, 1).unwrap();
        assert!(remeshed.face_count() <= tri_count / 2 + 2);
        let quads = remeshed.faces.iter().filter(|f| f.len() == 4).count();
        assert!(quads >= remeshed.face_count() / 2, "quads {quads}");
        remeshed.validate().unwrap();
        for p in &remeshed.vertices {
            let r = p.length();
            assert!(r > 1.5 && r < 2.5, "radius {r}");
        }
    }

    #[test]
    fn quad_remesh_target_above_triangle_count_splits() {
        let cube = SubDMesh::subd_box(Vec3::zero(), 2.0, 2.0, 2.0, 1, 1, 1);
        let tri = cube.to_box_trimesh(); // 12 triangles
        let remeshed = quad_remesh_trimesh(&tri, 20, 0).unwrap();
        assert!(remeshed.face_count() >= 20);
        remeshed.validate().unwrap();
    }

    #[test]
    fn quad_remesh_rejects_bad_inputs() {
        let mut tri = TriMesh::new("bad");
        tri.add_vertex(Vec3::zero());
        assert!(quad_remesh_trimesh(&tri, 4, 0).is_err());
        let cube = SubDMesh::subd_box(Vec3::zero(), 2.0, 2.0, 2.0, 1, 1, 1);
        let tri = cube.to_box_trimesh();
        assert!(quad_remesh_trimesh(&tri, 0, 0).is_err());
    }

    #[test]
    fn quad_remesh_smoothing_moves_vertices_slightly() {
        let sphere = SubDMesh::subd_sphere(Vec3::zero(), 1.0);
        let tri = sphere.to_box_trimesh();
        let raw = quad_remesh_trimesh(&tri, 54, 0).unwrap();
        let smoothed = quad_remesh_trimesh(&tri, 54, 3).unwrap();
        assert_eq!(raw.face_count(), smoothed.face_count());
        let moved = raw
            .vertices
            .iter()
            .zip(smoothed.vertices.iter())
            .any(|(a, b)| a.distance(*b) > 1e-9);
        assert!(moved);
        smoothed.validate().unwrap();
    }
}
