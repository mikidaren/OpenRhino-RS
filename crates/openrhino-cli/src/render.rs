//! Native headless multi-view software renderer (pure Rust, zero deps).
//!
//! `openrhino render <input> --out <preview.png>` loads `.obj`, `.step` or
//! `.json` (SceneDoc/BlueprintGraph) via [`crate::scene::load_any`] and
//! rasterizes every mesh with a two-sided studio shader (warm key + cool
//! sky fill + ground bounce, crease-only facet edges) into a crisp PNG: a
//! 2x2 grid (`Perspective 3/4`, `Front Elevation`, `Right Elevation`,
//! `Top Plan`) by default, or a single
//! full-frame view. PNG output uses a stored-deflate zlib stream, so no
//! extra crates are needed.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use openrhino_geom::{TriMesh, Vec3};
use serde_json::{json, Value};

use crate::scene::{load_any, CliResult};

// ---------------------------------------------------------------------------
// Options
// ---------------------------------------------------------------------------

/// Panel background theme.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bg {
    Dark,
    Light,
}

impl Bg {
    pub fn rgb(self) -> [u8; 3] {
        match self {
            Bg::Dark => [27, 29, 34],
            Bg::Light => [238, 239, 242],
        }
    }

    fn divider_rgb(self) -> [u8; 3] {
        match self {
            Bg::Dark => [66, 69, 76],
            Bg::Light => [183, 186, 193],
        }
    }

    fn text_rgb(self) -> [u8; 3] {
        match self {
            Bg::Dark => [229, 231, 237],
            Bg::Light => [37, 39, 45],
        }
    }

    fn shadow_rgb(self) -> [u8; 3] {
        match self {
            Bg::Dark => [8, 9, 11],
            Bg::Light => [255, 255, 255],
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Bg::Dark => "dark",
            Bg::Light => "light",
        }
    }
}

/// Normalizes a `--views` value to `4view|perspective|front|right|top`.
pub fn normalize_views(raw: &str) -> CliResult<String> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "4view" | "4-view" | "four" | "grid" => Ok("4view".to_string()),
        "perspective" | "persp" | "3/4" => Ok("perspective".to_string()),
        "front" => Ok("front".to_string()),
        "right" => Ok("right".to_string()),
        "top" => Ok("top".to_string()),
        other => Err(format!(
            "unknown --views '{other}'; expected 4view, perspective, front, right or top"
        )),
    }
}

pub fn parse_bg(raw: &str) -> CliResult<Bg> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "dark" => Ok(Bg::Dark),
        "light" => Ok(Bg::Light),
        other => Err(format!("unknown --bg '{other}'; expected dark or light")),
    }
}

/// Crisp matte alabaster white override for Arctic mode.
const ARCTIC_COLOR: [u8; 3] = [242, 244, 247];
/// Clean light studio paper backdrop used by Arctic mode on a light bg.
const ARCTIC_BACKDROP: [u8; 3] = [234, 237, 242];
/// Flat architectural paper fill for Technical mode.
const TECHNICAL_FILL: [u8; 3] = [245, 243, 238];
/// Dark ink for Technical crease/silhouette edges.
const TECHNICAL_INK: [u8; 3] = [34, 38, 46];

/// Rhino 9 display mode (`--mode shaded|arctic|technical`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RenderMode {
    /// Default Rhino 9 Studio 3-point lighting + material colors.
    Shaded,
    /// Pure-white architectural clay mode with sky-dome ambient occlusion.
    Arctic,
    /// Flat paper fill with razor-sharp dark ink edges.
    Technical,
}

impl RenderMode {
    pub fn name(self) -> &'static str {
        match self {
            RenderMode::Shaded => "shaded",
            RenderMode::Arctic => "arctic",
            RenderMode::Technical => "technical",
        }
    }

    /// Panel backdrop: Arctic on a light bg uses its studio paper
    /// `[234, 237, 242]`; every other combination keeps the bg theme.
    fn backdrop_rgb(self, bg: Bg) -> [u8; 3] {
        match (self, bg) {
            (RenderMode::Arctic, Bg::Light) => ARCTIC_BACKDROP,
            _ => bg.rgb(),
        }
    }

    /// Base fill color, overriding the mesh/material color where the
    /// mode demands it (Arctic alabaster, Technical paper).
    fn fill_rgb(self, fallback: [f64; 3]) -> [f64; 3] {
        match self {
            RenderMode::Shaded => fallback,
            RenderMode::Arctic => u8_rgb(ARCTIC_COLOR),
            RenderMode::Technical => u8_rgb(TECHNICAL_FILL),
        }
    }

    fn light_rgb(self, n: Vec3) -> [f64; 3] {
        match self {
            RenderMode::Shaded => studio_light_rgb(n),
            RenderMode::Arctic => arctic_light_rgb(n),
            // Technical is a flat paper fill: no directional shading.
            RenderMode::Technical => [1.0, 1.0, 1.0],
        }
    }

    /// Barycentric crease threshold; Technical draws bolder ink edges.
    fn edge_threshold(self) -> f64 {
        match self {
            RenderMode::Technical => 0.048,
            _ => 0.035,
        }
    }

    /// Multiplicative crease darkening for non-ink modes. Arctic uses a
    /// soft `0.86` instead of the shaded mode's harsh darkening;
    /// Technical creases are drawn as ink, so this never darkens them.
    fn edge_factor(self) -> f64 {
        match self {
            RenderMode::Shaded => 0.68,
            RenderMode::Arctic => 0.86,
            RenderMode::Technical => 1.0,
        }
    }
}

pub fn parse_mode(raw: &str) -> CliResult<RenderMode> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "shaded" => Ok(RenderMode::Shaded),
        "arctic" => Ok(RenderMode::Arctic),
        "technical" => Ok(RenderMode::Technical),
        other => Err(format!(
            "unknown --mode '{other}'; expected shaded, arctic or technical"
        )),
    }
}

fn u8_rgb(rgb: [u8; 3]) -> [f64; 3] {
    [
        f64::from(rgb[0]) / 255.0,
        f64::from(rgb[1]) / 255.0,
        f64::from(rgb[2]) / 255.0,
    ]
}

// ---------------------------------------------------------------------------
// Camera / projection
// ---------------------------------------------------------------------------

struct Camera {
    right: Vec3,
    up: Vec3,
    fwd: Vec3,
    eye_dir: Vec3,
    eye: Option<Vec3>,
}

fn make_camera(
    eye_dir: Vec3,
    up_hint: Vec3,
    center: Vec3,
    dist: f64,
    perspective: bool,
) -> Camera {
    let fwd = eye_dir.scale(-1.0);
    let mut right = fwd.cross(up_hint).normalize();
    if right.length() < 0.5 {
        right = fwd.cross(Vec3::unit_x()).normalize();
    }
    let up = right.cross(fwd).normalize();
    let eye = perspective.then(|| center + eye_dir.scale(dist));
    Camera { right, up, fwd, eye_dir, eye }
}

/// Projected vertex: panel-space `(x, y)` plus a depth key (larger = nearer).
#[derive(Clone, Copy)]
struct Proj {
    x: f64,
    y: f64,
    key: f64,
}

fn project(cam: &Camera, center: Vec3, p: Vec3) -> Option<Proj> {
    let rel = p - center;
    match cam.eye {
        Some(eye) => {
            let v = p - eye;
            let z = v.dot(cam.fwd);
            if z <= 1e-9 || !z.is_finite() {
                return None;
            }
            Some(Proj {
                x: v.dot(cam.right) / z,
                y: v.dot(cam.up) / z,
                key: 1.0 / z,
            })
        }
        None => Some(Proj {
            x: rel.dot(cam.right),
            y: rel.dot(cam.up),
            key: rel.dot(cam.eye_dir),
        }),
    }
}

// ---------------------------------------------------------------------------
// Scene helpers
// ---------------------------------------------------------------------------

const PALETTE: [[f64; 3]; 6] = [
    [0.72, 0.48, 0.30], // warm bronze
    [0.45, 0.53, 0.60], // slate
    [0.55, 0.62, 0.50], // sage
    [0.78, 0.56, 0.36], // copper
    [0.60, 0.62, 0.66], // steel
    [0.72, 0.47, 0.40], // clay
];

fn mesh_color(mesh: &TriMesh, index: usize) -> [f64; 3] {
    let c = mesh.color;
    // White / the kernel default gray means "unset": use the palette.
    if c == [255, 255, 255] || c == [192, 192, 192] {
        return PALETTE[index % PALETTE.len()];
    }
    [f64::from(c[0]) / 255.0, f64::from(c[1]) / 255.0, f64::from(c[2]) / 255.0]
}

fn scene_bounds(meshes: &[TriMesh]) -> Option<(Vec3, f64)> {
    let mut lo = Vec3::new(f64::INFINITY, f64::INFINITY, f64::INFINITY);
    let mut hi = Vec3::new(f64::NEG_INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    let mut found = false;
    for mesh in meshes {
        for p in &mesh.positions {
            if !p[0].is_finite() || !p[1].is_finite() || !p[2].is_finite() {
                continue;
            }
            found = true;
            lo = Vec3::new(
                lo.x.min(f64::from(p[0])),
                lo.y.min(f64::from(p[1])),
                lo.z.min(f64::from(p[2])),
            );
            hi = Vec3::new(
                hi.x.max(f64::from(p[0])),
                hi.y.max(f64::from(p[1])),
                hi.z.max(f64::from(p[2])),
            );
        }
    }
    if !found {
        return None;
    }
    let center = (lo + hi).scale(0.5);
    let radius = ((hi - lo).length() * 0.5).max(0.5);
    Some((center, radius))
}

fn light_dir() -> Vec3 {
    Vec3::new(-0.42, -0.55, 0.82).normalize()
}

/// Rhino-style studio 3-point lighting for a unit face normal: a warm key
/// sun, a cool sky fill at 22%, and a warm ground bounce at 10%, over a
/// 0.28 ambient floor so shadowed faces stay readable. Returns the
/// per-channel diffuse multiplier (before the edge factor / specular).
fn studio_light_rgb(n: Vec3) -> [f64; 3] {
    let key_diff = n.dot(light_dir()).max(0.0);
    let sky_diff = n.dot(Vec3::new(0.55, 0.35, 0.75).normalize()).max(0.0);
    let ground_diff = n.dot(Vec3::new(0.0, 0.0, -1.0)).max(0.0);
    // Warm key tint (1.00, 0.96, 0.90), cool sky tint (0.82, 0.90, 1.05),
    // warm ground-bounce tint (1.00, 0.92, 0.82).
    [
        0.28 + 0.72 * key_diff + 0.22 * sky_diff * 0.82 + 0.10 * ground_diff,
        0.28 + 0.72 * key_diff * 0.96 + 0.22 * sky_diff * 0.90 + 0.10 * ground_diff * 0.92,
        0.28 + 0.72 * key_diff * 0.90 + 0.22 * sky_diff * 1.05 + 0.10 * ground_diff * 0.82,
    ]
}

/// Soft sky-dome ambient-occlusion lighting for Arctic mode: a bright
/// overhead sky (up-facing normal), a gentle ground bounce, and a faint
/// cool frontal fill over a high ambient floor, so the white clay stays
/// crisp and shadowed faces never go harsh or grey.
fn arctic_light_rgb(n: Vec3) -> [f64; 3] {
    let sky = n.dot(Vec3::unit_z()).max(0.0);
    let bounce = n.dot(Vec3::new(0.0, 0.0, -1.0)).max(0.0);
    let fill = n.dot(Vec3::new(0.2, -0.4, 0.85).normalize()).max(0.0);
    let v = 0.62 + 0.30 * sky + 0.14 * bounce + 0.08 * fill;
    [v * 0.98, v * 0.99, v * 1.02]
}

// ---------------------------------------------------------------------------
// Smart crease edges
// ---------------------------------------------------------------------------

/// A mesh edge keyed by its two quantized endpoints (sorted).
type EdgeKey = ((i64, i64, i64), (i64, i64, i64));

/// Quantizes a vertex position to a 1e-3 grid so flat-shaded split
/// vertices stored at the same 3D corner still share an edge.
fn quantize(p: Vec3) -> (i64, i64, i64) {
    (
        (p.x * 1000.0).round() as i64,
        (p.y * 1000.0).round() as i64,
        (p.z * 1000.0).round() as i64,
    )
}

fn edge_key(a: (i64, i64, i64), b: (i64, i64, i64)) -> EdgeKey {
    if a <= b { (a, b) } else { (b, a) }
}

/// Builds the set of edges worth drawing for `mesh`: boundary edges (one
/// adjacent triangle) and crease edges whose adjacent face normals turn
/// sharply (`n0.dot(n1) < 0.90`, i.e. a dihedral angle above ~25.8°).
/// Smooth interiors — coplanar diagonals, cylinder/NURBS facets — are
/// excluded, so curved shells render without triangulation lines while
/// sharp architectural corners stay crisp.
fn crease_edges(mesh: &TriMesh) -> HashSet<EdgeKey> {
    let mut edge_normals: HashMap<EdgeKey, Vec<Vec3>> = HashMap::new();
    let n = mesh.positions.len();
    for tri in mesh.indices.chunks_exact(3) {
        let idx = [tri[0] as usize, tri[1] as usize, tri[2] as usize];
        if idx.iter().any(|&i| i >= n) {
            continue;
        }
        let world = [
            Vec3::from_f32(mesh.positions[idx[0]]),
            Vec3::from_f32(mesh.positions[idx[1]]),
            Vec3::from_f32(mesh.positions[idx[2]]),
        ];
        if world.iter().any(|p| !p.x.is_finite() || !p.y.is_finite() || !p.z.is_finite()) {
            continue;
        }
        let nrm = (world[1] - world[0]).cross(world[2] - world[0]);
        if nrm.length() < 1e-12 {
            continue;
        }
        let q = [quantize(world[0]), quantize(world[1]), quantize(world[2])];
        if q[0] == q[1] || q[1] == q[2] || q[2] == q[0] {
            continue;
        }
        let normal = nrm.normalize();
        for (a, b) in [(q[0], q[1]), (q[1], q[2]), (q[2], q[0])] {
            edge_normals.entry(edge_key(a, b)).or_default().push(normal);
        }
    }
    let mut creases: HashSet<EdgeKey> = HashSet::new();
    for (edge, normals) in &edge_normals {
        let boundary = normals.len() == 1;
        let sharp = normals.iter().enumerate().any(|(i, a)| {
            normals[i + 1..]
                .iter()
                .any(|b| a.dot(*b) < 0.90)
        });
        if boundary || sharp {
            creases.insert(*edge);
        }
    }
    creases
}

// ---------------------------------------------------------------------------
// Panels
// ---------------------------------------------------------------------------

struct Panel {
    ox: u32,
    oy: u32,
    w: u32,
    h: u32,
    eye_dir: Vec3,
    up_hint: Vec3,
    perspective: bool,
    label: &'static str,
}

fn panel_views(mode: &str, width: u32, height: u32, orbit_eye: Option<Vec3>) -> Vec<Panel> {
    let persp = (
        orbit_eye.unwrap_or_else(default_perspective_eye_dir),
        Vec3::unit_z(),
        true,
        "PERSPECTIVE 3/4",
    );
    let front = (Vec3::new(0.0, -1.0, 0.0), Vec3::unit_z(), false, "FRONT ELEVATION");
    let right = (Vec3::unit_x(), Vec3::unit_z(), false, "RIGHT ELEVATION");
    let top = (Vec3::unit_z(), Vec3::unit_y(), false, "TOP PLAN");
    let mk = |ox: u32, oy: u32, w: u32, h: u32, v: &(Vec3, Vec3, bool, &'static str)| Panel {
        ox,
        oy,
        w,
        h,
        eye_dir: v.0,
        up_hint: v.1,
        perspective: v.2,
        label: v.3,
    };
    match mode {
        "perspective" => vec![mk(0, 0, width, height, &persp)],
        "front" => vec![mk(0, 0, width, height, &front)],
        "right" => vec![mk(0, 0, width, height, &right)],
        "top" => vec![mk(0, 0, width, height, &top)],
        _ => {
            let (hw, hh) = (width / 2, height / 2);
            vec![
                mk(0, 0, hw, hh, &persp),
                mk(hw, 0, width - hw, hh, &front),
                mk(0, hh, hw, height - hh, &right),
                mk(hw, hh, width - hw, height - hh, &top),
            ]
        }
    }
}

// ---------------------------------------------------------------------------
// Rasterizer
// ---------------------------------------------------------------------------

struct Tri {
    a: Proj,
    b: Proj,
    c: Proj,
    wa: Vec3,
    wb: Vec3,
    wc: Vec3,
    color: [f64; 3],
    /// `[AB, BC, CA]` — whether each edge is a boundary/crease edge worth
    /// drawing (smooth internal diagonals are `false`).
    crease: [bool; 3],
    /// Sanitized PBR fields copied from the source mesh.
    opacity: f32,
    roughness: f32,
    metalness: f32,
    mesh_index: usize,
    /// Mean projected depth key (larger = nearer) for back-to-front
    /// translucent ordering.
    centroid_key: f64,
    /// Whether this triangle belongs to Pass 2 (translucent) rather than
    /// Pass 1 (opaque). Always `false` in Technical mode.
    translucent: bool,
    /// Valid per-vertex normals `(n0, n1, n2)` for barycentric Phong
    /// interpolation, when the source mesh carries normals whose count
    /// matches `positions` and whose length exceeds `0.5`. `None` falls
    /// back seamlessly to the flat face normal.
    vertex_normals: Option<[Vec3; 3]>,
}

/// Returns the three vertex normals for triangle `idx` of `mesh` when
/// `mesh` has usable smooth normals: `normals.len()` matches
/// `positions.len()` (and is non-empty) and every referenced normal is
/// finite with length `> 0.5`. Otherwise returns `None` (flat shading).
fn validated_vertex_normals(mesh: &TriMesh, idx: [usize; 3]) -> Option<[Vec3; 3]> {
    if mesh.normals.is_empty() || mesh.normals.len() != mesh.positions.len() {
        return None;
    }
    let normals = [
        Vec3::from_f32(mesh.normals[idx[0]]),
        Vec3::from_f32(mesh.normals[idx[1]]),
        Vec3::from_f32(mesh.normals[idx[2]]),
    ];
    if normals.iter().any(|n| {
        !n.x.is_finite() || !n.y.is_finite() || !n.z.is_finite() || n.length() <= 0.5
    }) {
        return None;
    }
    Some(normals)
}

/// Barycentric Phong normal interpolation:
/// `(n0*w0 + n1*w1 + n2*w2).normalize()`. Returns `None` when the
/// interpolated normal degenerates (opposing vertex normals cancel) or
/// is non-finite, so the caller can fall back to the flat face normal.
fn interpolated_vertex_normal(
    normals: [Vec3; 3],
    w0: f64,
    w1: f64,
    w2: f64,
) -> Option<Vec3> {
    let n = normals[0].scale(w0) + normals[1].scale(w1) + normals[2].scale(w2);
    if !n.x.is_finite() || !n.y.is_finite() || !n.z.is_finite() || n.length() < 1e-12 {
        return None;
    }
    Some(n.normalize())
}

/// Two-sided lighting: flips `n` to face the camera (`eye_dir` points
/// from the scene toward the eye) when it points away.
fn two_sided(n: Vec3, eye_dir: Vec3) -> Vec3 {
    if n.dot(eye_dir) < 0.0 {
        n.scale(-1.0)
    } else {
        n
    }
}

/// Per-triangle shading evaluated for normal `n` (already two-sided and
/// unit length): `(diffuse shade, specular, effective alpha)`. The
/// Schlick Fresnel term is folded into the effective alpha, so glass
/// rim reflections use the same (possibly interpolated) normal as the
/// studio / Arctic diffuse lighting.
fn tri_shading(
    n: Vec3,
    view: Vec3,
    light: Vec3,
    display_mode: RenderMode,
    t: &Tri,
) -> ([f64; 3], [f64; 3], f64) {
    let shade = display_mode.light_rgb(n);
    // Subtle glossy highlight from the warm key light only (Shaded);
    // Arctic is matte clay and Technical is flat ink, so no specular.
    // Roughness-scaled: shininess/intensity are anchored at the
    // default roughness 0.55 (legacy exponent 28, scale 1.0) so
    // default opaque meshes keep identical pixels, while smooth
    // (low-roughness) surfaces get a tighter, stronger highlight.
    // Metalness tints the specular by the base color and boosts it.
    let key_dot = n.dot(light);
    let roughness = f64::from(t.roughness.clamp(0.0, 1.0));
    let metalness = f64::from(t.metalness.clamp(0.0, 1.0));
    let spec_scalar = if display_mode == RenderMode::Shaded && key_dot > 0.0 {
        let refl = (light.scale(-1.0) + n.scale(2.0 * key_dot)).normalize();
        let shininess = (28.0 * (1.0 - roughness) / 0.45).clamp(4.0, 128.0);
        let spec_scale = ((1.05 - roughness) / 0.50).clamp(0.25, 2.0);
        refl.dot(view).max(0.0).powf(shininess)
            * 0.38
            * spec_scale
            * (1.0 + metalness * 0.6)
    } else {
        0.0
    };
    let spec = [
        spec_scalar * ((1.0 - metalness) + metalness * t.color[0]),
        spec_scalar * ((1.0 - metalness) + metalness * t.color[1]),
        spec_scalar * ((1.0 - metalness) + metalness * t.color[2]),
    ];
    // Schlick Fresnel rim reflection on glass (translucent pass):
    // grazing fragments reflect more, face-on fragments stay clear.
    let fresnel = schlick_fresnel(n.dot(view), t.metalness);
    let eff_alpha = effective_alpha(t.opacity, fresnel, display_mode);
    (shade, spec, eff_alpha)
}

fn to_byte(v: f64) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0).round() as u8
}

/// Sanitized `(opacity, roughness, metalness)` for a mesh: non-finite
/// values fall back to the kernel defaults (`1.0`, `0.55`, `0.0`).
fn mesh_pbr(mesh: &TriMesh) -> (f32, f32, f32) {
    let opacity = if mesh.opacity.is_finite() {
        mesh.opacity.clamp(0.02, 1.0)
    } else {
        1.0
    };
    let roughness = if mesh.roughness.is_finite() {
        mesh.roughness.clamp(0.0, 1.0)
    } else {
        0.55
    };
    let metalness = if mesh.metalness.is_finite() {
        mesh.metalness.clamp(0.0, 1.0)
    } else {
        0.0
    };
    (opacity, roughness, metalness)
}

/// A mesh is translucent (Pass 2) when its opacity is below the opaque
/// threshold. Technical mode is a flat ink drawing, so it stays opaque.
fn is_translucent_opacity(opacity: f32, display_mode: RenderMode) -> bool {
    display_mode != RenderMode::Technical && opacity < 0.98
}

/// Schlick Fresnel reflectance for incidence cosine `cos_theta`
/// (`1.0` = face-on): `F0 = 0.04 + 0.86 * metalness` (dielectric glass
/// rim to metallic reflection), `F = F0 + (1 - F0) * (1 - cos)^5`.
fn schlick_fresnel(cos_theta: f64, metalness: f32) -> f64 {
    let f0 = 0.04 + 0.86 * f64::from(metalness.clamp(0.0, 1.0));
    let m = 1.0 - cos_theta.clamp(0.0, 1.0);
    f0 + (1.0 - f0) * m.powi(5)
}

/// Effective translucent alpha: `(opacity + fresnel * 0.25)` clamped to
/// `0.12..=0.96`; Arctic uses a slightly softer (`* 0.85`) alpha.
fn effective_alpha(opacity: f32, fresnel: f64, display_mode: RenderMode) -> f64 {
    let base = if opacity.is_finite() {
        f64::from(opacity.clamp(0.02, 1.0))
    } else {
        1.0
    };
    let alpha = (base + fresnel.clamp(0.0, 1.0) * 0.25).clamp(0.12, 0.96);
    match display_mode {
        RenderMode::Arctic => (alpha * 0.85).clamp(0.10, 0.92),
        _ => alpha,
    }
}

/// Alpha-blends linear-ish source color `src` over framebuffer `dst`:
/// `out = src * alpha + dst * (1 - alpha)` per channel.
fn alpha_blend(src: [f64; 3], dst: [u8; 3], alpha: f64) -> [u8; 3] {
    let a = alpha.clamp(0.0, 1.0);
    [
        to_byte(src[0] * a + f64::from(dst[0]) / 255.0 * (1.0 - a)),
        to_byte(src[1] * a + f64::from(dst[1]) / 255.0 * (1.0 - a)),
        to_byte(src[2] * a + f64::from(dst[2]) / 255.0 * (1.0 - a)),
    ]
}

#[allow(clippy::too_many_arguments)]
fn render_panel(
    frame: &mut [[u8; 3]],
    zbuf: &mut [f64],
    frame_w: u32,
    meshes: &[TriMesh],
    center: Vec3,
    radius: f64,
    panel: &Panel,
    display_mode: RenderMode,
) {
    if panel.w == 0 || panel.h == 0 {
        return;
    }
    let dist = (radius * 3.4).max(1.0);
    let cam = make_camera(panel.eye_dir, panel.up_hint, center, dist, panel.perspective);
    // Collect projected triangles (unscaled), then fit to the panel.
    let mut tris: Vec<Tri> = Vec::new();
    for (mi, mesh) in meshes.iter().enumerate() {
        let color = display_mode.fill_rgb(mesh_color(mesh, mi));
        let (opacity, roughness, metalness) = mesh_pbr(mesh);
        let translucent = is_translucent_opacity(opacity, display_mode);
        let creases = crease_edges(mesh);
        let n = mesh.positions.len();
        for tri in mesh.indices.chunks_exact(3) {
            let idx = [tri[0] as usize, tri[1] as usize, tri[2] as usize];
            if idx.iter().any(|&i| i >= n) {
                continue;
            }
            let world = [
                Vec3::from_f32(mesh.positions[idx[0]]),
                Vec3::from_f32(mesh.positions[idx[1]]),
                Vec3::from_f32(mesh.positions[idx[2]]),
            ];
            if world.iter().any(|p| !p.x.is_finite() || !p.y.is_finite() || !p.z.is_finite()) {
                continue;
            }
            let Some(a) = project(&cam, center, world[0]) else { continue };
            let Some(b) = project(&cam, center, world[1]) else { continue };
            let Some(c) = project(&cam, center, world[2]) else { continue };
            let q = [
                quantize(world[0]),
                quantize(world[1]),
                quantize(world[2]),
            ];
            let crease = [
                creases.contains(&edge_key(q[0], q[1])),
                creases.contains(&edge_key(q[1], q[2])),
                creases.contains(&edge_key(q[2], q[0])),
            ];
            tris.push(Tri {
                a,
                b,
                c,
                wa: world[0],
                wb: world[1],
                wc: world[2],
                color,
                crease,
                opacity,
                roughness,
                metalness,
                mesh_index: mi,
                centroid_key: (a.key + b.key + c.key) / 3.0,
                translucent,
                vertex_normals: validated_vertex_normals(mesh, idx),
            });
        }
    }
    if tris.is_empty() {
        return;
    }
    let (mut min_x, mut min_y) = (f64::INFINITY, f64::INFINITY);
    let (mut max_x, mut max_y) = (f64::NEG_INFINITY, f64::NEG_INFINITY);
    for t in &tris {
        for p in [t.a, t.b, t.c] {
            min_x = min_x.min(p.x);
            max_x = max_x.max(p.x);
            min_y = min_y.min(p.y);
            max_y = max_y.max(p.y);
        }
    }
    let span_x = (max_x - min_x).max(1e-9);
    let span_y = (max_y - min_y).max(1e-9);
    let scale = (f64::from(panel.w) * 0.92 / span_x).min(f64::from(panel.h) * 0.88 / span_y);
    let mid_x = (min_x + max_x) * 0.5;
    let mid_y = (min_y + max_y) * 0.5;
    let map = |p: Proj| Proj {
        x: (p.x - mid_x) * scale + f64::from(panel.w) * 0.5,
        y: f64::from(panel.h) * 0.5 - (p.y - mid_y) * scale,
        key: p.key,
    };
    // Bake panel-space mapping into the triangles so both passes share it.
    for t in &mut tris {
        t.a = map(t.a);
        t.b = map(t.b);
        t.c = map(t.c);
    }
    // ---- Pass 1 (opaque): rasterize every opaque triangle in scene
    // order, writing depth to the shared Z-buffer and RGB to the
    // framebuffer (Rhino 9 Studio crease-edge shading plus a subtle
    // roughness-scaled specular highlight). All-opaque scenes are
    // pixel-identical to the historical single-pass path (default
    // roughness 0.55 / metalness 0.0 keeps the legacy specular).
    let opaque_order: Vec<usize> = tris
        .iter()
        .enumerate()
        .filter(|(_, t)| !t.translucent)
        .map(|(i, _)| i)
        .collect();
    rasterize_tris(
        frame,
        zbuf,
        None,
        frame_w,
        panel,
        &cam,
        display_mode,
        &tris,
        &opaque_order,
        false,
    );
    // ---- Pass 2 (translucent glass): group translucent triangles by
    // mesh, draw mesh groups back-to-front (painter's algorithm), and
    // within a group front-to-back against a per-mesh translucent
    // Z-buffer so two triangles of the same glass shell blend at most
    // once per pixel. Fragments are tested against the frozen Pass-1
    // opaque Z-buffer (the shared `zbuf`, never overwritten here), so
    // interiors behind opaque geometry stay hidden while objects
    // behind glass remain visible through the alpha blend.
    let mut groups: Vec<(usize, Vec<usize>)> = Vec::new();
    let mut group_pos: HashMap<usize, usize> = HashMap::new();
    for (i, t) in tris.iter().enumerate() {
        if t.translucent {
            match group_pos.get(&t.mesh_index) {
                Some(&pos) => groups[pos].1.push(i),
                None => {
                    group_pos.insert(t.mesh_index, groups.len());
                    groups.push((t.mesh_index, vec![i]));
                }
            }
        }
    }
    let avg_key = |idxs: &[usize]| {
        idxs.iter().map(|&i| tris[i].centroid_key).sum::<f64>()
            / idxs.len().max(1) as f64
    };
    for (_, idxs) in &mut groups {
        idxs.sort_by(|&a, &b| {
            tris[b]
                .centroid_key
                .partial_cmp(&tris[a].centroid_key)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
    }
    groups.sort_by(|(_, a), (_, b)| {
        avg_key(a)
            .partial_cmp(&avg_key(b))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    for (_, idxs) in &groups {
        let mut trans_zbuf =
            vec![f64::NEG_INFINITY; (panel.w as usize) * (panel.h as usize)];
        rasterize_tris(
            frame,
            &mut trans_zbuf,
            Some(&*zbuf),
            frame_w,
            panel,
            &cam,
            display_mode,
            &tris,
            idxs,
            true,
        );
    }
}

/// Rasterizes the triangles listed in `order` (indices into `tris`).
///
/// Opaque pass (`translucent_pass = false`): `zbuf` is the shared
/// frame Z-buffer, tested and written per fragment. Translucent pass:
/// `zbuf` is a per-mesh translucent Z-buffer (panel-local indexing,
/// front-to-back within the mesh so a glass shell blends once per
/// pixel) while `occlude_zbuf` is the frozen Pass-1 opaque Z-buffer
/// (frame indexing) that fragments must pass but never overwrite.
#[allow(clippy::too_many_arguments)]
fn rasterize_tris(
    frame: &mut [[u8; 3]],
    zbuf: &mut [f64],
    occlude_zbuf: Option<&[f64]>,
    frame_w: u32,
    panel: &Panel,
    cam: &Camera,
    display_mode: RenderMode,
    tris: &[Tri],
    order: &[usize],
    translucent_pass: bool,
) {
    let light = light_dir();
    for &tri_index in order {
        let t = &tris[tri_index];
        let (a, b, c) = (t.a, t.b, t.c);
        let area2 = (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x);
        if area2.abs() < 1e-12 {
            continue;
        }
        let nrm = (t.wb - t.wa).cross(t.wc - t.wa);
        if nrm.length() < 1e-12 {
            continue;
        }
        // Flat face normal, two-sided flipped to the camera-facing side.
        let flat_n = two_sided(nrm.normalize(), cam.eye_dir);
        let view = match cam.eye {
            Some(eye) => (eye - (t.wa + t.wb + t.wc).scale(1.0 / 3.0)).normalize(),
            None => cam.eye_dir,
        };
        // Flat-shaded fallback (used verbatim when the mesh has no valid
        // per-vertex normals, and when Phong interpolation degenerates).
        let flat_shading = tri_shading(flat_n, view, light, display_mode, t);
        let (x_lo, x_hi) = (a.x.min(b.x).min(c.x).floor(), a.x.max(b.x).max(c.x).ceil());
        let (y_lo, y_hi) = (a.y.min(b.y).min(c.y).floor(), a.y.max(b.y).max(c.y).ceil());
        for py in y_lo as i64..y_hi as i64 + 1 {
            if py < 0 || py >= i64::from(panel.h) {
                continue;
            }
            for px in x_lo as i64..x_hi as i64 + 1 {
                if px < 0 || px >= i64::from(panel.w) {
                    continue;
                }
                let (cx, cy) = (px as f64 + 0.5, py as f64 + 0.5);
                let e0 = (c.x - b.x) * (cy - b.y) - (c.y - b.y) * (cx - b.x);
                let e1 = (a.x - c.x) * (cy - c.y) - (a.y - c.y) * (cx - c.x);
                let e2 = (b.x - a.x) * (cy - a.y) - (b.y - a.y) * (cx - a.x);
                let (w0, w1, w2) = (e0 / area2, e1 / area2, e2 / area2);
                if w0 < -1e-9 || w1 < -1e-9 || w2 < -1e-9 {
                    continue;
                }
                let key = w0 * a.key + w1 * b.key + w2 * c.key;
                let gi = ((panel.oy + py as u32) * frame_w + (panel.ox + px as u32)) as usize;
                if translucent_pass {
                    // Test against the frozen opaque Z-buffer (hidden
                    // interiors stay occluded) and this mesh's own
                    // translucent Z-buffer; never write the opaque one.
                    let Some(occlude) = occlude_zbuf else {
                        continue;
                    };
                    if gi >= occlude.len() || key <= occlude[gi] + 1e-12 {
                        continue;
                    }
                    let li = (py as usize) * (panel.w as usize) + px as usize;
                    if li >= zbuf.len() || key <= zbuf[li] + 1e-12 {
                        continue;
                    }
                    zbuf[li] = key;
                } else {
                    if gi >= zbuf.len() || key <= zbuf[gi] + 1e-12 {
                        continue;
                    }
                    zbuf[gi] = key;
                }
                // Smooth Phong per-pixel shading: when this triangle
                // carries valid vertex normals, interpolate and
                // normalize the normal at this fragment and reuse that
                // same normal for the two-sided studio / Arctic diffuse
                // lighting, the specular highlight, and the Schlick
                // Fresnel glass alpha. Without vertex normals (or on a
                // degenerate interpolation) the flat triangle shading
                // above is used unchanged.
                let (shade, spec, eff_alpha) = match t.vertex_normals {
                    Some(vertex_normals) => match interpolated_vertex_normal(
                        vertex_normals, w0, w1, w2,
                    ) {
                        Some(n) => tri_shading(
                            two_sided(n, cam.eye_dir),
                            view,
                            light,
                            display_mode,
                            t,
                        ),
                        None => flat_shading,
                    },
                    None => flat_shading,
                };
                // Crease-edge shading: darken only fragments near a
                // boundary/crease edge (w2~0 along AB, w0~0 along BC,
                // w1~0 along CA). Smooth internal diagonals and smooth
                // facet boundaries shade seamlessly with no line.
                let edge_threshold = display_mode.edge_threshold();
                let on_crease = (t.crease[0] && w2 < edge_threshold)
                    || (t.crease[1] && w0 < edge_threshold)
                    || (t.crease[2] && w1 < edge_threshold);
                frame[gi] = if display_mode == RenderMode::Technical && on_crease {
                    TECHNICAL_INK
                } else {
                    let edge = if on_crease {
                        display_mode.edge_factor()
                    } else {
                        1.0
                    };
                    let src = [
                        t.color[0] * shade[0] * edge + spec[0],
                        t.color[1] * shade[1] * edge + spec[1],
                        t.color[2] * shade[2] * edge + spec[2],
                    ];
                    if translucent_pass {
                        // Alpha blend over the Pass-1 framebuffer;
                        // crisp crease edges (glass mullions) blend at
                        // near-opaque alpha so they stay razor sharp.
                        let mut alpha = eff_alpha;
                        if on_crease {
                            let crease_alpha = match display_mode {
                                RenderMode::Arctic => 0.72,
                                _ => 0.85,
                            };
                            alpha = alpha.max(crease_alpha);
                        }
                        alpha_blend(src, frame[gi], alpha)
                    } else {
                        [to_byte(src[0]), to_byte(src[1]), to_byte(src[2])]
                    }
                };
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Label text (tiny 3x5 bitmap font, uppercase view names)
// ---------------------------------------------------------------------------

fn glyph(ch: char) -> [u8; 5] {
    match ch.to_ascii_uppercase() {
        'A' => [2, 5, 7, 5, 5],
        'C' => [3, 4, 4, 4, 3],
        'E' => [7, 4, 6, 4, 7],
        'F' => [7, 4, 6, 4, 4],
        'G' => [3, 4, 5, 5, 3],
        'H' => [5, 5, 7, 5, 5],
        'I' => [7, 2, 2, 2, 7],
        'L' => [4, 4, 4, 4, 7],
        'N' => [5, 7, 5, 5, 5],
        'O' => [2, 5, 5, 5, 2],
        'P' => [6, 5, 6, 4, 4],
        'R' => [6, 5, 6, 5, 5],
        'S' => [3, 4, 2, 1, 6],
        'T' => [7, 2, 2, 2, 2],
        'V' => [5, 5, 5, 5, 2],
        '3' => [6, 1, 2, 1, 6],
        '4' => [5, 5, 7, 1, 1],
        '/' => [1, 1, 2, 4, 4],
        _ => [0, 0, 0, 0, 0],
    }
}

fn put_px(frame: &mut [[u8; 3]], w: u32, h: u32, x: i64, y: i64, color: [u8; 3]) {
    if x >= 0 && y >= 0 && x < i64::from(w) && y < i64::from(h) {
        frame[(y as u32 * w + x as u32) as usize] = color;
    }
}

fn draw_label(frame: &mut [[u8; 3]], w: u32, h: u32, panel: &Panel, text: &str, bg: Bg) {
    let scale: i64 = if panel.w >= 160 { 2 } else { 1 };
    let (x0, y0) = (i64::from(panel.ox) + 8, i64::from(panel.oy) + 7);
    for (pass, color) in [(1i64, bg.shadow_rgb()), (0i64, bg.text_rgb())] {
        for (ci, ch) in text.chars().enumerate() {
            let rows = glyph(ch);
            let gx = x0 + ci as i64 * 4 * scale + pass;
            for (row, bits) in rows.iter().enumerate() {
                for col in 0..3i64 {
                    if bits & (1 << (2 - col)) != 0 {
                        for dy in 0..scale {
                            for dx in 0..scale {
                                put_px(
                                    frame,
                                    w,
                                    h,
                                    gx + col * scale + dx,
                                    y0 + row as i64 * scale + pass + dy,
                                    color,
                                );
                            }
                        }
                    }
                }
            }
        }
    }
}

fn draw_dividers(frame: &mut [[u8; 3]], width: u32, height: u32, color: [u8; 3]) {
    let (mx, my) = (i64::from(width / 2), i64::from(height / 2));
    for y in 0..i64::from(height) {
        for x in [mx - 1, mx] {
            put_px(frame, width, height, x, y, color);
        }
    }
    for x in 0..i64::from(width) {
        for y in [my - 1, my] {
            put_px(frame, width, height, x, y, color);
        }
    }
}

// ---------------------------------------------------------------------------
// Frame rendering
// ---------------------------------------------------------------------------

/// Renders `meshes` into an RGB framebuffer (`width*height` pixels).
#[allow(dead_code)]
pub(crate) fn render_image(
    meshes: &[TriMesh],
    width: u32,
    height: u32,
    mode: &str,
    bg: Bg,
) -> Vec<[u8; 3]> {
    // No orbit override: the perspective panel keeps its exact historical
    // eye direction, so every existing render is pixel-identical.
    render_image_impl(meshes, width, height, mode, bg, None, RenderMode::Shaded)
}

/// Renders `meshes` in the given Rhino 9 display mode.
///
/// Kept as the mode-aware entry point alongside
/// [`render_image`]; it is not yet wired into the CLI dispatch, so
/// the dead-code lint is allowed here rather than deleting the API.
#[allow(dead_code)]
pub(crate) fn render_image_with_mode(
    meshes: &[TriMesh],
    width: u32,
    height: u32,
    mode: &str,
    bg: Bg,
    display_mode: RenderMode,
) -> Vec<[u8; 3]> {
    render_image_with_camera(meshes, width, height, mode, bg, display_mode, None, None)
}

/// Parses one optional camera angle flag (`--azimuth` / `--elevation`,
/// in degrees): `None` stays `None`, finite numbers pass through, and
/// non-numeric / non-finite values are errors naming the flag.
pub fn parse_camera_angle(raw: Option<&str>, flag: &str) -> CliResult<Option<f64>> {
    match raw {
        None => Ok(None),
        Some(text) => {
            let value: f64 = text
                .trim()
                .parse()
                .map_err(|_| format!("--{flag} '{text}': expected a number (degrees)"))?;
            if !value.is_finite() {
                return Err(format!("--{flag} must be finite, got {value}"));
            }
            Ok(Some(value))
        }
    }
}

/// The historical default perspective eye direction (before any orbit).
fn default_perspective_eye_dir() -> Vec3 {
    Vec3::new(1.0, -1.2, 0.72).normalize()
}

/// Eye direction for the perspective panel from optional azimuth /
/// elevation angles (degrees), or `None` when neither is provided (the
/// default camera is then kept unchanged). Angles are converted to
/// radians and combined as
/// `eye_dir = (el.cos() * az.cos(), el.cos() * az.sin(), el.sin())`
/// normalized. When only one axis is provided, the other keeps the
/// angle of the default camera. Non-finite angles yield `None`.
pub(crate) fn camera_eye_dir(
    azimuth_deg: Option<f64>,
    elevation_deg: Option<f64>,
) -> Option<Vec3> {
    if azimuth_deg.is_none() && elevation_deg.is_none() {
        return None;
    }
    if azimuth_deg.is_some_and(|v| !v.is_finite())
        || elevation_deg.is_some_and(|v| !v.is_finite())
    {
        return None;
    }
    let default = default_perspective_eye_dir();
    let default_azimuth = default.y.atan2(default.x);
    let default_elevation = default.z.clamp(-1.0, 1.0).asin();
    let az = azimuth_deg.map_or(default_azimuth, f64::to_radians);
    let el = elevation_deg.map_or(default_elevation, f64::to_radians);
    Some(Vec3::new(el.cos() * az.cos(), el.cos() * az.sin(), el.sin()).normalize())
}

/// Renders `meshes` in `display_mode`, optionally orbiting only the
/// perspective camera to `azimuth_deg` / `elevation_deg` (degrees; see
/// [`camera_eye_dir`]). Orthographic panels keep their fixed directions.
pub fn render_image_with_camera(
    meshes: &[TriMesh],
    width: u32,
    height: u32,
    mode: &str,
    bg: Bg,
    display_mode: RenderMode,
    azimuth_deg: Option<f64>,
    elevation_deg: Option<f64>,
) -> Vec<[u8; 3]> {
    let orbit_eye = camera_eye_dir(azimuth_deg, elevation_deg);
    render_image_impl(meshes, width, height, mode, bg, orbit_eye, display_mode)
}

/// Renders `meshes` with the perspective camera orbited to the given
/// azimuth/elevation (degrees). Orthographic panels (front/right/top in
/// `4view` and the single orthographic modes) keep their fixed directions;
/// the perspective panel — the whole frame in `perspective` mode — uses
/// `eye_dir = (el.cos() * az.cos(), el.cos() * az.sin(), el.sin())`
/// normalized (angles converted from degrees to radians).
pub fn render_image_orbit(
    meshes: &[TriMesh],
    width: u32,
    height: u32,
    mode: &str,
    bg: Bg,
    azimuth_deg: f64,
    elevation_deg: f64,
) -> Vec<[u8; 3]> {
    render_image_with_camera(
        meshes,
        width,
        height,
        mode,
        bg,
        RenderMode::Shaded,
        Some(azimuth_deg),
        Some(elevation_deg),
    )
}

fn render_image_impl(
    meshes: &[TriMesh],
    width: u32,
    height: u32,
    mode: &str,
    bg: Bg,
    orbit_eye: Option<Vec3>,
    display_mode: RenderMode,
) -> Vec<[u8; 3]> {
    let mut frame = vec![display_mode.backdrop_rgb(bg); (width as usize) * (height as usize)];
    if width == 0 || height == 0 {
        return frame;
    }
    let (center, radius) = scene_bounds(meshes).unwrap_or((Vec3::zero(), 1.0));
    let panels = panel_views(mode, width, height, orbit_eye);
    let mut zbuf = vec![f64::NEG_INFINITY; frame.len()];
    for panel in &panels {
        render_panel(
            &mut frame,
            &mut zbuf,
            width,
            meshes,
            center,
            radius,
            panel,
            display_mode,
        );
    }
    if mode == "4view" {
        draw_dividers(&mut frame, width, height, bg.divider_rgb());
    }
    for panel in &panels {
        draw_label(&mut frame, width, height, panel, panel.label, bg);
    }
    frame
}

// ---------------------------------------------------------------------------
// PNG encoder (stored-deflate zlib, zero dependencies)
// ---------------------------------------------------------------------------

fn crc32_parts(parts: &[&[u8]]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for part in parts {
        for &b in *part {
            crc ^= u32::from(b);
            for _ in 0..8 {
                crc = if crc & 1 == 1 { (crc >> 1) ^ 0xEDB8_8320 } else { crc >> 1 };
            }
        }
    }
    crc ^ 0xFFFF_FFFF
}

fn adler32(data: &[u8]) -> u32 {
    let (mut a, mut b) = (1u32, 0u32);
    for &x in data {
        a = (a + u32::from(x)) % 65521;
        b = (b + a) % 65521;
    }
    (b << 16) | a
}

fn zlib_stored(raw: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(raw.len() + raw.len() / 65535 * 5 + 6);
    out.extend_from_slice(&[0x78, 0x01]);
    if raw.is_empty() {
        out.push(1);
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&(!0u16).to_le_bytes());
    } else {
        let mut chunks = raw.chunks(65535).peekable();
        while let Some(chunk) = chunks.next() {
            out.push(u8::from(chunks.peek().is_none()));
            let len = u16::try_from(chunk.len()).unwrap_or(u16::MAX);
            out.extend_from_slice(&len.to_le_bytes());
            out.extend_from_slice(&(!len).to_le_bytes());
            out.extend_from_slice(chunk);
        }
    }
    out.extend_from_slice(&adler32(raw).to_be_bytes());
    out
}

fn png_chunk(out: &mut Vec<u8>, ty: &[u8; 4], data: &[u8]) {
    let len = u32::try_from(data.len()).unwrap_or(u32::MAX);
    out.extend_from_slice(&len.to_be_bytes());
    out.extend_from_slice(ty);
    out.extend_from_slice(data);
    out.extend_from_slice(&crc32_parts(&[ty, data]).to_be_bytes());
}

/// Encodes an RGB framebuffer as a PNG (8-bit truecolor, no interlace).
pub(crate) fn encode_png(width: u32, height: u32, rgb: &[[u8; 3]]) -> Vec<u8> {
    let mut raw: Vec<u8> = Vec::with_capacity((height as usize) * (1 + width as usize * 3));
    for y in 0..height as usize {
        raw.push(0); // filter: none
        for x in 0..width as usize {
            let px = rgb.get(y * width as usize + x).copied().unwrap_or([0, 0, 0]);
            raw.extend_from_slice(&px);
        }
    }
    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&width.to_be_bytes());
    ihdr.extend_from_slice(&height.to_be_bytes());
    ihdr.extend_from_slice(&[8, 2, 0, 0, 0]); // depth 8, truecolor, no interlace
    let mut out = vec![137u8, 80, 78, 71, 13, 10, 26, 10];
    png_chunk(&mut out, b"IHDR", &ihdr);
    png_chunk(&mut out, b"IDAT", &zlib_stored(&raw));
    png_chunk(&mut out, b"IEND", &[]);
    out
}

// ---------------------------------------------------------------------------
// File-level entry point (CLI + MCP)
// ---------------------------------------------------------------------------

/// Loads `input` via `load_any`, renders it in the default `Shaded`
/// display mode, writes PNG to `output`.
#[allow(dead_code)]
#[allow(clippy::too_many_arguments)]
pub fn render_file(
    input: &Path,
    output: &Path,
    width: u32,
    height: u32,
    views: &str,
    bg_raw: &str,
    freecad_cmd: Option<&str>,
) -> CliResult<Value> {
    render_file_with_mode(
        input,
        output,
        width,
        height,
        views,
        bg_raw,
        RenderMode::Shaded,
        freecad_cmd,
    )
}

/// Loads `input` via `load_any`, renders it in `display_mode`, writes
/// PNG to `output`.
#[allow(clippy::too_many_arguments)]
pub fn render_file_with_mode(
    input: &Path,
    output: &Path,
    width: u32,
    height: u32,
    views: &str,
    bg_raw: &str,
    display_mode: RenderMode,
    freecad_cmd: Option<&str>,
) -> CliResult<Value> {
    render_file_with_mode_and_camera(
        input,
        output,
        width,
        height,
        views,
        bg_raw,
        display_mode,
        freecad_cmd,
        None,
        None,
    )
}

/// Loads `input` via `load_any`, renders it in `display_mode` and
/// writes PNG to `output`, optionally orbiting the perspective camera
/// to `azimuth_deg` / `elevation_deg` (degrees; `None` keeps the
/// default camera for that axis).
#[allow(clippy::too_many_arguments)]
pub fn render_file_with_mode_and_camera(
    input: &Path,
    output: &Path,
    width: u32,
    height: u32,
    views: &str,
    bg_raw: &str,
    display_mode: RenderMode,
    freecad_cmd: Option<&str>,
    azimuth_deg: Option<f64>,
    elevation_deg: Option<f64>,
) -> CliResult<Value> {
    if let Some(value) = azimuth_deg {
        if !value.is_finite() {
            return Err(format!("--azimuth must be finite, got {value}"));
        }
    }
    if let Some(value) = elevation_deg {
        if !value.is_finite() {
            return Err(format!("--elevation must be finite, got {value}"));
        }
    }
    let mode = normalize_views(views)?;
    let bg = parse_bg(bg_raw)?;
    if width == 0 || height == 0 || width > 8192 || height > 8192 {
        return Err(format!(
            "invalid render size {width}x{height}; expected 8..=8192 per side"
        ));
    }
    let doc = load_any(input, freecad_cmd)?;
    let triangle_count: usize = doc.meshes.iter().map(|m| m.indices.len() / 3).sum();
    let frame = render_image_with_camera(
        &doc.meshes,
        width,
        height,
        &mode,
        bg,
        display_mode,
        azimuth_deg,
        elevation_deg,
    );
    let png = encode_png(width, height, &frame);
    std::fs::write(output, &png).map_err(|e| format!("failed to write {}: {e}", output.display()))?;
    Ok(json!({
        "ok": true,
        "command": "render",
        "input": input.display().to_string(),
        "output": output.display().to_string(),
        "width": width,
        "height": height,
        "views": mode,
        "bg": bg.name(),
        "mode": display_mode.name(),
        "azimuth": azimuth_deg,
        "elevation": elevation_deg,
        "mesh_count": doc.meshes.len(),
        "triangle_count": triangle_count,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use openrhino_geom::{make_box, make_cylinder};

    fn scene() -> Vec<TriMesh> {
        vec![
            make_box(4.0, 3.0, 2.0, Vec3::zero()),
            make_cylinder(1.0, 3.0, 24, Vec3::new(4.5, 0.0, -1.5)),
        ]
    }

    fn shaded_pixels(frame: &[[u8; 3]], bg: Bg) -> usize {
        frame.iter().filter(|&&px| px != bg.rgb()).count()
    }

    #[test]
    fn png_magic_ihdr_and_iend() {
        let frame = render_image(&scene(), 400, 300, "4view", Bg::Dark);
        let png = encode_png(400, 300, &frame);
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
        assert_eq!(&png[12..16], b"IHDR");
        assert_eq!(u32::from_be_bytes(png[16..20].try_into().unwrap()), 400);
        assert_eq!(u32::from_be_bytes(png[20..24].try_into().unwrap()), 300);
        assert_eq!(&png[png.len() - 8..png.len() - 4], b"IEND");
        // Stored (uncompressed) IDAT is always larger than the raw framing.
        assert!(png.len() > 400 * 300 * 3);
    }

    #[test]
    fn box_and_cylinder_produce_shaded_pixels() {
        let frame = render_image(&scene(), 400, 300, "4view", Bg::Dark);
        assert!(shaded_pixels(&frame, Bg::Dark) > 1000, "expected visible shading");
        let mut colors: Vec<[u8; 3]> =
            frame.iter().copied().filter(|&px| px != Bg::Dark.rgb()).collect();
        colors.sort_unstable();
        colors.dedup();
        assert!(colors.len() >= 8, "expected a shading gradient, got {} colors", colors.len());
    }

    fn q(x: f64, y: f64, z: f64) -> (i64, i64, i64) {
        quantize(Vec3::new(x, y, z))
    }

    #[test]
    fn crease_edges_box_sharp_only_no_diagonals() {
        // Flat-shaded split corners still share edges via quantization;
        // the 6 internal face diagonals are smooth and excluded.
        let creases = crease_edges(&make_box(4.0, 3.0, 2.0, Vec3::zero()));
        assert_eq!(creases.len(), 12, "box has exactly 12 sharp edges");
        assert!(creases.contains(&edge_key(q(-2.0, -1.5, -1.0), q(2.0, -1.5, -1.0))));
        assert!(!creases.contains(&edge_key(q(-2.0, -1.5, -1.0), q(2.0, -1.5, 1.0))));
        assert!(!creases.contains(&edge_key(q(2.0, -1.5, -1.0), q(-2.0, -1.5, 1.0))));
    }

    #[test]
    fn crease_edges_cylinder_rims_only_smooth_sides() {
        // 24 segments at 15deg steps: side joins (dot ~0.97) and quad
        // diagonals are smooth; only the 2x24 cap rims are creases.
        let creases = crease_edges(&make_cylinder(1.0, 3.0, 24, Vec3::zero()));
        assert_eq!(creases.len(), 48, "only top/bottom rims are creases");
        assert!(!creases.contains(&edge_key(q(1.0, 0.0, 0.0), q(1.0, 0.0, 3.0))));
        let a = 15.0f64.to_radians();
        let rim = edge_key(
            q(1.0, 0.0, 0.0),
            quantize(Vec3::new(a.cos(), a.sin(), 0.0)),
        );
        assert!(creases.contains(&rim), "bottom rim segment must be a crease");
    }

    #[test]
    fn crease_edges_boundary_and_flat_quad() {
        let mut quad = TriMesh::new("Quad");
        quad.positions = vec![
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [1.0, 1.0, 0.0],
            [0.0, 1.0, 0.0],
        ];
        quad.indices = vec![0, 1, 2, 0, 2, 3];
        let creases = crease_edges(&quad);
        assert_eq!(creases.len(), 4, "only the 4 boundary edges");
        assert!(!creases.contains(&edge_key(q(0.0, 0.0, 0.0), q(1.0, 1.0, 0.0))));

        let mut tri = TriMesh::new("Tri");
        tri.positions = vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];
        tri.indices = vec![0, 1, 2];
        assert_eq!(crease_edges(&tri).len(), 3, "all boundary edges drawn");
    }

    #[test]
    fn studio_lighting_key_sky_ground() {
        let key = studio_light_rgb(light_dir());
        assert!(key[0] > key[2], "warm key should favor red: {key:?}");
        let sky_dir = Vec3::new(0.55, 0.35, 0.75).normalize();
        let sky = studio_light_rgb(sky_dir);
        assert!(sky[2] > sky[0], "cool sky should favor blue: {sky:?}");
        let down = studio_light_rgb(Vec3::new(0.0, 0.0, -1.0));
        assert!(down[0] > 0.36, "ground bounce lifts undersides: {down:?}");
        assert!(down[0] < studio_light_rgb(Vec3::unit_z())[0]);
        assert!(studio_light_rgb(Vec3::unit_x()).iter().all(|c| *c >= 0.28));
    }

    #[test]
    fn single_views_and_light_bg_render() {
        for mode in ["perspective", "front", "top", "right"] {
            let frame = render_image(&scene(), 240, 180, mode, Bg::Light);
            assert!(shaded_pixels(&frame, Bg::Light) > 300, "{mode} view empty");
            let png = encode_png(240, 180, &frame);
            assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n", "{mode}");
        }
    }

    #[test]
    fn views_and_bg_parsing() {
        assert_eq!(normalize_views("4VIEW").unwrap(), "4view");
        assert_eq!(normalize_views(" perspective ").unwrap(), "perspective");
        assert_eq!(normalize_views("front").unwrap(), "front");
        assert_eq!(normalize_views("top").unwrap(), "top");
        assert!(normalize_views("bogus").is_err());
        assert_eq!(parse_bg("light").unwrap(), Bg::Light);
        assert_eq!(parse_bg("DARK").unwrap(), Bg::Dark);
        assert!(parse_bg("blue").is_err());
    }

    #[test]
    fn parse_mode_accepts_rhino_modes() {
        assert_eq!(parse_mode("shaded").unwrap(), RenderMode::Shaded);
        assert_eq!(parse_mode(" ARCTIC ").unwrap(), RenderMode::Arctic);
        assert_eq!(parse_mode("Technical").unwrap(), RenderMode::Technical);
        assert_eq!(RenderMode::Shaded.name(), "shaded");
        assert_eq!(RenderMode::Arctic.name(), "arctic");
        assert_eq!(RenderMode::Technical.name(), "technical");
        assert!(parse_mode("wireframe").is_err());
        assert!(parse_mode("").is_err());
    }

    #[test]
    fn arctic_and_technical_modes_render_distinct_outputs() {
        let shaded = render_image_with_mode(
            &scene(),
            320,
            240,
            "perspective",
            Bg::Dark,
            RenderMode::Shaded,
        );
        let arctic = render_image_with_mode(
            &scene(),
            320,
            240,
            "perspective",
            Bg::Light,
            RenderMode::Arctic,
        );
        let technical = render_image_with_mode(
            &scene(),
            320,
            240,
            "perspective",
            Bg::Light,
            RenderMode::Technical,
        );
        assert_ne!(shaded, arctic);
        assert_ne!(arctic, technical);
        assert_ne!(shaded, technical);
        // Shaded stays backwards-compatible with the historical path.
        assert_eq!(
            shaded,
            render_image(&scene(), 320, 240, "perspective", Bg::Dark)
        );
        // Arctic on a light bg uses its clean studio paper backdrop and
        // still shades a visible white-clay mesh against it.
        assert!(arctic.contains(&[234, 237, 242]));
        assert!(
            arctic
                .iter()
                .filter(|&&px| px != [234, 237, 242])
                .count()
                > 300,
            "arctic mesh should be visible on its paper backdrop"
        );
        // Technical is a flat paper fill with razor-sharp dark ink edges.
        assert!(technical.contains(&[245, 243, 238]));
        assert!(technical.contains(&[34, 38, 46]));
        assert_eq!(
            RenderMode::Arctic.backdrop_rgb(Bg::Light),
            [234, 237, 242]
        );
        assert_eq!(RenderMode::Arctic.backdrop_rgb(Bg::Dark), Bg::Dark.rgb());
    }

    #[test]
    fn empty_scene_is_a_valid_blank_png() {
        let frame = render_image(&[], 120, 90, "4view", Bg::Dark);
        let png = encode_png(120, 90, &frame);
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
    }

    #[test]
    fn translucent_glass_reveals_opaque_object_behind() {
        // Front elevation looks along +Y, so the mesh at smaller Y is
        // in front. Glass is listed FIRST to prove the 2-pass renderer
        // draws opaque geometry before blending translucent glass over
        // it, regardless of scene order.
        let mut glass = make_box(3.0, 1.0, 3.0, Vec3::new(0.0, -2.0, 0.0));
        glass.name = "Glass".to_string();
        glass.color = [30, 80, 220];
        let glass = glass.with_pbr(0.40, 0.12, 0.08);
        let mut red = make_box(4.0, 1.0, 4.0, Vec3::new(0.0, 2.0, 0.0));
        red.name = "Red Behind".to_string();
        red.color = [220, 30, 30];
        let red = red.with_opacity(1.0);
        let meshes = vec![glass, red];

        let (w, h) = (320u32, 240u32);
        let frame = render_image(&meshes, w, h, "front", Bg::Light);
        let center = frame[(h / 2) as usize * w as usize + (w / 2) as usize];
        // Center pixel: blue glass (opacity 0.40) blended over the red
        // opaque box behind it must carry BOTH channels strongly:
        // red leaks through (r high, far above the green channel) and
        // glass blue is present (b high). A pure-red pixel would have
        // b ~= g, a pure-blue pixel would have r ~= g.
        assert!(
            center[0] >= 40 && center[2] >= 40,
            "center pixel {center:?} should blend red (behind) and blue (glass)"
        );
        assert!(
            i32::from(center[0]) > i32::from(center[1]) + 20
                && i32::from(center[2]) > i32::from(center[1]) + 20,
            "center pixel {center:?} should show both red and blue over green"
        );
        // Somewhere in the frame there is also pure-ish red (the ring
        // of the larger red box outside the smaller glass pane), and
        // the blended center differs from that pure red.
        assert!(
            frame
                .iter()
                .any(|px| px[0] > 80 && px[2] < 60 && i32::from(px[0]) > i32::from(px[1]) + 30),
            "expected a pure red region outside the glass pane"
        );
        assert!(
            frame
                .iter()
                .any(|px| px[0] >= 40 && px[2] >= 40 && i32::from(px[0]) > i32::from(px[1]) + 20 && i32::from(px[2]) > i32::from(px[1]) + 20),
            "expected blended red+blue pixels where glass overlaps the red box"
        );
        // Control: the red box alone at the center is (nearly) pure red,
        // so the blue channel above really comes from the glass blend.
        let red_only = render_image(&[meshes[1].clone()], w, h, "front", Bg::Light);
        let red_center = red_only[(h / 2) as usize * w as usize + (w / 2) as usize];
        assert!(
            i32::from(center[2]) > i32::from(red_center[2]) + 20,
            "blended center {center:?} should be bluer than red-only {red_center:?}"
        );
        assert!(
            center[0] < red_center[0],
            "blended center {center:?} should be less red than red-only {red_center:?}"
        );
    }

    #[test]
    fn translucent_effective_alpha_fresnel_and_arctic_softening() {
        // Face-on glass: Fresnel ~= F0 (0.04 dielectric), so
        // eff_alpha ~= opacity + 0.04 * 0.25.
        let face_on = schlick_fresnel(1.0, 0.0);
        assert!((face_on - 0.04).abs() < 1e-9, "face-on fresnel {face_on}");
        let a = effective_alpha(0.40, face_on, RenderMode::Shaded);
        assert!((a - 0.41).abs() < 1e-6, "shaded eff_alpha {a}");
        // Grazing incidence reflects much more.
        let grazing = schlick_fresnel(0.0, 0.0);
        assert!((grazing - 1.0).abs() < 1e-9, "grazing fresnel {grazing}");
        assert!(
            effective_alpha(0.40, grazing, RenderMode::Shaded) > a + 0.2,
            "grazing glass should be far more opaque"
        );
        // Arctic softens the same alpha.
        let arctic = effective_alpha(0.40, face_on, RenderMode::Arctic);
        assert!(arctic < a, "arctic alpha {arctic} should be softer than shaded {a}");
        // Blend math: 50% white over black is mid grey.
        assert_eq!(alpha_blend([1.0, 1.0, 1.0], [0, 0, 0], 0.5), [128, 128, 128]);
        assert_eq!(alpha_blend([0.0, 0.0, 1.0], [255, 0, 0], 0.0), [255, 0, 0]);
    }

    #[test]
    fn smooth_phong_normals_interpolate_unlike_flat_shading() {
        // Barycentric Phong interpolation: unit length, and a corner
        // weight reproduces that vertex normal exactly.
        let normals = [Vec3::unit_z(), Vec3::unit_x(), Vec3::unit_y()];
        let mid = interpolated_vertex_normal(normals, 1.0 / 3.0, 1.0 / 3.0, 1.0 / 3.0)
            .expect("non-degenerate interpolation");
        assert!((mid.length() - 1.0).abs() < 1e-9, "interpolated normal {mid:?}");
        let corner = interpolated_vertex_normal(normals, 1.0, 0.0, 0.0).unwrap();
        assert!(corner.dot(normals[0]) > 1.0 - 1e-9, "corner weight {corner:?}");
        // Opposing vertex normals cancel: the caller falls back to flat.
        let opposing = [Vec3::unit_z(), Vec3::unit_z().scale(-1.0), Vec3::unit_z()];
        assert!(interpolated_vertex_normal(opposing, 0.5, 0.5, 0.0).is_none());

        // A cylinder carries smooth per-vertex normals; dropping them (or
        // desyncing the count) falls back to flat facet shading.
        let smooth = make_cylinder(1.0, 3.0, 24, Vec3::zero());
        assert!(validated_vertex_normals(&smooth, [0, 1, 2]).is_some());
        let mut flat = smooth.clone();
        flat.normals.clear();
        assert!(validated_vertex_normals(&flat, [0, 1, 2]).is_none());
        let mut desynced = smooth.clone();
        desynced.normals.pop();
        assert!(validated_vertex_normals(&desynced, [0, 1, 2]).is_none());

        let render = |meshes: &[TriMesh]| {
            render_image_with_camera(
                meshes,
                240,
                180,
                "perspective",
                Bg::Dark,
                RenderMode::Shaded,
                None,
                None,
            )
        };
        let smooth_frame = render(std::slice::from_ref(&smooth));
        let flat_frame = render(std::slice::from_ref(&flat));
        assert_ne!(
            smooth_frame, flat_frame,
            "Phong normal interpolation must differ from flat shading"
        );
        // Both still shade the same silhouette against the backdrop.
        assert!(shaded_pixels(&smooth_frame, Bg::Dark) > 300);
        assert!(shaded_pixels(&flat_frame, Bg::Dark) > 300);
    }

    #[test]
    fn camera_angle_cli_parsing_and_orbit() {
        // Absent flags stay None; finite numbers pass through trimmed.
        assert_eq!(parse_camera_angle(None, "azimuth").unwrap(), None);
        assert_eq!(parse_camera_angle(Some(" -38.5 "), "azimuth").unwrap(), Some(-38.5));
        assert_eq!(parse_camera_angle(Some("26"), "elevation").unwrap(), Some(26.0));
        // Non-numeric and non-finite values are errors naming the flag.
        let err = parse_camera_angle(Some("north"), "azimuth").unwrap_err();
        assert!(err.contains("--azimuth"), "{err}");
        let err = parse_camera_angle(Some("inf"), "elevation").unwrap_err();
        assert!(err.contains("--elevation"), "{err}");
        assert!(parse_camera_angle(Some("NaN"), "azimuth").is_err());

        // No flags keep the historical default camera untouched.
        assert!(camera_eye_dir(None, None).is_none());
        // Explicit angles orbit it: (el.cos()*az.cos(), el.cos()*az.sin(), el.sin()).
        let orbit = camera_eye_dir(Some(45.0), Some(30.0)).unwrap();
        let (az, el) = (45.0f64.to_radians(), 30.0f64.to_radians());
        assert!((orbit.length() - 1.0).abs() < 1e-9, "orbit {orbit:?}");
        assert!((orbit.x - el.cos() * az.cos()).abs() < 1e-9, "orbit {orbit:?}");
        assert!((orbit.y - el.cos() * az.sin()).abs() < 1e-9, "orbit {orbit:?}");
        assert!((orbit.z - el.sin()).abs() < 1e-9, "orbit {orbit:?}");
        // A single axis keeps the default angle of the other axis.
        let default = default_perspective_eye_dir();
        let only_az = camera_eye_dir(Some(0.0), None).unwrap();
        assert!((only_az.z - default.z).abs() < 1e-9, "elevation must be kept: {only_az:?}");
        assert!(only_az.y.abs() < 1e-9, "azimuth 0 has no Y component: {only_az:?}");
        assert!(only_az.x > 0.9, "azimuth 0 looks along +X: {only_az:?}");
        // Non-finite angles never orbit.
        assert!(camera_eye_dir(Some(f64::NAN), None).is_none());

        // Wiring: None/None is pixel-identical to the historical path, and
        // real angles move the perspective camera.
        let base = render_image_with_camera(
            &scene(),
            240,
            180,
            "perspective",
            Bg::Dark,
            RenderMode::Shaded,
            None,
            None,
        );
        assert_eq!(base, render_image(&scene(), 240, 180, "perspective", Bg::Dark));
        let orbited = render_image_with_camera(
            &scene(),
            240,
            180,
            "perspective",
            Bg::Dark,
            RenderMode::Shaded,
            Some(120.0),
            Some(15.0),
        );
        assert_ne!(base, orbited, "--azimuth/--elevation must orbit the camera");
        assert!(shaded_pixels(&orbited, Bg::Dark) > 300);
    }
}
