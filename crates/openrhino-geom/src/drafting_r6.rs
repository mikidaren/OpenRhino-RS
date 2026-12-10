//! Drafting annotations, hatch, contour/section, Make2D hidden-line
//! removal and paper-space layout (Wave R6-5A).
//!
//! The implementations in this module are deliberately self-contained
//! and forgiving of imperfect input (empty meshes, degenerate
//! triangles, zero-length directions, non-finite parameters degrade
//! to empty / fallback geometry instead of panicking), matching the
//! style of the rest of the geometry kernel.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::curve::{Curve, CurveKind};
use crate::math::{Plane, Vec3};
use crate::mesh::TriMesh;

// ---------------------------------------------------------------------
// Small helpers
// ---------------------------------------------------------------------

const EPS: f64 = 1e-9;
const SPATIAL_TOLERANCE: f64 = 1e-4;
const STITCH_TOLERANCE: f64 = 1e-4;

/// Formats a number for SVG/DXF output, trimming trailing zeros.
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

fn any_perpendicular(dir: Vec3) -> Vec3 {
    let helper = if dir.z.abs() < 0.9 {
        Vec3::unit_z()
    } else {
        Vec3::unit_x()
    };
    let perp = dir.cross(helper).normalize();
    if perp == Vec3::zero() {
        Vec3::unit_y()
    } else {
        perp
    }
}

fn sanitize_positive(value: f64, fallback: f64) -> f64 {
    if value.is_finite() && value > 0.0 {
        value
    } else {
        fallback
    }
}

type SpatialKey = (i64, i64, i64);

fn spatial_key(point: Vec3) -> SpatialKey {
    (
        (point.x / SPATIAL_TOLERANCE).round() as i64,
        (point.y / SPATIAL_TOLERANCE).round() as i64,
        (point.z / SPATIAL_TOLERANCE).round() as i64,
    )
}

fn edge_key(a: Vec3, b: Vec3) -> (SpatialKey, SpatialKey) {
    let ka = spatial_key(a);
    let kb = spatial_key(b);
    if ka <= kb {
        (ka, kb)
    } else {
        (kb, ka)
    }
}

/// All triangles of all meshes as vertex triples (degenerate /
/// out-of-range index triples are skipped).
fn mesh_triangles(meshes: &[TriMesh]) -> Vec<[Vec3; 3]> {
    let mut triangles = Vec::new();
    for mesh in meshes {
        for tri in mesh.indices.chunks_exact(3) {
            let ia = tri[0] as usize;
            let ib = tri[1] as usize;
            let ic = tri[2] as usize;
            if ia < mesh.positions.len()
                && ib < mesh.positions.len()
                && ic < mesh.positions.len()
            {
                triangles.push([
                    Vec3::from_f32(mesh.positions[ia]),
                    Vec3::from_f32(mesh.positions[ib]),
                    Vec3::from_f32(mesh.positions[ic]),
                ]);
            }
        }
    }
    triangles
}

fn face_normal(triangle: &[Vec3; 3]) -> Vec3 {
    (triangle[1] - triangle[0])
        .cross(triangle[2] - triangle[0])
        .normalize()
}

fn curve_polyline_segments(curve: &Curve) -> Vec<(Vec3, Vec3)> {
    let mut points: Vec<Vec3> = curve.points.clone();
    if curve.closed && points.len() > 1 {
        let first = points[0];
        let last = points[points.len() - 1];
        if first.distance(last) < EPS {
            points.pop();
        }
    }
    if points.len() < 2 {
        return Vec::new();
    }
    let mut segments: Vec<(Vec3, Vec3)> =
        points.windows(2).map(|w| (w[0], w[1])).collect();
    if curve.closed && points.len() >= 3 {
        segments.push((points[points.len() - 1], points[0]));
    }
    segments
}

// ---------------------------------------------------------------------
// A. Annotations & dimensions
// ---------------------------------------------------------------------

/// An aligned linear dimension between `start` and `end`, drawn on a
/// dimension line through `offset_pt` parallel to `start -> end`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LinearDimension {
    pub id: String,
    pub start: Vec3,
    pub end: Vec3,
    pub offset_pt: Vec3,
    pub plane: Plane,
    pub text_override: Option<String>,
    pub arrow_size: f64,
}

impl LinearDimension {
    pub fn aligned(start: Vec3, end: Vec3, offset_pt: Vec3, plane: Plane) -> Self {
        let measurement = start.distance(end);
        Self {
            id: uuid::Uuid::new_v4().to_string(),
            start,
            end,
            offset_pt,
            plane,
            text_override: None,
            arrow_size: (measurement * 0.05).clamp(0.05, 1.0),
        }
    }

    pub fn measurement(&self) -> f64 {
        self.start.distance(self.end)
    }

    pub fn display_text(&self) -> String {
        match &self.text_override {
            Some(text) => text.clone(),
            None => format!("{:.2}", self.measurement()),
        }
    }

    /// Extension lines from `start`/`end` to the dimension line, the
    /// dimension line itself, and two arrowhead wings at each end.
    pub fn geometry_segments(&self) -> Vec<(Vec3, Vec3)> {
        let dir = (self.end - self.start).normalize();
        let dir = if dir == Vec3::zero() {
            let x = self.plane.x_axis.normalize();
            if x == Vec3::zero() {
                Vec3::unit_x()
            } else {
                x
            }
        } else {
            dir
        };
        let mut perp = self.plane.normal.cross(dir).normalize();
        if perp == Vec3::zero() {
            perp = any_perpendicular(dir);
        }
        let arrow = if self.arrow_size.is_finite() && self.arrow_size > 0.0 {
            self.arrow_size
        } else {
            0.1
        };

        // Project start/end onto the dimension line (through offset_pt).
        let project = |point: Vec3| -> Vec3 {
            let t = (point - self.offset_pt).dot(dir);
            self.offset_pt + dir.scale(t)
        };
        let dim_start = project(self.start);
        let dim_end = project(self.end);

        let mut segments = vec![
            (self.start, dim_start),
            (self.end, dim_end),
            (dim_start, dim_end),
        ];
        // Arrowhead at dim_start points back along -dir; at dim_end +dir.
        for (tip, inward) in [(dim_start, dir), (dim_end, -dir)] {
            let wing_a = tip + inward.scale(arrow) + perp.scale(arrow * 0.35);
            let wing_b = tip + inward.scale(arrow) - perp.scale(arrow * 0.35);
            segments.push((tip, wing_a));
            segments.push((tip, wing_b));
        }
        segments
    }
}

/// An angular dimension at `vertex` between the rays to `ray_a` and
/// `ray_b`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AngularDimension {
    pub id: String,
    pub vertex: Vec3,
    pub ray_a: Vec3,
    pub ray_b: Vec3,
    pub arc_radius: f64,
    pub text_override: Option<String>,
}

impl AngularDimension {
    fn unit_dirs(&self) -> (Vec3, Vec3) {
        (
            (self.ray_a - self.vertex).normalize(),
            (self.ray_b - self.vertex).normalize(),
        )
    }

    pub fn angle_deg(&self) -> f64 {
        let (a, b) = self.unit_dirs();
        if a == Vec3::zero() || b == Vec3::zero() {
            return 0.0;
        }
        a.dot(b).clamp(-1.0, 1.0).acos().to_degrees()
    }

    pub fn display_text(&self) -> String {
        match &self.text_override {
            Some(text) => text.clone(),
            None => format!("{:.1}°", self.angle_deg()),
        }
    }

    /// Points along the dimension arc. `segments` is the number of
    /// arc segments, so `segments + 1` points are returned (matching
    /// [`Curve::arc`]); `segments == 0` clamps to one segment.
    pub fn arc_points(&self, segments: usize) -> Vec<Vec3> {
        let segments = segments.max(1);
        let (a, b) = self.unit_dirs();
        if a == Vec3::zero() || b == Vec3::zero() {
            return vec![self.vertex; segments + 1];
        }
        let dot = a.dot(b).clamp(-1.0, 1.0);
        let theta = dot.acos();
        let orth = b - a.scale(dot);
        let e2 = if orth.length() > 1e-12 {
            orth.normalize()
        } else {
            any_perpendicular(a)
        };
        let radius = if self.arc_radius.is_finite() {
            self.arc_radius
        } else {
            0.0
        };
        (0..=segments)
            .map(|i| {
                let phi = theta * i as f64 / segments as f64;
                self.vertex + a.scale(radius * phi.cos()) + e2.scale(radius * phi.sin())
            })
            .collect()
    }
}

/// A radius or diameter dimension for the circle through `rim_point`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RadialDimension {
    pub id: String,
    pub center: Vec3,
    pub rim_point: Vec3,
    pub is_diameter: bool,
    pub text_override: Option<String>,
}

impl RadialDimension {
    pub fn value(&self) -> f64 {
        let radius = self.center.distance(self.rim_point);
        if self.is_diameter {
            radius * 2.0
        } else {
            radius
        }
    }

    pub fn display_text(&self) -> String {
        match &self.text_override {
            Some(text) => text.clone(),
            None => {
                if self.is_diameter {
                    format!("Ø{:.2}", self.value())
                } else {
                    format!("R{:.2}", self.value())
                }
            }
        }
    }

    /// Leader/diameter line plus arrowhead(s) at the rim point(s).
    pub fn geometry_segments(&self) -> Vec<(Vec3, Vec3)> {
        let delta = self.rim_point - self.center;
        let radius = delta.length();
        let dir = if radius > EPS {
            delta.normalize()
        } else {
            Vec3::unit_x()
        };
        let perp = any_perpendicular(dir);
        let arrow = if radius > EPS {
            (radius * 0.15).max(0.05)
        } else {
            0.05
        };
        let extension = self.rim_point + dir.scale(arrow);
        let line_start = if self.is_diameter {
            self.center - dir.scale(radius)
        } else {
            self.center
        };
        let mut segments = vec![(line_start, extension)];
        let arrow_at = |tip: Vec3| -> Vec<(Vec3, Vec3)> {
            let wing_a = tip - dir.scale(arrow) + perp.scale(arrow * 0.4);
            let wing_b = tip - dir.scale(arrow) - perp.scale(arrow * 0.4);
            vec![(tip, wing_a), (tip, wing_b)]
        };
        segments.extend(arrow_at(self.rim_point));
        if self.is_diameter {
            // Opposite arrowhead points the other way.
            let tip = self.center - dir.scale(radius);
            let wing_a = tip + dir.scale(arrow) + perp.scale(arrow * 0.4);
            let wing_b = tip + dir.scale(arrow) - perp.scale(arrow * 0.4);
            segments.push((tip, wing_a));
            segments.push((tip, wing_b));
        }
        segments
    }
}

/// An ordinate dimension measuring the X (or Y) offset of
/// `feature_pt` from `origin`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OrdinateDimension {
    pub id: String,
    pub origin: Vec3,
    pub feature_pt: Vec3,
    pub leader_end: Vec3,
    pub measure_x: bool,
}

impl OrdinateDimension {
    pub fn value(&self) -> f64 {
        if self.measure_x {
            self.feature_pt.x - self.origin.x
        } else {
            self.feature_pt.y - self.origin.y
        }
    }

    pub fn display_text(&self) -> String {
        format!("{:.2}", self.value())
    }

    /// Leader from the feature point to `leader_end` plus an
    /// origin-to-feature measuring segment.
    pub fn geometry_segments(&self) -> Vec<(Vec3, Vec3)> {
        vec![
            (self.feature_pt, self.leader_end),
            (self.origin, self.feature_pt),
        ]
    }
}

/// A free-form leader annotation: a polyline ending in an arrowhead
/// at the last point, with associated `text`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LeaderAnnotation {
    pub id: String,
    pub points: Vec<Vec3>,
    pub text: String,
    pub arrow_size: f64,
}

impl LeaderAnnotation {
    pub fn segments(&self) -> Vec<(Vec3, Vec3)> {
        if self.points.len() < 2 {
            return Vec::new();
        }
        let mut segments: Vec<(Vec3, Vec3)> =
            self.points.windows(2).map(|w| (w[0], w[1])).collect();
        let tip = *self.points.last().unwrap();
        let prev = self.points[self.points.len() - 2];
        let dir = (tip - prev).normalize();
        if dir != Vec3::zero() {
            let arrow = if self.arrow_size.is_finite() && self.arrow_size > 0.0 {
                self.arrow_size
            } else {
                0.1
            };
            let perp = any_perpendicular(dir);
            segments.push((tip, tip - dir.scale(arrow) + perp.scale(arrow * 0.4)));
            segments.push((tip, tip - dir.scale(arrow) - perp.scale(arrow * 0.4)));
        }
        segments
    }
}

/// A text label anchored at `origin` in `plane`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TextAnnotation {
    pub id: String,
    pub origin: Vec3,
    pub plane: Plane,
    pub text: String,
    pub height: f64,
    pub font: String,
}

/// A dot marker with a short label (e.g. a named point).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TextDot {
    pub id: String,
    pub point: Vec3,
    pub label: String,
}

/// A center mark: a crosshair through `center` in the XY plane.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Centermark {
    pub id: String,
    pub center: Vec3,
    pub radius: f64,
}

impl Centermark {
    pub fn segments(&self) -> Vec<(Vec3, Vec3)> {
        let r = self.radius;
        vec![
            (
                self.center + Vec3::new(-r, 0.0, 0.0),
                self.center + Vec3::new(r, 0.0, 0.0),
            ),
            (
                self.center + Vec3::new(0.0, -r, 0.0),
                self.center + Vec3::new(0.0, r, 0.0),
            ),
        ]
    }
}

/// A revision-cloud polyline: `points` are the cloud vertices
/// (a closed loop, with or without a duplicated closing point) and
/// each edge is subdivided into scalloped arcs of roughly
/// `arc_chord` length bulging outward.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RevCloud {
    pub id: String,
    pub points: Vec<Vec3>,
    pub arc_chord: f64,
}

impl RevCloud {
    /// Samples the scalloped polyline. Each arc is sampled with
    /// `segs_per_arc` points (the arc endpoint is the next arc's
    /// first sample, avoiding duplicates); a closing sample equal
    /// to the first point is appended for closed clouds.
    pub fn sample_points(&self, segs_per_arc: usize) -> Vec<Vec3> {
        let segs_per_arc = segs_per_arc.max(1);
        if self.points.len() < 2 {
            return self.points.clone();
        }
        let mut verts: Vec<Vec3> = self.points.clone();
        let explicitly_closed = verts.len() > 2
            && verts.first().unwrap().distance(*verts.last().unwrap()) < EPS;
        if explicitly_closed {
            verts.pop();
        }
        let closed = verts.len() >= 3;
        if verts.len() < 2 {
            return verts;
        }
        // Polygon centroid and Newell normal for outward orientation.
        let centroid = verts
            .iter()
            .fold(Vec3::zero(), |acc, p| acc + *p)
            .scale(1.0 / verts.len() as f64);
        let mut edges: Vec<(Vec3, Vec3)> = verts.windows(2).map(|w| (w[0], w[1])).collect();
        if closed {
            edges.push((verts[verts.len() - 1], verts[0]));
        }
        let mut normal = Vec3::zero();
        for (a, b) in &edges {
            normal = normal + a.cross(*b);
        }
        if normal.length() < EPS {
            normal = Vec3::unit_z();
        } else {
            normal = normal.normalize();
        }

        let chord = sanitize_positive(self.arc_chord, 0.0);
        let mut sampled: Vec<Vec3> = Vec::new();
        for (a, b) in &edges {
            let (a, b) = (*a, *b);
            let length = a.distance(b);
            if length < EPS {
                continue;
            }
            let dir = (b - a).normalize();
            let arc_count = if chord > 0.0 {
                ((length / chord).ceil() as usize).max(1)
            } else {
                1
            };
            let sub_len = length / arc_count as f64;
            for arc in 0..arc_count {
                let sub_a = a.lerp(b, arc as f64 / arc_count as f64);
                let sub_b = a.lerp(b, (arc + 1) as f64 / arc_count as f64);
                let sub_mid = sub_a.lerp(sub_b, 0.5);
                let mut perp = normal.cross(dir).normalize();
                if perp == Vec3::zero() {
                    perp = any_perpendicular(dir);
                }
                if (sub_mid - centroid).dot(perp) < 0.0 {
                    perp = -perp;
                }
                for j in 0..segs_per_arc {
                    let t = j as f64 / segs_per_arc as f64;
                    let along = sub_a.lerp(sub_b, t);
                    let bulge = (std::f64::consts::PI * t).sin() * sub_len * 0.5;
                    sampled.push(along + perp.scale(bulge));
                }
            }
        }
        // Closing / final endpoint.
        sampled.push(if closed { verts[0] } else { *verts.last().unwrap() });
        sampled
    }
}

// ---------------------------------------------------------------------
// B. Hatch engine
// ---------------------------------------------------------------------

/// Hatch fill patterns.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum HatchPattern {
    Solid,
    Parallel { spacing: f64, angle_deg: f64 },
    Cross { spacing: f64, angle_deg: f64 },
    Ansi31,
    Ansi37,
    Grid { spacing: f64 },
}

/// A 2D hatch region: one outer ring, optional hole rings, the fill
/// pattern, a pattern origin (`base_point`) and a pattern `scale`
/// multiplying the line spacing.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HatchRegion {
    pub outer: Vec<[f64; 2]>,
    pub holes: Vec<Vec<[f64; 2]>>,
    pub pattern: HatchPattern,
    pub base_point: [f64; 2],
    pub scale: f64,
}

fn ring_segments_2d(ring: &[[f64; 2]]) -> Vec<([f64; 2], [f64; 2])> {
    if ring.len() < 2 {
        return Vec::new();
    }
    let mut segments: Vec<([f64; 2], [f64; 2])> =
        ring.windows(2).map(|w| (w[0], w[1])).collect();
    if ring.len() >= 3 {
        segments.push((ring[ring.len() - 1], ring[0]));
    }
    segments
}

/// Generates hatch lines for `region` by exact scanline/polygon
/// intersection in pattern-local coordinates (even-odd rule across
/// outer + hole rings, so holes are clipped out). Line families are
/// rotated by the pattern angle about `base_point` and their
/// spacing is multiplied by `region.scale` (a non-positive or
/// non-finite scale falls back to 1). [`HatchPattern::Solid`]
/// returns the boundary segments of the outer and hole rings.
pub fn generate_hatch_lines(region: &HatchRegion) -> Vec<([f64; 2], [f64; 2])> {
    if matches!(region.pattern, HatchPattern::Solid) {
        let mut segments = ring_segments_2d(&region.outer);
        for hole in &region.holes {
            segments.extend(ring_segments_2d(hole));
        }
        return segments;
    }
    if region.outer.len() < 3 {
        return Vec::new();
    }

    let scale = sanitize_positive(region.scale, 1.0);
    let families: Vec<(f64, f64)> = match region.pattern {
        HatchPattern::Solid => Vec::new(), // handled above
        HatchPattern::Parallel { spacing, angle_deg } => {
            vec![(angle_deg, sanitize_positive(spacing, 1.0) * scale)]
        }
        HatchPattern::Cross { spacing, angle_deg } => {
            let spacing = sanitize_positive(spacing, 1.0) * scale;
            vec![(angle_deg, spacing), (angle_deg + 90.0, spacing)]
        }
        HatchPattern::Ansi31 => vec![(45.0, 1.0 * scale)],
        HatchPattern::Ansi37 => vec![(-45.0, 1.0 * scale)],
        HatchPattern::Grid { spacing } => {
            let spacing = sanitize_positive(spacing, 1.0) * scale;
            vec![(0.0, spacing), (90.0, spacing)]
        }
    };

    let base = region.base_point;
    let mut all_rings: Vec<&Vec<[f64; 2]>> = vec![&region.outer];
    for hole in &region.holes {
        if hole.len() >= 3 {
            all_rings.push(hole);
        }
    }

    let mut lines = Vec::new();
    for (angle_deg, spacing) in families {
        if !(spacing.is_finite() && spacing > 0.0) {
            continue;
        }
        let theta = angle_deg.to_radians();
        let (sin, cos) = theta.sin_cos();
        // Snap cardinal rotations to exact values: cos(90deg) is
        // ~6e-17, not 0, and that residue can push a vertex a hair
        // across a coincident scanline, corrupting the half-open
        // edge rule below (e.g. an extra boundary hatch line).
        let snap_unit = |v: f64| {
            if v.abs() <= 1e-12 {
                0.0
            } else if (v.abs() - 1.0).abs() <= 1e-12 {
                v.signum()
            } else {
                v
            }
        };
        let (sin, cos) = (snap_unit(sin), snap_unit(cos));
        // Rotate rings into pattern-local coordinates: lines become
        // horizontal scanlines q.y = k * spacing.
        let local_rings: Vec<Vec<[f64; 2]>> = all_rings
            .iter()
            .map(|ring| {
                ring.iter()
                    .map(|p| {
                        let dx = p[0] - base[0];
                        let dy = p[1] - base[1];
                        [dx * cos + dy * sin, -dx * sin + dy * cos]
                    })
                    .collect()
            })
            .collect();
        let mut y_min = f64::INFINITY;
        let mut y_max = f64::NEG_INFINITY;
        for ring in &local_rings {
            for p in ring {
                y_min = y_min.min(p[1]);
                y_max = y_max.max(p[1]);
            }
        }
        if !y_min.is_finite() || !y_max.is_finite() {
            continue;
        }
        let k_start = (y_min / spacing - 1e-9).ceil() as i64;
        let k_end = (y_max / spacing + 1e-9).floor() as i64;
        for k in k_start..=k_end {
            let c = k as f64 * spacing;
            let mut xs: Vec<f64> = Vec::new();
            for ring in &local_rings {
                if ring.len() < 3 {
                    continue;
                }
                for i in 0..ring.len() {
                    let p1 = ring[i];
                    let p2 = ring[(i + 1) % ring.len()];
                    let (y1, y2) = (p1[1], p2[1]);
                    // Treat a vertex within rounding distance of the
                    // scanline as lying on it, so the half-open rule
                    // behaves as in exact arithmetic for any angle.
                    let y1 = if (y1 - c).abs() <= EPS { c } else { y1 };
                    let y2 = if (y2 - c).abs() <= EPS { c } else { y2 };
                    if (y1 <= c && c < y2) || (y2 <= c && c < y1) {
                        let t = (c - y1) / (y2 - y1);
                        xs.push(p1[0] + t * (p2[0] - p1[0]));
                    }
                }
            }
            xs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
            // Even-odd pairing clips holes out of the fill.
            for pair in xs.chunks_exact(2) {
                let (xa, xb) = (pair[0], pair[1]);
                if xb - xa <= EPS {
                    continue;
                }
                let to_world = |q: [f64; 2]| -> [f64; 2] {
                    [
                        base[0] + q[0] * cos - q[1] * sin,
                        base[1] + q[0] * sin + q[1] * cos,
                    ]
                };
                lines.push((to_world([xa, c]), to_world([xb, c])));
            }
        }
    }
    lines
}

// ---------------------------------------------------------------------
// C. Contour, section & silhouette
// ---------------------------------------------------------------------

fn tri_plane_segment(triangle: &[Vec3; 3], plane: &Plane) -> Option<(Vec3, Vec3)> {
    let normal = plane.normal.normalize();
    let normal = if normal == Vec3::zero() {
        Vec3::unit_z()
    } else {
        normal
    };
    let distances: [f64; 3] = triangle
        .iter()
        .map(|p| (*p - plane.origin).dot(normal))
        .collect::<Vec<_>>()
        .try_into()
        .unwrap_or([0.0; 3]);
    // Coplanar triangles are skipped: neighbouring non-coplanar
    // triangles already contribute the section through their edges.
    if distances.iter().all(|d| d.abs() <= EPS) {
        return None;
    }
    let mut points: Vec<Vec3> = Vec::new();
    let push_point = |point: Vec3, points: &mut Vec<Vec3>| {
        if points.iter().all(|p| p.distance(point) > EPS) {
            points.push(point);
        }
    };
    for i in 0..3 {
        let a = triangle[i];
        let b = triangle[(i + 1) % 3];
        let (da, db) = (distances[i], distances[(i + 1) % 3]);
        if da.abs() <= EPS {
            push_point(a, &mut points);
        }
        if da * db < 0.0 {
            let t = da / (da - db);
            push_point(a.lerp(b, t), &mut points);
        }
    }
    if points.len() < 2 {
        return None;
    }
    // Farthest pair (robust when a vertex lies exactly on the plane).
    let mut best = (points[0], points[1]);
    let mut best_len = points[0].distance(points[1]);
    for i in 0..points.len() {
        for j in (i + 1)..points.len() {
            let len = points[i].distance(points[j]);
            if len > best_len {
                best_len = len;
                best = (points[i], points[j]);
            }
        }
    }
    if best_len <= EPS {
        None
    } else {
        Some(best)
    }
}

fn simplify_collinear(mut points: Vec<Vec3>, closed: bool) -> Vec<Vec3> {
    // Drop consecutive duplicates.
    let mut deduped: Vec<Vec3> = Vec::with_capacity(points.len());
    for point in points.drain(..) {
        match deduped.last() {
            Some(last) if last.distance(point) <= EPS => {}
            _ => deduped.push(point),
        }
    }
    let mut points = deduped;
    if closed && points.len() > 1 {
        let first = points[0];
        let last = points[points.len() - 1];
        if first.distance(last) <= EPS {
            points.pop();
        }
    }
    let collinear = |prev: Vec3, curr: Vec3, next: Vec3| -> bool {
        let u = curr - prev;
        let v = next - curr;
        let (lu, lv) = (u.length(), v.length());
        if lu <= EPS || lv <= EPS {
            return true;
        }
        u.cross(v).length() <= 1e-7 * lu * lv && u.dot(v) > 0.0
    };
    loop {
        if points.len() < 3 {
            break;
        }
        let mut removed = false;
        let n = points.len();
        let mut remove_index: Option<usize> = None;
        for i in 0..n {
            if closed {
                let prev = points[(i + n - 1) % n];
                let next = points[(i + 1) % n];
                if collinear(prev, points[i], next) {
                    remove_index = Some(i);
                    break;
                }
            } else if i > 0 && i + 1 < n {
                if collinear(points[i - 1], points[i], points[i + 1]) {
                    remove_index = Some(i);
                    break;
                }
            }
        }
        if let Some(index) = remove_index {
            if closed && points.len() <= 3 {
                break;
            }
            points.remove(index);
            removed = true;
        }
        if !removed {
            break;
        }
    }
    points
}

fn stitch_segments(mut segments: Vec<(Vec3, Vec3)>) -> Vec<Curve> {
    let mut curves = Vec::new();
    while let Some(first) = segments.pop() {
        let mut chain: Vec<Vec3> = vec![first.0, first.1];
        loop {
            // Extend the tail.
            let tail = *chain.last().unwrap();
            if let Some(index) = segments.iter().position(|seg| {
                seg.0.distance(tail) <= STITCH_TOLERANCE
                    || seg.1.distance(tail) <= STITCH_TOLERANCE
            }) {
                let seg = segments.remove(index);
                let other = if seg.0.distance(tail) <= STITCH_TOLERANCE {
                    seg.1
                } else {
                    seg.0
                };
                if other.distance(tail) > EPS {
                    chain.push(other);
                }
                continue;
            }
            // Extend the head.
            let head = chain[0];
            if let Some(index) = segments.iter().position(|seg| {
                seg.0.distance(head) <= STITCH_TOLERANCE
                    || seg.1.distance(head) <= STITCH_TOLERANCE
            }) {
                let seg = segments.remove(index);
                let other = if seg.0.distance(head) <= STITCH_TOLERANCE {
                    seg.1
                } else {
                    seg.0
                };
                if other.distance(head) > EPS {
                    chain.insert(0, other);
                }
                continue;
            }
            break;
        }
        let closed = chain.len() >= 3
            && chain[0].distance(*chain.last().unwrap()) <= STITCH_TOLERANCE;
        let points = simplify_collinear(chain, closed);
        if points.len() >= 2 {
            curves.push(Curve {
                points,
                closed,
                kind: CurveKind::Polyline,
            });
        }
    }
    curves
}

/// Intersects every mesh triangle with `plane` exactly and stitches
/// the resulting segments into ordered polylines.
pub fn section_meshes(meshes: &[TriMesh], plane: &Plane) -> Vec<Curve> {
    let mut segments = Vec::new();
    for triangle in mesh_triangles(meshes) {
        if let Some(segment) = tri_plane_segment(&triangle, plane) {
            segments.push(segment);
        }
    }
    stitch_segments(segments)
}

/// Section curves at parallel planes `origin + k * spacing * normal`
/// (interior levels only) spanning the combined bounding box of
/// `meshes` along `normal`.
pub fn contour_meshes(
    meshes: &[TriMesh],
    origin: Vec3,
    normal: Vec3,
    spacing: f64,
) -> Vec<Curve> {
    if !(spacing.is_finite() && spacing > 0.0) || meshes.is_empty() {
        return Vec::new();
    }
    let n = normal.normalize();
    let n = if n == Vec3::zero() {
        Vec3::unit_z()
    } else {
        n
    };
    let mut t_min = f64::INFINITY;
    let mut t_max = f64::NEG_INFINITY;
    for mesh in meshes {
        for position in &mesh.positions {
            let t = Vec3::from_f32(*position).dot(n);
            t_min = t_min.min(t);
            t_max = t_max.max(t);
        }
    }
    if !t_min.is_finite() || !t_max.is_finite() || t_max - t_min < EPS {
        return Vec::new();
    }
    let t0 = origin.dot(n);
    let k_min = ((t_min - t0) / spacing).floor() as i64 + 1;
    let k_max = ((t_max - t0) / spacing).ceil() as i64 - 1;
    let mut curves = Vec::new();
    for k in k_min..=k_max {
        let t = t0 + k as f64 * spacing;
        let plane_origin = origin + n.scale(t - t0);
        let plane = Plane::from_origin_normal(plane_origin, n);
        curves.extend(section_meshes(meshes, &plane));
    }
    curves
}

struct SilhouetteEntry {
    a: Vec3,
    b: Vec3,
    normals: Vec<Vec3>,
}

/// Edges of the meshes that are creases (dihedral angle > 30°),
/// boundary edges (single adjacent face), or silhouette edges for
/// the view direction (adjacent faces on opposite sides of the
/// view plane). `view_dir` points from the object towards the
/// viewer; flipping it yields the same silhouette edge set.
pub fn silhouette_edges(meshes: &[TriMesh], view_dir: Vec3) -> Vec<(Vec3, Vec3)> {
    let view = view_dir.normalize();
    let view = if view == Vec3::zero() {
        Vec3::unit_z()
    } else {
        view
    };
    let mut entries: Vec<SilhouetteEntry> = Vec::new();
    let mut index_by_key: HashMap<(SpatialKey, SpatialKey), usize> = HashMap::new();
    for triangle in mesh_triangles(meshes) {
        let normal = face_normal(&triangle);
        if normal == Vec3::zero() {
            continue;
        }
        for edge in [
            (triangle[0], triangle[1]),
            (triangle[1], triangle[2]),
            (triangle[2], triangle[0]),
        ] {
            let key = edge_key(edge.0, edge.1);
            let index = match index_by_key.get(&key) {
                Some(&index) => index,
                None => {
                    let (a, b) = if key.0 <= key.1 {
                        (edge.0, edge.1)
                    } else {
                        (edge.1, edge.0)
                    };
                    let index = entries.len();
                    entries.push(SilhouetteEntry {
                        a,
                        b,
                        normals: Vec::new(),
                    });
                    index_by_key.insert(key, index);
                    index
                }
            };
            entries[index].normals.push(normal);
        }
    }

    let crease_cos = 30.0f64.to_radians().cos();
    let mut edges = Vec::new();
    for entry in &entries {
        let normals = &entry.normals;
        let boundary = normals.len() == 1;
        let mut crease = false;
        let mut silhouette = false;
        for i in 0..normals.len() {
            for j in (i + 1)..normals.len() {
                let dot = normals[i].dot(normals[j]).clamp(-1.0, 1.0);
                if dot < crease_cos {
                    crease = true;
                }
                let (di, dj) = (normals[i].dot(view), normals[j].dot(view));
                let zero_i = di.abs() <= 1e-9;
                let zero_j = dj.abs() <= 1e-9;
                if di * dj < 0.0 || zero_i != zero_j {
                    silhouette = true;
                }
            }
        }
        if boundary || crease || silhouette {
            edges.push((entry.a, entry.b));
        }
    }
    edges
}

// ---------------------------------------------------------------------
// D. Make2D hidden-line removal
// ---------------------------------------------------------------------

/// Named orthographic / pictorial views for Make2D projection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Make2DView {
    Top,
    Front,
    Right,
    Perspective,
    FourView,
}

impl Make2DView {
    pub fn as_str(&self) -> &'static str {
        match self {
            Make2DView::Top => "Top",
            Make2DView::Front => "Front",
            Make2DView::Right => "Right",
            Make2DView::Perspective => "Perspective",
            Make2DView::FourView => "FourView",
        }
    }
}

/// One projected 2D segment with its visibility classification.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProjectedSegment2D {
    pub start: [f64; 2],
    pub end: [f64; 2],
    pub hidden: bool,
    pub layer: String,
    pub view_name: String,
}

/// Result of a Make2D projection: classified segments plus their
/// overall 2D bounds (zero when there are no segments).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Make2DResult {
    pub segments: Vec<ProjectedSegment2D>,
    pub bounds_min: [f64; 2],
    pub bounds_max: [f64; 2],
}

struct ViewFrame {
    u: Vec3,
    v: Vec3,
    depth: Vec3,
    name: &'static str,
}

fn view_frame(view: Make2DView) -> ViewFrame {
    match view {
        Make2DView::Top => ViewFrame {
            u: Vec3::unit_x(),
            v: Vec3::unit_y(),
            depth: Vec3::unit_z(),
            name: "Top",
        },
        Make2DView::Front => ViewFrame {
            u: Vec3::unit_x(),
            v: Vec3::unit_z(),
            depth: Vec3::new(0.0, -1.0, 0.0),
            name: "Front",
        },
        Make2DView::Right => ViewFrame {
            u: Vec3::unit_y(),
            v: Vec3::unit_z(),
            depth: Vec3::unit_x(),
            name: "Right",
        },
        Make2DView::Perspective => {
            // Isometric pictorial view from (1, -1, 1).
            let eye = Vec3::new(1.0, -1.0, 1.0).normalize();
            let u = Vec3::unit_z().cross(eye).normalize();
            let u = if u == Vec3::zero() {
                Vec3::unit_x()
            } else {
                u
            };
            let v = eye.cross(u).normalize();
            ViewFrame {
                u,
                v,
                depth: eye,
                name: "Perspective",
            }
        }
        Make2DView::FourView => view_frame(Make2DView::Top),
    }
}

fn project_point(point: Vec3, frame: &ViewFrame) -> ([f64; 2], f64) {
    (
        [point.dot(frame.u), point.dot(frame.v)],
        point.dot(frame.depth),
    )
}

struct ProjectedTriangle {
    points: [[f64; 2]; 3],
    depths: [f64; 3],
}

/// Padding applied to a triangle's 2D AABB for grid insertion and
/// AABB early-outs. The barycentric tolerance (`-1e-9`) can accept
/// points displaced outside a triangle by roughly `1e-9 * size`, so
/// this pad (at least `1e-9`, and `1e-7 * size` for large triangles)
/// guarantees the grid never prunes a triangle the original linear
/// scan would have reported, keeping visibility results identical.
fn triangle_aabb_pad(aabb: [f64; 4]) -> f64 {
    let width = (aabb[2] - aabb[0]).abs();
    let height = (aabb[3] - aabb[1]).abs();
    (width.max(height) * 1e-7).max(1e-9)
}

/// Exact barycentric occlusion test against a single projected
/// triangle (the per-triangle core of the original linear scan).
fn projected_triangle_occludes(
    triangle: &ProjectedTriangle,
    point2d: [f64; 2],
    depth: f64,
    epsilon: f64,
) -> bool {
    let [a, b, c] = triangle.points;
    let v0 = [b[0] - a[0], b[1] - a[1]];
    let v1 = [c[0] - a[0], c[1] - a[1]];
    let v2 = [point2d[0] - a[0], point2d[1] - a[1]];
    let denominator = v0[0] * v1[1] - v1[0] * v0[1];
    if denominator.abs() < 1e-12 {
        return false;
    }
    let alpha = (v2[0] * v1[1] - v1[0] * v2[1]) / denominator;
    let beta = (v0[0] * v2[1] - v2[0] * v0[1]) / denominator;
    let gamma = 1.0 - alpha - beta;
    const TOL: f64 = -1e-9;
    if alpha < TOL || beta < TOL || gamma < TOL {
        return false;
    }
    let triangle_depth =
        gamma * triangle.depths[0] + alpha * triangle.depths[1] + beta * triangle.depths[2];
    triangle_depth > depth + epsilon
}

/// Uniform 64x64 2D spatial grid over the projected triangles'
/// overall 2D AABB, accelerating Make2D occlusion queries.
///
/// Each projected triangle is stored once alongside its
/// `[min_x, min_y, max_x, max_y]` AABB and its `max_depth`, and its
/// index is listed in every grid cell its (padded) AABB covers.
/// [`ProjectedTriangleGrid::is_occluded`] then only barycentrically
/// tests triangles in the query point's cell, after fast AABB and
/// `max_depth` early-outs, instead of linearly scanning every
/// projected triangle for every sub-segment.
struct ProjectedTriangleGrid {
    triangles: Vec<ProjectedTriangle>,
    triangle_aabbs: Vec<[f64; 4]>,
    triangle_max_depths: Vec<f64>,
    bounds_min: [f64; 2],
    bounds_max: [f64; 2],
    cells: Vec<Vec<u32>>,
}

impl ProjectedTriangleGrid {
    const RESOLUTION: usize = 64;

    fn new(triangles: Vec<ProjectedTriangle>) -> Self {
        let mut triangle_aabbs: Vec<[f64; 4]> = Vec::with_capacity(triangles.len());
        let mut triangle_max_depths: Vec<f64> = Vec::with_capacity(triangles.len());
        let mut bounds_min = [f64::INFINITY, f64::INFINITY];
        let mut bounds_max = [f64::NEG_INFINITY, f64::NEG_INFINITY];
        for triangle in &triangles {
            let aabb = [
                triangle.points[0][0].min(triangle.points[1][0]).min(triangle.points[2][0]),
                triangle.points[0][1].min(triangle.points[1][1]).min(triangle.points[2][1]),
                triangle.points[0][0].max(triangle.points[1][0]).max(triangle.points[2][0]),
                triangle.points[0][1].max(triangle.points[1][1]).max(triangle.points[2][1]),
            ];
            triangle_aabbs.push(aabb);
            triangle_max_depths.push(
                triangle.depths[0].max(triangle.depths[1]).max(triangle.depths[2]),
            );
            if aabb.iter().all(|v| v.is_finite()) {
                bounds_min[0] = bounds_min[0].min(aabb[0]);
                bounds_min[1] = bounds_min[1].min(aabb[1]);
                bounds_max[0] = bounds_max[0].max(aabb[2]);
                bounds_max[1] = bounds_max[1].max(aabb[3]);
            }
        }
        if !bounds_min[0].is_finite() {
            bounds_min = [0.0, 0.0];
            bounds_max = [0.0, 0.0];
        }

        let mut grid = Self {
            triangles,
            triangle_aabbs,
            triangle_max_depths,
            bounds_min,
            bounds_max,
            cells: vec![Vec::new(); Self::RESOLUTION * Self::RESOLUTION],
        };
        for index in 0..grid.triangles.len() {
            let aabb = grid.triangle_aabbs[index];
            if !aabb.iter().all(|v| v.is_finite()) {
                continue;
            }
            let pad = triangle_aabb_pad(aabb);
            let (x0, y0) = grid.cell_of([aabb[0] - pad, aabb[1] - pad]);
            let (x1, y1) = grid.cell_of([aabb[2] + pad, aabb[3] + pad]);
            for cy in y0..=y1 {
                for cx in x0..=x1 {
                    grid.cells[cy * Self::RESOLUTION + cx].push(index as u32);
                }
            }
        }
        grid
    }

    /// Cell size along one axis (`0.0` for a degenerate extent).
    fn cell_size(&self, axis: usize) -> f64 {
        let extent = self.bounds_max[axis] - self.bounds_min[axis];
        if extent.is_finite() && extent > 0.0 {
            extent / Self::RESOLUTION as f64
        } else {
            0.0
        }
    }

    /// Clamped grid cell coordinates for `point2d`. Points outside
    /// the grid AABB clamp to the nearest edge cell; the subsequent
    /// per-triangle AABB + barycentric checks still decide occlusion
    /// exactly as the linear scan did.
    fn cell_of(&self, point2d: [f64; 2]) -> (usize, usize) {
        let axis_index = |value: f64, axis: usize| -> usize {
            let size = self.cell_size(axis);
            if !(size > 0.0) || !value.is_finite() {
                let _ = value;
                return 0;
            }
            let t = ((value - self.bounds_min[axis]) / size).floor();
            if t <= 0.0 {
                0
            } else if t >= (Self::RESOLUTION - 1) as f64 {
                Self::RESOLUTION - 1
            } else {
                t as usize
            }
        };
        (axis_index(point2d[0], 0), axis_index(point2d[1], 1))
    }

    /// Whether any projected triangle in `point2d`'s grid cell
    /// occludes a point at `depth` (within `epsilon`). Identical in
    /// result to a linear barycentric scan over every triangle.
    fn is_occluded(&self, point2d: [f64; 2], depth: f64, epsilon: f64) -> bool {
        if self.triangles.is_empty()
            || !point2d[0].is_finite()
            || !point2d[1].is_finite()
        {
            return false;
        }
        let (cx, cy) = self.cell_of(point2d);
        for &index in &self.cells[cy * Self::RESOLUTION + cx] {
            let index = index as usize;
            let aabb = self.triangle_aabbs[index];
            // Fast AABB early-out (padded, see `triangle_aabb_pad`).
            let pad = triangle_aabb_pad(aabb);
            if point2d[0] < aabb[0] - pad
                || point2d[0] > aabb[2] + pad
                || point2d[1] < aabb[1] - pad
                || point2d[1] > aabb[3] + pad
            {
                continue;
            }
            // `max_depth` early-out: barycentric weights sum to 1
            // and are >= -1e-9, so the interpolated depth can exceed
            // `max_depth` by at most ~1e-9 * depth range; the slack
            // below (1e-7 * range) keeps this early-out exact.
            let triangle = &self.triangles[index];
            let depth_min = triangle.depths[0].min(triangle.depths[1]).min(triangle.depths[2]);
            let depth_range = (self.triangle_max_depths[index] - depth_min).abs();
            let slack = depth_range * 1e-7 + 1e-12;
            if self.triangle_max_depths[index] + slack <= depth + epsilon {
                continue;
            }
            if projected_triangle_occludes(triangle, point2d, depth, epsilon) {
                return true;
            }
        }
        false
    }
}

const MAKE2D_SUBDIVISIONS: usize = 8;

fn single_view_projection(
    meshes: &[TriMesh],
    curves: &[Curve],
    view: Make2DView,
    include_hidden: bool,
) -> Make2DResult {
    let frame = view_frame(view);

    // Collect candidate 3D edges, deduplicated spatially:
    // crease/boundary/silhouette edges, stored wireframe edges,
    // and curve polyline segments.
    let mut edges: Vec<(Vec3, Vec3)> = Vec::new();
    let mut seen: HashMap<(SpatialKey, SpatialKey), ()> = HashMap::new();
    let push_edge = |a: Vec3, b: Vec3, edges: &mut Vec<(Vec3, Vec3)>, seen: &mut HashMap<(SpatialKey, SpatialKey), ()>| {
        if a.distance(b) <= EPS {
            return;
        }
        let key = edge_key(a, b);
        if seen.insert(key, ()).is_none() {
            edges.push((a, b));
        }
    };
    for (a, b) in silhouette_edges(meshes, frame.depth) {
        push_edge(a, b, &mut edges, &mut seen);
    }
    for mesh in meshes {
        for pair in mesh.edges.chunks_exact(2) {
            push_edge(
                Vec3::from_f32(pair[0]),
                Vec3::from_f32(pair[1]),
                &mut edges,
                &mut seen,
            );
        }
    }
    for curve in curves {
        for (a, b) in curve_polyline_segments(curve) {
            push_edge(a, b, &mut edges, &mut seen);
        }
    }

    // Projected mesh triangles for depth testing, indexed in a
    // uniform 64x64 2D grid so each occlusion query only tests the
    // triangles covering the query point's cell.
    let grid = ProjectedTriangleGrid::new(
        mesh_triangles(meshes)
        .iter()
        .map(|triangle| {
            let mut points = [[0.0; 2]; 3];
            let mut depths = [0.0; 3];
            for (i, vertex) in triangle.iter().enumerate() {
                let (p2d, depth) = project_point(*vertex, &frame);
                points[i] = p2d;
                depths[i] = depth;
            }
            ProjectedTriangle { points, depths }
        })
        .collect(),
    );

    let mut bbox_diag = 0.0f64;
    for mesh in meshes {
        let bbox = mesh.bounding_box();
        if bbox.is_valid() {
            bbox_diag = bbox_diag.max(bbox.size().length());
        }
    }
    let depth_epsilon = (bbox_diag * 1e-6).max(1e-6);

    let mut segments: Vec<ProjectedSegment2D> = Vec::new();
    for (a, b) in &edges {
        for i in 0..MAKE2D_SUBDIVISIONS {
            let t0 = i as f64 / MAKE2D_SUBDIVISIONS as f64;
            let t1 = (i + 1) as f64 / MAKE2D_SUBDIVISIONS as f64;
            let p0 = a.lerp(*b, t0);
            let p1 = a.lerp(*b, t1);
            let (start2d, _) = project_point(p0, &frame);
            let (end2d, _) = project_point(p1, &frame);
            let dx = end2d[0] - start2d[0];
            let dy = end2d[1] - start2d[1];
            if dx * dx + dy * dy <= 1e-18 {
                continue; // edge along the view direction: a point
            }
            let midpoint = a.lerp(*b, 0.5 * (t0 + t1));
            let (mid2d, mid_depth) = project_point(midpoint, &frame);
            let hidden = grid.is_occluded(mid2d, mid_depth, depth_epsilon);
            if hidden && !include_hidden {
                continue;
            }
            segments.push(ProjectedSegment2D {
                start: start2d,
                end: end2d,
                hidden,
                layer: if hidden {
                    "Make2D_Hidden".to_string()
                } else {
                    "Make2D_Visible".to_string()
                },
                view_name: frame.name.to_string(),
            });
        }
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

/// Projects meshes and curves into a 2D drafting drawing with
/// hidden-line removal. Candidate edges (crease, boundary,
/// silhouette, wireframe and curve edges) are subdivided and each
/// sub-segment midpoint is depth-tested against the projected mesh
/// triangles, classifying it visible or hidden. `FourView` lays out
/// Top, Front, Right and Perspective into a non-overlapping 2x2
/// grid (Front bottom-left, Top top-left, Right bottom-right,
/// Perspective top-right).
pub fn make_2d_projection(
    meshes: &[TriMesh],
    curves: &[Curve],
    view: Make2DView,
    include_hidden: bool,
) -> Make2DResult {
    if view != Make2DView::FourView {
        return single_view_projection(meshes, curves, view, include_hidden);
    }

    let views = [
        Make2DView::Top,
        Make2DView::Front,
        Make2DView::Right,
        Make2DView::Perspective,
    ];
    let results: Vec<Make2DResult> = views
        .iter()
        .map(|v| single_view_projection(meshes, curves, *v, include_hidden))
        .collect();

    let cell_width = results
        .iter()
        .map(|r| r.bounds_max[0] - r.bounds_min[0])
        .fold(0.0f64, f64::max);
    let cell_height = results
        .iter()
        .map(|r| r.bounds_max[1] - r.bounds_min[1])
        .fold(0.0f64, f64::max);
    let largest = cell_width.max(cell_height);
    let gap = if largest > 0.0 { largest * 0.1 } else { 1.0 };

    // (column, row) in the 2x2 grid; row 0 is the bottom row.
    let positions: [(f64, f64); 4] = [
        (0.0, 1.0), // Top: top-left
        (0.0, 0.0), // Front: bottom-left
        (1.0, 0.0), // Right: bottom-right
        (1.0, 1.0), // Perspective: top-right
    ];

    let mut segments: Vec<ProjectedSegment2D> = Vec::new();
    for (result, (col, row)) in results.iter().zip(positions.iter()) {
        let offset = [
            col * (cell_width + gap),
            row * (cell_height + gap),
        ];
        for segment in &result.segments {
            let shift = |point: [f64; 2]| -> [f64; 2] {
                [
                    point[0] - result.bounds_min[0] + offset[0],
                    point[1] - result.bounds_min[1] + offset[1],
                ]
            };
            segments.push(ProjectedSegment2D {
                start: shift(segment.start),
                end: shift(segment.end),
                hidden: segment.hidden,
                layer: segment.layer.clone(),
                view_name: segment.view_name.clone(),
            });
        }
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

/// Exports a Make2D result as a standalone SVG drawing sized
/// `width_mm` x `height_mm`, with visible lines in
/// `Make2D-Visible` and hidden lines (dashed) in `Make2D-Hidden`.
pub fn export_make2d_svg(result: &Make2DResult, width_mm: f64, height_mm: f64) -> String {
    let bounds_width = result.bounds_max[0] - result.bounds_min[0];
    let bounds_height = result.bounds_max[1] - result.bounds_min[1];
    let width = if width_mm.is_finite() && width_mm > 0.0 {
        width_mm
    } else if bounds_width > 0.0 {
        bounds_width
    } else {
        100.0
    };
    let height = if height_mm.is_finite() && height_mm > 0.0 {
        height_mm
    } else if bounds_height > 0.0 {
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
        fmt_num(result.bounds_min[0]),
        fmt_num(result.bounds_min[1]),
        fmt_num(view_width),
        fmt_num(view_height)
    ));
    svg.push_str("<g id=\"Make2D-Visible\">\n");
    for segment in result.segments.iter().filter(|s| !s.hidden) {
        svg.push_str(&format!(
            "<line x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\" stroke=\"black\"/>\n",
            fmt_num(segment.start[0]),
            fmt_num(segment.start[1]),
            fmt_num(segment.end[0]),
            fmt_num(segment.end[1])
        ));
    }
    svg.push_str("</g>\n");
    svg.push_str("<g id=\"Make2D-Hidden\" stroke-dasharray=\"4 3\">\n");
    for segment in result.segments.iter().filter(|s| s.hidden) {
        svg.push_str(&format!(
            "<line x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\" stroke=\"black\" stroke-dasharray=\"4 3\"/>\n",
            fmt_num(segment.start[0]),
            fmt_num(segment.start[1]),
            fmt_num(segment.end[0]),
            fmt_num(segment.end[1])
        ));
    }
    svg.push_str("</g>\n");
    svg.push_str("</svg>\n");
    svg
}

/// Exports a Make2D result as ASCII DXF R12 with `Make2D_Visible`
/// and `Make2D_Hidden` layers carrying `LINE` entities.
pub fn export_make2d_dxf(result: &Make2DResult) -> String {
    fn group(out: &mut String, code: i32, value: &str) {
        out.push_str(&format!("{code}\n{value}\n"));
    }

    let mut dxf = String::new();
    // HEADER
    group(&mut dxf, 0, "SECTION");
    group(&mut dxf, 2, "HEADER");
    group(&mut dxf, 9, "$ACADVER");
    group(&mut dxf, 1, "AC1009");
    group(&mut dxf, 0, "ENDSEC");
    // TABLES: layer table with both Make2D layers.
    group(&mut dxf, 0, "SECTION");
    group(&mut dxf, 2, "TABLES");
    group(&mut dxf, 0, "TABLE");
    group(&mut dxf, 2, "LAYER");
    group(&mut dxf, 70, "2");
    for (name, color) in [("Make2D_Visible", "7"), ("Make2D_Hidden", "8")] {
        group(&mut dxf, 0, "LAYER");
        group(&mut dxf, 2, name);
        group(&mut dxf, 70, "0");
        group(&mut dxf, 62, color);
        group(&mut dxf, 6, "CONTINUOUS");
    }
    group(&mut dxf, 0, "ENDTAB");
    group(&mut dxf, 0, "ENDSEC");
    // BLOCKS: minimal model-space block.
    group(&mut dxf, 0, "SECTION");
    group(&mut dxf, 2, "BLOCKS");
    group(&mut dxf, 0, "BLOCK");
    group(&mut dxf, 8, "0");
    group(&mut dxf, 2, "*Model_Space");
    group(&mut dxf, 70, "0");
    group(&mut dxf, 10, "0");
    group(&mut dxf, 20, "0");
    group(&mut dxf, 30, "0");
    group(&mut dxf, 3, "*Model_Space");
    group(&mut dxf, 0, "ENDBLK");
    group(&mut dxf, 8, "0");
    group(&mut dxf, 0, "ENDSEC");
    // ENTITIES
    group(&mut dxf, 0, "SECTION");
    group(&mut dxf, 2, "ENTITIES");
    for segment in &result.segments {
        group(&mut dxf, 0, "LINE");
        group(
            &mut dxf,
            8,
            if segment.hidden {
                "Make2D_Hidden"
            } else {
                "Make2D_Visible"
            },
        );
        group(&mut dxf, 10, &fmt_num(segment.start[0]));
        group(&mut dxf, 20, &fmt_num(segment.start[1]));
        group(&mut dxf, 30, "0");
        group(&mut dxf, 11, &fmt_num(segment.end[0]));
        group(&mut dxf, 21, &fmt_num(segment.end[1]));
        group(&mut dxf, 31, "0");
    }
    group(&mut dxf, 0, "ENDSEC");
    group(&mut dxf, 0, "EOF");
    dxf
}

// ---------------------------------------------------------------------
// E. Paper-space layout model
// ---------------------------------------------------------------------

/// Standard paper sizes (see [`PaperSize::dimensions_mm`]).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum PaperSize {
    A4,
    A3,
    A1,
    ArchD,
    Custom(f64, f64),
}

impl PaperSize {
    /// `(width_mm, height_mm)`; when `landscape` is true the
    /// portrait dimensions of a standard size are swapped, and a
    /// `Custom(w, h)` size is likewise swapped.
    pub fn dimensions_mm(&self, landscape: bool) -> (f64, f64) {
        let (w, h) = match *self {
            PaperSize::A4 => (210.0, 297.0),
            PaperSize::A3 => (297.0, 420.0),
            PaperSize::A1 => (594.0, 841.0),
            PaperSize::ArchD => (609.6, 914.4), // 24" x 36"
            PaperSize::Custom(w, h) => (
                if w.is_finite() { w } else { 0.0 },
                if h.is_finite() { h } else { 0.0 },
            ),
        };
        if landscape {
            (h, w)
        } else {
            (w, h)
        }
    }
}

/// One paper-space detail viewport showing a named Make2D view.
/// `(x_mm, y_mm)` is the viewport's lower-left corner on the page
/// (paper coordinates grow up); `hidden_layers` lists mesh layer
/// names excluded from this detail's projection.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DetailViewport {
    pub id: String,
    pub name: String,
    pub x_mm: f64,
    pub y_mm: f64,
    pub width_mm: f64,
    pub height_mm: f64,
    pub view: Make2DView,
    pub scale: f64,
    pub locked: bool,
    pub hidden_layers: Vec<String>,
}

/// A paper-space page with a title block and detail viewports.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PageLayout {
    pub id: String,
    pub name: String,
    pub paper: PaperSize,
    pub landscape: bool,
    pub title_block: String,
    pub details: Vec<DetailViewport>,
}

fn sanitize_svg_id(raw: &str, fallback: &str) -> String {
    let cleaned: String = raw
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' {
                ch
            } else {
                '-'
            }
        })
        .collect();
    if cleaned.is_empty() {
        fallback.to_string()
    } else {
        cleaned
    }
}

/// Exports a page layout as an SVG sheet: the paper outline, its
/// name/title block, and every detail viewport (fitted, aspect
/// preserved, centred, and clipped to its rectangle) drawn from a
/// Make2D projection of the meshes/curves that are not on a layer
/// hidden by that detail.
pub fn export_layout_svg(
    layout: &PageLayout,
    meshes: &[TriMesh],
    curves: &[Curve],
) -> String {
    let (page_w, page_h) = layout.paper.dimensions_mm(layout.landscape);
    let mut svg = String::new();
    svg.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    svg.push_str(&format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{}mm\" height=\"{}mm\" viewBox=\"0 0 {} {}\">\n",
        fmt_num(page_w),
        fmt_num(page_h),
        fmt_num(page_w),
        fmt_num(page_h)
    ));
    svg.push_str(&format!(
        "<rect x=\"0\" y=\"0\" width=\"{}\" height=\"{}\" fill=\"white\" stroke=\"black\"/>\n",
        fmt_num(page_w),
        fmt_num(page_h)
    ));
    svg.push_str(&format!(
        "<text x=\"5\" y=\"10\" font-size=\"6\" fill=\"black\">{}</text>\n",
        escape_xml(&layout.name)
    ));

    for (index, detail) in layout.details.iter().enumerate() {
        // Paper Y grows up; SVG Y grows down.
        let rect_x = detail.x_mm;
        let rect_width = detail.width_mm.max(0.0);
        let rect_height = detail.height_mm.max(0.0);
        let rect_top = page_h - detail.y_mm - rect_height;
        let group_id = sanitize_svg_id(&detail.id, &format!("detail-{index}"));

        let visible_meshes: Vec<TriMesh> = meshes
            .iter()
            .filter(|mesh| !detail.hidden_layers.contains(&mesh.layer))
            .cloned()
            .collect();
        let projection = make_2d_projection(
            &visible_meshes,
            curves,
            detail.view,
            true,
        );

        svg.push_str(&format!(
            "<clipPath id=\"clip-{index}\"><rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\"/></clipPath>\n",
            fmt_num(rect_x),
            fmt_num(rect_top),
            fmt_num(rect_width),
            fmt_num(rect_height)
        ));
        svg.push_str(&format!("<g id=\"{group_id}\" clip-path=\"url(#clip-{index})\">\n"));
        svg.push_str(&format!(
            "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" fill=\"none\" stroke=\"black\" stroke-width=\"0.5\"/>\n",
            fmt_num(rect_x),
            fmt_num(rect_top),
            fmt_num(rect_width),
            fmt_num(rect_height)
        ));
        svg.push_str(&format!(
            "<text x=\"{}\" y=\"{}\" font-size=\"4\" fill=\"black\">{}</text>\n",
            fmt_num(rect_x + 2.0),
            fmt_num(rect_top + 5.0),
            escape_xml(&detail.name)
        ));

        let content_width = projection.bounds_max[0] - projection.bounds_min[0];
        let content_height = projection.bounds_max[1] - projection.bounds_min[1];
        let fit_scale = if content_width > 0.0 && content_height > 0.0 {
            (rect_width / content_width).min(rect_height / content_height)
        } else {
            1.0
        };
        let offset_x = (rect_width - content_width * fit_scale) * 0.5;
        let offset_y = (rect_height - content_height * fit_scale) * 0.5;
        let to_svg = |point: [f64; 2]| -> [f64; 2] {
            [
                rect_x + offset_x + (point[0] - projection.bounds_min[0]) * fit_scale,
                // Flip model Y so it grows up on the paper.
                rect_top + offset_y
                    + (projection.bounds_max[1] - point[1]) * fit_scale,
            ]
        };

        svg.push_str("<g class=\"Make2D-Visible\">\n");
        for segment in projection.segments.iter().filter(|s| !s.hidden) {
            let (a, b) = (to_svg(segment.start), to_svg(segment.end));
            svg.push_str(&format!(
                "<line x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\" stroke=\"black\"/>\n",
                fmt_num(a[0]),
                fmt_num(a[1]),
                fmt_num(b[0]),
                fmt_num(b[1])
            ));
        }
        svg.push_str("</g>\n");
        svg.push_str("<g class=\"Make2D-Hidden\" stroke-dasharray=\"4 3\">\n");
        for segment in projection.segments.iter().filter(|s| s.hidden) {
            let (a, b) = (to_svg(segment.start), to_svg(segment.end));
            svg.push_str(&format!(
                "<line x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\" stroke=\"black\" stroke-dasharray=\"4 3\"/>\n",
                fmt_num(a[0]),
                fmt_num(a[1]),
                fmt_num(b[0]),
                fmt_num(b[1])
            ));
        }
        svg.push_str("</g>\n");
        svg.push_str("</g>\n");
    }

    svg.push_str(&format!(
        "<text x=\"5\" y=\"{}\" font-size=\"4\" fill=\"black\">{}</text>\n",
        fmt_num((page_h - 5.0).max(0.0)),
        escape_xml(&layout.title_block)
    ));
    svg.push_str("</svg>\n");
    svg
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::solid::{make_box, make_sphere};

    fn approx(a: f64, b: f64) {
        assert!((a - b).abs() < 1e-6, "expected {a} ~= {b}");
    }

    fn vec_approx(actual: Vec3, expected: Vec3) {
        approx(actual.x, expected.x);
        approx(actual.y, expected.y);
        approx(actual.z, expected.z);
    }

    fn square_region(pattern: HatchPattern) -> HatchRegion {
        HatchRegion {
            outer: vec![
                [0.0, 0.0],
                [10.0, 0.0],
                [10.0, 10.0],
                [0.0, 10.0],
            ],
            holes: Vec::new(),
            pattern,
            base_point: [0.0, 0.0],
            scale: 1.0,
        }
    }

    fn release_box() -> TriMesh {
        make_box(2.0, 3.0, 4.0, Vec3::zero())
    }

    #[test]
    fn linear_dimension_measurement_display_and_override() {
        let dim = LinearDimension::aligned(
            Vec3::zero(),
            Vec3::new(3.0, 4.0, 0.0),
            Vec3::new(0.0, 5.0, 0.0),
            Plane::xy(),
        );
        approx(dim.measurement(), 5.0);
        assert_eq!(dim.display_text(), "5.00");
        assert!(!dim.id.is_empty());
        assert!(dim.arrow_size > 0.0);

        let overridden = LinearDimension {
            text_override: Some("DIM X".to_string()),
            ..dim
        };
        assert_eq!(overridden.display_text(), "DIM X");
        approx(overridden.measurement(), 5.0);
    }

    #[test]
    fn linear_dimension_geometry_segments() {
        let dim = LinearDimension::aligned(
            Vec3::zero(),
            Vec3::new(4.0, 0.0, 0.0),
            Vec3::new(2.0, 3.0, 0.0),
            Plane::xy(),
        );
        let segments = dim.geometry_segments();
        // 2 extension lines + dimension line + 2x2 arrowhead wings.
        assert_eq!(segments.len(), 7);
        // Dimension line runs (0,3,0) -> (4,3,0).
        vec_approx(segments[2].0, Vec3::new(0.0, 3.0, 0.0));
        vec_approx(segments[2].1, Vec3::new(4.0, 3.0, 0.0));
        // Extension lines reach from the measured points to it.
        vec_approx(segments[0].0, Vec3::zero());
        vec_approx(segments[0].1, Vec3::new(0.0, 3.0, 0.0));
        vec_approx(segments[1].0, Vec3::new(4.0, 0.0, 0.0));
        vec_approx(segments[1].1, Vec3::new(4.0, 3.0, 0.0));
        // Arrowhead tips sit on the dimension line ends.
        assert!(segments[3].0.distance(Vec3::new(0.0, 3.0, 0.0)) < 1e-9);
        assert!(segments[5].0.distance(Vec3::new(4.0, 3.0, 0.0)) < 1e-9);
    }

    #[test]
    fn angular_dimension_angle_arc_and_text() {
        let dim = AngularDimension {
            id: "ang1".to_string(),
            vertex: Vec3::zero(),
            ray_a: Vec3::new(1.0, 0.0, 0.0),
            ray_b: Vec3::new(0.0, 1.0, 0.0),
            arc_radius: 2.0,
            text_override: None,
        };
        approx(dim.angle_deg(), 90.0);
        assert!(dim.display_text().contains("90"));
        let arc = dim.arc_points(4);
        assert_eq!(arc.len(), 5);
        vec_approx(arc[0], Vec3::new(2.0, 0.0, 0.0));
        vec_approx(arc[4], Vec3::new(0.0, 2.0, 0.0));
        for point in &arc {
            approx(point.length(), 2.0);
        }
        vec_approx(arc[2], Vec3::new(2.0 * 0.5f64.sqrt(), 2.0 * 0.5f64.sqrt(), 0.0));

        let straight = AngularDimension {
            ray_b: Vec3::new(-1.0, 0.0, 0.0),
            ..dim.clone()
        };
        approx(straight.angle_deg(), 180.0);
        for point in straight.arc_points(8) {
            assert!(point.x.is_finite() && point.y.is_finite() && point.z.is_finite());
            approx(point.length(), 2.0);
        }

        let overridden = AngularDimension {
            text_override: Some("90° TYP".to_string()),
            ..dim
        };
        assert_eq!(overridden.display_text(), "90° TYP");
    }

    #[test]
    fn radial_dimension_radius_and_diameter() {
        let radius_dim = RadialDimension {
            id: "r1".to_string(),
            center: Vec3::zero(),
            rim_point: Vec3::new(3.0, 0.0, 0.0),
            is_diameter: false,
            text_override: None,
        };
        approx(radius_dim.value(), 3.0);
        assert_eq!(radius_dim.display_text(), "R3.00");
        let segments = radius_dim.geometry_segments();
        assert!(segments.len() >= 3);
        // Leader extends past the rim point.
        assert!(segments[0].1.x > 3.0);
        vec_approx(segments[0].0, Vec3::zero());

        let diameter_dim = RadialDimension {
            is_diameter: true,
            ..radius_dim.clone()
        };
        approx(diameter_dim.value(), 6.0);
        assert!(diameter_dim.display_text().contains("6.00"));
        // Diameter line spans rim to rim through the centre.
        let diameter_segments = diameter_dim.geometry_segments();
        vec_approx(diameter_segments[0].0, Vec3::new(-3.0, 0.0, 0.0));
        assert!(diameter_segments[0].1.x > 3.0);
        assert_eq!(diameter_segments.len(), 5);
    }

    #[test]
    fn ordinate_dimension_measures_x_or_y() {
        let base = OrdinateDimension {
            id: "ord1".to_string(),
            origin: Vec3::new(1.0, 1.0, 0.0),
            feature_pt: Vec3::new(4.0, 3.0, 0.0),
            leader_end: Vec3::new(6.0, 3.0, 0.0),
            measure_x: true,
        };
        approx(base.value(), 3.0);
        assert_eq!(base.display_text(), "3.00");
        let y_dim = OrdinateDimension {
            measure_x: false,
            ..base.clone()
        };
        approx(y_dim.value(), 2.0);
        assert_eq!(y_dim.geometry_segments().len(), 2);
    }

    #[test]
    fn leader_text_and_centermark_annotations() {
        let leader = LeaderAnnotation {
            id: "lead1".to_string(),
            points: vec![
                Vec3::zero(),
                Vec3::new(1.0, 0.0, 0.0),
                Vec3::new(2.0, 1.0, 0.0),
            ],
            text: "Note 1".to_string(),
            arrow_size: 0.5,
        };
        let segments = leader.segments();
        assert_eq!(segments.len(), 4); // 2 polyline + 2 arrowhead wings
        let tip = Vec3::new(2.0, 1.0, 0.0);
        assert!(segments[2].0.distance(tip) < 1e-9);
        assert!(segments[3].0.distance(tip) < 1e-9);

        let text = TextAnnotation {
            id: "txt1".to_string(),
            origin: Vec3::new(1.0, 2.0, 3.0),
            plane: Plane::xy(),
            text: "Hello".to_string(),
            height: 2.5,
            font: "Arial".to_string(),
        };
        assert_eq!(text.text, "Hello");
        approx(text.height, 2.5);
        assert_eq!(text.font, "Arial");

        let dot = TextDot {
            id: "dot1".to_string(),
            point: Vec3::new(1.0, 2.0, 3.0),
            label: "P1".to_string(),
        };
        vec_approx(dot.point, Vec3::new(1.0, 2.0, 3.0));
        assert_eq!(dot.label, "P1");

        let mark = Centermark {
            id: "cm1".to_string(),
            center: Vec3::new(1.0, 2.0, 3.0),
            radius: 2.0,
        };
        let cross = mark.segments();
        assert_eq!(cross.len(), 2);
        vec_approx(cross[0].0, Vec3::new(-1.0, 2.0, 3.0));
        vec_approx(cross[0].1, Vec3::new(3.0, 2.0, 3.0));
        vec_approx(cross[1].0, Vec3::new(1.0, 0.0, 3.0));
        vec_approx(cross[1].1, Vec3::new(1.0, 4.0, 3.0));
    }

    #[test]
    fn revcloud_scalloped_sampling() {
        let cloud = RevCloud {
            id: "rc1".to_string(),
            points: vec![
                Vec3::new(0.0, 0.0, 0.0),
                Vec3::new(2.0, 0.0, 0.0),
                Vec3::new(2.0, 2.0, 0.0),
                Vec3::new(0.0, 2.0, 0.0),
            ],
            arc_chord: 1.0,
        };
        let sampled = cloud.sample_points(4);
        assert!(sampled.len() > cloud.points.len());
        vec_approx(sampled[0], Vec3::new(0.0, 0.0, 0.0));
        // Closed cloud returns to its first point.
        vec_approx(*sampled.last().unwrap(), Vec3::new(0.0, 0.0, 0.0));
        // The bottom edge bulges outward (below y = 0).
        assert!(sampled.iter().any(|p| p.y < -0.1 && p.x > 0.0 && p.x < 2.0));
        // Every sampled point stays in the cloud plane.
        for point in &sampled {
            approx(point.z, 0.0);
        }

        // Open polyline clouds do not close the loop.
        let open = RevCloud {
            points: vec![Vec3::zero(), Vec3::new(2.0, 0.0, 0.0)],
            ..cloud.clone()
        };
        let open_sampled = open.sample_points(3);
        vec_approx(*open_sampled.last().unwrap(), Vec3::new(2.0, 0.0, 0.0));

        // Degenerate input is returned unchanged.
        let single = RevCloud {
            points: vec![Vec3::new(1.0, 1.0, 1.0)],
            ..cloud
        };
        assert_eq!(single.sample_points(4), vec![Vec3::new(1.0, 1.0, 1.0)]);
    }

    #[test]
    fn hatch_parallel_scanline_lines() {
        let region = square_region(HatchPattern::Parallel {
            spacing: 2.0,
            angle_deg: 0.0,
        });
        let lines = generate_hatch_lines(&region);
        // Scanlines y = 0, 2, 4, 6, 8 (y = 10 has no interior span).
        assert_eq!(lines.len(), 5);
        for (a, b) in &lines {
            approx(a[1], b[1]);
            approx(a[0], 0.0);
            approx(b[0], 10.0);
        }
        let ys: Vec<f64> = lines.iter().map(|l| l.0[1]).collect();
        assert_eq!(ys, vec![0.0, 2.0, 4.0, 6.0, 8.0]);
    }

    #[test]
    fn hatch_holes_are_clipped_even_odd() {
        let mut region = square_region(HatchPattern::Parallel {
            spacing: 1.0,
            angle_deg: 0.0,
        });
        region.holes = vec![vec![
            [4.0, 4.0],
            [6.0, 4.0],
            [6.0, 6.0],
            [4.0, 6.0],
        ]];
        let lines = generate_hatch_lines(&region);
        // Lines crossing the hole height are split around it.
        let through_hole: Vec<_> = lines.iter().filter(|l| (l.0[1] - 5.0).abs() < 1e-9).collect();
        assert_eq!(through_hole.len(), 2);
        for (a, b) in &lines {
            // No segment may span across the hole interior.
            let crosses_hole = a[1] > 4.0
                && a[1] < 6.0
                && a[0] < 6.0 - 1e-9
                && b[0] > 4.0 + 1e-9;
            assert!(!crosses_hole, "segment {a:?}-{b:?} crosses hole");
        }
    }

    #[test]
    fn hatch_rotation_cross_and_grid() {
        // 90-degree parallel lines are vertical.
        let vertical = square_region(HatchPattern::Parallel {
            spacing: 2.0,
            angle_deg: 90.0,
        });
        let lines = generate_hatch_lines(&vertical);
        assert_eq!(lines.len(), 5);
        for (a, b) in &lines {
            approx(a[0], b[0]);
            approx(a[1], 0.0);
            approx(b[1], 10.0);
        }

        // Cross = two perpendicular families.
        let cross = square_region(HatchPattern::Cross {
            spacing: 5.0,
            angle_deg: 0.0,
        });
        assert_eq!(generate_hatch_lines(&cross).len(), 4);

        // Grid = horizontal + vertical families.
        let grid = square_region(HatchPattern::Grid { spacing: 5.0 });
        assert_eq!(generate_hatch_lines(&grid).len(), 4);

        // 45-degree lines run diagonally and stay inside the square.
        let diagonal = square_region(HatchPattern::Parallel {
            spacing: 2.0,
            angle_deg: 45.0,
        });
        let lines = generate_hatch_lines(&diagonal);
        assert!(!lines.is_empty());
        let direction = Vec3::new(
            std::f64::consts::FRAC_1_SQRT_2,
            std::f64::consts::FRAC_1_SQRT_2,
            0.0,
        );
        for (a, b) in &lines {
            let seg = Vec3::new(b[0] - a[0], b[1] - a[1], 0.0).normalize();
            approx(seg.dot(direction).abs(), 1.0);
            for point in [a, b] {
                assert!(point[0] >= -1e-6 && point[0] <= 10.0 + 1e-6);
                assert!(point[1] >= -1e-6 && point[1] <= 10.0 + 1e-6);
            }
        }
    }

    #[test]
    fn hatch_scale_and_base_point_shift_pattern() {
        let unit = square_region(HatchPattern::Parallel {
            spacing: 1.0,
            angle_deg: 0.0,
        });
        assert_eq!(generate_hatch_lines(&unit).len(), 10);

        let mut doubled = unit.clone();
        doubled.scale = 2.0;
        assert_eq!(generate_hatch_lines(&doubled).len(), 5);

        // A base point offset by half a spacing shifts the family.
        let mut shifted = square_region(HatchPattern::Parallel {
            spacing: 2.0,
            angle_deg: 0.0,
        });
        shifted.base_point = [0.0, 1.0];
        let lines = generate_hatch_lines(&shifted);
        let ys: Vec<f64> = lines.iter().map(|l| l.0[1]).collect();
        assert_eq!(ys, vec![1.0, 3.0, 5.0, 7.0, 9.0]);
    }

    #[test]
    fn hatch_solid_and_ansi_patterns() {
        let mut solid = square_region(HatchPattern::Solid);
        solid.holes = vec![vec![
            [4.0, 4.0],
            [6.0, 4.0],
            [6.0, 6.0],
            [4.0, 6.0],
        ]];
        let boundary = generate_hatch_lines(&solid);
        assert_eq!(boundary.len(), 8); // outer ring + hole ring

        let ansi31 = square_region(HatchPattern::Ansi31).clone();
        let lines31 = generate_hatch_lines(&ansi31);
        assert!(!lines31.is_empty());
        let d31 = Vec3::new(
            std::f64::consts::FRAC_1_SQRT_2,
            std::f64::consts::FRAC_1_SQRT_2,
            0.0,
        );
        for (a, b) in &lines31 {
            let seg = Vec3::new(b[0] - a[0], b[1] - a[1], 0.0).normalize();
            approx(seg.dot(d31).abs(), 1.0);
        }

        let ansi37 = square_region(HatchPattern::Ansi37);
        let lines37 = generate_hatch_lines(&ansi37);
        assert!(!lines37.is_empty());
        let d37 = Vec3::new(
            -std::f64::consts::FRAC_1_SQRT_2,
            std::f64::consts::FRAC_1_SQRT_2,
            0.0,
        );
        for (a, b) in &lines37 {
            let seg = Vec3::new(b[0] - a[0], b[1] - a[1], 0.0).normalize();
            approx(seg.dot(d37).abs(), 1.0);
        }
    }

    #[test]
    fn hatch_degenerate_region_is_empty() {
        let region = HatchRegion {
            outer: vec![[0.0, 0.0], [1.0, 0.0]],
            holes: Vec::new(),
            pattern: HatchPattern::Parallel {
                spacing: 1.0,
                angle_deg: 0.0,
            },
            base_point: [0.0, 0.0],
            scale: 1.0,
        };
        assert!(generate_hatch_lines(&region).is_empty());
    }

    #[test]
    fn section_of_box_is_four_edge_loop_with_exact_perimeter() {
        let meshes = vec![release_box()];
        let sections = section_meshes(&meshes, &Plane::xy());
        assert_eq!(sections.len(), 1);
        let curve = &sections[0];
        assert!(curve.closed);
        // Collinear diagonal crossings are simplified away.
        assert_eq!(curve.points.len(), 4);
        // 2 (x) by 3 (y) rectangle at z = 0: perimeter 10.
        approx(curve.length(), 10.0);
        for point in &curve.points {
            approx(point.z, 0.0);
            assert!(point.x.abs() <= 1.0 + 1e-9);
            assert!(point.y.abs() <= 1.5 + 1e-9);
        }
        let xs: Vec<f64> = curve.points.iter().map(|p| p.x).collect();
        assert!(xs.iter().any(|x| (*x - 1.0).abs() < 1e-9));
        assert!(xs.iter().any(|x| (*x + 1.0).abs() < 1e-9));
    }

    #[test]
    fn section_miss_and_open_section() {
        let meshes = vec![release_box()];
        let far = Plane::from_origin_normal(Vec3::new(0.0, 0.0, 100.0), Vec3::unit_z());
        assert!(section_meshes(&meshes, &far).is_empty());

        // A plane past one face cuts an open single rectangle on a
        // half box? Cutting x=0.5 through the box still closes.
        let offset = Plane::from_origin_normal(Vec3::new(0.5, 0.0, 0.0), Vec3::unit_x());
        let sections = section_meshes(&meshes, &offset);
        assert_eq!(sections.len(), 1);
        assert!(sections[0].closed);
        approx(sections[0].length(), 2.0 * (3.0 + 4.0));
    }

    #[test]
    fn contour_meshes_span_bounding_box() {
        let meshes = vec![release_box()];
        // Box spans z in [-2, 2]; interior integer levels -1, 0, 1.
        let contours = contour_meshes(&meshes, Vec3::zero(), Vec3::unit_z(), 1.0);
        assert_eq!(contours.len(), 3);
        for curve in &contours {
            assert!(curve.closed);
            approx(curve.length(), 10.0);
        }
        let zs: Vec<f64> = contours.iter().map(|c| c.points[0].z).collect();
        assert!(zs.iter().any(|z| (*z + 1.0).abs() < 1e-6));
        assert!(zs.iter().any(|z| z.abs() < 1e-6));
        assert!(zs.iter().any(|z| (*z - 1.0).abs() < 1e-6));

        // Coarser spacing yields fewer contours; bad spacing none.
        assert_eq!(
            contour_meshes(&meshes, Vec3::zero(), Vec3::unit_z(), 2.0).len(),
            1
        );
        assert!(contour_meshes(&meshes, Vec3::zero(), Vec3::unit_z(), 0.0).is_empty());
        assert!(contour_meshes(&[], Vec3::zero(), Vec3::unit_z(), 1.0).is_empty());
    }

    #[test]
    fn silhouette_edges_box_and_sphere() {
        let meshes = vec![release_box()];
        // All 12 box edges are 90-degree creases.
        let edges = silhouette_edges(&meshes, Vec3::new(0.0, -1.0, 0.0));
        assert_eq!(edges.len(), 12);
        for (a, b) in &edges {
            assert!(a.distance(*b) > 0.0);
        }
        // Flipping the view direction keeps the silhouette set.
        let flipped = silhouette_edges(&meshes, Vec3::new(0.0, 1.0, 0.0));
        assert_eq!(flipped.len(), 12);

        let sphere = vec![make_sphere(1.0, 16, 8, Vec3::zero())];
        let sphere_edges = silhouette_edges(&sphere, Vec3::unit_z());
        assert!(!sphere_edges.is_empty());
        for (a, b) in &sphere_edges {
            assert!(a.length() <= 1.0 + 1e-4);
            assert!(b.length() <= 1.0 + 1e-4);
        }
    }

    #[test]
    fn make2d_box_classifies_visible_and_hidden() {
        let meshes = vec![release_box()];
        let with_hidden =
            make_2d_projection(&meshes, &[], Make2DView::Top, true);
        assert!(!with_hidden.segments.is_empty());
        assert!(with_hidden.segments.iter().any(|s| !s.hidden));
        assert!(with_hidden.segments.iter().any(|s| s.hidden));
        // Top view of a 2 x 3 box: bounds x in [-1, 1], y in [-1.5, 1.5].
        approx(with_hidden.bounds_min[0], -1.0);
        approx(with_hidden.bounds_max[0], 1.0);
        approx(with_hidden.bounds_min[1], -1.5);
        approx(with_hidden.bounds_max[1], 1.5);
        for segment in &with_hidden.segments {
            assert_eq!(segment.view_name, "Top");
            assert_eq!(
                segment.layer,
                if segment.hidden {
                    "Make2D_Hidden"
                } else {
                    "Make2D_Visible"
                }
            );
            let dx = segment.end[0] - segment.start[0];
            let dy = segment.end[1] - segment.start[1];
            assert!(dx * dx + dy * dy > 0.0);
        }

        let visible_only =
            make_2d_projection(&meshes, &[], Make2DView::Top, false);
        assert!(!visible_only.segments.is_empty());
        assert!(visible_only.segments.iter().all(|s| !s.hidden));
        assert!(visible_only.segments.len() < with_hidden.segments.len());
    }

    #[test]
    fn make2d_stacked_boxes_occlude_back_box() {
        // Front view looks along +Y; the box at y = -2 is in front.
        let front = make_box(2.0, 2.0, 2.0, Vec3::new(0.0, -2.0, 0.0));
        let back = make_box(2.0, 2.0, 2.0, Vec3::new(0.0, 2.0, 0.0));
        let result = make_2d_projection(
            &[front, back],
            &[],
            Make2DView::Front,
            true,
        );
        assert!(result.segments.iter().any(|s| !s.hidden));
        assert!(result.segments.iter().any(|s| s.hidden));
        assert_eq!(result.segments[0].view_name, "Front");
        approx(result.bounds_min[0], -1.0);
        approx(result.bounds_max[0], 1.0);
        approx(result.bounds_min[1], -1.0);
        approx(result.bounds_max[1], 1.0);
    }

    #[test]
    fn make2d_curve_behind_box_is_hidden() {
        let meshes = vec![make_box(2.0, 2.0, 2.0, Vec3::zero())];
        // Curve runs along X behind the box (y = 2) in Front view.
        let curves = vec![Curve::line(
            Vec3::new(-3.0, 2.0, 0.0),
            Vec3::new(3.0, 2.0, 0.0),
        )];
        let result = make_2d_projection(&meshes, &curves, Make2DView::Front, true);
        let curve_hidden: Vec<_> = result
            .segments
            .iter()
            .filter(|s| {
                s.hidden
                    && s.start[1].abs() < 1e-9
                    && s.end[1].abs() < 1e-9
                    && s.start[0].abs() < 1.0
                    && s.end[0].abs() < 1.0
            })
            .collect();
        assert!(!curve_hidden.is_empty(), "curve behind box should be hidden");
        // The parts of the curve outside the box silhouette are visible.
        let curve_visible: Vec<_> = result
            .segments
            .iter()
            .filter(|s| {
                !s.hidden
                    && s.start[1].abs() < 1e-9
                    && (s.start[0].abs() > 1.0 || s.end[0].abs() > 1.0)
            })
            .collect();
        assert!(!curve_visible.is_empty());
    }

    #[test]
    fn make2d_single_views_name_segments() {
        let meshes = vec![release_box()];
        for (view, name) in [
            (Make2DView::Top, "Top"),
            (Make2DView::Front, "Front"),
            (Make2DView::Right, "Right"),
            (Make2DView::Perspective, "Perspective"),
        ] {
            let result = make_2d_projection(&meshes, &[], view, true);
            assert!(!result.segments.is_empty(), "view {name} empty");
            assert!(result.segments.iter().all(|s| s.view_name == name));
            assert!(result.bounds_max[0] > result.bounds_min[0]);
            assert!(result.bounds_max[1] > result.bounds_min[1]);
        }
    }

    #[test]
    fn make2d_four_view_layout_is_non_overlapping_grid() {
        let meshes = vec![release_box()];
        let result = make_2d_projection(&meshes, &[], Make2DView::FourView, true);
        assert!(!result.segments.is_empty());

        let mut bounds_by_view: Vec<(&str, [f64; 2], [f64; 2])> = Vec::new();
        for name in ["Top", "Front", "Right", "Perspective"] {
            let segs: Vec<_> = result
                .segments
                .iter()
                .filter(|s| s.view_name == name)
                .collect();
            assert!(!segs.is_empty(), "missing view {name}");
            let mut min = [f64::INFINITY, f64::INFINITY];
            let mut max = [f64::NEG_INFINITY, f64::NEG_INFINITY];
            for seg in &segs {
                for point in [seg.start, seg.end] {
                    min[0] = min[0].min(point[0]);
                    min[1] = min[1].min(point[1]);
                    max[0] = max[0].max(point[0]);
                    max[1] = max[1].max(point[1]);
                }
            }
            bounds_by_view.push((name, min, max));
        }
        // No two view rectangles overlap.
        for i in 0..bounds_by_view.len() {
            for j in (i + 1)..bounds_by_view.len() {
                let (_, amin, amax) = bounds_by_view[i];
                let (_, bmin, bmax) = bounds_by_view[j];
                let x_overlap = amin[0] < bmax[0] - 1e-9 && bmin[0] < amax[0] - 1e-9;
                let y_overlap = amin[1] < bmax[1] - 1e-9 && bmin[1] < amax[1] - 1e-9;
                assert!(
                    !(x_overlap && y_overlap),
                    "views {} and {} overlap",
                    bounds_by_view[i].0, bounds_by_view[j].0
                );
            }
        }
        // The combined bounds contain every view on the sheet.
        approx(result.bounds_min[0], 0.0);
        approx(result.bounds_min[1], 0.0);
        assert!(result.bounds_max[0] > 0.0);
        assert!(result.bounds_max[1] > 0.0);
    }

    #[test]
    fn make2d_empty_input_has_zero_bounds() {
        let result = make_2d_projection(&[], &[], Make2DView::Top, true);
        assert!(result.segments.is_empty());
        assert_eq!(result.bounds_min, [0.0, 0.0]);
        assert_eq!(result.bounds_max, [0.0, 0.0]);

        let four = make_2d_projection(&[], &[], Make2DView::FourView, true);
        assert!(four.segments.is_empty());
        assert_eq!(four.bounds_min, [0.0, 0.0]);
        assert_eq!(four.bounds_max, [0.0, 0.0]);
    }

    #[test]
    fn make2d_svg_export_is_valid_and_classified() {
        let meshes = vec![release_box()];
        let result = make_2d_projection(&meshes, &[], Make2DView::Top, true);
        let svg = export_make2d_svg(&result, 297.0, 210.0);
        assert!(svg.starts_with("<?xml"));
        assert!(svg.contains("<svg xmlns=\"http://www.w3.org/2000/svg\""));
        assert!(svg.contains("width=\"297mm\""));
        assert!(svg.contains("height=\"210mm\""));
        assert!(svg.contains("viewBox=\"-1 -1.5 2 3\""), "svg: {svg}");
        assert!(svg.contains("<g id=\"Make2D-Visible\">"));
        assert!(svg.contains("<g id=\"Make2D-Hidden\" stroke-dasharray=\"4 3\">"));
        assert_eq!(svg.matches("<line").count(), result.segments.len());
        assert!(svg.trim_end().ends_with("</svg>"));
        // Visible group precedes the hidden group.
        let visible_at = svg.find("Make2D-Visible").unwrap();
        let hidden_at = svg.find("Make2D-Hidden").unwrap();
        assert!(visible_at < hidden_at);
    }

    #[test]
    fn make2d_dxf_export_is_r12_with_layers() {
        let meshes = vec![release_box()];
        let result = make_2d_projection(&meshes, &[], Make2DView::Front, true);
        let dxf = export_make2d_dxf(&result);
        assert!(dxf.contains("SECTION"));
        assert!(dxf.contains("HEADER"));
        assert!(dxf.contains("$ACADVER"));
        assert!(dxf.contains("AC1009"));
        assert!(dxf.contains("TABLES"));
        assert!(dxf.contains("Make2D_Visible"));
        assert!(dxf.contains("Make2D_Hidden"));
        assert!(dxf.contains("ENTITIES"));
        assert_eq!(dxf.matches("\nLINE\n").count(), result.segments.len());
        assert!(dxf.trim_end().ends_with("EOF"));
        // ASCII only.
        assert!(dxf.is_ascii());
    }

    #[test]
    fn make2d_empty_exports_remain_valid() {
        let empty = make_2d_projection(&[], &[], Make2DView::Top, true);
        let svg = export_make2d_svg(&empty, 0.0, 0.0);
        assert!(svg.contains("<g id=\"Make2D-Visible\">"));
        assert!(svg.contains("<g id=\"Make2D-Hidden\" stroke-dasharray=\"4 3\">"));
        assert_eq!(svg.matches("<line").count(), 0);

        let dxf = export_make2d_dxf(&empty);
        assert!(dxf.contains("Make2D_Visible"));
        assert!(dxf.contains("Make2D_Hidden"));
        assert_eq!(dxf.matches("\nLINE\n").count(), 0);
        assert!(dxf.trim_end().ends_with("EOF"));
    }

    #[test]
    fn make2d_spatial_grid_tower_200_boxes_fast_and_matches_linear_scan() {
        // 200 boxes (10 x 10 footprint, 2 storeys) = 200 * 12 = 2,400
        // triangles. In Front view (looking along +Y) the boxes nearer
        // y = -6 occlude identical boxes behind them, so the result
        // must contain both visible and hidden segments.
        let mut meshes = Vec::new();
        for i in 0..200usize {
            let col = (i % 10) as f64;
            let row = ((i / 10) % 10) as f64;
            let storey = (i / 100) as f64;
            meshes.push(make_box(
                2.0,
                2.0,
                2.0,
                Vec3::new(col * 3.0 - 13.5, row * 3.0 - 13.5, storey * 3.0),
            ));
        }
        let triangles: usize = meshes.iter().map(|m| m.triangle_count()).sum();
        assert_eq!(triangles, 2400);

        let started = std::time::Instant::now();
        let front = make_2d_projection(&meshes, &[], Make2DView::Front, true);
        let elapsed = started.elapsed();
        assert!(
            elapsed < std::time::Duration::from_secs(5),
            "grid Make2D on 200 boxes took {elapsed:?}"
        );
        assert!(!front.segments.is_empty());
        assert!(front.segments.iter().any(|s| !s.hidden));
        assert!(front.segments.iter().any(|s| s.hidden));
        assert!(front.bounds_max[0] > front.bounds_min[0]);
        assert!(front.bounds_max[1] > front.bounds_min[1]);
        for segment in &front.segments {
            assert!(segment.start.iter().all(|v| v.is_finite()));
            assert!(segment.end.iter().all(|v| v.is_finite()));
        }

        let top = make_2d_projection(&meshes, &[], Make2DView::Top, true);
        assert!(!top.segments.is_empty());
        assert!(top.segments.iter().any(|s| !s.hidden));
        assert!(top.segments.iter().any(|s| s.hidden));

        // The grid must agree exactly with a brute-force linear
        // barycentric scan over every projected triangle.
        let frame = view_frame(Make2DView::Front);
        let projected: Vec<ProjectedTriangle> = mesh_triangles(&meshes)
            .iter()
            .map(|triangle| {
                let mut points = [[0.0; 2]; 3];
                let mut depths = [0.0; 3];
                for (i, vertex) in triangle.iter().enumerate() {
                    let (p2d, depth) = project_point(*vertex, &frame);
                    points[i] = p2d;
                    depths[i] = depth;
                }
                ProjectedTriangle { points, depths }
            })
            .collect();
        let grid = ProjectedTriangleGrid::new(projected);
        let linear = |point2d: [f64; 2], depth: f64, epsilon: f64| -> bool {
            grid.triangles
                .iter()
                .any(|t| projected_triangle_occludes(t, point2d, depth, epsilon))
        };
        for depth in [-20.0, -13.5, 0.0, 13.5, 20.0] {
            for ix in 0..21 {
                for iy in 0..21 {
                    let point = [
                        -16.0 + ix as f64 * 1.6,
                        -4.0 + iy as f64 * 0.4,
                    ];
                    assert_eq!(
                        grid.is_occluded(point, depth, 1e-6),
                        linear(point, depth, 1e-6),
                        "grid/linear mismatch at {point:?} depth {depth}"
                    );
                }
            }
        }
    }

    #[test]
    fn paper_size_dimensions() {
        assert_eq!(PaperSize::A4.dimensions_mm(false), (210.0, 297.0));
        assert_eq!(PaperSize::A4.dimensions_mm(true), (297.0, 210.0));
        assert_eq!(PaperSize::A3.dimensions_mm(false), (297.0, 420.0));
        assert_eq!(PaperSize::A3.dimensions_mm(true), (420.0, 297.0));
        assert_eq!(PaperSize::A1.dimensions_mm(false), (594.0, 841.0));
        assert_eq!(PaperSize::A1.dimensions_mm(true), (841.0, 594.0));
        assert_eq!(PaperSize::ArchD.dimensions_mm(false), (609.6, 914.4));
        assert_eq!(PaperSize::ArchD.dimensions_mm(true), (914.4, 609.6));
        assert_eq!(PaperSize::Custom(100.0, 200.0).dimensions_mm(false), (100.0, 200.0));
        assert_eq!(PaperSize::Custom(100.0, 200.0).dimensions_mm(true), (200.0, 100.0));
    }

    #[test]
    fn layout_svg_export_draws_page_and_details() {
        let mut hidden_box = make_box(2.0, 2.0, 2.0, Vec3::new(5.0, 0.0, 0.0));
        hidden_box.layer = "HiddenLayer".to_string();
        let meshes = vec![release_box(), hidden_box];
        let layout = PageLayout {
            id: "page1".to_string(),
            name: "Assembly <Sheet>".to_string(),
            paper: PaperSize::A4,
            landscape: false,
            title_block: "Title & Block".to_string(),
            details: vec![DetailViewport {
                id: "detail-front".to_string(),
                name: "Front View".to_string(),
                x_mm: 10.0,
                y_mm: 20.0,
                width_mm: 100.0,
                height_mm: 80.0,
                view: Make2DView::Front,
                scale: 1.0,
                locked: true,
                hidden_layers: vec!["HiddenLayer".to_string()],
            }],
        };
        let svg = export_layout_svg(&layout, &meshes, &[]);
        assert!(svg.starts_with("<?xml"));
        assert!(svg.contains("width=\"210mm\""));
        assert!(svg.contains("height=\"297mm\""));
        assert!(svg.contains("viewBox=\"0 0 210 297\""));
        // Page outline rect and detail viewport rect (Y flipped:
        // 297 - 20 - 80 = 197).
        assert!(svg.contains("<rect x=\"0\" y=\"0\" width=\"210\" height=\"297\""));
        assert!(svg.contains("id=\"detail-front\""));
        assert!(svg.contains("x=\"10\" y=\"197\" width=\"100\" height=\"80\""));
        // Names/title are XML-escaped, never raw markup.
        assert!(svg.contains("Assembly &lt;Sheet&gt;"));
        assert!(svg.contains("Title &amp; Block"));
        assert!(!svg.contains("Assembly <Sheet>"));
        assert!(svg.contains("Front View"));
        assert!(svg.contains("<line"));
        assert!(svg.trim_end().ends_with("</svg>"));
    }

    #[test]
    fn layout_hidden_layers_exclude_meshes() {
        let mut only = release_box();
        only.layer = "Secret".to_string();
        let layout = PageLayout {
            id: "p".to_string(),
            name: "Sheet".to_string(),
            paper: PaperSize::A3,
            landscape: true,
            title_block: String::new(),
            details: vec![DetailViewport {
                id: "d1".to_string(),
                name: "Top".to_string(),
                x_mm: 0.0,
                y_mm: 0.0,
                width_mm: 100.0,
                height_mm: 100.0,
                view: Make2DView::Top,
                scale: 1.0,
                locked: false,
                hidden_layers: vec!["Secret".to_string()],
            }],
        };
        let svg = export_layout_svg(&layout, &[only.clone()], &[]);
        assert!(!svg.contains("<line"), "hidden-layer mesh must not draw");
        // Same layout with the layer visible draws lines again.
        let shown = export_layout_svg(&layout, &[release_box()], &[]);
        assert!(shown.contains("<line"));
        assert!(shown.contains("width=\"420mm\""));
        assert!(shown.contains("height=\"297mm\""));
    }
}
