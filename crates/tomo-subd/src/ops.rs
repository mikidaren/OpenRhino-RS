//! Full Rhino-style SubD modeling operations on the control cage:
//! creases, extrude, inset, bevel, bridge, insert-edge-loop, reflect
//! (live symmetry) and bicubic patch extraction for `ToNURBS`.

use crate::mesh::{clamp_sharpness, edge_key};
use crate::{SubDError, SubDMesh, SubDResult};
use tomo_geom::{Plane, Vec3};
use std::collections::{HashMap, HashSet};

fn dedup_faces(mesh: &SubDMesh, face_indices: &[usize]) -> SubDResult<Vec<usize>> {
    if face_indices.is_empty() {
        return Err(SubDError::InvalidParameter(
            "no faces selected".to_string(),
        ));
    }
    let mut seen = HashSet::new();
    let mut selected = Vec::new();
    for &face_index in face_indices {
        if face_index >= mesh.faces.len() {
            return Err(SubDError::InvalidFaceIndex(face_index));
        }
        if seen.insert(face_index) {
            selected.push(face_index);
        }
    }
    Ok(selected)
}

fn directed_edges(face: &[usize]) -> Vec<(usize, usize)> {
    (0..face.len())
        .map(|i| (face[i], face[(i + 1) % face.len()]))
        .collect()
}

fn retain_faces(mesh: &mut SubDMesh, removed: &HashSet<usize>) {
    let mut index = 0_usize;
    mesh.faces.retain(|_| {
        let keep = !removed.contains(&index);
        index += 1;
        keep
    });
}

fn plane_normal(plane: &Plane) -> Vec3 {
    let normal = plane.normal.normalize();
    if normal == Vec3::zero() {
        Vec3::unit_z()
    } else {
        normal
    }
}

fn push_unique(out: &mut Vec<usize>, index: usize) {
    if out.last() != Some(&index) {
        out.push(index);
    }
}

fn check_face_vertices(mesh: &SubDMesh, face: &[usize]) -> SubDResult<()> {
    match face.iter().copied().find(|&v| v >= mesh.vertices.len()) {
        Some(v) => Err(SubDError::InvalidVertexIndex(v)),
        None => Ok(()),
    }
}

impl SubDMesh {
    // -- Creases ---------------------------------------------------------

    /// Sets (clamped to `0.0..=1.0`) or clears a crease on an edge.
    /// Invalid indices and self-loops are ignored; see
    /// [`SubDMesh::try_set_crease`] for the checked form.
    pub fn set_crease(&mut self, a: usize, b: usize, sharpness: f64) {
        let _ = self.try_set_crease(a, b, sharpness);
    }

    pub fn try_set_crease(&mut self, a: usize, b: usize, sharpness: f64) -> SubDResult<()> {
        if a == b {
            return Err(SubDError::InvalidEdge(a, b));
        }
        if a >= self.vertices.len() {
            return Err(SubDError::InvalidVertexIndex(a));
        }
        if b >= self.vertices.len() {
            return Err(SubDError::InvalidVertexIndex(b));
        }
        let sharpness = clamp_sharpness(sharpness);
        if sharpness <= 0.0 {
            self.creases.remove(&edge_key(a, b));
        } else {
            self.creases.insert(edge_key(a, b), sharpness);
        }
        Ok(())
    }

    pub fn remove_crease(&mut self, a: usize, b: usize) {
        self.creases.remove(&edge_key(a, b));
    }

    pub fn clear_creases(&mut self) {
        self.creases.clear();
    }

    // -- Extrude ---------------------------------------------------------

    /// Extrudes selected faces along their normals, building clean quad
    /// side walls and offset cap faces. Adjacent selected faces extrude
    /// as one region (no internal walls between them).
    pub fn extrude_faces(
        &self,
        face_indices: &[usize],
        distance: f64,
    ) -> SubDResult<SubDMesh> {
        if !distance.is_finite() || distance == 0.0 {
            return Err(SubDError::InvalidParameter(
                "extrude distance must be finite and non-zero".to_string(),
            ));
        }
        let selected = dedup_faces(self, face_indices)?;
        let selected_set: HashSet<usize> = selected.iter().copied().collect();

        let mut result = self.clone();
        // One offset vertex per original vertex, shifted by the average
        // of the selected incident face normals times `distance`, so a
        // multi-face region extrudes as a single welded surface.
        let mut shift_sum: HashMap<usize, Vec3> = HashMap::new();
        let mut shift_count: HashMap<usize, f64> = HashMap::new();
        for &face_index in &selected {
            let face = self.faces[face_index].clone();
            if face.len() < 3 {
                return Err(SubDError::DegenerateFace(face_index));
            }
            let normal = crate::mesh::face_normal_of(&self.vertices, &face);
            if normal == Vec3::zero() {
                return Err(SubDError::DegenerateFace(face_index));
            }
            let shift = normal.scale(distance);
            for &vertex in &face {
                if vertex >= self.vertices.len() {
                    return Err(SubDError::InvalidVertexIndex(vertex));
                }
                let entry = shift_sum.entry(vertex).or_insert(Vec3::zero());
                *entry = *entry + shift;
                *shift_count.entry(vertex).or_insert(0.0) += 1.0;
            }
        }
        let mut offset: HashMap<usize, usize> = HashMap::new();
        let mut caps: Vec<Vec<usize>> = Vec::new();
        for &face_index in &selected {
            let face = self.faces[face_index].clone();
            let mut cap = Vec::with_capacity(face.len());
            for &vertex in &face {
                let new_index = match offset.get(&vertex) {
                    Some(&existing) => existing,
                    None => {
                        let average =
                            shift_sum[&vertex].scale(1.0 / shift_count[&vertex]);
                        let created = result.vertices.len();
                        result.vertices.push(self.vertices[vertex] + average);
                        offset.insert(vertex, created);
                        created
                    }
                };
                cap.push(new_index);
            }
            caps.push(cap);
        }

        let mut selected_directed: HashSet<(usize, usize)> = HashSet::new();
        for &face_index in &selected {
            for directed in directed_edges(&self.faces[face_index]) {
                selected_directed.insert(directed);
            }
        }
        let mut sides: Vec<Vec<usize>> = Vec::new();
        for &face_index in &selected {
            for (a, b) in directed_edges(&self.faces[face_index]) {
                if !selected_directed.contains(&(b, a)) {
                    sides.push(vec![a, b, offset[&b], offset[&a]]);
                }
            }
        }

        retain_faces(&mut result, &selected_set);
        result.faces.extend(sides);
        result.faces.extend(caps);

        // Cap rim edges inherit the crease of the face edge they copy.
        for &face_index in &selected {
            for (a, b) in directed_edges(&self.faces[face_index]) {
                if let Some(&sharpness) = self.creases.get(&edge_key(a, b)) {
                    let key = edge_key(offset[&a], offset[&b]);
                    result.creases.insert(key, sharpness);
                }
            }
        }
        Ok(result)
    }

    // -- Inset -------------------------------------------------------------

    /// Insets selected faces toward their centres by `ratio` of the
    /// centre-to-corner distance (`0.0 < ratio < 1.0`), leaving a quad
    /// ledge around each inset face.
    pub fn inset_faces(&self, face_indices: &[usize], ratio: f64) -> SubDResult<SubDMesh> {
        if !ratio.is_finite() || ratio <= 0.0 || ratio >= 1.0 {
            return Err(SubDError::InvalidParameter(
                "inset ratio must be between 0 and 1".to_string(),
            ));
        }
        let selected = dedup_faces(self, face_indices)?;
        let selected_set: HashSet<usize> = selected.iter().copied().collect();
        let mut result = self.clone();
        retain_faces(&mut result, &selected_set);

        for &face_index in &selected {
            let face = self.faces[face_index].clone();
            if face.len() < 3 {
                return Err(SubDError::DegenerateFace(face_index));
            }
            let centre = crate::mesh::face_center_of(&self.vertices, &face);
            let mut inner: Vec<usize> = Vec::with_capacity(face.len());
            for &vertex in &face {
                if vertex >= self.vertices.len() {
                    return Err(SubDError::InvalidVertexIndex(vertex));
                }
                let point = self.vertices[vertex].lerp(centre, ratio);
                inner.push(result.add_vertex(point));
            }
            for i in 0..face.len() {
                let next = (i + 1) % face.len();
                result.faces.push(vec![face[i], face[next], inner[next], inner[i]]);
                if let Some(&sharpness) = self.creases.get(&edge_key(face[i], face[next])) {
                    let key = edge_key(inner[i], inner[next]);
                    result.creases.insert(key, sharpness);
                }
            }
            result.faces.push(inner);
        }
        Ok(result)
    }

    // -- Bevel -------------------------------------------------------------

    /// Chamfer-bevels edges: each bevelled edge is replaced by a strip
    /// face joining lines inset into the two adjacent faces, with a
    /// small triangle closing each end of the strip. `width` is an
    /// absolute distance inset from each endpoint (clamped per edge).
    pub fn bevel_edges(&self, edges: &[(usize, usize)], width: f64) -> SubDResult<SubDMesh> {
        if edges.is_empty() {
            return Err(SubDError::InvalidParameter(
                "no edges selected".to_string(),
            ));
        }
        if !width.is_finite() || width <= 0.0 {
            return Err(SubDError::InvalidParameter(
                "bevel width must be finite and positive".to_string(),
            ));
        }
        for &(a, b) in edges {
            if a == b {
                return Err(SubDError::InvalidEdge(a, b));
            }
            if a >= self.vertices.len() {
                return Err(SubDError::InvalidVertexIndex(a));
            }
            if b >= self.vertices.len() {
                return Err(SubDError::InvalidVertexIndex(b));
            }
        }

        let mut result = self.clone();
        for &(raw_a, raw_b) in edges {
            let (a, b) = edge_key(raw_a, raw_b);
            let incident: Vec<usize> = result
                .faces
                .iter()
                .enumerate()
                .filter(|(_, face)| face_contains_edge(face, a, b))
                .map(|(index, _)| index)
                .collect();
            if incident.is_empty() {
                continue;
            }
            if incident.len() > 2 {
                return Err(SubDError::Unsupported(
                    "bevel of a non-manifold edge".to_string(),
                ));
            }

            struct Patch {
                face_index: usize,
                a_off: usize,
                b_off: usize,
                a_to_b: bool,
            }
            let mut patches: Vec<Patch> = Vec::new();
            for &face_index in &incident {
                let face = result.faces[face_index].clone();
                let Some(other_a) = face_other_neighbour(&face, a, b) else {
                    continue;
                };
                let Some(other_b) = face_other_neighbour(&face, b, a) else {
                    continue;
                };
                let near_a = *result.vertices.get(other_a)
                    .ok_or(SubDError::InvalidVertexIndex(other_a))?;
                let near_b = *result.vertices.get(other_b)
                    .ok_or(SubDError::InvalidVertexIndex(other_b))?;
                let len_a = result.vertices[a].distance(near_a);
                let len_b = result.vertices[b].distance(near_b);
                let t_a = if len_a > 0.0 {
                    (width / len_a).clamp(0.02, 0.45)
                } else {
                    0.0
                };
                let t_b = if len_b > 0.0 {
                    (width / len_b).clamp(0.02, 0.45)
                } else {
                    0.0
                };
                let a_off = result.add_vertex(
                    result.vertices[a].lerp(near_a, t_a),
                );
                let b_off = result.add_vertex(
                    result.vertices[b].lerp(near_b, t_b),
                );
                patches.push(Patch {
                    face_index,
                    a_off,
                    b_off,
                    a_to_b: face_traverses(&face, a, b),
                });
            }
            if patches.is_empty() {
                continue;
            }

            for patch in &patches {
                let face = result.faces[patch.face_index].clone();
                // Drop both edge endpoints and insert the offset segment
                // at the first endpoint in face order (wrap-safe).
                let mut new_face: Vec<usize> = Vec::with_capacity(face.len());
                for &vertex in &face {
                    if vertex == a && patch.a_to_b {
                        new_face.push(patch.a_off);
                        new_face.push(patch.b_off);
                    } else if vertex == b && !patch.a_to_b {
                        new_face.push(patch.b_off);
                        new_face.push(patch.a_off);
                    } else if vertex == a || vertex == b {
                        continue;
                    } else {
                        new_face.push(vertex);
                    }
                }
                if new_face.len() >= 3 {
                    result.faces[patch.face_index] = new_face;
                }
            }

            if patches.len() == 2 {
                let (first, second) = (&patches[0], &patches[1]);
                result
                    .faces
                    .push(vec![first.a_off, second.a_off, second.b_off, first.b_off]);
                result
                    .faces
                    .push(vec![a, second.a_off, first.a_off]);
                result
                    .faces
                    .push(vec![b, first.b_off, second.b_off]);
            } else if patches.len() == 1 {
                let patch = &patches[0];
                if patch.a_to_b {
                    result
                        .faces
                        .push(vec![a, b, patch.b_off, patch.a_off]);
                } else {
                    result
                        .faces
                        .push(vec![b, a, patch.a_off, patch.b_off]);
                }
            }
            result.creases.remove(&(a, b));
        }
        Ok(result)
    }

    // -- Bridge ------------------------------------------------------------

    /// Bridges two faces of equal length with a multi-segment quad tube:
    /// both faces are removed and their loops are connected ring by
    /// ring (best rotation/reflection alignment of the second loop).
    pub fn bridge_faces(
        &self,
        face_a: usize,
        face_b: usize,
        segments: usize,
    ) -> SubDResult<SubDMesh> {
        if face_a == face_b {
            return Err(SubDError::InvalidParameter(
                "cannot bridge a face to itself".to_string(),
            ));
        }
        if face_a >= self.faces.len() {
            return Err(SubDError::InvalidFaceIndex(face_a));
        }
        if face_b >= self.faces.len() {
            return Err(SubDError::InvalidFaceIndex(face_b));
        }
        if segments == 0 {
            return Err(SubDError::InvalidParameter(
                "bridge needs at least one segment".to_string(),
            ));
        }
        let loop_a = &self.faces[face_a];
        let loop_b = &self.faces[face_b];
        if loop_a.len() != loop_b.len() || loop_a.len() < 3 {
            return Err(SubDError::Unsupported(
                "bridge faces must have the same vertex count (>= 3)".to_string(),
            ));
        }
        check_face_vertices(self, loop_a)?;
        check_face_vertices(self, loop_b)?;
        let n = loop_a.len();
        let count_error = || SubDError::InvalidParameter("bridge output count is not representable".into());
        let capacity_error = || SubDError::InvalidParameter("bridge output cannot be allocated".into());
        let extra_faces = segments.checked_mul(n).ok_or_else(count_error)?;
        let extra_vertices = (segments - 1).checked_mul(n).ok_or_else(count_error)?;

        // Best alignment of loop_b onto loop_a (rotation x reflection).
        let permute = |i, reversed, shift| {
            let j = (i + shift) % n;
            loop_b[if reversed { n - 1 - j } else { j }]
        };
        let score = |reversed, shift| {
            loop_a.iter().enumerate().fold(0., |sum, (i, &a)| {
                let d = self.vertices[a].distance(self.vertices[permute(i, reversed, shift)]);
                sum + d * d
            })
        };
        let mut best = (score(false, 0), false, 0);
        for reversed in [false, true] {
            for shift in usize::from(!reversed)..n {
                let d = score(reversed, shift);
                if d < best.0 {
                    best = (d, reversed, shift);
                }
            }
        }

        let mut result = self.clone();
        let removed: HashSet<usize> = [face_a, face_b].into_iter().collect();
        retain_faces(&mut result, &removed);
        result.vertices.try_reserve_exact(extra_vertices).map_err(|_| capacity_error())?;
        result.faces.try_reserve_exact(extra_faces).map_err(|_| capacity_error())?;
        let mut previous = loop_a.clone();
        let mut ring = Vec::new();
        ring.try_reserve_exact(n).map_err(|_| capacity_error())?;
        for step in 1..=segments {
            let t = step as f64 / segments as f64;
            ring.clear();
            for (i, &a) in loop_a.iter().enumerate() {
                let b = permute(i, best.1, best.2);
                ring.push(if step == segments {
                    b
                } else {
                    result.add_vertex(self.vertices[a].lerp(self.vertices[b], t))
                });
            }
            for i in 0..n {
                let next = (i + 1) % n;
                let mut quad = Vec::new();
                quad.try_reserve_exact(4).map_err(|_| capacity_error())?;
                quad.extend([previous[i], previous[next], ring[next], ring[i]]);
                result.faces.push(quad);
            }
            std::mem::swap(&mut previous, &mut ring);
        }
        Ok(result)
    }

    // -- Insert edge loop ----------------------------------------------------

    /// Splits every face incident to `edge` by a chord from the edge
    /// point at parameter `t` to the farthest opposite edge of the face,
    /// inserting an edge loop through the edge.
    pub fn insert_edge_loop(&self, edge: (usize, usize), t: f64) -> SubDResult<SubDMesh> {
        if !t.is_finite() || t <= 0.0 || t >= 1.0 {
            return Err(SubDError::InvalidParameter(
                "edge-loop parameter must be between 0 and 1".to_string(),
            ));
        }
        let (a, b) = edge_key(edge.0, edge.1);
        if a == b {
            return Err(SubDError::InvalidEdge(a, b));
        }
        if a >= self.vertices.len() {
            return Err(SubDError::InvalidVertexIndex(a));
        }
        if b >= self.vertices.len() {
            return Err(SubDError::InvalidVertexIndex(b));
        }
        let incident: Vec<usize> = self
            .faces
            .iter()
            .enumerate()
            .filter(|(_, face)| face_contains_edge(face, a, b))
            .map(|(index, _)| index)
            .collect();
        if incident.is_empty() {
            return Err(SubDError::InvalidEdge(a, b));
        }

        let mut result = self.clone();
        let edge_point_pos = self.vertices[a].lerp(self.vertices[b], t);
        let edge_point = result.add_vertex(edge_point_pos);
        let edge_midpoint = (self.vertices[a] + self.vertices[b]).scale(0.5);

        for face_index in incident {
            let face = result.faces[face_index].clone();
            check_face_vertices(self, &face)?;
            // Farthest edge (other than the target edge) from the target.
            let mut opposite: Option<(usize, usize)> = None;
            let mut best_distance = f64::NEG_INFINITY;
            for (x, y) in directed_edges(&face) {
                if edge_key(x, y) == (a, b) {
                    continue;
                }
                let midpoint = (result.vertices[x] + result.vertices[y]).scale(0.5);
                let distance = midpoint.distance(edge_midpoint);
                if distance > best_distance {
                    best_distance = distance;
                    opposite = Some((x, y));
                }
            }
            let Some((ox, oy)) = opposite else {
                continue;
            };
            // The opposite edge is traversed against the target edge,
            // so the synchronised parameter is mirrored.
            let opposite_pos = result.vertices[ox].lerp(result.vertices[oy], 1.0 - t);
            let opposite_point = result.add_vertex(opposite_pos);

            let mut augmented: Vec<usize> = Vec::with_capacity(face.len() + 2);
            for (current, next) in directed_edges(&face) {
                augmented.push(current);
                if edge_key(current, next) == (a, b) {
                    augmented.push(edge_point);
                }
                if current == ox && next == oy {
                    augmented.push(opposite_point);
                }
            }
            let Some(first) = augmented.iter().position(|&v| v == edge_point) else {
                continue;
            };
            let Some(second) = augmented.iter().position(|&v| v == opposite_point) else {
                continue;
            };
            let (lo, hi) = if first < second {
                (first, second)
            } else {
                (second, first)
            };
            let mut first_face: Vec<usize> = augmented[lo..=hi].to_vec();
            let mut second_face: Vec<usize> = augmented[hi..].to_vec();
            second_face.extend_from_slice(&augmented[..=lo]);
            if first_face.len() >= 3 && second_face.len() >= 3 {
                result.faces[face_index] = std::mem::take(&mut first_face);
                result.faces.push(second_face);
            }
        }

        if let Some(&sharpness) = self.creases.get(&(a, b)) {
            result.creases.remove(&(a, b));
            result.creases.insert(edge_key(a, edge_point), sharpness);
            result.creases.insert(edge_key(edge_point, b), sharpness);
        }
        Ok(result)
    }

    // -- Reflect (live symmetry) ----------------------------------------------

    /// Rhino `Reflect`: clips the cage to the kept side of `plane`,
    /// mirrors that side across the plane and welds the seam vertices
    /// lying on the plane, giving a cage symmetric about the plane.
    pub fn reflect(&self, plane: Plane) -> SubDResult<SubDMesh> {
        self.validate()?;
        if self.faces.is_empty() || self.vertices.is_empty() {
            return Err(SubDError::EmptyMesh);
        }
        let normal = plane_normal(&plane);
        let origin = plane.origin;
        let signed = |point: Vec3| (point - origin).dot(normal);
        let total: f64 = self.vertices.iter().map(|&point| signed(point)).sum();
        let sign = if total >= 0.0 { 1.0 } else { -1.0 };
        const EPS: f64 = 1e-7;

        // Clip every face to the kept half-space (Sutherland-Hodgman).
        let mut clipped_vertices: Vec<Vec3> = self.vertices.clone();
        let mut intersection_map: HashMap<(usize, usize), usize> = HashMap::new();
        let mut clipped_faces: Vec<Vec<usize>> = Vec::new();
        for face in &self.faces {
            let mut out: Vec<usize> = Vec::new();
            for i in 0..face.len() {
                let current = face[i];
                let next = face[(i + 1) % face.len()];
                let p_current = self.vertices[current];
                let p_next = self.vertices[next];
                let d_current = sign * signed(p_current);
                let d_next = sign * signed(p_next);
                let current_in = d_current >= -EPS;
                let next_in = d_next >= -EPS;
                if current_in {
                    push_unique(&mut out, current);
                }
                if current_in != next_in {
                    let dc = signed(p_current);
                    let dn = signed(p_next);
                    let denom = dc - dn;
                    let t = if denom.abs() > 0.0 {
                        (dc / denom).clamp(0.0, 1.0)
                    } else {
                        0.5
                    };
                    let key = edge_key(current, next);
                    let intersection_index =
                        *intersection_map.entry(key).or_insert_with(|| {
                            let mut point = p_current.lerp(p_next, t);
                            // Snap exactly onto the plane.
                            point = point - normal.scale(signed(point));
                            let created = clipped_vertices.len();
                            clipped_vertices.push(point);
                            created
                        });
                    push_unique(&mut out, intersection_index);
                }
            }
            if out.len() >= 3 {
                if out.first() == out.last() {
                    out.pop();
                }
                if out.len() >= 3 {
                    clipped_faces.push(out);
                }
            }
        }
        if clipped_faces.is_empty() {
            return Err(SubDError::Unsupported(
                "reflect plane clips away the whole cage".to_string(),
            ));
        }

        // Compact to vertices actually used by the clipped faces.
        let mut used: HashSet<usize> = HashSet::new();
        for face in &clipped_faces {
            used.extend(face.iter().copied());
        }
        let mut old_indices: Vec<usize> = used.into_iter().collect();
        old_indices.sort_unstable();
        let mut remap: HashMap<usize, usize> = HashMap::new();
        for (new_index, &old_index) in old_indices.iter().enumerate() {
            remap.insert(old_index, new_index);
        }
        let compact_vertices: Vec<Vec3> = old_indices
            .iter()
            .map(|&old_index| clipped_vertices[old_index])
            .collect();
        let compact_faces: Vec<Vec<usize>> = clipped_faces
            .iter()
            .map(|face| face.iter().map(|&v| remap[&v]).collect())
            .collect();
        let mut compact_creases: HashMap<(usize, usize), f64> = HashMap::new();
        for (&(a, b), &sharpness) in &self.creases {
            if let (Some(&na), Some(&nb)) = (remap.get(&a), remap.get(&b)) {
                compact_creases.insert(edge_key(na, nb), sharpness);
            }
        }
        let clipped = SubDMesh {
            name: self.name.clone(),
            vertices: compact_vertices,
            faces: compact_faces,
            creases: compact_creases,
            reflect_plane: Some(plane),
        };

        // Mirror the clipped half and weld seam vertices on the plane.
        let mut result = clipped.clone();
        let mut mirror_map: Vec<usize> = vec![0; clipped.vertices.len()];
        for (i, &point) in clipped.vertices.iter().enumerate() {
            let distance = signed(point);
            if distance.abs() <= 1e-6 {
                mirror_map[i] = i;
            } else {
                let created = result.vertices.len();
                result
                    .vertices
                    .push(point - normal.scale(2.0 * distance));
                mirror_map[i] = created;
            }
        }
        for face in &clipped.faces {
            let mirrored: Vec<usize> =
                face.iter().rev().map(|&vertex| mirror_map[vertex]).collect();
            result.faces.push(mirrored);
        }
        for (&(a, b), &sharpness) in &clipped.creases {
            let (ma, mb) = (mirror_map[a], mirror_map[b]);
            if ma != mb {
                result.creases.insert(edge_key(ma, mb), sharpness);
            }
        }
        result.reflect_plane = Some(plane);
        Ok(result)
    }

    // -- ToNURBS patch extraction ----------------------------------------------

    /// Extracts one 4x4 bicubic B-spline control-point grid per regular
    /// quad face (all four corners valence 4 with quad neighbours on
    /// every side and a diagonal face at every corner). On a regular
    /// mesh Catmull-Clark is bicubic B-spline subdivision, so these are
    /// exactly the patches produced by one Catmull-Clark step. When no
    /// face is fully regular (e.g. a single quad), every quad face
    /// yields a patch whose missing neighbours are filled by
    /// parallelogram extrapolation, so the result is never empty for a
    /// quad cage. Each patch is `rows[v][u]`, `v, u` in `0..4`:
    /// the central 2x2 are the face corners.
    pub fn to_nurbs_patches(&self) -> Vec<Vec<Vec<Vec3>>> {
        let mut regular: Vec<Vec<Vec<Vec3>>> = Vec::new();
        let mut fallback: Vec<Vec<Vec<Vec3>>> = Vec::new();
        for (face_index, face) in self.faces.iter().enumerate() {
            if face.len() != 4
                || face
                    .iter()
                    .any(|&vertex| vertex >= self.vertices.len())
            {
                continue;
            }
            match regular_patch_grid(self, face_index, face) {
                Some(grid) => regular.push(
                    grid.iter()
                        .map(|row| row.iter().map(|&v| self.vertices[v]).collect())
                        .collect(),
                ),
                None => fallback.push(extrapolated_patch(self, face_index, face)),
            }
        }
        if regular.is_empty() {
            fallback
        } else {
            regular
        }
    }

    // -- Crease / scale / delete / subdivide-cage (Rhino 9 tools) -----------

    /// Rhino `Crease`: sets the semi-sharp crease weight, clamped to
    /// `0.0..=10.0`, on every specified undirected edge. A clamped
    /// weight of `0.0` clears the edge (smooth). Self-loops and
    /// out-of-range indices are ignored, matching `set_crease`.
    /// Catmull-Clark clamps the stored weight to `0.0..=1.0` when
    /// blending edge/vertex points, so any weight at or above `1.0`
    /// behaves as a fully sharp crease during subdivision.
    pub fn crease_edges(&mut self, edges: &[(usize, usize)], weight: f64) {
        let weight = if weight.is_nan() {
            0.0
        } else {
            weight.clamp(0.0, 10.0)
        };
        for &(a, b) in edges {
            if a == b || a >= self.vertices.len() || b >= self.vertices.len() {
                continue;
            }
            let key = edge_key(a, b);
            if weight <= 0.0 {
                self.creases.remove(&key);
            } else {
                self.creases.insert(key, weight);
            }
        }
    }

    /// Rhino `RemoveCrease`: clears every crease, restoring a fully
    /// smooth cage.
    pub fn remove_all_creases(&mut self) {
        self.creases.clear();
    }

    /// Scales the vertices of `face_idx` uniformly about the face
    /// centroid by `factor` (finite and `> 0.01`). Vertices are shared
    /// in the cage, so neighbouring faces follow the moved corners.
    /// On error the mesh is left unchanged.
    pub fn scale_face(&mut self, face_idx: usize, factor: f64) -> Result<(), String> {
        if !factor.is_finite() || factor <= 0.01 {
            return Err(format!(
                "scale factor must be finite and > 0.01, got {factor}"
            ));
        }
        let face = match self.faces.get(face_idx) {
            Some(face) => face.clone(),
            None => return Err(format!("invalid face index {face_idx}")),
        };
        if face.len() < 3 {
            return Err(format!("degenerate face {face_idx}"));
        }
        for &vertex in &face {
            if vertex >= self.vertices.len() {
                return Err(format!("invalid vertex index {vertex}"));
            }
        }
        let centroid = crate::mesh::face_center_of(&self.vertices, &face);
        let mut seen = HashSet::new();
        for &vertex in &face {
            if seen.insert(vertex) {
                let point = self.vertices[vertex];
                self.vertices[vertex] = centroid + (point - centroid).scale(factor);
            }
        }
        Ok(())
    }

    /// Removes `face_idx`, leaving its edges as an open boundary
    /// (e.g. a skylight opening before `bridge_faces`). Creases on
    /// edges that no longer exist in the cage are pruned; creases on
    /// surviving boundary edges are kept. Vertex indices are stable.
    pub fn delete_face(&mut self, face_idx: usize) -> Result<(), String> {
        if face_idx >= self.faces.len() {
            return Err(format!("invalid face index {face_idx}"));
        }
        self.faces.remove(face_idx);
        let mut live_edges: HashSet<(usize, usize)> = HashSet::new();
        for face in &self.faces {
            for (a, b) in directed_edges(face) {
                if a != b {
                    live_edges.insert(edge_key(a, b));
                }
            }
        }
        self.creases.retain(|edge, _| live_edges.contains(edge));
        Ok(())
    }

    /// Rhino `Subdivide`: permanently refines the control cage by
    /// `levels.clamp(1, 3)` Catmull-Clark iterations, returning the
    /// refined cage. Semi-sharp crease weights decay per level
    /// exactly as in `subdivide` (sharpness `1.0` stays sharp).
    pub fn subdivide_cage(&self, levels: usize) -> SubDMesh {
        self.subdivide(levels.clamp(1, 3))
    }
}

fn face_contains_edge(face: &[usize], a: usize, b: usize) -> bool {
    face_traverses(face, a, b) || face_traverses(face, b, a)
}

fn face_traverses(face: &[usize], a: usize, b: usize) -> bool {
    if face.len() < 2 {
        return false;
    }
    (0..face.len()).any(|i| face[i] == a && face[(i + 1) % face.len()] == b)
}

/// The neighbour of `vertex` in `face` that is not `exclude`.
fn face_other_neighbour(face: &[usize], vertex: usize, exclude: usize) -> Option<usize> {
    let position = face.iter().position(|&v| v == vertex)?;
    let len = face.len();
    let previous = face[(position + len - 1) % len];
    let next = face[(position + 1) % len];
    if previous != exclude && previous != vertex {
        Some(previous)
    } else if next != exclude && next != vertex {
        Some(next)
    } else {
        None
    }
}

fn vertex_neighbours(mesh: &SubDMesh, vertex: usize) -> HashSet<usize> {
    let mut neighbours = HashSet::new();
    for face in &mesh.faces {
        if let Some(position) = face.iter().position(|&v| v == vertex) {
            let len = face.len();
            neighbours.insert(face[(position + len - 1) % len]);
            neighbours.insert(face[(position + 1) % len]);
        }
    }
    neighbours
}

fn incident_face_count(mesh: &SubDMesh, vertex: usize) -> usize {
    mesh.faces
        .iter()
        .filter(|face| face.contains(&vertex))
        .count()
}

/// The other quad face sharing edge `a-b`, if any.
fn other_quad_face(
    mesh: &SubDMesh,
    current_face: usize,
    a: usize,
    b: usize,
) -> Option<Vec<usize>> {
    mesh.faces.iter().enumerate().find_map(|(index, face)| {
        if index != current_face && face.len() == 4 && face_contains_edge(face, a, b) {
            Some(face.clone())
        } else {
            None
        }
    })
}

/// Diagonal vertex at corner `a` across neighbours `x` and `y`: the
/// fourth vertex of the quad face through `a`, `x` and `y`.
fn corner_diagonal(mesh: &SubDMesh, a: usize, x: usize, y: usize) -> Option<usize> {
    let neighbours_x = vertex_neighbours(mesh, x);
    let neighbours_y = vertex_neighbours(mesh, y);
    let mut candidates: Vec<usize> = neighbours_x
        .intersection(&neighbours_y)
        .copied()
        .filter(|&candidate| candidate != a)
        .collect();
    candidates.sort_unstable();
    candidates.into_iter().find(|&candidate| {
        mesh.faces.iter().any(|face| {
            face.contains(&a)
                && face.contains(&x)
                && face.contains(&y)
                && face.contains(&candidate)
        })
    })
}

fn corner_neighbour_indices(
    mesh: &SubDMesh,
    face_index: usize,
    face: &[usize],
) -> ([Option<usize>; 8], [Option<usize>; 4]) {
    // Order: nb_a, nb_b, nt_d, nt_c, nl_a, nl_d, nr_b, nr_c and the
    // diagonals at a, b, c, d. Face order is a, b, c, d.
    let (a, b, c, d) = (face[0], face[1], face[2], face[3]);
    let aligned = |edge_a: usize, edge_b: usize| -> (Option<usize>, Option<usize>) {
        match other_quad_face(mesh, face_index, edge_a, edge_b) {
            Some(other) => (
                face_other_neighbour(&other, edge_a, edge_b),
                face_other_neighbour(&other, edge_b, edge_a),
            ),
            None => (None, None),
        }
    };
    let (nb_a, nb_b) = aligned(a, b);
    let (nt_d, nt_c) = aligned(d, c);
    let (nl_a, nl_d) = aligned(a, d);
    let (nr_b, nr_c) = aligned(b, c);
    let diag_a = match (nb_a, nl_a) {
        (Some(x), Some(y)) => corner_diagonal(mesh, a, x, y),
        _ => None,
    };
    let diag_b = match (nb_b, nr_b) {
        (Some(x), Some(y)) => corner_diagonal(mesh, b, x, y),
        _ => None,
    };
    let diag_c = match (nr_c, nt_c) {
        (Some(x), Some(y)) => corner_diagonal(mesh, c, x, y),
        _ => None,
    };
    let diag_d = match (nl_d, nt_d) {
        (Some(x), Some(y)) => corner_diagonal(mesh, d, x, y),
        _ => None,
    };
    (
        [nb_a, nb_b, nt_d, nt_c, nl_a, nl_d, nr_b, nr_c],
        [diag_a, diag_b, diag_c, diag_d],
    )
}

fn regular_patch_grid(
    mesh: &SubDMesh,
    face_index: usize,
    face: &[usize],
) -> Option<Vec<Vec<usize>>> {
    let (a, b, c, d) = (face[0], face[1], face[2], face[3]);
    if [a, b, c, d]
        .iter()
        .any(|&vertex| incident_face_count(mesh, vertex) != 4)
    {
        return None;
    }
    let ([nb_a, nb_b, nt_d, nt_c, nl_a, nl_d, nr_b, nr_c], [diag_a, diag_b, diag_c, diag_d]) =
        corner_neighbour_indices(mesh, face_index, face);
    Some(vec![
        vec![
            diag_a?,
            nb_a?,
            nb_b?,
            diag_b?,
        ],
        vec![nl_a?, a, b, nr_b?],
        vec![nl_d?, d, c, nr_c?],
        vec![diag_d?, nt_d?, nt_c?, diag_c?],
    ])
}

fn extrapolated_patch(
    mesh: &SubDMesh,
    face_index: usize,
    face: &[usize],
) -> Vec<Vec<Vec3>> {
    let (a, b, c, d) = (face[0], face[1], face[2], face[3]);
    let (pa, pb, pc, pd) = (
        mesh.vertices[a],
        mesh.vertices[b],
        mesh.vertices[c],
        mesh.vertices[d],
    );
    let ([nb_a, nb_b, nt_d, nt_c, nl_a, nl_d, nr_b, nr_c], diagonals) =
        corner_neighbour_indices(mesh, face_index, face);
    let point_or = |index: Option<usize>, estimate: Vec3| -> Vec3 {
        index
            .filter(|&vertex| vertex < mesh.vertices.len())
            .map_or(estimate, |vertex| mesh.vertices[vertex])
    };
    let p_nb_a = point_or(nb_a, pa.scale(2.0) - pd);
    let p_nb_b = point_or(nb_b, pb.scale(2.0) - pc);
    let p_nt_d = point_or(nt_d, pd.scale(2.0) - pa);
    let p_nt_c = point_or(nt_c, pc.scale(2.0) - pb);
    let p_nl_a = point_or(nl_a, pa.scale(2.0) - pb);
    let p_nl_d = point_or(nl_d, pd.scale(2.0) - pc);
    let p_nr_b = point_or(nr_b, pb.scale(2.0) - pa);
    let p_nr_c = point_or(nr_c, pc.scale(2.0) - pd);
    let p_diag_a = point_or(diagonals[0], p_nb_a + p_nl_a - pa);
    let p_diag_b = point_or(diagonals[1], p_nb_b + p_nr_b - pb);
    let p_diag_c = point_or(diagonals[2], p_nr_c + p_nt_c - pc);
    let p_diag_d = point_or(diagonals[3], p_nl_d + p_nt_d - pd);
    vec![
        vec![p_diag_a, p_nb_a, p_nb_b, p_diag_b],
        vec![p_nl_a, pa, pb, p_nr_b],
        vec![p_nl_d, pd, pc, p_nr_c],
        vec![p_diag_d, p_nt_d, p_nt_c, p_diag_c],
    ]
}

// -- Free-function forms ----------------------------------------------------

pub fn set_crease(mesh: &mut SubDMesh, a: usize, b: usize, sharpness: f64) {
    mesh.set_crease(a, b, sharpness);
}

pub fn remove_crease(mesh: &mut SubDMesh, a: usize, b: usize) {
    mesh.remove_crease(a, b);
}

pub fn extrude_faces(
    mesh: &SubDMesh,
    face_indices: &[usize],
    distance: f64,
) -> SubDResult<SubDMesh> {
    mesh.extrude_faces(face_indices, distance)
}

pub fn inset_faces(
    mesh: &SubDMesh,
    face_indices: &[usize],
    ratio: f64,
) -> SubDResult<SubDMesh> {
    mesh.inset_faces(face_indices, ratio)
}

pub fn bevel_edges(mesh: &SubDMesh, edges: &[(usize, usize)], width: f64) -> SubDResult<SubDMesh> {
    mesh.bevel_edges(edges, width)
}

pub fn bridge_faces(
    mesh: &SubDMesh,
    face_a: usize,
    face_b: usize,
    segments: usize,
) -> SubDResult<SubDMesh> {
    mesh.bridge_faces(face_a, face_b, segments)
}

pub fn insert_edge_loop(mesh: &SubDMesh, edge: (usize, usize), t: f64) -> SubDResult<SubDMesh> {
    mesh.insert_edge_loop(edge, t)
}

pub fn reflect(mesh: &SubDMesh, plane: Plane) -> SubDResult<SubDMesh> {
    mesh.reflect(plane)
}

pub fn to_nurbs_patches(mesh: &SubDMesh) -> Vec<Vec<Vec<Vec3>>> {
    mesh.to_nurbs_patches()
}

pub fn crease_edges(mesh: &mut SubDMesh, edges: &[(usize, usize)], weight: f64) {
    mesh.crease_edges(edges, weight);
}

pub fn remove_all_creases(mesh: &mut SubDMesh) {
    mesh.remove_all_creases();
}

pub fn scale_face(mesh: &mut SubDMesh, face_idx: usize, factor: f64) -> Result<(), String> {
    mesh.scale_face(face_idx, factor)
}

pub fn delete_face(mesh: &mut SubDMesh, face_idx: usize) -> Result<(), String> {
    mesh.delete_face(face_idx)
}

pub fn subdivide_cage(mesh: &SubDMesh, levels: usize) -> SubDMesh {
    mesh.subdivide_cage(levels)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn approx(actual: f64, expected: f64) {
        assert!(
            (actual - expected).abs() < 1e-9,
            "expected {expected}, got {actual}"
        );
    }

    fn face_area(mesh: &SubDMesh, face_index: usize) -> f64 {
        let face = &mesh.faces[face_index];
        let mut sum = Vec3::zero();
        for i in 0..face.len() {
            sum = sum + mesh.vertices[face[i]]
                .cross(mesh.vertices[face[(i + 1) % face.len()]]);
        }
        sum.length() * 0.5
    }

    #[test]
    fn bridge_preserves_aligned_tube_and_rejects_only_unrepresentable_counts() {
        let mut mesh = SubDMesh::new("two separate square rims");
        for z in [0., 3.] {
            for (x, y) in [(0., 0.), (2., 0.), (2., 2.), (0., 2.)] {
                mesh.add_vertex(Vec3::new(x, y, z));
            }
        }
        mesh.add_face(&[0, 1, 2, 3]).unwrap();
        mesh.add_face(&[6, 5, 4, 7]).unwrap();
        let source = mesh.clone();
        let out = bridge_faces(&mesh, 0, 1, 3).unwrap();
        assert_eq!((out.vertices.len(), out.faces.len()), (16, 12));
        for (step, z) in [1., 2.].into_iter().enumerate() {
            for i in 0..4 {
                let p = source.vertices[i];
                assert_eq!(out.vertices[8 + step * 4 + i], Vec3::new(p.x, p.y, z));
            }
        }
        assert_eq!(out.faces[0], vec![0, 1, 9, 8]);
        assert_eq!(out.faces[8], vec![12, 13, 5, 4]);
        assert!(out.faces.iter().all(|face| face.len() == 4));
        out.validate().unwrap();
        // The first count overflows usize; the second fits a face count
        // but cannot fit Vec storage. Neither should enter the loop.
        for n in [usize::MAX, usize::MAX / 4] {
            assert!(matches!(mesh.bridge_faces(0, 1, n), Err(SubDError::InvalidParameter(_))));
        }
        assert_eq!(mesh, source);
        mesh.faces[1][2] = usize::MAX;
        assert_eq!(mesh.bridge_faces(0, 1, 2), Err(SubDError::InvalidVertexIndex(usize::MAX)));
    }

    #[test]
    fn edge_edits_report_a_missing_incident_vertex_without_unwind() {
        let mut mesh = SubDMesh::subd_plane(Vec3::zero(), 2., 2., 1, 1);
        mesh.faces[0] = vec![0, 1, usize::MAX, 2];
        let malformed = mesh.clone();
        for result in [mesh.bevel_edges(&[(0, 1)], 0.2), mesh.insert_edge_loop((0, 1), 0.5)] {
            assert_eq!(result, Err(SubDError::InvalidVertexIndex(usize::MAX)));
        }
        assert_eq!(mesh, malformed);
    }

    #[test]
    fn crease_set_clamp_and_remove() {
        let mut mesh = SubDMesh::subd_plane(Vec3::zero(), 2.0, 2.0, 1, 1);
        mesh.set_crease(0, 1, 2.5);
        approx(mesh.crease_sharpness(1, 0), 1.0);
        mesh.set_crease(1, 0, 0.4);
        approx(mesh.crease_sharpness(0, 1), 0.4);
        mesh.set_crease(0, 1, 0.0);
        approx(mesh.crease_sharpness(0, 1), 0.0);
        assert!(mesh.creases.is_empty());

        mesh.set_crease(0, 99, 1.0); // ignored, no panic
        assert!(mesh.creases.is_empty());
        assert!(mesh.try_set_crease(0, 99, 1.0).is_err());
        assert!(mesh.try_set_crease(0, 0, 1.0).is_err());

        set_crease(&mut mesh, 3, 2, 0.75);
        approx(mesh.crease_sharpness(2, 3), 0.75);
        remove_crease(&mut mesh, 2, 3);
        assert!(mesh.creases.is_empty());
    }

    #[test]
    fn extrude_box_top_face() {
        let cube = SubDMesh::subd_box(Vec3::zero(), 2.0, 2.0, 2.0, 1, 1, 1);
        // Face 0 is a +Z top quad; extruding it raises a clean tower.
        let extruded = cube.extrude_faces(&[0], 1.0).unwrap();
        assert_eq!(extruded.vertex_count(), 12);
        assert_eq!(extruded.face_count(), 10); // 6 - 1 + 4 sides + 1 cap
        assert!(extruded.is_closed());
        approx(extruded.bounding_box().max.z, 2.0);
        approx(extruded.bounding_box().min.z, -1.0);
        extruded.validate().unwrap();

        assert!(cube.extrude_faces(&[99], 1.0).is_err());
        assert!(cube.extrude_faces(&[0], 0.0).is_err());
        assert!(cube.extrude_faces(&[], 1.0).is_err());

        // Free-function form.
        let via_fn = extrude_faces(&cube, &[0], 1.0).unwrap();
        assert_eq!(via_fn.face_count(), extruded.face_count());
    }

    #[test]
    fn inset_box_top_face_shrinks() {
        let cube = SubDMesh::subd_box(Vec3::zero(), 2.0, 2.0, 2.0, 1, 1, 1);
        let inset = cube.inset_faces(&[0], 0.25).unwrap();
        assert_eq!(inset.vertex_count(), 12);
        assert_eq!(inset.face_count(), 10); // 6 - 1 + 4 ledge + 1 inner
        let inner_index = inset.face_count() - 1;
        approx(face_area(&inset, inner_index), 2.25);
        inset.validate().unwrap();

        assert!(cube.inset_faces(&[0], 0.0).is_err());
        assert!(cube.inset_faces(&[0], 1.0).is_err());
        assert!(cube.inset_faces(&[42], 0.25).is_err());
    }

    #[test]
    fn bevel_box_edge_adds_strip() {
        let cube = SubDMesh::subd_box(Vec3::zero(), 2.0, 2.0, 2.0, 1, 1, 1);
        let edge = cube.edges()[0];
        let bevelled = cube.bevel_edges(&[edge], 0.2).unwrap();
        assert!(bevelled.vertex_count() > cube.vertex_count());
        assert!(bevelled.face_count() > cube.face_count());
        // 8 + 4 offset points; 6 faces + 1 strip + 2 end triangles,
        // with the 2 incident faces reshaped in place.
        assert_eq!(bevelled.vertex_count(), 12);
        assert_eq!(bevelled.face_count(), 9);
        approx(bevelled.crease_sharpness(edge.0, edge.1), 0.0);
        bevelled.validate().unwrap();

        assert!(cube.bevel_edges(&[], 0.2).is_err());
        assert!(cube.bevel_edges(&[edge], -1.0).is_err());
        assert!(cube.bevel_edges(&[(0, 0)], 0.2).is_err());
    }

    #[test]
    fn bridge_two_plane_faces_with_tube() {
        let plane = SubDMesh::subd_plane(Vec3::zero(), 2.0, 1.0, 2, 1);
        assert_eq!(plane.face_count(), 2);
        let bridged = plane.bridge_faces(0, 1, 2).unwrap();
        // 2 faces removed, 2 segments x 4 tube quads added; one new ring.
        assert_eq!(bridged.vertex_count(), plane.vertex_count() + 4);
        assert_eq!(bridged.face_count(), 8);
        assert!(bridged.faces.iter().all(|face| face.len() == 4));
        bridged.validate().unwrap();

        assert!(plane.bridge_faces(0, 0, 1).is_err());
        assert!(plane.bridge_faces(0, 1, 0).is_err());
        assert!(plane.bridge_faces(0, 99, 1).is_err());

        let one = bridge_faces(&plane, 0, 1, 1).unwrap();
        assert_eq!(one.face_count(), 4);
        assert_eq!(one.vertex_count(), plane.vertex_count());
    }

    #[test]
    fn insert_edge_loop_splits_faces() {
        let plane = SubDMesh::subd_plane(Vec3::zero(), 2.0, 2.0, 1, 1);
        let looped = plane.insert_edge_loop((0, 1), 0.5).unwrap();
        // +1 split point on the edge, +1 on the opposite edge; 1 face -> 2.
        assert_eq!(looped.vertex_count(), 6);
        assert_eq!(looped.face_count(), 2);
        assert!(looped
            .vertices
            .iter()
            .any(|&point| point == Vec3::new(-1.0, 0.0, 0.0)));
        looped.validate().unwrap();

        assert!(plane.insert_edge_loop((0, 1), 0.0).is_err());
        assert!(plane.insert_edge_loop((0, 1), 1.0).is_err());
        assert!(plane.insert_edge_loop((0, 99), 0.5).is_err());

        // Interior edge of a 2x1 plane splits both incident faces.
        let wide = SubDMesh::subd_plane(Vec3::zero(), 2.0, 1.0, 2, 1);
        let interior_edge = wide.edges().into_iter().find(|&(a, b)| {
            wide.faces
                .iter()
                .filter(|face| face_contains_edge(face, a, b))
                .count()
                == 2
        });
        let interior_edge = interior_edge.unwrap();
        let split = wide.insert_edge_loop(interior_edge, 0.5).unwrap();
        assert_eq!(split.face_count(), wide.face_count() + 2);
        assert_eq!(split.vertex_count(), wide.vertex_count() + 3);
    }

    #[test]
    fn reflect_offset_quad_is_symmetric() {
        // Single quad spanning x in [0, 2]; reflect across x = 0.
        let quad = SubDMesh::subd_plane(Vec3::new(1.0, 0.0, 0.0), 2.0, 2.0, 1, 1);
        let reflected = quad.reflect(Plane::yz()).unwrap();
        assert_eq!(reflected.face_count(), 2);
        // Two seam vertices on the plane are welded; the two x=2
        // corners gain mirrored counterparts: 4 + 2 = 6 vertices.
        assert_eq!(reflected.vertex_count(), 6);
        assert!(reflected.reflect_plane.is_some());
        for point in &reflected.vertices {
            let mirror = Vec3::new(-point.x, point.y, point.z);
            assert!(
                reflected.vertices.iter().any(|&other| {
                    (other.x - mirror.x).abs() < 1e-9
                        && (other.y - mirror.y).abs() < 1e-9
                        && (other.z - mirror.z).abs() < 1e-9
                }),
                "no mirrored counterpart for {point:?}"
            );
        }
        approx(reflected.bounding_box().min.x, -2.0);
        approx(reflected.bounding_box().max.x, 2.0);
    }

    #[test]
    fn reflect_centered_box_stays_centered_and_closed() {
        let cube = SubDMesh::subd_box(Vec3::zero(), 2.0, 2.0, 2.0, 1, 1, 1);
        let reflected = cube.reflect(Plane::yz()).unwrap();
        let bbox = reflected.bounding_box();
        approx(bbox.min.x, -1.0);
        approx(bbox.max.x, 1.0);
        approx(bbox.min.y, -1.0);
        approx(bbox.max.y, 1.0);
        approx(bbox.min.z, -1.0);
        approx(bbox.max.z, 1.0);
        assert!(reflected.is_closed());
        reflected.validate().unwrap();
    }

    #[test]
    fn nurbs_patches_are_4x4() {
        // Single quad: no regular neighbourhood, extrapolated fallback.
        let plane = SubDMesh::subd_plane(Vec3::zero(), 2.0, 2.0, 1, 1);
        let patches = plane.to_nurbs_patches();
        assert_eq!(patches.len(), 1);
        assert_eq!(patches[0].len(), 4);
        assert!(patches[0].iter().all(|row| row.len() == 4));
        // Central 2x2 are the face corners.
        assert_eq!(patches[0][1][1], plane.vertices[plane.faces[0][0]]);
        assert_eq!(patches[0][1][2], plane.vertices[plane.faces[0][1]]);
        assert_eq!(patches[0][2][2], plane.vertices[plane.faces[0][2]]);
        assert_eq!(patches[0][2][1], plane.vertices[plane.faces[0][3]]);

        // Closed cube (all corners extraordinary): fallback gives 6.
        let cube = SubDMesh::subd_box(Vec3::zero(), 2.0, 2.0, 2.0, 1, 1, 1);
        let cube_patches = cube.to_nurbs_patches();
        assert_eq!(cube_patches.len(), 6);
        assert!(cube_patches
            .iter()
            .all(|patch| patch.len() == 4 && patch.iter().all(|row| row.len() == 4)));

        // Larger plane grid: the centre face is fully regular; its
        // patch must be built from real neighbouring vertices.
        let grid = SubDMesh::subd_plane(Vec3::zero(), 4.0, 4.0, 3, 3);
        let grid_patches = grid.to_nurbs_patches();
        assert_eq!(grid_patches.len(), 1);
        let centre_face = &grid.faces[4];
        assert_eq!(grid_patches[0][1][1], grid.vertices[centre_face[0]]);
        assert_eq!(grid_patches[0][2][2], grid.vertices[centre_face[2]]);

        // Sphere: at least one regular panel-interior patch.
        let sphere = SubDMesh::subd_sphere(Vec3::zero(), 1.0);
        let sphere_patches = sphere.to_nurbs_patches();
        assert!(!sphere_patches.is_empty());
        assert!(sphere_patches
            .iter()
            .all(|patch| patch.len() == 4 && patch.iter().all(|row| row.len() == 4)));
        for patch in &sphere_patches {
            for row in patch {
                for point in row {
                    assert!(point.x.is_finite() && point.y.is_finite() && point.z.is_finite());
                }
            }
        }
    }

    #[test]
    fn crease_edges_sharpens_and_remove_all_creases_restores_smooth() {
        let mut mesh = SubDMesh::subd_plane(Vec3::zero(), 2.0, 2.0, 1, 1);
        crease_edges(&mut mesh, &[(0, 1), (3, 2)], 2.5);
        approx(mesh.crease_sharpness(1, 0), 2.5);
        approx(mesh.crease_sharpness(2, 3), 2.5);
        assert_eq!(mesh.creases.len(), 2);

        // Weight clamps to 10.0; invalid and self edges are ignored.
        crease_edges(&mut mesh, &[(0, 1)], 99.0);
        approx(mesh.crease_sharpness(0, 1), 10.0);
        crease_edges(&mut mesh, &[(0, 0), (0, 99)], 1.0);
        assert_eq!(mesh.creases.len(), 2);

        // A non-positive clamped weight clears the edge back to smooth.
        crease_edges(&mut mesh, &[(0, 1)], -3.0);
        approx(mesh.crease_sharpness(0, 1), 0.0);
        assert_eq!(mesh.creases.len(), 1);

        remove_all_creases(&mut mesh);
        assert!(mesh.creases.is_empty());
        approx(mesh.crease_sharpness(2, 3), 0.0);

        // Method forms agree with the free functions.
        mesh.crease_edges(&[(0, 2)], 0.5);
        approx(mesh.crease_sharpness(2, 0), 0.5);
        mesh.remove_all_creases();
        assert!(mesh.creases.is_empty());
    }

    #[test]
    fn scale_face_shrinks_face_area_proportionally() {
        let mut plane = SubDMesh::subd_plane(Vec3::zero(), 2.0, 2.0, 1, 1);
        let before = face_area(&plane, 0);
        approx(before, 4.0);

        scale_face(&mut plane, 0, 0.5).unwrap();
        let after = face_area(&plane, 0);
        approx(after, before * 0.25);
        approx(after, 1.0);

        // Scaling about the centroid leaves the centre in place.
        let centre = plane.face_center(0).unwrap();
        approx(centre.x, 0.0);
        approx(centre.y, 0.0);
        approx(centre.z, 0.0);
        plane.validate().unwrap();

        // Growing a face scales its area by factor squared as well.
        let mut plane = SubDMesh::subd_plane(Vec3::zero(), 2.0, 2.0, 1, 1);
        plane.scale_face(0, 2.0).unwrap();
        approx(face_area(&plane, 0), 16.0);
    }

    #[test]
    fn scale_face_rejects_invalid_index_and_zero_factor() {
        let mut mesh = SubDMesh::subd_plane(Vec3::zero(), 2.0, 2.0, 1, 1);
        assert!(scale_face(&mut mesh, 99, 0.5).is_err());
        assert!(scale_face(&mut mesh, 0, 0.0).is_err());
        assert!(scale_face(&mut mesh, 0, 0.01).is_err());
        assert!(scale_face(&mut mesh, 0, -1.0).is_err());
        assert!(scale_face(&mut mesh, 0, f64::NAN).is_err());
        assert!(scale_face(&mut mesh, 0, f64::INFINITY).is_err());
        assert!(mesh.scale_face(99, 0.5).is_err());
        // Rejected calls leave the mesh untouched.
        approx(face_area(&mesh, 0), 4.0);
        mesh.validate().unwrap();
    }

    #[test]
    fn delete_face_creates_open_boundary_edges() {
        let mut cube = SubDMesh::subd_box(Vec3::zero(), 2.0, 2.0, 2.0, 1, 1, 1);
        assert!(cube.is_closed());

        delete_face(&mut cube, 0).unwrap();
        assert_eq!(cube.face_count(), 5);
        assert!(!cube.is_closed());
        cube.validate().unwrap();

        // The four edges of the removed face survive as boundary
        // edges shared by exactly one remaining face.
        let boundary = cube
            .edges()
            .into_iter()
            .filter(|&(a, b)| {
                cube.faces
                    .iter()
                    .filter(|face| face_contains_edge(face, a, b))
                    .count()
                    == 1
            })
            .count();
        assert_eq!(boundary, 4);
        // Every cube edge (and its crease) still exists on a side face.
        assert_eq!(cube.creases.len(), 12);

        assert!(delete_face(&mut cube, 99).is_err());
        let face_count = cube.face_count();
        assert!(delete_face(&mut cube, face_count).is_err());
        assert_eq!(cube.face_count(), 5);

        // Deleting the only face of a plane leaves a valid empty cage.
        let mut plane = SubDMesh::subd_plane(Vec3::zero(), 2.0, 2.0, 1, 1);
        plane.delete_face(0).unwrap();
        assert_eq!(plane.face_count(), 0);
        assert!(!plane.is_closed());
        plane.validate().unwrap();
    }

    #[test]
    fn subdivide_cage_quadruples_quad_face_count_per_level() {
        let plane = SubDMesh::subd_plane(Vec3::zero(), 2.0, 2.0, 2, 2);
        assert_eq!(plane.face_count(), 4);
        assert!(plane.faces.iter().all(|face| face.len() == 4));

        let once = subdivide_cage(&plane, 1);
        assert_eq!(once.face_count(), 16);
        assert!(once.faces.iter().all(|face| face.len() == 4));
        once.validate().unwrap();

        let twice = subdivide_cage(&plane, 2);
        assert_eq!(twice.face_count(), 64);
        twice.validate().unwrap();

        // Levels clamp to 1..=3.
        assert_eq!(subdivide_cage(&plane, 0).face_count(), 16);
        assert_eq!(subdivide_cage(&plane, 99).face_count(), 256);

        // The original cage is not mutated.
        assert_eq!(plane.face_count(), 4);
        assert_eq!(plane.subdivide_cage(1).face_count(), 16);
    }

    #[test]
    fn subdivide_cage_preserves_topology_and_bounded_box() {
        // Sharp-creased closed cube: Catmull-Clark keeps it closed
        // and pinned corners hold the exact bounding box.
        let cube = SubDMesh::subd_box(Vec3::zero(), 2.0, 2.0, 2.0, 1, 1, 1);
        assert!(cube.is_closed());
        for levels in [1_usize, 2, 3] {
            let refined = subdivide_cage(&cube, levels);
            assert!(refined.is_closed(), "level {levels} must stay closed");
            assert_eq!(refined.face_count(), cube.face_count() * 4_usize.pow(levels as u32));
            let bbox = refined.bounding_box();
            approx(bbox.min.x, -1.0);
            approx(bbox.max.x, 1.0);
            approx(bbox.min.y, -1.0);
            approx(bbox.max.y, 1.0);
            approx(bbox.min.z, -1.0);
            approx(bbox.max.z, 1.0);
            refined.validate().unwrap();
        }

        // Semi-sharp crease weights decay by 0.5 per level: the two
        // sub-edges of a 0.75 crease carry 0.25 after one level.
        let mut plane = SubDMesh::subd_plane(Vec3::zero(), 2.0, 2.0, 1, 1);
        crease_edges(&mut plane, &[(0, 1)], 0.75);
        let refined = subdivide_cage(&plane, 1);
        assert_eq!(refined.creases.len(), 2);
        assert!(refined
            .creases
            .values()
            .all(|&sharpness| (sharpness - 0.25).abs() < 1e-9));
        refined.validate().unwrap();
    }
}
