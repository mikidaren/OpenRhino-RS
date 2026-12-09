//! Quad-dominant SubD control-cage representation and primitives.
//!
//! Coordinates follow the Z-up convention of `openrhino-geom`.
//! Crease sharpness is stored on the canonical undirected mesh edge
//! `(min(a, b), max(a, b))` with `0.0` = smooth and `1.0` = sharp.

use openrhino_geom::{BoundingBox, Plane, TriMesh, Vec3};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::collections::{HashMap, HashSet};

/// One control-cage face as an ordered loop of vertex indices.
pub type SubDFace = Vec<usize>;

/// Errors returned by fallible SubD operations.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum SubDError {
    #[error("invalid vertex index {0}")]
    InvalidVertexIndex(usize),
    #[error("invalid face index {0}")]
    InvalidFaceIndex(usize),
    #[error("invalid edge ({0}, {1})")]
    InvalidEdge(usize, usize),
    #[error("invalid parameter: {0}")]
    InvalidParameter(String),
    #[error("degenerate face {0}")]
    DegenerateFace(usize),
    #[error("empty mesh")]
    EmptyMesh,
    #[error("unsupported operation: {0}")]
    Unsupported(String),
}

/// Result alias used by every fallible SubD operation.
pub type SubDResult<T> = Result<T, SubDError>;

/// Canonical undirected edge key.
pub fn edge_key(a: usize, b: usize) -> (usize, usize) {
    (a.min(b), a.max(b))
}

pub(crate) fn clamp_sharpness(value: f64) -> f64 {
    if value.is_finite() {
        value.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

/// A crease on one canonical edge.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SubDEdgeCrease {
    pub a: usize,
    pub b: usize,
    /// `0.0` = smooth, `1.0` = fully sharp.
    pub sharpness: f64,
}

impl SubDEdgeCrease {
    pub fn new(a: usize, b: usize, sharpness: f64) -> Self {
        let (a, b) = edge_key(a, b);
        Self {
            a,
            b,
            sharpness: clamp_sharpness(sharpness),
        }
    }

    pub fn from_edge(edge: (usize, usize), sharpness: f64) -> Self {
        Self::new(edge.0, edge.1, sharpness)
    }

    pub fn edge(&self) -> (usize, usize) {
        (self.a, self.b)
    }
}

impl From<(usize, usize, f64)> for SubDEdgeCrease {
    fn from(value: (usize, usize, f64)) -> Self {
        Self::new(value.0, value.1, value.2)
    }
}

/// Rhino SubD display mode (`Tab` toggles between them).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum SubDDisplayMode {
    /// Flat control-cage mode.
    #[default]
    BoxMode,
    /// Catmull-Clark subdivided smooth mode.
    Smooth,
}

impl SubDDisplayMode {
    pub fn to_trimesh(&self, mesh: &SubDMesh, level: usize) -> TriMesh {
        match self {
            Self::BoxMode => mesh.to_box_trimesh(),
            Self::Smooth => mesh.to_smooth_trimesh(level),
        }
    }

    pub fn is_box_mode(&self) -> bool {
        matches!(self, Self::BoxMode)
    }
}

/// Average of the valid vertices of a face.
pub fn face_center_of(vertices: &[Vec3], face: &[usize]) -> Vec3 {
    let mut sum = Vec3::zero();
    let mut count = 0.0_f64;
    for &index in face {
        if index < vertices.len() {
            sum = sum + vertices[index];
            count += 1.0;
        }
    }
    if count > 0.0 {
        sum.scale(1.0 / count)
    } else {
        Vec3::zero()
    }
}

/// Newell normal of a face (unit length, zero for a degenerate face).
pub fn face_normal_of(vertices: &[Vec3], face: &[usize]) -> Vec3 {
    if face.len() < 3 {
        return Vec3::zero();
    }
    let mut sum = Vec3::zero();
    for i in 0..face.len() {
        let a = face[i];
        let b = face[(i + 1) % face.len()];
        if a < vertices.len() && b < vertices.len() {
            sum = sum + vertices[a].cross(vertices[b]);
        }
    }
    sum.normalize()
}

/// Quad-dominant SubD control cage.
#[derive(Debug, Clone, PartialEq)]
pub struct SubDMesh {
    pub name: String,
    pub vertices: Vec<Vec3>,
    pub faces: Vec<SubDFace>,
    /// Canonical edge -> sharpness `0.0..=1.0`.
    pub creases: HashMap<(usize, usize), f64>,
    pub reflect_plane: Option<Plane>,
}

// Serde through a list of crease triples: a JSON object cannot use the
// `(usize, usize)` map keys directly, but the in-memory field type above
// stays exactly the canonical-edge hash map from the specification.
#[derive(Serialize, Deserialize)]
struct SubDMeshRepr {
    name: String,
    vertices: Vec<Vec3>,
    faces: Vec<SubDFace>,
    creases: Vec<(usize, usize, f64)>,
    reflect_plane: Option<Plane>,
}

impl Serialize for SubDMesh {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let repr = SubDMeshRepr {
            name: self.name.clone(),
            vertices: self.vertices.clone(),
            faces: self.faces.clone(),
            creases: self
                .creases
                .iter()
                .map(|(&(a, b), &sharpness)| (a, b, sharpness))
                .collect(),
            reflect_plane: self.reflect_plane,
        };
        repr.serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for SubDMesh {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let repr = SubDMeshRepr::deserialize(deserializer)?;
        Ok(Self {
            name: repr.name,
            vertices: repr.vertices,
            faces: repr.faces,
            creases: repr
                .creases
                .into_iter()
                .map(|(a, b, sharpness)| (edge_key(a, b), clamp_sharpness(sharpness)))
                .filter(|((a, b), _)| a != b)
                .collect(),
            reflect_plane: repr.reflect_plane,
        })
    }
}

impl SubDMesh {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            vertices: Vec::new(),
            faces: Vec::new(),
            creases: HashMap::new(),
            reflect_plane: None,
        }
    }

    pub fn empty(name: impl Into<String>) -> Self {
        Self::new(name)
    }

    pub fn with_name(mut self, name: impl Into<String>) -> Self {
        self.name = name.into();
        self
    }

    pub fn vertex_count(&self) -> usize {
        self.vertices.len()
    }

    pub fn face_count(&self) -> usize {
        self.faces.len()
    }

    pub fn edge_count(&self) -> usize {
        self.edges().len()
    }

    pub fn is_empty(&self) -> bool {
        self.vertices.is_empty() || self.faces.is_empty()
    }

    pub fn add_vertex(&mut self, point: Vec3) -> usize {
        self.vertices.push(point);
        self.vertices.len() - 1
    }

    /// Appends an unchecked face (used when building edited cages).
    pub fn push_face(&mut self, face: SubDFace) {
        self.faces.push(face);
    }

    pub fn add_face(&mut self, face: &[usize]) -> SubDResult<usize> {
        if face.len() < 3 {
            return Err(SubDError::InvalidParameter(
                "face needs at least 3 vertices".to_string(),
            ));
        }
        for &index in face {
            if index >= self.vertices.len() {
                return Err(SubDError::InvalidVertexIndex(index));
            }
        }
        let mut unique = HashSet::new();
        for &index in face {
            if !unique.insert(index) {
                return Err(SubDError::InvalidParameter(
                    "face repeats a vertex".to_string(),
                ));
            }
        }
        self.faces.push(face.to_vec());
        Ok(self.faces.len() - 1)
    }

    /// Sorted canonical edges of the cage.
    pub fn edges(&self) -> Vec<(usize, usize)> {
        let mut set = HashSet::new();
        for face in &self.faces {
            if face.len() < 2 {
                continue;
            }
            for i in 0..face.len() {
                let a = face[i];
                let b = face[(i + 1) % face.len()];
                if a < self.vertices.len() && b < self.vertices.len() && a != b {
                    set.insert(edge_key(a, b));
                }
            }
        }
        let mut edges: Vec<(usize, usize)> = set.into_iter().collect();
        edges.sort_unstable();
        edges
    }

    pub fn crease_sharpness(&self, a: usize, b: usize) -> f64 {
        self.creases
            .get(&edge_key(a, b))
            .copied()
            .unwrap_or(0.0)
    }

    pub fn has_crease(&self, a: usize, b: usize) -> bool {
        self.crease_sharpness(a, b) > 0.0
    }

    pub fn creases_list(&self) -> Vec<SubDEdgeCrease> {
        let mut list: Vec<SubDEdgeCrease> = self
            .creases
            .iter()
            .map(|(&(a, b), &sharpness)| SubDEdgeCrease::new(a, b, sharpness))
            .filter(|crease| crease.sharpness > 0.0)
            .collect();
        list.sort_by_key(|crease| (crease.a, crease.b));
        list
    }

    pub fn face_center(&self, face_index: usize) -> Option<Vec3> {
        self.faces
            .get(face_index)
            .map(|face| face_center_of(&self.vertices, face))
    }

    pub fn face_normal(&self, face_index: usize) -> Option<Vec3> {
        self.faces
            .get(face_index)
            .map(|face| face_normal_of(&self.vertices, face))
    }

    pub fn bounding_box(&self) -> BoundingBox {
        let mut bbox = BoundingBox::empty();
        for point in &self.vertices {
            bbox.expand(*point);
        }
        bbox
    }

    pub fn bounds(&self) -> BoundingBox {
        self.bounding_box()
    }

    pub fn validate(&self) -> SubDResult<()> {
        for (face_index, face) in self.faces.iter().enumerate() {
            if face.len() < 3 {
                return Err(SubDError::DegenerateFace(face_index));
            }
            for &index in face {
                if index >= self.vertices.len() {
                    return Err(SubDError::InvalidVertexIndex(index));
                }
            }
        }
        for &(a, b) in self.creases.keys() {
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
        Ok(())
    }

    /// True when every edge is shared by exactly two faces.
    pub fn is_closed(&self) -> bool {
        if self.faces.is_empty() {
            return false;
        }
        let mut counts: HashMap<(usize, usize), usize> = HashMap::new();
        for face in &self.faces {
            if face.len() < 3 {
                return false;
            }
            for i in 0..face.len() {
                let a = face[i];
                let b = face[(i + 1) % face.len()];
                if a >= self.vertices.len() || b >= self.vertices.len() || a == b {
                    return false;
                }
                *counts.entry(edge_key(a, b)).or_insert(0) += 1;
            }
        }
        counts.values().all(|&count| count == 2)
    }

    pub fn is_watertight(&self) -> bool {
        self.is_closed()
    }

    // -- Primitives ----------------------------------------------------

    /// Axis-aligned SubD box. Box boundary edges are sharp creases, so
    /// subdivision keeps the crisp cube silhouette (Rhino behaviour).
    pub fn subd_box(
        center: Vec3,
        width: f64,
        depth: f64,
        height: f64,
        seg_x: usize,
        seg_y: usize,
        seg_z: usize,
    ) -> Self {
        grid_box(
            center,
            width.abs(),
            depth.abs(),
            height.abs(),
            seg_x,
            seg_y,
            seg_z,
            None,
            "SubD Box",
        )
    }

    /// Open SubD plane in the XY plane through `center`.
    pub fn subd_plane(
        center: Vec3,
        width: f64,
        depth: f64,
        seg_x: usize,
        seg_y: usize,
    ) -> Self {
        let (seg_x, seg_y) = (seg_x.max(1), seg_y.max(1));
        let mut mesh = Self::new("SubD Plane");
        let mut ids = vec![vec![0_usize; seg_y + 1]; seg_x + 1];
        for ix in 0..=seg_x {
            for iy in 0..=seg_y {
                let point = center
                    + Vec3::new(
                        (ix as f64 / seg_x as f64 - 0.5) * width.abs(),
                        (iy as f64 / seg_y as f64 - 0.5) * depth.abs(),
                        0.0,
                    );
                ids[ix][iy] = mesh.add_vertex(point);
            }
        }
        for ix in 0..seg_x {
            for iy in 0..seg_y {
                mesh.faces.push(vec![
                    ids[ix][iy],
                    ids[ix + 1][iy],
                    ids[ix + 1][iy + 1],
                    ids[ix][iy + 1],
                ]);
            }
        }
        mesh
    }

    /// SubD cylinder rising `height` above `base` (the bottom centre).
    /// Rim edges are sharp creases, as on a Rhino SubD cylinder.
    pub fn subd_cylinder(
        base: Vec3,
        radius: f64,
        height: f64,
        sides: usize,
        height_segs: usize,
    ) -> Self {
        let sides = sides.max(3);
        let height_segs = height_segs.max(1);
        let radius = radius.abs();
        let mut mesh = Self::new("SubD Cylinder");
        let mut rings: Vec<Vec<usize>> = Vec::new();
        for level in 0..=height_segs {
            let z = height * (level as f64 / height_segs as f64);
            let mut ring = Vec::with_capacity(sides);
            for side in 0..sides {
                let angle = 2.0 * std::f64::consts::PI * side as f64 / sides as f64;
                ring.push(mesh.add_vertex(
                    base + Vec3::new(radius * angle.cos(), radius * angle.sin(), z),
                ));
            }
            rings.push(ring);
        }
        for level in 0..height_segs {
            for side in 0..sides {
                let next = (side + 1) % sides;
                mesh.faces.push(vec![
                    rings[level][side],
                    rings[level][next],
                    rings[level + 1][next],
                    rings[level + 1][side],
                ]);
            }
        }
        let mut bottom = rings[0].clone();
        bottom.reverse();
        mesh.faces.push(bottom);
        mesh.faces.push(rings[height_segs].clone());
        for ring in [&rings[0], &rings[height_segs]] {
            for side in 0..sides {
                let a = ring[side];
                let b = ring[(side + 1) % sides];
                mesh.creases.insert(edge_key(a, b), 1.0);
            }
        }
        mesh
    }

    /// Quad-cube sphere: a 3x3-per-face cube cage projected onto the
    /// sphere. No poles, just like Rhino's `SubDSphere`.
    pub fn subd_sphere(center: Vec3, radius: f64) -> Self {
        let radius = radius.abs();
        grid_box(
            center,
            2.0 * radius,
            2.0 * radius,
            2.0 * radius,
            3,
            3,
            3,
            Some(radius),
            "SubD Sphere",
        )
    }

    /// SubD torus around the Z axis through `center`.
    pub fn subd_torus(
        center: Vec3,
        major_radius: f64,
        minor_radius: f64,
        u_segs: usize,
        v_segs: usize,
    ) -> Self {
        let u_segs = u_segs.max(3);
        let v_segs = v_segs.max(3);
        let mut mesh = Self::new("SubD Torus");
        let mut ids = vec![vec![0_usize; v_segs]; u_segs];
        for iu in 0..u_segs {
            let u = 2.0 * std::f64::consts::PI * iu as f64 / u_segs as f64;
            for iv in 0..v_segs {
                let v = 2.0 * std::f64::consts::PI * iv as f64 / v_segs as f64;
                let ring_radius = major_radius + minor_radius * v.cos();
                ids[iu][iv] = mesh.add_vertex(
                    center
                        + Vec3::new(
                            ring_radius * u.cos(),
                            ring_radius * u.sin(),
                            minor_radius * v.sin(),
                        ),
                );
            }
        }
        for iu in 0..u_segs {
            for iv in 0..v_segs {
                let iu_next = (iu + 1) % u_segs;
                let iv_next = (iv + 1) % v_segs;
                mesh.faces.push(vec![
                    ids[iu][iv],
                    ids[iu_next][iv],
                    ids[iu_next][iv_next],
                    ids[iu][iv_next],
                ]);
            }
        }
        mesh
    }

    // -- Display export --------------------------------------------------

    /// `Tab` box mode: the flat control cage as a triangle mesh.
    /// Vertices are duplicated per face so flat normals are exact.
    pub fn to_box_trimesh(&self) -> TriMesh {
        build_box_trimesh(self)
    }

    /// `Tab` smooth mode: Catmull-Clark subdivided cage triangulated
    /// with shared vertices and smooth normals.
    pub fn to_smooth_trimesh(&self, level: usize) -> TriMesh {
        if level == 0 {
            build_smooth_trimesh(self)
        } else {
            build_smooth_trimesh(&self.subdivide(level))
        }
    }

    pub fn to_trimesh(&self, mode: SubDDisplayMode, level: usize) -> TriMesh {
        mode.to_trimesh(self, level)
    }

    pub fn display_trimesh(&self, mode: SubDDisplayMode, level: usize) -> TriMesh {
        mode.to_trimesh(self, level)
    }
}

/// Welded box-cage surface on a `seg_x` x `seg_y` x `seg_z` grid.
/// With `sphere_radius`, grid points are projected onto that sphere.
fn grid_box(
    center: Vec3,
    width: f64,
    depth: f64,
    height: f64,
    seg_x: usize,
    seg_y: usize,
    seg_z: usize,
    sphere_radius: Option<f64>,
    name: &str,
) -> SubDMesh {
    let (seg_x, seg_y, seg_z) = (seg_x.max(1), seg_y.max(1), seg_z.max(1));
    let mut mesh = SubDMesh::new(name);
    let mut map: HashMap<(usize, usize, usize), usize> = HashMap::new();
    let mut keys: Vec<(usize, usize, usize)> = Vec::new();
    for ix in 0..=seg_x {
        for iy in 0..=seg_y {
            for iz in 0..=seg_z {
                if ix != 0 && ix != seg_x && iy != 0 && iy != seg_y && iz != 0 && iz != seg_z {
                    continue;
                }
                let mut point = center
                    + Vec3::new(
                        (ix as f64 / seg_x as f64 - 0.5) * width,
                        (iy as f64 / seg_y as f64 - 0.5) * depth,
                        (iz as f64 / seg_z as f64 - 0.5) * height,
                    );
                if let Some(radius) = sphere_radius {
                    point = center + (point - center).normalize().scale(radius);
                }
                map.insert((ix, iy, iz), mesh.add_vertex(point));
                keys.push((ix, iy, iz));
            }
        }
    }
    let idx = |ix: usize, iy: usize, iz: usize| map[&(ix, iy, iz)];
    for ix in 0..seg_x {
        for iy in 0..seg_y {
            mesh.faces.push(vec![
                idx(ix, iy, seg_z),
                idx(ix + 1, iy, seg_z),
                idx(ix + 1, iy + 1, seg_z),
                idx(ix, iy + 1, seg_z),
            ]);
            mesh.faces.push(vec![
                idx(ix, iy, 0),
                idx(ix, iy + 1, 0),
                idx(ix + 1, iy + 1, 0),
                idx(ix + 1, iy, 0),
            ]);
        }
    }
    for ix in 0..seg_x {
        for iz in 0..seg_z {
            mesh.faces.push(vec![
                idx(ix, 0, iz),
                idx(ix + 1, 0, iz),
                idx(ix + 1, 0, iz + 1),
                idx(ix, 0, iz + 1),
            ]);
            mesh.faces.push(vec![
                idx(ix, seg_y, iz),
                idx(ix, seg_y, iz + 1),
                idx(ix + 1, seg_y, iz + 1),
                idx(ix + 1, seg_y, iz),
            ]);
        }
    }
    for iy in 0..seg_y {
        for iz in 0..seg_z {
            mesh.faces.push(vec![
                idx(0, iy, iz),
                idx(0, iy, iz + 1),
                idx(0, iy + 1, iz + 1),
                idx(0, iy + 1, iz),
            ]);
            mesh.faces.push(vec![
                idx(seg_x, iy, iz),
                idx(seg_x, iy + 1, iz),
                idx(seg_x, iy + 1, iz + 1),
                idx(seg_x, iy, iz + 1),
            ]);
        }
    }
    if sphere_radius.is_none() {
        let segs = [seg_x, seg_y, seg_z];
        for (a, b) in mesh.edges() {
            let ka = [keys[a].0, keys[a].1, keys[a].2];
            let kb = [keys[b].0, keys[b].1, keys[b].2];
            let extreme_shared = (0..3)
                .filter(|&dim| ka[dim] == kb[dim] && (ka[dim] == 0 || ka[dim] == segs[dim]))
                .count();
            if extreme_shared >= 2 {
                mesh.creases.insert(edge_key(a, b), 1.0);
            }
        }
    }
    mesh
}

fn build_box_trimesh(mesh: &SubDMesh) -> TriMesh {
    let mut tri = TriMesh::new(format!("{} Box", mesh.name));
    for face in &mesh.faces {
        if face.len() < 3 || face.iter().any(|&index| index >= mesh.vertices.len()) {
            continue;
        }
        let start = tri.positions.len();
        for &index in face {
            tri.positions.push(mesh.vertices[index].to_f32());
        }
        for i in 1..face.len() - 1 {
            tri.indices.extend_from_slice(&[
                start as u32,
                (start + i) as u32,
                (start + i + 1) as u32,
            ]);
        }
    }
    for (a, b) in mesh.edges() {
        tri.add_edge(mesh.vertices[a], mesh.vertices[b]);
    }
    if !tri.positions.is_empty() {
        tri.compute_flat_normals();
    }
    tri
}

fn build_smooth_trimesh(mesh: &SubDMesh) -> TriMesh {
    let mut tri = TriMesh::new(format!("{} Smooth", mesh.name));
    for point in &mesh.vertices {
        tri.positions.push(point.to_f32());
    }
    for face in &mesh.faces {
        if face.len() < 3 || face.iter().any(|&index| index >= mesh.vertices.len()) {
            continue;
        }
        for i in 1..face.len() - 1 {
            tri.indices.extend_from_slice(&[
                face[0] as u32,
                face[i] as u32,
                face[i + 1] as u32,
            ]);
        }
    }
    for (a, b) in mesh.edges() {
        tri.add_edge(mesh.vertices[a], mesh.vertices[b]);
    }
    if !tri.positions.is_empty() {
        tri.compute_smooth_normals();
    }
    tri
}

/// Free-function form of [`SubDMesh::subd_box`].
pub fn subd_box(
    center: Vec3,
    width: f64,
    depth: f64,
    height: f64,
    seg_x: usize,
    seg_y: usize,
    seg_z: usize,
) -> SubDMesh {
    SubDMesh::subd_box(center, width, depth, height, seg_x, seg_y, seg_z)
}

/// Free-function form of [`SubDMesh::subd_plane`].
pub fn subd_plane(center: Vec3, width: f64, depth: f64, seg_x: usize, seg_y: usize) -> SubDMesh {
    SubDMesh::subd_plane(center, width, depth, seg_x, seg_y)
}

/// Free-function form of [`SubDMesh::subd_cylinder`].
pub fn subd_cylinder(
    base: Vec3,
    radius: f64,
    height: f64,
    sides: usize,
    height_segs: usize,
) -> SubDMesh {
    SubDMesh::subd_cylinder(base, radius, height, sides, height_segs)
}

/// Free-function form of [`SubDMesh::subd_sphere`].
pub fn subd_sphere(center: Vec3, radius: f64) -> SubDMesh {
    SubDMesh::subd_sphere(center, radius)
}

/// Free-function form of [`SubDMesh::subd_torus`].
pub fn subd_torus(
    center: Vec3,
    major_radius: f64,
    minor_radius: f64,
    u_segs: usize,
    v_segs: usize,
) -> SubDMesh {
    SubDMesh::subd_torus(center, major_radius, minor_radius, u_segs, v_segs)
}

/// Free-function form of [`SubDMesh::to_box_trimesh`].
pub fn to_box_trimesh(mesh: &SubDMesh) -> TriMesh {
    mesh.to_box_trimesh()
}

/// Free-function form of [`SubDMesh::to_smooth_trimesh`].
pub fn to_smooth_trimesh(mesh: &SubDMesh, level: usize) -> TriMesh {
    mesh.to_smooth_trimesh(level)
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

    #[test]
    fn box_primitive_counts_creases_and_bounds() {
        let mesh = SubDMesh::subd_box(Vec3::new(1.0, 2.0, 3.0), 2.0, 4.0, 6.0, 1, 1, 1);
        assert_eq!(mesh.vertex_count(), 8);
        assert_eq!(mesh.face_count(), 6);
        assert!(mesh.faces.iter().all(|face| face.len() == 4));
        assert_eq!(mesh.creases.len(), 12);
        assert!(mesh.creases.values().all(|&sharpness| sharpness == 1.0));
        assert!(mesh.is_closed());
        let bbox = mesh.bounding_box();
        approx(bbox.min.x, 0.0);
        approx(bbox.max.x, 2.0);
        approx(bbox.min.y, 0.0);
        approx(bbox.max.y, 4.0);
        approx(bbox.min.z, 0.0);
        approx(bbox.max.z, 6.0);
        mesh.validate().unwrap();

        let segmented = SubDMesh::subd_box(Vec3::zero(), 2.0, 2.0, 2.0, 2, 3, 1);
        assert_eq!(segmented.face_count(), 2 * (2 * 3 + 2 * 1 + 3 * 1));
        assert!(segmented.is_closed());
        assert!(segmented.crease_sharpness(0, 1) >= 0.0);
    }

    #[test]
    fn plane_cylinder_and_torus_primitives() {
        let plane = SubDMesh::subd_plane(Vec3::new(0.0, 0.0, 5.0), 4.0, 2.0, 2, 1);
        assert_eq!(plane.vertex_count(), 6);
        assert_eq!(plane.face_count(), 2);
        assert!(!plane.is_closed());
        approx(plane.bounding_box().max.x, 2.0);
        approx(plane.bounding_box().min.z, 5.0);

        let cylinder = SubDMesh::subd_cylinder(Vec3::new(0.0, 0.0, 1.0), 2.0, 3.0, 4, 2);
        assert_eq!(cylinder.vertex_count(), 12);
        assert_eq!(cylinder.face_count(), 4 * 2 + 2);
        assert_eq!(cylinder.creases.len(), 8);
        assert!(cylinder.is_closed());
        approx(cylinder.bounding_box().max.z, 4.0);
        approx(cylinder.bounding_box().max.x, 2.0);

        let torus = SubDMesh::subd_torus(Vec3::zero(), 3.0, 1.0, 4, 3);
        assert_eq!(torus.vertex_count(), 12);
        assert_eq!(torus.face_count(), 12);
        assert!(torus.faces.iter().all(|face| face.len() == 4));
        assert!(torus.is_closed());
        approx(torus.bounding_box().max.x, 4.0);
        // With v_segs = 3 the tube angles are 0/120/240 degrees, so the
        // highest cage point reaches minor_radius * sin(120deg).
        approx(torus.bounding_box().max.z, 3.0_f64.sqrt() / 2.0);
        for point in &torus.vertices {
            let radial = (point.x * point.x + point.y * point.y).sqrt();
            assert!(radial >= 2.0 - 1e-9 && radial <= 4.0 + 1e-9);
        }
    }

    #[test]
    fn sphere_is_quad_cube_on_radius() {
        let sphere = SubDMesh::subd_sphere(Vec3::new(1.0, 2.0, 3.0), 2.0);
        assert_eq!(sphere.face_count(), 54);
        assert!(sphere.faces.iter().all(|face| face.len() == 4));
        assert!(sphere.is_closed());
        assert!(sphere.creases.is_empty());
        for point in &sphere.vertices {
            approx(point.distance(Vec3::new(1.0, 2.0, 3.0)), 2.0);
        }
        // Free-function form agrees with the constructor.
        assert_eq!(subd_sphere(Vec3::zero(), 1.0).face_count(), 54);
    }

    #[test]
    fn box_and_smooth_display_meshes_differ() {
        let mesh = SubDMesh::subd_box(Vec3::zero(), 2.0, 2.0, 2.0, 1, 1, 1);
        let boxed = mesh.to_box_trimesh();
        assert_eq!(boxed.triangle_count(), 12);
        assert_eq!(boxed.vertex_count(), 24);
        assert_eq!(boxed.normals.len(), boxed.vertex_count());

        let smooth = mesh.to_smooth_trimesh(1);
        assert_eq!(smooth.triangle_count(), 48);
        assert!(smooth.triangle_count() > boxed.triangle_count());
        assert_eq!(smooth.normals.len(), smooth.vertex_count());
        for normal in &smooth.normals {
            let len = Vec3::from_f32(*normal).length();
            assert!((len - 1.0).abs() < 1e-5, "normal length {len}");
        }

        let by_mode = mesh.to_trimesh(SubDDisplayMode::Smooth, 2);
        assert_eq!(by_mode.triangle_count(), 192);
        let by_box = SubDDisplayMode::BoxMode.to_trimesh(&mesh, 3);
        assert_eq!(by_box.triangle_count(), boxed.triangle_count());
    }

    #[test]
    fn edge_crease_value_object() {
        let crease = SubDEdgeCrease::new(5, 2, 1.7);
        assert_eq!(crease.edge(), (2, 5));
        approx(crease.sharpness, 1.0);
        assert_eq!(
            SubDEdgeCrease::from((3, 1, 0.25)),
            SubDEdgeCrease::new(1, 3, 0.25)
        );
    }
}
