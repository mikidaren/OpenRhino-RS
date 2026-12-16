//! Triangle meshes interchangeable with the viewport and STEP export.

use crate::math::{BoundingBox, Vec3};
use serde::{Deserialize, Serialize};

fn default_opacity() -> f32 {
    1.0
}

fn default_roughness() -> f32 {
    0.55
}

/// Scientific heatmap legend metadata attached to a [`TriMesh`] for
/// viewport rendering (title, unit, value range and palette name).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HeatmapMetadata {
    pub title: String,
    pub unit: String,
    pub min_value: f64,
    pub max_value: f64,
    pub palette: String,
}

fn sanitize_colormap_t(t: f64) -> f64 {
    if t.is_finite() {
        t.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

fn interpolate_colormap(stops: &[(f64, [u8; 3]); 5], t: f64) -> [u8; 3] {
    let t = sanitize_colormap_t(t);
    for window in stops.windows(2) {
        let (t0, c0) = window[0];
        let (t1, c1) = window[1];
        if t <= t1 || t1 == stops[stops.len() - 1].0 {
            let span = t1 - t0;
            let u = if span > 0.0 {
                ((t - t0) / span).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let mut out = [0u8; 3];
            for i in 0..3 {
                let v = f64::from(c0[i]) + (f64::from(c1[i]) - f64::from(c0[i])) * u;
                out[i] = v.round().clamp(0.0, 255.0) as u8;
            }
            return out;
        }
    }
    stops[stops.len() - 1].1
}

/// 5-stop UCL depthmapX-style ramp (blue -> cyan -> green -> yellow -> red).
pub fn colormap_space_syntax(t: f64) -> [u8; 3] {
    interpolate_colormap(
        &[
            (0.00, [29, 78, 216]),
            (0.25, [6, 182, 212]),
            (0.50, [34, 197, 94]),
            (0.75, [234, 179, 8]),
            (1.00, [220, 38, 38]),
        ],
        t,
    )
}

/// 5-stop Turbo ramp.
pub fn colormap_turbo(t: f64) -> [u8; 3] {
    interpolate_colormap(
        &[
            (0.00, [48, 18, 59]),
            (0.25, [40, 188, 235]),
            (0.50, [164, 252, 60]),
            (0.75, [251, 126, 33]),
            (1.00, [122, 4, 3]),
        ],
        t,
    )
}

/// 5-stop Viridis ramp.
pub fn colormap_viridis(t: f64) -> [u8; 3] {
    interpolate_colormap(
        &[
            (0.00, [68, 1, 84]),
            (0.25, [59, 82, 139]),
            (0.50, [33, 145, 140]),
            (0.75, [94, 201, 98]),
            (1.00, [253, 231, 37]),
        ],
        t,
    )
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
    /// Optional per-vertex RGB colors (when non-empty, length matches `positions.len()`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub vertex_colors: Vec<[u8; 3]>,
    /// Optional scientific heatmap legend metadata for viewport rendering.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub heatmap_meta: Option<HeatmapMetadata>,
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
            vertex_colors: Vec::new(),
            heatmap_meta: None,
        }
    }

    pub fn with_vertex_colors(mut self, colors: Vec<[u8; 3]>) -> Self {
        self.vertex_colors = colors;
        self
    }

    pub fn with_heatmap_meta(mut self, meta: HeatmapMetadata) -> Self {
        self.heatmap_meta = Some(meta);
        self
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

    /// Adds a quad `a -> b -> c -> d` with a uniform per-vertex color
    /// `rgb`. Existing vertices are backfilled with `self.color` first
    /// when `vertex_colors` is shorter than `positions`, so the
    /// invariant `vertex_colors.len() == positions.len()` is preserved
    /// for meshes built through this method.
    pub fn add_colored_quad(&mut self, a: Vec3, b: Vec3, c: Vec3, d: Vec3, rgb: [u8; 3]) {
        if self.vertex_colors.len() < self.positions.len() {
            self.vertex_colors.resize(self.positions.len(), self.color);
        }
        let ia = self.add_vertex(a);
        let ib = self.add_vertex(b);
        let ic = self.add_vertex(c);
        let id = self.add_vertex(d);
        self.vertex_colors.extend_from_slice(&[rgb, rgb, rgb, rgb]);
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
        if !self.vertex_colors.is_empty() || !other.vertex_colors.is_empty() {
            if self.vertex_colors.len() < self.positions.len() {
                let color = self.color;
                self.vertex_colors.resize(self.positions.len(), color);
            }
            if other.vertex_colors.len() == other.positions.len() {
                self.vertex_colors.extend_from_slice(&other.vertex_colors);
            } else {
                let filler = vec![other.color; other.positions.len()];
                self.vertex_colors.extend_from_slice(&filler);
            }
        }
        if self.heatmap_meta.is_none() && other.heatmap_meta.is_some() {
            self.heatmap_meta.clone_from(&other.heatmap_meta);
        }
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
        // Normals are directions: rotate them without the pivot translation.
        map_points(&mut self.normals, |n| n.rotate_z_deg(deg));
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rotate_z_turns_face_normals_without_translating_them() {
        let mut mesh = TriMesh::new("wall");
        let pivot = Vec3::new(4.0, 7.0, 2.0);
        mesh.add_triangle(pivot, pivot + Vec3::unit_y(), pivot + Vec3::unit_z());
        mesh.compute_flat_normals();
        mesh.rotate_z_deg(90.0, pivot);
        assert_eq!(mesh.positions[1], [3.0, 7.0, 2.0]);
        for n in &mesh.normals {
            assert!(Vec3::from_f32(*n).distance(Vec3::unit_y()) < 1e-6);
        }
        assert_eq!(mesh.normals.len(), 3);
    }

    #[test]
    fn rotate_z_preserves_authored_normals_and_empty_buffers() {
        let mut mesh = TriMesh::new("custom");
        mesh.add_triangle(Vec3::zero(), Vec3::unit_x(), Vec3::unit_y());
        mesh.rotate_z_deg(90.0, Vec3::zero());
        assert!(mesh.normals.is_empty());
        mesh.normals = vec![[0.0, 1.0, 0.0], [0.0, 0.0, 1.0], [0.0; 3]];
        mesh.rotate_z_deg(-90.0, Vec3::zero());
        assert!(Vec3::from_f32(mesh.normals[0]).distance(Vec3::unit_x()) < 1e-6);
        assert_eq!(mesh.normals[1], [0.0, 0.0, 1.0]);
        assert_eq!(mesh.normals[2], [0.0; 3]);
    }

    fn sample_meta() -> HeatmapMetadata {
        HeatmapMetadata {
            title: "Test".to_string(),
            unit: "m".to_string(),
            min_value: 0.0,
            max_value: 1.0,
            palette: "depthmapx".to_string(),
        }
    }

    #[test]
    fn colormap_space_syntax_endpoints_and_stops() {
        assert_eq!(colormap_space_syntax(0.0), [29, 78, 216]);
        assert_eq!(colormap_space_syntax(0.25), [6, 182, 212]);
        assert_eq!(colormap_space_syntax(0.5), [34, 197, 94]);
        assert_eq!(colormap_space_syntax(0.75), [234, 179, 8]);
        assert_eq!(colormap_space_syntax(1.0), [220, 38, 38]);
        // Midpoint of first segment is the average of its stops.
        let mid = colormap_space_syntax(0.125);
        assert_eq!(mid[0], ((29.0_f64 + 6.0) / 2.0).round() as u8);
    }

    #[test]
    fn colormap_turbo_endpoints_and_stops() {
        assert_eq!(colormap_turbo(0.0), [48, 18, 59]);
        assert_eq!(colormap_turbo(0.25), [40, 188, 235]);
        assert_eq!(colormap_turbo(0.5), [164, 252, 60]);
        assert_eq!(colormap_turbo(0.75), [251, 126, 33]);
        assert_eq!(colormap_turbo(1.0), [122, 4, 3]);
    }

    #[test]
    fn colormap_viridis_endpoints_and_stops() {
        assert_eq!(colormap_viridis(0.0), [68, 1, 84]);
        assert_eq!(colormap_viridis(0.25), [59, 82, 139]);
        assert_eq!(colormap_viridis(0.5), [33, 145, 140]);
        assert_eq!(colormap_viridis(0.75), [94, 201, 98]);
        assert_eq!(colormap_viridis(1.0), [253, 231, 37]);
    }

    #[test]
    fn colormaps_clamp_and_treat_nonfinite_as_zero() {
        for f in [colormap_space_syntax, colormap_turbo, colormap_viridis] {
            assert_eq!(f(-3.0), f(0.0));
            assert_eq!(f(2.5), f(1.0));
            assert_eq!(f(f64::NAN), f(0.0));
            assert_eq!(f(f64::INFINITY), f(0.0));
            assert_eq!(f(f64::NEG_INFINITY), f(0.0));
        }
    }

    #[test]
    fn add_colored_quad_backfills_existing_vertices_with_mesh_color() {
        let mut mesh = TriMesh::new("Quad").with_color([10, 20, 30]);
        mesh.add_triangle(
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(1.0, 0.0, 0.0),
            Vec3::new(0.0, 1.0, 0.0),
        );
        assert!(mesh.vertex_colors.is_empty());
        mesh.add_colored_quad(
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(1.0, 0.0, 0.0),
            Vec3::new(1.0, 1.0, 0.0),
            Vec3::new(0.0, 1.0, 0.0),
            [200, 1, 2],
        );
        assert_eq!(mesh.vertex_colors.len(), mesh.positions.len());
        assert_eq!(mesh.vertex_colors.len(), 7);
        assert_eq!(&mesh.vertex_colors[..3], &[[10, 20, 30]; 3]);
        assert_eq!(&mesh.vertex_colors[3..], &[[200, 1, 2]; 4]);
        assert_eq!(mesh.triangle_count(), 3);
    }

    #[test]
    fn merge_mixed_colored_and_uncolored_backfills_and_propagates_meta() {
        let mut colored = TriMesh::new("Colored")
            .with_color([1, 2, 3])
            .with_heatmap_meta(sample_meta());
        colored.add_colored_quad(
            Vec3::zero(),
            Vec3::unit_x(),
            Vec3::new(1.0, 1.0, 0.0),
            Vec3::unit_y(),
            [9, 9, 9],
        );
        let mut plain = TriMesh::new("Plain").with_color([7, 8, 9]);
        plain.add_triangle(
            Vec3::zero(),
            Vec3::unit_x(),
            Vec3::unit_y(),
        );
        // Uncolored target merging colored source adopts colors + meta.
        let mut target = plain.clone();
        target.merge(&colored);
        assert_eq!(target.vertex_colors.len(), target.positions.len());
        assert_eq!(&target.vertex_colors[..3], &[[7, 8, 9]; 3]);
        assert_eq!(&target.vertex_colors[3..], &[[9, 9, 9]; 4]);
        assert_eq!(target.heatmap_meta, Some(sample_meta()));
        // Colored target merging uncolored source backfills with source color.
        let mut rev = colored.clone();
        rev.merge(&plain);
        assert_eq!(rev.vertex_colors.len(), rev.positions.len());
        assert_eq!(&rev.vertex_colors[4..], &[[7, 8, 9]; 3]);
        // Both uncolored stays uncolored (backward compatibility).
        let mut a = TriMesh::new("A");
        a.add_triangle(Vec3::zero(), Vec3::unit_x(), Vec3::unit_y());
        let mut b = TriMesh::new("B");
        b.add_triangle(Vec3::zero(), Vec3::unit_x(), Vec3::unit_y());
        a.merge(&b);
        assert!(a.vertex_colors.is_empty());
        assert!(a.heatmap_meta.is_none());
    }

    #[test]
    fn with_vertex_colors_and_heatmap_meta_builders() {
        let mesh = TriMesh::new("B")
            .with_vertex_colors(vec![[1, 1, 1]])
            .with_heatmap_meta(sample_meta());
        assert_eq!(mesh.vertex_colors, vec![[1, 1, 1]]);
        assert_eq!(mesh.heatmap_meta, Some(sample_meta()));
    }

    #[test]
    fn serde_backward_compat_and_colored_round_trip() {
        // Legacy JSON without the new fields deserializes to empty/None.
        let legacy = r#"{"id":"id1","name":"Legacy","layer":"Default","color":[1,2,3],"opacity":1.0,"roughness":0.55,"metalness":0.0,"positions":[[0.0,0.0,0.0]],"normals":[],"indices":[],"edges":[]}"#;
        let decoded: TriMesh = serde_json::from_str(legacy).expect("legacy TriMesh JSON");
        assert!(decoded.vertex_colors.is_empty());
        assert!(decoded.heatmap_meta.is_none());
        // Empty fields are skipped on serialization.
        let encoded = serde_json::to_string(&decoded).unwrap();
        assert!(!encoded.contains("vertex_colors"), "{encoded}");
        assert!(!encoded.contains("heatmap_meta"), "{encoded}");
        // Colored meshes round-trip.
        let mut colored = TriMesh::new("Colored").with_heatmap_meta(sample_meta());
        colored.add_colored_quad(
            Vec3::zero(),
            Vec3::unit_x(),
            Vec3::new(1.0, 1.0, 0.0),
            Vec3::unit_y(),
            [3, 4, 5],
        );
        let encoded = serde_json::to_string(&colored).unwrap();
        let back: TriMesh = serde_json::from_str(&encoded).unwrap();
        assert_eq!(back.vertex_colors, colored.vertex_colors);
        assert_eq!(back.heatmap_meta, colored.heatmap_meta);
    }
}
