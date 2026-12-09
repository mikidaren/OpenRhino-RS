//! Triangle meshes interchangeable with the viewport and STEP export.

use crate::math::{BoundingBox, Vec3};
use serde::{Deserialize, Serialize};

fn default_opacity() -> f32 {
    1.0
}

fn default_roughness() -> f32 {
    0.55
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TriMesh {
    pub id: String,
    pub name: String,
    pub layer: String,
    pub color: [u8; 3],
    /// Alpha opacity in `0.02..=1.0` (`1.0` = opaque, `< 0.98` = translucent).
    #[serde(default = "default_opacity")]
    pub opacity: f32,
    /// Surface roughness in `0.0..=1.0` (lower = glossier).
    #[serde(default = "default_roughness")]
    pub roughness: f32,
    /// Metalness in `0.0..=1.0` (`0.0` = dielectric, `1.0` = metal).
    #[serde(default)]
    pub metalness: f32,
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub indices: Vec<u32>,
    /// Wireframe / isocurve segments as point pairs, drawn as lines.
    pub edges: Vec<[f32; 3]>,
}

fn map_points(points: &mut [[f32; 3]], transform: impl Fn(Vec3) -> Vec3) {
    for p in points.iter_mut() {
        *p = transform(Vec3::from_f32(*p)).to_f32();
    }
}

impl TriMesh {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            id: uuid::Uuid::new_v4().to_string(),
            name: name.into(),
            layer: "Default".to_string(),
            color: [192, 192, 192],
            opacity: default_opacity(),
            roughness: default_roughness(),
            metalness: 0.0,
            positions: Vec::new(),
            normals: Vec::new(),
            indices: Vec::new(),
            edges: Vec::new(),
        }
    }

    pub fn with_name(mut self, name: impl Into<String>) -> Self {
        self.name = name.into();
        self
    }

    pub fn with_color(mut self, color: [u8; 3]) -> Self {
        self.color = color;
        self
    }

    pub fn with_layer(mut self, layer: impl Into<String>) -> Self {
        self.layer = layer.into();
        self
    }

    /// Sets opacity clamped to `0.02..=1.0` (non-finite falls back to `1.0`).
    pub fn with_opacity(mut self, opacity: f32) -> Self {
        self.opacity = if opacity.is_finite() {
            opacity.clamp(0.02, 1.0)
        } else {
            default_opacity()
        };
        self
    }

    /// Sets the PBR material properties, each clamped to its valid range
    /// (opacity `0.02..=1.0`, roughness/metalness `0.0..=1.0`); non-finite
    /// inputs fall back to the defaults (`1.0` / `0.55` / `0.0`).
    pub fn with_pbr(mut self, opacity: f32, roughness: f32, metalness: f32) -> Self {
        self = self.with_opacity(opacity);
        self.roughness = if roughness.is_finite() {
            roughness.clamp(0.0, 1.0)
        } else {
            default_roughness()
        };
        self.metalness = if metalness.is_finite() {
            metalness.clamp(0.0, 1.0)
        } else {
            0.0
        };
        self
    }

    pub fn add_vertex(&mut self, point: Vec3) -> u32 {
        self.positions.push(point.to_f32());
        u32::try_from(self.positions.len() - 1).unwrap_or(u32::MAX)
    }

    pub fn add_triangle_indices(&mut self, a: u32, b: u32, c: u32) {
        self.indices.extend_from_slice(&[a, b, c]);
    }

    pub fn add_triangle(&mut self, a: Vec3, b: Vec3, c: Vec3) {
        let base = self.add_vertex(a);
        let b_index = self.add_vertex(b);
        let c_index = self.add_vertex(c);
        self.add_triangle_indices(base, b_index, c_index);
    }

    /// Adds a quad `a -> b -> c -> d` as triangles `(a, b, c)` and
    /// `(a, c, d)`.
    pub fn add_quad(&mut self, a: Vec3, b: Vec3, c: Vec3, d: Vec3) {
        let ia = self.add_vertex(a);
        let ib = self.add_vertex(b);
        let ic = self.add_vertex(c);
        let id = self.add_vertex(d);
        self.add_triangle_indices(ia, ib, ic);
        self.add_triangle_indices(ia, ic, id);
    }

    pub fn add_edge(&mut self, a: Vec3, b: Vec3) {
        self.edges.push(a.to_f32());
        self.edges.push(b.to_f32());
    }

    /// Gives every triangle its own face normal (repeated for its three
    /// vertices). Works best on non-indexed triangle soup.
    pub fn compute_flat_normals(&mut self) {
        self.normals = vec![[0.0, 0.0, 1.0]; self.positions.len()];
        for tri in self.indices.chunks_exact(3) {
            let (ia, ib, ic) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
            if ia >= self.positions.len()
                || ib >= self.positions.len()
                || ic >= self.positions.len()
            {
                continue;
            }
            let a = Vec3::from_f32(self.positions[ia]);
            let b = Vec3::from_f32(self.positions[ib]);
            let c = Vec3::from_f32(self.positions[ic]);
            let mut normal = (b - a).cross(c - a).normalize();
            if normal == Vec3::zero() {
                normal = Vec3::unit_z();
            }
            let n = normal.to_f32();
            self.normals[ia] = n;
            self.normals[ib] = n;
            self.normals[ic] = n;
        }
    }

    /// Averages face normals across shared vertices (area weighted).
    pub fn compute_smooth_normals(&mut self) {
        let mut accumulated = vec![Vec3::zero(); self.positions.len()];
        for tri in self.indices.chunks_exact(3) {
            let (ia, ib, ic) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
            if ia >= accumulated.len() || ib >= accumulated.len() || ic >= accumulated.len() {
                continue;
            }
            let a = Vec3::from_f32(self.positions[ia]);
            let b = Vec3::from_f32(self.positions[ib]);
            let c = Vec3::from_f32(self.positions[ic]);
            let face = (b - a).cross(c - a);
            accumulated[ia] = accumulated[ia] + face;
            accumulated[ib] = accumulated[ib] + face;
            accumulated[ic] = accumulated[ic] + face;
        }
        self.normals = accumulated
            .iter()
            .map(|n| {
                let mut unit = n.normalize();
                if unit == Vec3::zero() {
                    unit = Vec3::unit_z();
                }
                unit.to_f32()
            })
            .collect();
    }

    pub fn merge(&mut self, other: &TriMesh) {
        // An empty target adopts the source's material; its name is only
        // inherited when empty, so a custom name set via `TriMesh::new`
        // (e.g. "BooleanUnion") survives the first merge. A non-empty
        // target always keeps its own PBR properties and color.
        if self.positions.is_empty() {
            if self.name.is_empty() {
                self.name.clone_from(&other.name);
            }
            self.color = other.color;
            self.opacity = other.opacity;
            self.roughness = other.roughness;
            self.metalness = other.metalness;
        }
        let offset = self.positions.len() as u32;
        self.positions.extend_from_slice(&other.positions);
        self.normals.extend_from_slice(&other.normals);
        self.indices
            .extend(other.indices.iter().map(|i| i + offset));
        self.edges.extend_from_slice(&other.edges);
    }

    pub fn translate(&mut self, delta: Vec3) {
        map_points(&mut self.positions, |p| p + delta);
        map_points(&mut self.edges, |p| p + delta);
    }

    pub fn rotate_z_deg(&mut self, deg: f64, center: Vec3) {
        let transform = |p: Vec3| (p - center).rotate_z_deg(deg) + center;
        map_points(&mut self.positions, transform);
        map_points(&mut self.edges, transform);
    }

    /// Rotates the mesh around the arbitrary axis through `origin`
    /// along `axis` by `angle_deg` degrees. Positions and wireframe
    /// edges are transformed; existing per-vertex normals are rotated
    /// by the same rotation (preserving sharp/flat edges), otherwise
    /// normals are recomputed. A degenerate axis is a no-op.
    pub fn rotate_axis(&mut self, origin: Vec3, axis: Vec3, angle_deg: f64) {
        let axis_len = axis.length();
        if !axis_len.is_finite() || axis_len < 1e-12 {
            return;
        }
        let radians = angle_deg.to_radians();
        let transform = |p: Vec3| origin + (p - origin).rotate_axis(axis, radians);
        map_points(&mut self.positions, transform);
        map_points(&mut self.edges, transform);
        if self.normals.len() == self.positions.len() && !self.normals.is_empty() {
            for normal in self.normals.iter_mut() {
                let v = Vec3::from_f32(*normal);
                if v == Vec3::zero() {
                    continue;
                }
                let rotated = v.rotate_axis(axis, radians).normalize();
                if rotated != Vec3::zero() {
                    *normal = rotated.to_f32();
                }
            }
        } else if !self.indices.is_empty() {
            if self.positions.len() == self.indices.len() {
                self.compute_flat_normals();
            } else {
                self.compute_smooth_normals();
            }
        }
    }

    pub fn scale(&mut self, factors: Vec3, center: Vec3) {
        let transform = |p: Vec3| {
            let d = p - center;
            center + Vec3::new(d.x * factors.x, d.y * factors.y, d.z * factors.z)
        };
        map_points(&mut self.positions, transform);
        map_points(&mut self.edges, transform);
        // Correct normals for non-uniform scaling (inverse-transpose).
        if self.normals.len() == self.positions.len()
            && factors.x != 0.0
            && factors.y != 0.0
            && factors.z != 0.0
        {
            for n in self.normals.iter_mut() {
                let v = Vec3::from_f32(*n);
                let corrected =
                    Vec3::new(v.x / factors.x, v.y / factors.y, v.z / factors.z).normalize();
                if corrected != Vec3::zero() {
                    *n = corrected.to_f32();
                }
            }
        }
    }

    pub fn bounding_box(&self) -> BoundingBox {
        let mut bbox = BoundingBox::empty();
        for p in &self.positions {
            bbox.expand(Vec3::from_f32(*p));
        }
        bbox
    }

    pub fn triangle_count(&self) -> usize {
        self.indices.len() / 3
    }

    pub fn vertex_count(&self) -> usize {
        self.positions.len()
    }

    pub fn is_empty(&self) -> bool {
        self.positions.is_empty()
    }
}
