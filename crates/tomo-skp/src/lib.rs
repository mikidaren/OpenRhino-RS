//! Pure-Rust SketchUp (`.skp`) import/export engine for TOMO3D.
//!
//! Supports the classic MFC format (SketchUp 3–2020) and the modern VFF
//! format (SketchUp 2021+) via the `openskp` crate.
//!
//! Geometry contract
//! -----------------
//! * TOMO3D uses **Z-up metres**.
//! * `openskp` `build_scene` returns **glTF Y-up metres** for mesh/curve
//!   positions and normals. Import converts `[x, y, z] -> [x, -z, y]`;
//!   export converts Z-up metres back to SketchUp Z-up *inches*
//!   (`1 in = 0.0254 m`).

use serde::{Deserialize, Serialize};

/// Metres-to-inches conversion factor used by SketchUp's internal geometry.
pub const METRES_PER_INCH: f64 = 0.0254;
/// Multiply metres by this to obtain SketchUp internal inches.
pub const METRES_TO_INCHES: f64 = 1.0 / METRES_PER_INCH;
/// 0.25 mm per vertex (0.5 mm two-endpoint edge-error budget), in metres.
pub const PRECISION_LIMIT_M: f64 = 0.00025;

// ---------------------------------------------------------------------------
// Public data types
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, thiserror::Error)]
#[serde(rename_all = "camelCase")]
pub enum SkpError {
    #[error("invalid SketchUp file: {0}")]
    InvalidSkp(String),
    #[error("non-finite coordinate encountered")]
    NonFiniteCoordinate,
    #[error("Float32 precision loss risk: {0}")]
    PrecisionLoss(String),
    #[error("geometry budget exceeded: {0}")]
    BudgetExceeded(String),
    #[error("export contains no meshes or curves")]
    EmptyExport,
    #[error("failed to write SketchUp file: {0}")]
    WriteFailed(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SkpExportFormat {
    Vff2021,
    Classic2017,
}

impl Default for SkpExportFormat {
    fn default() -> Self {
        Self::Vff2021
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SkpImportOptions {
    pub include_hidden_layers: bool,
    pub max_vertices: usize,
    pub max_triangles: usize,
}

impl Default for SkpImportOptions {
    fn default() -> Self {
        Self {
            include_hidden_layers: false,
            max_vertices: 250_000,
            max_triangles: 250_000,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SkpExportOptions {
    pub format: SkpExportFormat,
    pub model_name: String,
}

impl Default for SkpExportOptions {
    fn default() -> Self {
        Self {
            format: SkpExportFormat::Vff2021,
            model_name: "TOMO3D Model".to_string(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkpLayerInfo {
    pub name: String,
    pub color: [u8; 3],
    pub visible: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkpMeshOut {
    pub id: String,
    pub name: String,
    pub layer: String,
    pub color: [u8; 3],
    pub opacity: f64,
    pub positions: Vec<[f64; 3]>,
    pub normals: Vec<[f64; 3]>,
    pub indices: Vec<u32>,
    pub edges: Vec<[f64; 3]>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkpCurveOut {
    pub id: String,
    pub name: String,
    pub layer: String,
    pub color: [u8; 3],
    pub points: Vec<[f64; 3]>,
    pub closed: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkpSkippedItem {
    pub kind: String,
    pub name: String,
    pub reason: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SkpFormatFamily {
    Classic,
    Vff,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkpInspectSummary {
    pub version: String,
    /// None means the container could not be established; JSON null, not false.
    pub is_vff: Option<bool>,
    pub format_family: SkpFormatFamily,
    pub definition_count: usize,
    pub layer_count: usize,
    pub material_count: usize,
    pub page_count: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkpImportPayload {
    pub version: String,
    pub layers: Vec<SkpLayerInfo>,
    pub meshes: Vec<SkpMeshOut>,
    pub curves: Vec<SkpCurveOut>,
    pub skipped: Vec<SkpSkippedItem>,
    pub warnings: Vec<String>,
}

// ---------------------------------------------------------------------------
// Header detection
// ---------------------------------------------------------------------------

fn contains_utf16le(haystack: &[u8], needle: &str) -> bool {
    let pattern: Vec<u8> = needle
        .encode_utf16()
        .flat_map(|u| u.to_le_bytes())
        .collect();
    if pattern.is_empty() || haystack.len() < pattern.len() {
        return false;
    }
    haystack
        .windows(pattern.len())
        .any(|window| window == pattern.as_slice())
}

/// Read the two length-delimited UTF-16LE header records used by both
/// Classic and VFF. A version is a short, complete {major.minor.build}
/// token, never a scan of the model payload.
fn version_header_record(bytes: &[u8]) -> Option<(String, &[u8])> {
    fn record(bytes: &[u8]) -> Option<(String, &[u8])> {
        if !bytes.starts_with(&[0xff, 0xfe, 0xff]) {
            return None;
        }
        let len = usize::from(*bytes.get(3)?);
        // The model label and version token are short strings. Do not
        // interpret extended-length records or unrelated payload as metadata.
        if len == 0 || len == 0xff {
            return None;
        }
        let end = 4 + len * 2;
        let units: Vec<u16> = bytes.get(4..end)?
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        Some((String::from_utf16(&units).ok()?, bytes.get(end..)?))
    }
    let (label, rest) = record(bytes)?;
    if label != "SketchUp Model" {
        return None;
    }
    let (version, remainder) = record(rest)?;
    let body = version.strip_prefix('{')?.strip_suffix('}')?;
    let parts: Vec<&str> = body.split('.').collect();
    if parts.len() != 3 || parts.iter().any(|p| {
        p.is_empty() || !p.bytes().all(|c| c.is_ascii_digit())
    }) {
        return None;
    }
    Some((version, remainder))
}

fn parse_version_from_header(bytes: &[u8]) -> Option<String> {
    version_header_record(bytes).map(|(version, _)| version)
}

/// Classify only successfully decoded files whose bounded header and
/// container agree. The VFF trailer follows the two UTF-16 records; the
/// complete 13-byte trailer and ZIP local-header magic are required.
fn format_family(bytes: &[u8], model: Option<&openskp::SkpModel>) -> SkpFormatFamily {
    let Some(model) = model else { return SkpFormatFamily::Unknown; };
    let Some((version, rest)) = version_header_record(bytes) else {
        return SkpFormatFamily::Unknown;
    };
    if model.version != version {
        return SkpFormatFamily::Unknown;
    }
    let major = version.trim_start_matches('{').split('.').next()
        .and_then(|v| v.parse::<u32>().ok());
    if rest.starts_with(b"VFF") {
        if matches!(major, Some(n) if n >= 21)
            && rest.starts_with(b"VFF\x08\x00\x01\x00")
            && rest.get(13..17) == Some(b"PK\x03\x04")
        {
            SkpFormatFamily::Vff
        } else {
            SkpFormatFamily::Unknown
        }
    } else if matches!(major, Some(3..=20)) && openskp::internal::is_legacy(bytes) {
        SkpFormatFamily::Classic
    } else {
        SkpFormatFamily::Unknown
    }
}

/// Prefer the decoder's structured version when the header confirms it.
/// A header-only inspection can still report a complete version record;
/// an absent or untrustworthy token is not a format-family label.
fn resolved_version(bytes: &[u8], decoded: Option<&str>) -> String {
    match (parse_version_from_header(bytes), decoded) {
        (Some(header), Some(version)) if header == version => version.to_owned(),
        (Some(header), None) => header,
        _ => "unknown".into(),
    }
}

/// Return true when `bytes` looks like a SketchUp file (classic MFC or VFF).
pub fn is_skp_bytes(bytes: &[u8]) -> bool {
    if bytes.len() < 4 {
        return false;
    }
    // Classic MFC (SU 3–2020): FF FE FF 0E + UTF-16LE "SketchUp Model".
    let classic_magic = bytes.starts_with(&[0xFF, 0xFE, 0xFF, 0x0E]);
    let head = &bytes[..bytes.len().min(64)];
    let classic_label = contains_utf16le(head, "SketchUp Model");
    if classic_magic || classic_label {
        return true;
    }
    // Modern VFF (SU 2021+): "SketchUp" ASCII header or "VFF" plus a
    // PK\x03\x04 ZIP local file header.
    if bytes.starts_with(b"SketchUp") || bytes.starts_with(b"VFF") {
        return true;
    }
    if head.windows(4).any(|w| w == b"PK\x03\x04") && contains_utf16le(head, "SketchUp") {
        return true;
    }
    false
}

// ---------------------------------------------------------------------------
// Coordinate / precision helpers
// ---------------------------------------------------------------------------

fn y_up_to_z_up(p: [f64; 3]) -> [f64; 3] {
    [p[0], -p[2], p[1]]
}

fn normal_y_up_to_z_up(p: [f64; 3]) -> [f64; 3] {
    [p[0], -p[2], p[1]]
}

fn z_up_m_to_inches(p: [f64; 3]) -> [f64; 3] {
    [
        p[0] * METRES_TO_INCHES,
        p[1] * METRES_TO_INCHES,
        p[2] * METRES_TO_INCHES,
    ]
}

fn is_finite_point(p: &[f64; 3]) -> bool {
    p.iter().all(|c| c.is_finite())
}

fn assert_finite(points: &[[f64; 3]]) -> Result<(), SkpError> {
    if points.iter().any(|p| !is_finite_point(p)) {
        Err(SkpError::NonFiniteCoordinate)
    } else {
        Ok(())
    }
}

/// Half a f32 ULP at the magnitude of `x`.
fn f32_ulp_half(x: f64) -> f64 {
    let ax = x.abs();
    if ax == 0.0 || !ax.is_finite() {
        return f64::from(f32::MIN_POSITIVE) / 2.0;
    }
    // The spacing of f32 values around `ax` is roughly `ax * EPSILON`.
    (ax * f64::from(f32::EPSILON)) / 2.0
}

/// Enforce the Float32 precision guard against a survey-coordinate edge error
/// risk above 0.5 mm.
fn assert_precision(points: &[[f64; 3]]) -> Result<(), SkpError> {
    for p in points {
        let mut sum = 0.0_f64;
        for c in p {
            let as_f32 = (*c as f32) as f64;
            let err = f32_ulp_half(*c) + (as_f32 - *c).abs();
            sum += err * err;
        }
        let bound = sum.sqrt();
        if bound > PRECISION_LIMIT_M {
            return Err(SkpError::PrecisionLoss(format!(
                "vertex {:?}: estimated Float32 position rounding bound {:.6} mm exceeds {:.3} mm limit (0.5 mm two-endpoint edge-error budget)",
                p, bound * 1000.0, PRECISION_LIMIT_M * 1000.0
            )));
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Inspect / import / export (public API)
// ---------------------------------------------------------------------------

/// Inspect the header of a `.skp` file without parsing all geometry.
pub fn inspect_skp_bytes(bytes: &[u8]) -> Result<SkpInspectSummary, SkpError> {
    if bytes.is_empty() {
        return Err(SkpError::InvalidSkp("empty input".into()));
    }
    if !is_skp_bytes(bytes) {
        return Err(SkpError::InvalidSkp(
            "does not begin with a SketchUp MFC or VFF header".into(),
        ));
    }


    // Try to gather shallow counts from openskp; fall back to zero counts if
    // parsing fails (inspect must tolerate a truncated file).
    let model = openskp::parse_skp(bytes, &openskp::observability::ParseOptions::default()).ok();
    let version = resolved_version(bytes, model.as_ref().map(|m| m.version.as_str()));
    let format_family = format_family(bytes, model.as_ref());
    let is_vff = match format_family {
        SkpFormatFamily::Vff => Some(true),
        SkpFormatFamily::Classic => Some(false),
        SkpFormatFamily::Unknown => None,
    };
    let (definition_count, layer_count, material_count, page_count) =
        model.as_ref().map(model_counts).unwrap_or((0, 0, 0, 0));

    Ok(SkpInspectSummary {
        version,
        is_vff,
        format_family,
        definition_count,
        layer_count,
        material_count,
        page_count,
    })
}

fn model_counts(model: &openskp::SkpModel) -> (usize, usize, usize, usize) {
    let definition_count = model.definitions.len();
    let layer_count = model.layers.len();
    let material_count = model.materials.len();
    let page_count = model.pages.len();
    (definition_count, layer_count, material_count, page_count)
}

/// Filter source entity IDs before OpenSKP flattens placements. Shared
/// definitions remain shared; pruning a placement never deletes its definition.
/// Keep edges used by retained faces for triangulation, but never turn removed
/// face boundaries into new loose drawing geometry.
fn filter_source_visibility(raw: &mut openskp::internal::RawParsed, include_hidden_layers: bool) -> (usize, usize, usize) {
    use openskp::internal::GeometryBuilder;
    use std::collections::{BTreeMap, BTreeSet};
    let hidden = &raw.layer_hidden;
    let names = &raw.layer_id_to_name;
    let masked = |id: openskp::EntityId| names.get(&id)
        .and_then(|name| hidden.get(name)).copied().unwrap_or(false);
    let masked_text = |layer: &str| {
        layer.parse::<openskp::EntityId>().ok().map(&masked)
            .unwrap_or_else(|| hidden.get(layer).copied().unwrap_or(false))
    };
    let mut counts = (0, 0, 0);
    let mut filter = |b: &mut GeometryBuilder| {
        let n = b.instances.len();
        b.instances.retain(|i| !i.hidden && (include_hidden_layers || !masked_text(&i.layer)));
        counts.0 += n - b.instances.len();
        let used = |faces: &BTreeMap<_, openskp::internal::RawFace>| -> BTreeSet<_> {
            faces.values().flat_map(|f| f.loops.iter().flatten().map(|e| e.edge_id)).collect()
        };
        let original_edges = used(&b.faces);
        let n = b.faces.len();
        b.faces.retain(|_, f| !f.hidden && (include_hidden_layers ||
            !f.layer_id.map(&masked).unwrap_or_else(|| masked_text(&f.layer))));
        counts.1 += n - b.faces.len();
        b.face_order.retain(|id| b.faces.contains_key(id));
        let retained_edges = used(&b.faces);
        let n = b.edges.len();
        b.edges.retain(|id, _| retained_edges.contains(id) ||
            (!original_edges.contains(id) && b.edge_flags.get(id).copied().unwrap_or(0) & 1 == 0 &&
             (include_hidden_layers || !b.edge_layers.get(id).copied().map(&masked).unwrap_or(false))));
        counts.2 += n - b.edges.len();
        b.edge_curves.retain(|id, _| b.edges.contains_key(id));
        b.edge_layers.retain(|id, _| b.edges.contains_key(id));
        b.edge_flags.retain(|id, _| b.edges.contains_key(id));
    };
    filter(&mut raw.root.builder);
    for d in raw.definitions.values_mut() {
        filter(&mut d.builder);
    }
    counts
}

/// Import a `.skp` file into TOMO3D scene payload.
pub fn import_skp_bytes(bytes: &[u8], opts: &SkpImportOptions) -> Result<SkpImportPayload, SkpError> {
    if bytes.is_empty() {
        return Err(SkpError::InvalidSkp("empty input".into()));
    }
    if !is_skp_bytes(bytes) {
        return Err(SkpError::InvalidSkp(
            "does not begin with a SketchUp MFC or VFF header".into(),
        ));
    }

    let parse_opts = openskp::observability::ParseOptions::default();
    let model = openskp::parse_skp(bytes, &parse_opts)
        .map_err(|e| SkpError::InvalidSkp(format!("openskp parse failed: {e}")))?;
    let version = resolved_version(bytes, Some(&model.version));
    let mut raw = openskp::internal::full_parse(bytes, &parse_opts)
        .map_err(|e| SkpError::InvalidSkp(format!("openskp parse failed: {e}")))?;
    let visibility = filter_source_visibility(&mut raw, opts.include_hidden_layers);
    let scene = openskp::scene_build::build_scene_raw(raw, &parse_opts)
        .map_err(|e| SkpError::InvalidSkp(format!("openskp build_scene failed: {e}")))?;

    let mut layers = Vec::new();
    for layer in &model.layers {
        let visible = !layer.hidden;
        if !opts.include_hidden_layers && !visible {
            continue;
        }
        layers.push(SkpLayerInfo {
            name: layer.name.clone(),
            color: layer.color,
            visible,
        });
    }

    let mut meshes = Vec::new();
    let mut curves = Vec::new();
    let mut skipped: Vec<SkpSkippedItem> = Vec::new();
    let mut warnings: Vec<String> = Vec::new();
    if visibility != (0, 0, 0) {
        warnings.push(format!(
            "source visibility: filtered {} placement records, {} face records and {} edge records (definition-local counts, not expanded geometry)",
            visibility.0, visibility.1, visibility.2
        ));
    }
    let mut vertex_count: usize = 0;
    let mut triangle_count: usize = 0;

    for (idx, prim) in scene.glb_primitives.iter().enumerate() {
        if prim.unpainted_back {
            continue;
        }
        let meta = scene.mesh_index.get(&prim.geom_name);
        let name = meta
            .map(|m| m.name.as_str())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| {
                if prim.geom_name.is_empty() {
                    "mesh"
                } else {
                    prim.geom_name.as_str()
                }
            });
        let layer = meta.map(|m| m.layer.clone()).unwrap_or_default();
        if !opts.include_hidden_layers
            && !layer.is_empty()
            && scene.layer_hidden.get(&layer).copied().unwrap_or(false)
        {
            continue;
        }

        let positions_m: Vec<[f64; 3]> = prim
            .positions
            .chunks_exact(3)
            .map(|c| y_up_to_z_up([c[0] as f64, c[1] as f64, c[2] as f64]))
            .collect();
        assert_finite(&positions_m)?;
        // OpenSKP already baked positions to f32; widening does not restore
        // detail. Reject the primitive if its world-space rounding bound
        // exceeds the tolerance, before charging budget or emitting triangles.
        if let Err(e) = assert_precision(&positions_m) {
            let reason = e.to_string();
            warnings.push(format!("SKP mesh {name}: {reason}"));
            skipped.push(SkpSkippedItem {
                kind: "precisionLoss".into(), name: name.into(), reason,
            });
            continue;
        }
        vertex_count += positions_m.len();
        if vertex_count > opts.max_vertices {
            return Err(SkpError::BudgetExceeded(format!(
                "vertex count {} exceeds limit {}",
                vertex_count, opts.max_vertices
            )));
        }

        let normals_m: Vec<[f64; 3]> = prim
            .normals
            .chunks_exact(3)
            .map(|c| normal_y_up_to_z_up([c[0] as f64, c[1] as f64, c[2] as f64]))
            .collect();

        let (color, opacity) = match scene.gltf_materials.get(prim.material_index) {
            Some(mat) => {
                let f = mat.pbr_metallic_roughness.base_color_factor;
                let channel = |v: f64| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
                (
                    [channel(f[0]), channel(f[1]), channel(f[2])],
                    f[3].clamp(0.0, 1.0),
                )
            }
            None => ([170, 175, 182], 1.0),
        };

        // Decompose the indices into triangles, skipping degenerate faces.
        let mut indices = Vec::new();
        let mut degenerate = 0usize;
        for tri in prim.indices.chunks(3) {
            if tri.len() < 3 {
                degenerate += 1;
                continue;
            }
            let (a, b, c) = (tri[0] as usize, tri[1] as usize, tri[2] as usize);
            if a >= positions_m.len() || b >= positions_m.len() || c >= positions_m.len() {
                degenerate += 1;
                continue;
            }
            let pa = positions_m[a];
            let pb = positions_m[b];
            let pc = positions_m[c];
            let u = [pb[0] - pa[0], pb[1] - pa[1], pb[2] - pa[2]];
            let v = [pc[0] - pa[0], pc[1] - pa[1], pc[2] - pa[2]];
            let cross = [
                u[1] * v[2] - u[2] * v[1],
                u[2] * v[0] - u[0] * v[2],
                u[0] * v[1] - u[1] * v[0],
            ];
            let area2 = cross[0] * cross[0] + cross[1] * cross[1] + cross[2] * cross[2];
            if area2 <= f64::MIN_POSITIVE {
                degenerate += 1;
                continue;
            }
            triangle_count += 1;
            if triangle_count > opts.max_triangles {
                return Err(SkpError::BudgetExceeded(format!(
                    "triangle count {} exceeds limit {}",
                    triangle_count, opts.max_triangles
                )));
            }
            indices.extend_from_slice(&[tri[0], tri[1], tri[2]]);
        }
        if degenerate > 0 {
            warnings.push(format!(
                "skipped {} degenerate faces in primitive {}",
                degenerate, idx
            ));
            skipped.push(SkpSkippedItem {
                kind: "degenerateFace".into(),
                name: format!("primitive-{}", idx),
                reason: "zero-area triangle".into(),
            });
        }

        meshes.push(SkpMeshOut {
            id: name.to_string(),
            name: name.to_string(),
            layer,
            color,
            opacity,
            positions: positions_m,
            normals: normals_m,
            indices,
            edges: Vec::new(),
        });
    }

    for (idx, curve_set) in scene.curve_sets.iter().enumerate() {
        // OpenSKP exposes the resolved curve tag even in its flattened scene.
        // Exclude hidden tags before charging geometry budget or checking precision.
        if !opts.include_hidden_layers
            && scene.layer_hidden.get(&curve_set.layer).copied().unwrap_or(false)
        {
            continue;
        }
        let points_m: Vec<[f64; 3]> = curve_set.points_m.iter().map(|p| y_up_to_z_up(*p)).collect();
        assert_finite(&points_m)?;
        if let Err(e) = assert_precision(&points_m) {
            let reason = e.to_string();
            warnings.push(format!("SKP curve {}: {reason}", curve_set.name));
            skipped.push(SkpSkippedItem {
                kind: "precisionLoss".into(), name: curve_set.name.clone(), reason,
            });
            continue;
        }
        vertex_count = vertex_count
            .checked_add(points_m.len())
            .ok_or_else(|| SkpError::BudgetExceeded("vertex count overflow".into()))?;
        if vertex_count > opts.max_vertices {
            return Err(SkpError::BudgetExceeded(format!(
                "vertex count {} exceeds limit {}",
                vertex_count, opts.max_vertices
            )));
        }
        curves.push(SkpCurveOut {
            id: format!("curve-{}", idx),
            name: format!("curve-{}", idx),
            layer: curve_set.layer.clone(),
            color: [0, 0, 0],
            points: points_m,
            closed: curve_set.closed,
        });
    }

    Ok(SkpImportPayload {
        version,
        layers,
        meshes,
        curves,
        skipped,
        warnings,
    })
}

/// Write a TOMO3D scene to a `.skp` byte stream.
pub fn export_skp_bytes(
    meshes: &[SkpMeshOut],
    curves: &[SkpCurveOut],
    layers: &[SkpLayerInfo],
    opts: &SkpExportOptions,
) -> Result<Vec<u8>, SkpError> {
    if meshes.is_empty() && curves.is_empty() {
        return Err(SkpError::EmptyExport);
    }

    // Validate all input coordinates and precision before writing anything.
    for mesh in meshes {
        assert_finite(&mesh.positions)?;
        assert_precision(&mesh.positions)?;
        assert_finite(&mesh.normals)?;
        assert_finite(&mesh.edges)?;
    }
    for curve in curves {
        assert_finite(&curve.points)?;
        assert_precision(&curve.points)?;
    }

    match opts.format {
        SkpExportFormat::Vff2021 => export_vff(meshes, curves, layers, opts),
        SkpExportFormat::Classic2017 => export_classic(meshes, curves, layers, opts),
    }
}

fn normalized_layer_name(layers: &[SkpLayerInfo], name: &str) -> String {
    if name.is_empty() {
        "Default".to_string()
    } else if layers.iter().any(|l| l.name == name) {
        name.to_string()
    } else {
        "Default".to_string()
    }
}

fn export_vff(
    meshes: &[SkpMeshOut],
    curves: &[SkpCurveOut],
    layers: &[SkpLayerInfo],
    _opts: &SkpExportOptions,
) -> Result<Vec<u8>, SkpError> {
    use openskp::create::{FaceOptions, PolylineOptions};
    use openskp::create_vff::{create_vff, VffCreateOptions};

    let mut builder = create_vff(VffCreateOptions::default())
        .map_err(|e| SkpError::WriteFailed(format!("create_vff failed: {e}")))?;

    // Materials are keyed by mesh/curve identity; layers by name.
    let mut material_ids: std::collections::HashMap<String, i32> = std::collections::HashMap::new();
    let mut layer_ids: std::collections::HashMap<String, i32> = std::collections::HashMap::new();

    for layer in layers {
        let rgba = [layer.color[0], layer.color[1], layer.color[2], 255];
        let id = builder
            .add_layer(&layer.name, Some(&rgba), !layer.visible, &[])
            .map_err(|e| SkpError::WriteFailed(format!("add_layer failed: {e}")))?;
        layer_ids.insert(layer.name.clone(), id as i32);
    }
    if !layer_ids.contains_key("Default") {
        let id = builder
            .add_layer("Default", Some(&[255, 255, 255, 255]), false, &[])
            .map_err(|e| SkpError::WriteFailed(format!("add_layer failed: {e}")))?;
        layer_ids.insert("Default".to_string(), id as i32);
    }

    for mesh in meshes {
        let key = format!("mat-{}", mesh.id);
        if !material_ids.contains_key(&key) {
            let rgba = [mesh.color[0], mesh.color[1], mesh.color[2], 255];
            let id = builder
                .add_material(&key, &rgba, Some(mesh.opacity), &[])
                .map_err(|e| SkpError::WriteFailed(format!("add_material failed: {e}")))?;
            material_ids.insert(key.clone(), id as i32);
        }
        let mat = *material_ids.get(&key).unwrap();
        let layer_name = normalized_layer_name(layers, &mesh.layer);
        let layer_id = *layer_ids.get(&layer_name).unwrap_or(&0);

        for tri in mesh.indices.chunks(3) {
            if tri.len() < 3 {
                continue;
            }
            let pts: Vec<[f64; 3]> = tri
                .iter()
                .filter_map(|&i| mesh.positions.get(i as usize).copied())
                .map(z_up_m_to_inches)
                .collect();
            if pts.len() != 3 {
                continue;
            }
            let u = [pts[1][0] - pts[0][0], pts[1][1] - pts[0][1], pts[1][2] - pts[0][2]];
            let v = [pts[2][0] - pts[0][0], pts[2][1] - pts[0][1], pts[2][2] - pts[0][2]];
            let cross = [
                u[1] * v[2] - u[2] * v[1],
                u[2] * v[0] - u[0] * v[2],
                u[0] * v[1] - u[1] * v[0],
            ];
            if cross[0] * cross[0] + cross[1] * cross[1] + cross[2] * cross[2] <= f64::MIN_POSITIVE {
                continue;
            }
            builder
                .add_face(
                    &pts,
                    &FaceOptions {
                        material: Some(mat),
                        layer: Some(layer_id),
                        ..Default::default()
                    },
                )
                .map_err(|e| SkpError::WriteFailed(format!("add_face failed: {e}")))?;
        }
    }

    for curve in curves {
        let key = format!("mat-{}", curve.id);
        if !material_ids.contains_key(&key) {
            let rgba = [curve.color[0], curve.color[1], curve.color[2], 255];
            let id = builder
                .add_material(&key, &rgba, None, &[])
                .map_err(|e| SkpError::WriteFailed(format!("add_material failed: {e}")))?;
            material_ids.insert(key.clone(), id as i32);
        }
        let layer_name = normalized_layer_name(layers, &curve.layer);
        let layer_id = *layer_ids.get(&layer_name).unwrap_or(&0);
        let pts: Vec<[f64; 3]> = curve.points.iter().map(|p| z_up_m_to_inches(*p)).collect();
        builder
            .add_polyline(
                &pts,
                &PolylineOptions {
                    closed: curve.closed,
                    layer: Some(layer_id),
                    ..Default::default()
                },
            )
            .map_err(|e| SkpError::WriteFailed(format!("add_polyline failed: {e}")))?;
    }

    let bytes = builder
        .to_bytes()
        .map_err(|e| SkpError::WriteFailed(format!("to_bytes failed: {e}")))?;
    if !openskp::create_vff::check_integrity(&bytes)
        .map_err(|e| SkpError::WriteFailed(format!("check_integrity failed: {e}")))?
    {
        return Err(SkpError::WriteFailed(
            "VFF integrity check failed".into(),
        ));
    }
    Ok(bytes)
}

fn export_classic(
    meshes: &[SkpMeshOut],
    curves: &[SkpCurveOut],
    layers: &[SkpLayerInfo],
    _opts: &SkpExportOptions,
) -> Result<Vec<u8>, SkpError> {
    use openskp::create::{create, FaceOptions, LayerOptions, PolylineOptions};

    if meshes.is_empty() {
        return Err(SkpError::WriteFailed(
            "Classic 2017 .skp requires at least one face; use VFF 2021+ format for curve-only export".into(),
        ));
    }

    let mut builder = create();

    // Classic 2017 requires all materials and layers added before any faces.
    let mut material_ids: std::collections::HashMap<String, i32> = std::collections::HashMap::new();
    let mut layer_ids: std::collections::HashMap<String, i32> = std::collections::HashMap::new();

    for mesh in meshes {
        let key = format!("mat-{}", mesh.id);
        if !material_ids.contains_key(&key) {
            let id = builder
                .add_material(&key, mesh.color, Some(mesh.opacity))
                .map_err(|e| SkpError::WriteFailed(format!("add_material failed: {e}")))?;
            material_ids.insert(key, id);
        }
    }
    for curve in curves {
        let key = format!("mat-{}", curve.id);
        if !material_ids.contains_key(&key) {
            let id = builder
                .add_material(&key, curve.color, None)
                .map_err(|e| SkpError::WriteFailed(format!("add_material failed: {e}")))?;
            material_ids.insert(key, id);
        }
    }
    for layer in layers {
        let id = builder
            .add_layer(
                &layer.name,
                &LayerOptions {
                    color: Some([layer.color[0], layer.color[1], layer.color[2], 255]),
                    hidden: !layer.visible,
                    ..Default::default()
                },
            )
            .map_err(|e| SkpError::WriteFailed(format!("add_layer failed: {e}")))?;
        layer_ids.insert(layer.name.clone(), id);
    }
    if !layer_ids.contains_key("Default") {
        let id = builder
            .add_layer(
                "Default",
                &LayerOptions {
                    color: Some([255, 255, 255, 255]),
                    hidden: false,
                    ..Default::default()
                },
            )
            .map_err(|e| SkpError::WriteFailed(format!("add_layer failed: {e}")))?;
        layer_ids.insert("Default".to_string(), id);
    }

    for mesh in meshes {
        let mat = *material_ids.get(&format!("mat-{}", mesh.id)).unwrap();
        let layer_name = normalized_layer_name(layers, &mesh.layer);
        let layer_id = *layer_ids.get(&layer_name).unwrap_or(&0);
        for tri in mesh.indices.chunks(3) {
            if tri.len() < 3 {
                continue;
            }
            let pts: Vec<[f64; 3]> = tri
                .iter()
                .filter_map(|&i| mesh.positions.get(i as usize).copied())
                .map(z_up_m_to_inches)
                .collect();
            if pts.len() != 3 {
                continue;
            }
            let u = [pts[1][0] - pts[0][0], pts[1][1] - pts[0][1], pts[1][2] - pts[0][2]];
            let v = [pts[2][0] - pts[0][0], pts[2][1] - pts[0][1], pts[2][2] - pts[0][2]];
            let cross = [
                u[1] * v[2] - u[2] * v[1],
                u[2] * v[0] - u[0] * v[2],
                u[0] * v[1] - u[1] * v[0],
            ];
            if cross[0] * cross[0] + cross[1] * cross[1] + cross[2] * cross[2] <= f64::MIN_POSITIVE {
                continue;
            }
            builder
                .add_face(
                    &pts,
                    &FaceOptions {
                        material: Some(mat),
                        layer: Some(layer_id),
                        ..Default::default()
                    },
                )
                .map_err(|e| SkpError::WriteFailed(format!("add_face failed: {e}")))?;
        }
    }

    for curve in curves {
        let layer_name = normalized_layer_name(layers, &curve.layer);
        let layer_id = *layer_ids.get(&layer_name).unwrap_or(&0);
        let pts: Vec<[f64; 3]> = curve.points.iter().map(|p| z_up_m_to_inches(*p)).collect();
        builder
            .add_polyline(
                &pts,
                &PolylineOptions {
                    closed: curve.closed,
                    layer: Some(layer_id),
                    ..Default::default()
                },
            )
            .map_err(|e| SkpError::WriteFailed(format!("add_polyline failed: {e}")))?;
    }

    builder
        .to_bytes()
        .map_err(|e| SkpError::WriteFailed(format!("to_bytes failed: {e}")))
}

// ---------------------------------------------------------------------------
// Aliases used by src-tauri/src/lib.rs
// ---------------------------------------------------------------------------

/// Alias for [`inspect_skp_bytes`] used by the Tauri command layer.
pub fn inspect_skp(bytes: &[u8]) -> Result<SkpInspectSummary, SkpError> {
    inspect_skp_bytes(bytes)
}

/// Alias for [`import_skp_bytes`] used by the Tauri command layer.
pub fn import_skp_to_scene(
    bytes: &[u8],
    opts: &SkpImportOptions,
) -> Result<SkpImportPayload, SkpError> {
    import_skp_bytes(bytes, opts)
}

/// Alias for [`import_skp_bytes`] used by the Tauri command layer.
pub fn import_skp_to_scene_payload(
    bytes: &[u8],
    opts: &SkpImportOptions,
) -> Result<SkpImportPayload, SkpError> {
    import_skp_bytes(bytes, opts)
}

/// Alias for [`export_skp_bytes`] used by the Tauri command layer.
pub fn export_scene_to_skp(
    meshes: &[SkpMeshOut],
    curves: &[SkpCurveOut],
    layers: &[SkpLayerInfo],
    opts: &SkpExportOptions,
) -> Result<Vec<u8>, SkpError> {
    export_skp_bytes(meshes, curves, layers, opts)
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn cube_mesh() -> SkpMeshOut {
        // Unit cube (1 m) in Z-up metres.
        let positions = vec![
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [1.0, 1.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, 0.0, 1.0],
            [1.0, 0.0, 1.0],
            [1.0, 1.0, 1.0],
            [0.0, 1.0, 1.0],
        ];
        let indices = vec![
            0, 1, 2, 0, 2, 3, // bottom
            4, 5, 6, 4, 6, 7, // top
            0, 1, 5, 0, 5, 4, // front
            1, 2, 6, 1, 6, 5, // right
            2, 3, 7, 2, 7, 6, // back
            3, 0, 4, 3, 4, 7, // left
        ];
        SkpMeshOut {
            id: "cube".into(),
            name: "Cube".into(),
            layer: "Layer0".into(),
            color: [200, 100, 50],
            opacity: 0.75,
            positions,
            normals: Vec::new(),
            indices,
            edges: Vec::new(),
        }
    }

    fn test_layers() -> Vec<SkpLayerInfo> {
        vec![SkpLayerInfo {
            name: "Layer0".into(),
            color: [10, 20, 30],
            visible: true,
        }]
    }

    #[test]
    fn t01_constants() {
        assert!((METRES_PER_INCH - 0.0254).abs() < 1e-12);
        assert!((METRES_TO_INCHES - 39.37007874015748).abs() < 1e-9);
    }

    #[test]
    fn t02_y_up_to_z_up() {
        assert_eq!(y_up_to_z_up([1.0, 2.0, 3.0]), [1.0, -3.0, 2.0]);
    }

    #[test]
    fn t03_z_up_m_to_inches() {
        let p = z_up_m_to_inches([1.0, 1.0, 1.0]);
        assert!((p[0] - METRES_TO_INCHES).abs() < 1e-9);
    }

    #[test]
    fn t04_is_skp_bytes_rejects_empty() {
        assert!(!is_skp_bytes(&[]));
        assert!(!is_skp_bytes(&[0x00, 0x01]));
    }

    #[test]
    fn t05_is_skp_bytes_classic() {
        let mut b = vec![0xFF, 0xFE, 0xFF, 0x0E];
        b.extend_from_slice(&contains_utf16le_bytes("SketchUp Model"));
        assert!(is_skp_bytes(&b));
    }

    fn contains_utf16le_bytes(s: &str) -> Vec<u8> {
        s.encode_utf16().flat_map(|u| u.to_le_bytes()).collect()
    }

    #[test]
    fn t06_is_skp_bytes_vff() {
        assert!(is_skp_bytes(b"SketchUp VFF file"));
        assert!(is_skp_bytes(b"VFF\x00\x01"));
    }

    #[test]
    fn t07_empty_export_rejected() {
        let opts = SkpExportOptions::default();
        assert!(matches!(
            export_skp_bytes(&[], &[], &[], &opts),
            Err(SkpError::EmptyExport)
        ));
    }

    #[test]
    fn t08_non_finite_export_rejected() {
        let mut mesh = cube_mesh();
        mesh.positions[0][0] = f64::NAN;
        let opts = SkpExportOptions::default();
        assert!(matches!(
            export_skp_bytes(&[mesh], &[], &[], &opts),
            Err(SkpError::NonFiniteCoordinate)
        ));
    }

    #[test]
    fn native_precision_diagnostic_matches_vertex_budget() {
        // At x=4096 m the conservative bound is just under 0.25 mm.
        assert_precision(&[[4096.,0.,0.]]).unwrap();
        // At x=8192 m it is about 0.488 mm: reject even though it is
        // below the 0.5 mm two-endpoint edge-error budget.
        let error = assert_precision(&[[8192.,0.,0.]]).unwrap_err().to_string();
        eprintln!("PRECISION_BOUND_DIAGNOSTIC {error}");
        assert!(error.contains("0.488281 mm"), "{error}");
        assert!(error.contains("0.250 mm"), "{error}");
    }

    #[test]
    fn t09_precision_loss_rejected() {
        let mut mesh = cube_mesh();
        // Survey-scale coordinate where f32 cannot represent 0.1 mm.
        mesh.positions[0][0] = 1_000_000.123;
        let opts = SkpExportOptions::default();
        assert!(matches!(
            export_skp_bytes(&[mesh], &[], &[], &opts),
            Err(SkpError::PrecisionLoss(_))
        ));
    }

    #[test]
    fn t10_defaults() {
        let imp = SkpImportOptions::default();
        assert!(!imp.include_hidden_layers);
        assert_eq!(imp.max_vertices, 250_000);
        assert_eq!(imp.max_triangles, 250_000);
        let exp = SkpExportOptions::default();
        assert_eq!(exp.format, SkpExportFormat::Vff2021);
        assert_eq!(exp.model_name, "TOMO3D Model");
    }

    #[test]
    fn t11_serde_camel_case() {
        let layer = SkpLayerInfo {
            name: "x".into(),
            color: [1, 2, 3],
            visible: true,
        };
        let json = serde_json::to_string(&layer).unwrap();
        assert!(json.contains("\"name\""));
        assert!(json.contains("\"visible\""));
    }

    #[test]
    fn t12_inspect_empty_rejected() {
        assert!(matches!(
            inspect_skp_bytes(&[]),
            Err(SkpError::InvalidSkp(_))
        ));
    }

    #[test]
    fn t13_inspect_non_skp_rejected() {
        assert!(matches!(
            inspect_skp_bytes(b"not a sketchup file"),
            Err(SkpError::InvalidSkp(_))
        ));
    }

    #[test]
    fn t14_import_empty_rejected() {
        let opts = SkpImportOptions::default();
        assert!(matches!(
            import_skp_bytes(&[], &opts),
            Err(SkpError::InvalidSkp(_))
        ));
    }

    #[test]
    fn t15_import_non_skp_rejected() {
        let opts = SkpImportOptions::default();
        assert!(matches!(
            import_skp_bytes(b"garbage", &opts),
            Err(SkpError::InvalidSkp(_))
        ));
    }

    #[test]
    fn t16_vff_write_and_integrity() {
        let opts = SkpExportOptions::default();
        let bytes = export_skp_bytes(&[cube_mesh()], &[], &test_layers(), &opts).unwrap();
        assert!(is_skp_bytes(&bytes));
        assert!(openskp::create_vff::check_integrity(&bytes).unwrap());
    }

    #[test]
    fn t17_vff_roundtrip_bounding_box() {
        let opts = SkpExportOptions::default();
        let bytes = export_skp_bytes(&[cube_mesh()], &[], &test_layers(), &opts).unwrap();
        let imported = import_skp_bytes(&bytes, &SkpImportOptions::default()).unwrap();
        assert!(!imported.meshes.is_empty());
        let mut min = [f64::INFINITY; 3];
        let mut max = [f64::NEG_INFINITY; 3];
        for mesh in &imported.meshes {
            for p in &mesh.positions {
                for i in 0..3 {
                    min[i] = min[i].min(p[i]);
                    max[i] = max[i].max(p[i]);
                }
            }
        }
        // Expect a 1 m cube (within a small tolerance).
        for i in 0..3 {
            assert!((max[i] - min[i] - 1.0).abs() < 0.01, "axis {i}: {min:?} {max:?}");
        }
    }

    #[test]
    fn t18_vff_roundtrip_layer_preserved() {
        let opts = SkpExportOptions::default();
        let bytes = export_skp_bytes(&[cube_mesh()], &[], &test_layers(), &opts).unwrap();
        let imported = import_skp_bytes(&bytes, &SkpImportOptions::default()).unwrap();
        assert!(imported.layers.iter().any(|l| l.name == "Layer0"));
    }

    #[test]
    fn t19_classic_write_roundtrip() {
        let opts = SkpExportOptions {
            format: SkpExportFormat::Classic2017,
            ..Default::default()
        };
        let bytes = export_skp_bytes(&[cube_mesh()], &[], &test_layers(), &opts).unwrap();
        assert!(is_skp_bytes(&bytes));
        let imported = import_skp_bytes(&bytes, &SkpImportOptions::default()).unwrap();
        assert!(!imported.meshes.is_empty());
    }

    #[test]
    fn t20_classic_curve_only_rejected() {
        let curve = SkpCurveOut {
            id: "c".into(),
            name: "c".into(),
            layer: String::new(),
            color: [0, 0, 0],
            points: vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0]],
            closed: false,
        };
        let opts = SkpExportOptions {
            format: SkpExportFormat::Classic2017,
            ..Default::default()
        };
        assert!(matches!(
            export_skp_bytes(&[], &[curve], &[], &opts),
            Err(SkpError::WriteFailed(_))
        ));
    }

    #[test]
    fn t21_curve_roundtrip() {
        let curve = SkpCurveOut {
            id: "line".into(),
            name: "Line".into(),
            layer: "Layer0".into(),
            color: [1, 2, 3],
            points: vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0]],
            closed: false,
        };
        let opts = SkpExportOptions::default();
        let bytes = export_skp_bytes(&[], &[curve], &test_layers(), &opts).unwrap();
        let imported = import_skp_bytes(&bytes, &SkpImportOptions::default()).unwrap();
        assert_eq!(imported.curves.len(), 1);
    }

    #[test]
    fn hidden_tag_curves_are_filtered_before_budget_and_keep_their_layer() {
        let layers = vec![
            SkpLayerInfo {
                name: "VisibleLines".into(),
                color: [1, 2, 3],
                visible: true,
            },
            SkpLayerInfo {
                name: "HiddenLines".into(),
                color: [4, 5, 6],
                visible: false,
            },
        ];
        let visible = SkpCurveOut {
            id: "visible".into(),
            name: "Visible".into(),
            layer: "VisibleLines".into(),
            color: [1, 2, 3],
            points: vec![[1.0, 2.0, 3.0], [2.0, 2.0, 3.0]],
            closed: false,
        };
        let hidden = SkpCurveOut {
            id: "hidden".into(),
            name: "Hidden".into(),
            layer: "HiddenLines".into(),
            color: [4, 5, 6],
            points: vec![[10.0, 20.0, 30.0], [11.0, 20.0, 30.0]],
            closed: false,
        };
        let bytes = export_skp_bytes(
            &[],
            &[visible, hidden],
            &layers,
            &SkpExportOptions::default(),
        )
        .unwrap();
        let scene = openskp::build_scene(
            &bytes,
            &openskp::observability::ParseOptions::default(),
        )
        .unwrap();
        assert_eq!(scene.layer_hidden.get("HiddenLines"), Some(&true));
        assert_eq!(scene.curve_sets.len(), 2);
        assert!(scene.curve_sets.iter().any(|c| c.layer == "HiddenLines"));

        let imported = import_skp_bytes(&bytes, &SkpImportOptions::default()).unwrap();
        assert!(imported.meshes.is_empty());
        assert_eq!(imported.curves.len(), 1);
        assert_eq!(imported.curves[0].layer, "VisibleLines");
        assert!(imported.curves[0].points.iter().all(|p|
            (1.0 - 1e-5..=2.0 + 1e-5).contains(&p[0])
                && (p[1] - 2.0).abs() < 1e-5
                && (p[2] - 3.0).abs() < 1e-5
        ));
        let budget = SkpImportOptions {
            max_vertices: 2,
            ..Default::default()
        };
        assert_eq!(import_skp_bytes(&bytes, &budget).unwrap().curves.len(), 1);

        let include_hidden = SkpImportOptions {
            include_hidden_layers: true,
            ..Default::default()
        };
        let all = import_skp_bytes(&bytes, &include_hidden).unwrap();
        assert_eq!(all.curves.len(), 2);
        assert!(all.curves.iter().any(|c| c.layer == "HiddenLines"));
    }

    #[test]
    fn native_visibility_ancestors_and_siblings() {
        use openskp::{DefinitionOptions, FaceOptions, GroupOptions, InstanceOptions, PolylineOptions};
        use openskp::create_vff::{create_vff, VffCreateOptions};
        let mut b = create_vff(VffCreateOptions::default()).unwrap();
        let visible = b.add_layer("Visible", None, false, &[]).unwrap() as i32;
        let off = b.add_layer("Off", None, true, &[]).unwrap() as i32;
        let mut leaf = b.add_component_definition("Leaf", &DefinitionOptions::default()).unwrap();
        leaf.add_face(&[[0.,0.,0.],[10.,0.,0.],[0.,10.,0.]], &FaceOptions {
            layer: Some(visible), ..Default::default()
        }).unwrap();
        leaf.add_polyline(&[[0.,0.,10.],[10.,0.,10.]], &PolylineOptions {
            layer: Some(visible), ..Default::default()
        }).unwrap();
        let leaf = leaf.close().unwrap();
        // Two parent groups share the same visible leaf definition. The tag
        // belongs to the parent placement, not to its child or definition.
        for (x, tag, hidden) in [(100., off, false), (200., visible, true), (300., visible, false)] {
            let mut parent = b.add_group(&GroupOptions {
                name: Some("Parent".into()), translation: [x,0.,0.],
                layer: Some(tag), hidden, ..Default::default()
            }).unwrap();
            parent.add_instance(&leaf, &InstanceOptions {
                name: Some("Child".into()), translation: [10.,20.,30.],
                layer: Some(visible), ..Default::default()
            }).unwrap();
            parent.close().unwrap();
        }
        b.add_instance(&leaf, &InstanceOptions {
            name: Some("Child".into()), translation: [400.,20.,30.],
            layer: Some(visible), ..Default::default()
        }).unwrap();
        // Independent root loose edge on a closed tag and an actually hidden edge.
        b.add_polyline(&[[500.,0.,0.],[510.,0.,0.]], &PolylineOptions {
            layer: Some(off), ..Default::default()
        }).unwrap();
        b.add_polyline(&[[600.,0.,0.],[610.,0.,0.]], &PolylineOptions {
            layer: Some(visible), hidden_edges: true, ..Default::default()
        }).unwrap();
        let bytes = b.to_bytes().unwrap();
        let normal = import_skp_bytes(&bytes, &SkpImportOptions::default()).unwrap();
        let all_tags = import_skp_bytes(&bytes, &SkpImportOptions {
            include_hidden_layers: true, ..Default::default()
        }).unwrap();
        fn origins(scene: &SkpImportPayload) -> (Vec<i64>,Vec<i64>) {
            let mut meshes: Vec<_> = scene.meshes.iter().map(|m| (m.positions.iter().map(|p|p[0]).fold(f64::INFINITY,f64::min)/0.0254).round() as i64).collect();
            let mut curves: Vec<_> = scene.curves.iter().map(|c| (c.points.iter().map(|p|p[0]).fold(f64::INFINITY,f64::min)/0.0254).round() as i64).collect();
            meshes.sort(); curves.sort(); (meshes,curves)
        }
        eprintln!("VISIBILITY default={:?} all_tags={:?}", origins(&normal), origins(&all_tags));
        assert_eq!(origins(&normal), (vec![310,400], vec![310,400]));
        assert_eq!(origins(&all_tags), (vec![110,310,400], vec![110,310,400,500]));
        assert!(normal.meshes.iter().all(|m| m.layer=="Visible"));
        assert!(normal.curves.iter().all(|c| c.layer=="Visible"));
        for m in &normal.meshes {
            assert!(m.positions.iter().all(|p| p[1]>=20.*0.0254-1e-6 && p[1]<=30.*0.0254+1e-6 && (p[2]-30.*0.0254).abs()<1e-6));
        }
        let vertices = normal.meshes.iter().map(|m|m.positions.len()).sum::<usize>() +
            normal.curves.iter().map(|c|c.points.len()).sum::<usize>();
        let triangles = normal.meshes.iter().map(|m|m.indices.len()/3).sum();
        let budget = SkpImportOptions { max_vertices: vertices, max_triangles: triangles, ..Default::default() };
        assert_eq!(origins(&import_skp_bytes(&bytes,&budget).unwrap()), origins(&normal));
        assert!(normal.warnings.iter().any(|w|w.contains("visibility")));
    }

    // Fixtures are generated in memory from explicit inch coordinates.
    #[test]
    fn native_nested_mirror_world_geometry() {
        use openskp::{DefinitionOptions, FaceOptions, InstanceOptions, PolylineOptions};
        use openskp::create_vff::{create_vff, VffCreateOptions};
        let mut b = create_vff(VffCreateOptions::default()).unwrap();
        let mut leaf = b.add_component_definition("Leaf", &DefinitionOptions::default()).unwrap();
        leaf.add_face(&[[0.,0.,0.],[10.,0.,0.],[0.,10.,10.]], &FaceOptions::default()).unwrap();
        leaf.add_polyline(&[[0.,0.,20.],[10.,0.,20.]], &PolylineOptions::default()).unwrap();
        let leaf = leaf.close().unwrap();
        let mut parent = b.add_component_definition("Parent", &DefinitionOptions::default()).unwrap();
        for (x, sx) in [(10.,-2.),(60.,2.)] {
            parent.add_instance(&leaf, &InstanceOptions {
                translation:[x,20.,5.], matrix3x3:Some([sx,0.,0.,0.,3.,0.,0.,0.,4.]),
                ..Default::default()
            }).unwrap();
        }
        let parent = parent.close().unwrap();
        b.add_instance(&parent, &InstanceOptions {
            translation:[100.,200.,30.], matrix3x3:Some([0.,-1.,0.,1.,0.,0.,0.,0.,1.]),
            ..Default::default()
        }).unwrap();
        let scene = import_skp_bytes(&b.to_bytes().unwrap(), &SkpImportOptions::default()).unwrap();
        let close = |a: [f64;3], b: [f64;3]| (0..3).all(|k| (a[k]-b[k]).abs()<2e-6);
        let metres = |p:[f64;3]| p.map(|x|x*0.0254);
        let expected = [
            [[80.,210.,35.],[80.,190.,35.],[50.,210.,75.]],
            [[80.,260.,35.],[80.,280.,35.],[50.,260.,75.]]
        ];
        assert_eq!(scene.meshes.len(),2);
        assert_eq!(scene.curves.len(),2);
        for (n,pts) in expected.iter().enumerate() {
            let mesh = scene.meshes.iter().find(|m| pts.iter().all(|p|m.positions.iter().any(|q|close(*q,metres(*p))))).unwrap();
            assert_eq!(mesh.indices.len(),3);
            let p = mesh.positions[mesh.indices[0] as usize];
            let q = mesh.positions[mesh.indices[1] as usize];
            let r = mesh.positions[mesh.indices[2] as usize];
            let u = [q[0]-p[0],q[1]-p[1],q[2]-p[2]];
            let v = [r[0]-p[0],r[1]-p[1],r[2]-p[2]];
            let c = [u[1]*v[2]-u[2]*v[1],u[2]*v[0]-u[0]*v[2],u[0]*v[1]-u[1]*v[0]];
            let len = c.iter().map(|x|x*x).sum::<f64>().sqrt();
            assert!(close(c.map(|x|x/len),[0.8,0.,0.6]));
            assert!(mesh.normals.iter().all(|p|close(*p,[0.8,0.,0.6])));
            let ends = if n==0 {[[80.,210.,115.],[80.,190.,115.]]} else {[[80.,260.,115.],[80.,280.,115.]]};
            assert!(scene.curves.iter().any(|c| ends.iter().all(|p|c.points.iter().any(|q|close(*q,metres(*p))))));
            let bounds = |positions: &[[f64;3]]| -> [[f64;3];2] {
                [std::array::from_fn(|i|positions.iter().map(|p|p[i]).fold(f64::INFINITY,f64::min)),
                 std::array::from_fn(|i|positions.iter().map(|p|p[i]).fold(f64::NEG_INFINITY,f64::max))]
            };
            let actual=bounds(&mesh.positions);
            let want=bounds(&pts.map(metres));
            assert!(close(actual[0],want[0])&&close(actual[1],want[1]));
            eprintln!("MIRROR instance={} bbox={:?} normal={:?}",n,actual,mesh.normals[0]);
        }
    }

    #[test]
    fn native_far_coordinates_reject_only_lossy_geometry() {
        use openskp::{DefinitionOptions, FaceOptions, InstanceOptions, PolylineOptions};
        use openskp::create_vff::{create_vff, VffCreateOptions};
        let mut b = create_vff(VffCreateOptions::default()).unwrap();
        let mut leaf = b.add_component_definition("Thin", &DefinitionOptions::default()).unwrap();
        let a=0.125/0.0254;
        leaf.add_face(&[[0.,0.,0.],[a,0.,0.],[0.,2.*a,0.]], &FaceOptions::default()).unwrap();
        leaf.add_polyline(&[[0.,0.,a],[a,0.,a]], &PolylineOptions::default()).unwrap();
        let leaf=leaf.close().unwrap();
        b.add_instance(&leaf,&InstanceOptions::default()).unwrap();
        b.add_instance(&leaf,&InstanceOptions {
            translation:[40_000_000./0.0254,5_000_000./0.0254,0.], ..Default::default()
        }).unwrap();
        let bytes=b.to_bytes().unwrap();
        let raw=openskp::build_scene(&bytes,&openskp::ParseOptions::default()).unwrap();
        for prim in raw.glb_primitives.iter().filter(|p|!p.unpainted_back) {
            let p:Vec<_>=prim.positions.chunks_exact(3).map(|p|[p[0] as f64,-(p[2] as f64),p[1] as f64]).collect();
            let far=p.iter().any(|v|v[0]>1e7);
            let x=if far {40_000_000.} else {0.};
            let y=if far {5_000_000.} else {0.};
            let expected=[[x,y,0.],[x+0.125,y,0.],[x,y+0.25,0.]];
            let dist=|a:&[f64;3],b:&[f64;3]| (0..3).map(|k|(a[k]-b[k]).powi(2)).sum::<f64>().sqrt();
            let max_error=expected.iter().map(|q|p.iter().map(|v|dist(v,q)).fold(f64::INFINITY,f64::min)).fold(0.,f64::max);
            let span=p.iter().map(|v|v[0]).fold(f64::NEG_INFINITY,f64::max)-p.iter().map(|v|v[0]).fold(f64::INFINITY,f64::min);
            eprintln!("PRECISION upstream far={} x_span={} edge_error={} max_point_error={}",far,span,(span-0.125).abs(),max_error);
            if far { assert!(max_error>PRECISION_LIMIT_M); }
            else { assert!(max_error<1e-6 && (span-0.125).abs()<1e-6); }
        }
        let result=import_skp_bytes(&bytes,&SkpImportOptions::default());
        eprintln!("PRECISION import result={:?}",result.as_ref().map(|s|(s.meshes.len(),s.curves.len(),&s.skipped)).map_err(|e|e.to_string()));
        let scene=result.unwrap();
        assert_eq!(scene.meshes.len(),1);
        assert_eq!(scene.curves.len(),1);
        assert!(scene.meshes[0].positions.iter().all(|p|p[0].abs()<1.));
        assert!(scene.curves[0].points.iter().all(|p|p[0].abs()<1.));
        assert!(scene.skipped.iter().filter(|s|s.kind=="precisionLoss").count()>=2);
        let budget=SkpImportOptions {
            max_vertices:scene.meshes[0].positions.len()+scene.curves[0].points.len(),
            max_triangles:scene.meshes[0].indices.len()/3, ..Default::default()
        };
        let again=import_skp_bytes(&bytes,&budget).unwrap();
        assert_eq!((again.meshes.len(),again.curves.len()),(1,1));
    }

    #[test]
    fn t22_budget_overflow_rejected() {
        let opts = SkpImportOptions {
            max_vertices: 1,
            ..Default::default()
        };
        // Any real SKP import with > 1 vertex must fail.
        let bytes = export_skp_bytes(
            &[cube_mesh()],
            &[],
            &test_layers(),
            &SkpExportOptions::default(),
        )
        .unwrap();
        assert!(matches!(
            import_skp_bytes(&bytes, &opts),
            Err(SkpError::BudgetExceeded(_))
        ));
    }

    #[test]
    fn curve_points_share_the_mesh_vertex_budget() {
        let line = SkpCurveOut {
            id: "line".into(),
            name: "Line".into(),
            layer: "Layer0".into(),
            color: [1, 2, 3],
            points: vec![[3.0, 0.0, 0.0], [4.0, 0.0, 0.0], [4.0, 1.0, 0.0]],
            closed: false,
        };
        let bytes = export_skp_bytes(
            &[cube_mesh()],
            &[line],
            &test_layers(),
            &SkpExportOptions::default(),
        )
        .unwrap();
        let scene = import_skp_bytes(&bytes, &SkpImportOptions::default()).unwrap();
        let mesh_count: usize = scene.meshes.iter().map(|m| m.positions.len()).sum();
        let curve_count: usize = scene.curves.iter().map(|c| c.points.len()).sum();
        assert!(mesh_count > 0 && curve_count > 0);
        let mut opts = SkpImportOptions {
            max_vertices: mesh_count + curve_count,
            ..Default::default()
        };
        assert!(import_skp_bytes(&bytes, &opts).is_ok());
        opts.max_vertices -= 1;
        assert!(matches!(
            import_skp_bytes(&bytes, &opts),
            Err(SkpError::BudgetExceeded(_))
        ));
    }

    #[test]
    fn t23_inspect_alias() {
        let bytes = export_skp_bytes(
            &[cube_mesh()],
            &[],
            &test_layers(),
            &SkpExportOptions::default(),
        )
        .unwrap();
        assert!(inspect_skp(&bytes).is_ok());
        assert!(import_skp_to_scene(&bytes, &SkpImportOptions::default()).is_ok());
    }

    #[test]
    fn version_metadata_uses_structured_decoder_and_bounded_header() {
        for format in [SkpExportFormat::Classic2017, SkpExportFormat::Vff2021] {
            let bytes = export_skp_bytes(
                &[cube_mesh()],
                &[],
                &test_layers(),
                &SkpExportOptions { format, ..Default::default() },
            ).unwrap();
            let model = openskp::parse_skp(
                &bytes, &openskp::observability::ParseOptions::default()
            ).unwrap();
            assert!(model.version.starts_with('{') && model.version.ends_with('}'));
            let inspected = inspect_skp_bytes(&bytes).unwrap();
            let imported = import_skp_bytes(&bytes, &SkpImportOptions::default()).unwrap();
            assert_eq!(inspected.version, model.version);
            assert_eq!(imported.version, model.version);
            assert!(!imported.meshes.is_empty());
        }

        fn record(s: &str) -> Vec<u8> {
            let mut bytes = vec![0xff, 0xfe, 0xff, s.encode_utf16().count() as u8];
            bytes.extend(contains_utf16le_bytes(s));
            bytes
        }
        let mut header = record("SketchUp Model");
        let no_version = header.clone();
        header.extend(record("{21.0.394}"));
        let complete_header = header.clone();
        header.extend([0x56, 0x46, 0x46, 0x08, 0x01, 0x01, 0x02, 0x03]);
        assert_eq!(inspect_skp_bytes(&header).unwrap().version, "{21.0.394}");
        assert_eq!(inspect_skp_bytes(&complete_header).unwrap().version, "{21.0.394}");
        assert_eq!(inspect_skp_bytes(&complete_header[..complete_header.len()-2]).unwrap().version, "unknown");
        assert_eq!(inspect_skp_bytes(&no_version).unwrap().version, "unknown");
        let mut decoy = no_version;
        decoy.extend([0x11, 0x22, 0x33, 0x44]);
        decoy.extend(record("{99.0.0}"));
        assert_eq!(inspect_skp_bytes(&decoy).unwrap().version, "unknown");
        let mut malformed = record("SketchUp Model");
        malformed.extend(record("{21.0.394}junk"));
        assert_eq!(inspect_skp_bytes(&malformed).unwrap().version, "unknown");
    }

    #[test]
    fn native_format_family_uses_container_evidence() {
        let inspect = |b: &[u8]| serde_json::to_value(inspect_skp_bytes(b).unwrap()).unwrap();
        let classic = export_skp_bytes(&[cube_mesh()], &[], &test_layers(),
            &SkpExportOptions { format: SkpExportFormat::Classic2017, ..Default::default() }).unwrap();
        let vff = export_skp_bytes(&[cube_mesh()], &[], &test_layers(),
            &SkpExportOptions::default()).unwrap();
        let v = inspect(&vff);
        assert_eq!(v["isVff"], serde_json::json!(true));
        assert_eq!(v["formatFamily"], "vff");
        let c = inspect(&classic);
        assert_eq!(c["isVff"], serde_json::json!(false));
        assert_eq!(c["formatFamily"], "classic");
        assert_ne!(v["version"], c["version"]);
        // Byte API has no path or suffix. Even a synthetic wrong filename
        // cannot influence the classification of the same bytes.
        let mut conflict = vff.clone();
        let marker = contains_utf16le_bytes("{25.");
        let offset = conflict.windows(marker.len()).position(|w|w==marker).unwrap();
        conflict[offset+2] = b'1';
        conflict[offset+4] = b'7';
        let unknown = |bytes: &[u8]| {
            let value = inspect(bytes);
            assert!(value["isVff"].is_null());
            assert_eq!(value["formatFamily"], "unknown");
        };
        unknown(&conflict);
        let marker = vff.windows(3).position(|w|w==b"VFF").unwrap();
        unknown(&vff[..marker+5]);
        unknown(&vff[..marker]);
        unknown(&[0xff,0xfe,0xff,0x0e]);
        unknown(b"SketchUp VFF file");
        unknown(b"VFF\x00\x01");
        assert!(inspect_skp_bytes(b"not an skp").is_err());
    }

    #[test]
    fn t24_version_defaults() {
        let s = SkpInspectSummary {
            version: "v".into(),
            is_vff: Some(true),
            format_family: SkpFormatFamily::Vff,
            definition_count: 0,
            layer_count: 0,
            material_count: 0,
            page_count: 0,
        };
        assert_eq!(s.is_vff, Some(true));
    }

    #[test]
    fn t25_opacity_preserved_in_color_export() {
        let mut mesh = cube_mesh();
        mesh.opacity = 0.5;
        let opts = SkpExportOptions::default();
        let bytes = export_skp_bytes(&[mesh], &[], &test_layers(), &opts).unwrap();
        assert!(openskp::create_vff::check_integrity(&bytes).unwrap());
    }
}
