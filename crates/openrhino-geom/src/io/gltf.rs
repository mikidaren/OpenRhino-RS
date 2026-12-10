//! Pure-Rust glTF 2.0 / GLB interchange.
//!
//! Coordinates are stored as-is (the crate's Z-up CAD convention);
//! [`import_gltf_or_glb`] applies any node transforms found in the
//! file. Mesh names become glTF mesh/material names, layer and id are
//! preserved in `extras`, and `color`/`opacity`/`roughness`/
//! `metalness` become the PBR `baseColorFactor`, `metallicFactor`
//! and `roughnessFactor` (with `alphaMode: "BLEND"` when opacity
//! is `< 0.99`).

use crate::{GeomError, TriMesh};
use serde_json::{json, Value};
use std::path::Path;

// ---------------------------------------------------------------- base64

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

fn base64_encode(data: &[u8]) -> String {
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let b0 = u32::from(chunk[0]);
        let b1 = u32::from(*chunk.get(1).unwrap_or(&0));
        let b2 = u32::from(*chunk.get(2).unwrap_or(&0));
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(B64[(n >> 18) as usize & 63] as char);
        out.push(B64[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 {
            B64[(n >> 6) as usize & 63] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            B64[n as usize & 63] as char
        } else {
            '='
        });
    }
    out
}

fn base64_val(b: u8) -> Option<u32> {
    match b {
        b'A'..=b'Z' => Some(u32::from(b - b'A')),
        b'a'..=b'z' => Some(u32::from(b - b'a') + 26),
        b'0'..=b'9' => Some(u32::from(b - b'0') + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    }
}

fn base64_decode(text: &str) -> Result<Vec<u8>, GeomError> {
    let clean: Vec<u8> = text.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    let mut out = Vec::with_capacity(clean.len() * 3 / 4);
    let mut acc: u32 = 0;
    let mut bits: u32 = 0;
    let mut padding_seen = false;
    for &b in &clean {
        if b == b'=' {
            padding_seen = true;
            continue;
        }
        if padding_seen {
            return Err(GeomError::Parse(
                "gltf: data after base64 padding".to_string(),
            ));
        }
        let v = base64_val(b)
            .ok_or_else(|| GeomError::Parse("gltf: invalid base64 character".to_string()))?;
        acc = (acc << 6) | v;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(((acc >> bits) & 0xff) as u8);
        }
    }
    if bits >= 6 {
        return Err(GeomError::Parse("gltf: truncated base64 data".to_string()));
    }
    Ok(out)
}

// ---------------------------------------------------------------- helpers

fn clamp01(value: f32, fallback: f64) -> f64 {
    if value.is_finite() {
        f64::from(value).clamp(0.0, 1.0)
    } else {
        fallback
    }
}

fn mesh_normals(mesh: &TriMesh) -> Vec<[f32; 3]> {
    if mesh.normals.len() == mesh.positions.len() && !mesh.normals.is_empty() {
        return mesh.normals.clone();
    }
    if mesh.positions.is_empty() {
        return Vec::new();
    }
    let mut tmp = mesh.clone();
    if tmp.indices.is_empty() {
        tmp.normals = vec![[0.0, 0.0, 1.0]; tmp.positions.len()];
    } else if tmp.indices.len() == tmp.positions.len() {
        tmp.compute_flat_normals();
    } else {
        tmp.compute_smooth_normals();
    }
    tmp.normals
}

/// Cleaned triangle indices: only complete triangles whose vertices
/// all exist; a soup with no usable indices becomes sequential.
fn export_indices(mesh: &TriMesh) -> Vec<u32> {
    let n = mesh.positions.len() as u32;
    let mut out: Vec<u32> = Vec::new();
    for tri in mesh.indices.chunks_exact(3) {
        if tri.iter().all(|&i| i < n) {
            out.extend_from_slice(tri);
        }
    }
    if out.is_empty() && mesh.positions.len() >= 3 {
        out = (0..mesh.positions.len() / 3 * 3).map(|i| i as u32).collect();
    }
    out
}

fn build_document(meshes: &[TriMesh], embedded: bool) -> (Value, Vec<u8>) {
    let mut bin: Vec<u8> = Vec::new();
    let mut buffer_views: Vec<Value> = Vec::new();
    let mut accessors: Vec<Value> = Vec::new();
    let mut gltf_meshes: Vec<Value> = Vec::new();
    let mut materials: Vec<Value> = Vec::new();
    let mut nodes: Vec<Value> = Vec::new();

    fn push_view(buffer_views: &mut Vec<Value>, offset: usize, len: usize, target: u32) -> usize {
        let idx = buffer_views.len();
        let mut view = json!({"buffer": 0, "byteOffset": offset, "byteLength": len});
        if len > 0 {
            view["target"] = json!(target);
        }
        buffer_views.push(view);
        idx
    }

    for mesh in meshes {
        let mat_idx = materials.len();
        let [r, g, b] = mesh.color;
        let opacity = clamp01(mesh.opacity, 1.0);
        let mat_name = if mesh.name.trim().is_empty() {
            format!("Material{mat_idx}")
        } else {
            mesh.name.clone()
        };
        let mut material = json!({
            "name": mat_name,
            "pbrMetallicRoughness": {
                "baseColorFactor": [
                    f64::from(r) / 255.0,
                    f64::from(g) / 255.0,
                    f64::from(b) / 255.0,
                    opacity
                ],
                "metallicFactor": clamp01(mesh.metalness, 0.0),
                "roughnessFactor": clamp01(mesh.roughness, 0.55)
            }
        });
        if opacity < 0.99 {
            material["alphaMode"] = json!("BLEND");
        }
        materials.push(material);

        let mesh_idx = gltf_meshes.len();
        let mesh_name = if mesh.name.trim().is_empty() {
            format!("Mesh{mesh_idx}")
        } else {
            mesh.name.clone()
        };
        let mut gltf_mesh = json!({
            "name": mesh_name,
            "extras": {"layer": mesh.layer, "id": mesh.id},
            "primitives": []
        });

        if !mesh.positions.is_empty() {
            // POSITION
            let pos_offset = bin.len();
            let mut min = [f64::INFINITY; 3];
            let mut max = [f64::NEG_INFINITY; 3];
            for p in &mesh.positions {
                for c in 0..3 {
                    bin.extend_from_slice(&p[c].to_le_bytes());
                    let v = f64::from(p[c].is_finite().then_some(p[c]).unwrap_or(0.0));
                    // write finite value actually stored
                    min[c] = min[c].min(v);
                    max[c] = max[c].max(v);
                }
            }
            let pos_len = mesh.positions.len() * 12;
            let pos_view = push_view(&mut buffer_views, pos_offset, pos_len, 34962);
            let pos_acc = accessors.len();
            accessors.push(json!({
                "bufferView": pos_view, "componentType": 5126,
                "count": mesh.positions.len(), "type": "VEC3",
                "min": min, "max": max
            }));

            // NORMAL
            let normals = mesh_normals(mesh);
            let norm_offset = bin.len();
            for p in &normals {
                for c in 0..3 {
                    let v = if p[c].is_finite() { p[c] } else { 0.0 };
                    bin.extend_from_slice(&v.to_le_bytes());
                }
            }
            let norm_view =
                push_view(&mut buffer_views, norm_offset, normals.len() * 12, 34962);
            let norm_acc = accessors.len();
            accessors.push(json!({
                "bufferView": norm_view, "componentType": 5126,
                "count": normals.len(), "type": "VEC3"
            }));

            // INDICES (uint32)
            let indices = export_indices(mesh);
            let idx_offset = bin.len();
            for i in &indices {
                bin.extend_from_slice(&i.to_le_bytes());
            }
            let idx_view =
                push_view(&mut buffer_views, idx_offset, indices.len() * 4, 34963);
            let idx_acc = accessors.len();
            accessors.push(json!({
                "bufferView": idx_view, "componentType": 5125,
                "count": indices.len(), "type": "SCALAR"
            }));

            gltf_mesh["primitives"] = json!([{
                "attributes": {"POSITION": pos_acc, "NORMAL": norm_acc},
                "indices": idx_acc,
                "material": mat_idx,
                "mode": 4
            }]);
        }
        gltf_meshes.push(gltf_mesh);
        nodes.push(json!({"mesh": mesh_idx, "name": mesh_name}));
    }

    let mut doc = json!({
        "asset": {"version": "2.0", "generator": "openrhino-geom"},
        "scene": 0,
        "scenes": [{"nodes": (0..nodes.len()).collect::<Vec<_>>()}],
        "nodes": nodes,
        "meshes": gltf_meshes,
        "materials": materials,
        "accessors": accessors,
        "bufferViews": buffer_views,
    });
    if bin.is_empty() {
        doc["buffers"] = json!([]);
    } else if embedded {
        doc["buffers"] = json!([{
            "byteLength": bin.len(),
            "uri": format!("data:application/octet-stream;base64,{}", base64_encode(&bin))
        }]);
    } else {
        doc["buffers"] = json!([{"byteLength": bin.len()}]);
    }
    (doc, bin)
}

// ---------------------------------------------------------------- export

/// Self-contained glTF 2.0 JSON with the binary buffer embedded as a
/// `data:application/octet-stream;base64,...` URI.
pub fn to_gltf_json(meshes: &[TriMesh]) -> Result<String, GeomError> {
    let (doc, _bin) = build_document(meshes, true);
    serde_json::to_string_pretty(&doc).map_err(|e| GeomError::Parse(format!("gltf: {e}")))
}

/// Writes meshes as a self-contained `.gltf` JSON file.
pub fn export_gltf(meshes: &[TriMesh], path: &Path) -> Result<(), GeomError> {
    let text = to_gltf_json(meshes)?;
    std::fs::write(path, text)?;
    Ok(())
}

/// Writes meshes as a binary GLB 2.0 file: 12-byte header
/// (`glTF` magic, version 2, total length), a JSON chunk padded
/// with spaces, and a BIN chunk padded with zeros.
pub fn export_glb(meshes: &[TriMesh], path: &Path) -> Result<(), GeomError> {
    let (doc, bin) = build_document(meshes, false);
    let mut json_bytes =
        serde_json::to_vec(&doc).map_err(|e| GeomError::Parse(format!("gltf: {e}")))?;
    while json_bytes.len() % 4 != 0 {
        json_bytes.push(b' ');
    }
    let mut bin_padded = bin.clone();
    while !bin_padded.is_empty() && bin_padded.len() % 4 != 0 {
        bin_padded.push(0);
    }
    let bin_chunk_len = if bin.is_empty() { 0 } else { bin_padded.len() };
    let total = 12 + 8 + json_bytes.len() + if bin_chunk_len > 0 { 8 + bin_chunk_len } else { 0 };

    let mut out: Vec<u8> = Vec::with_capacity(total);
    out.extend_from_slice(b"glTF");
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&(total as u32).to_le_bytes());
    out.extend_from_slice(&(json_bytes.len() as u32).to_le_bytes());
    out.extend_from_slice(&0x4E4F_534Au32.to_le_bytes()); // "JSON"
    out.extend_from_slice(&json_bytes);
    if bin_chunk_len > 0 {
        out.extend_from_slice(&(bin_chunk_len as u32).to_le_bytes());
        out.extend_from_slice(&0x004E_4942u32.to_le_bytes()); // "BIN\0"
        out.extend_from_slice(&bin_padded);
    }
    std::fs::write(path, out)?;
    Ok(())
}

// ---------------------------------------------------------------- import

fn parse_err(msg: impl Into<String>) -> GeomError {
    GeomError::Parse(format!("gltf: {}", msg.into()))
}

fn get_array<'a>(v: &'a Value, key: &str) -> Vec<Value> {
    v.get(key)
        .and_then(|x| x.as_array())
        .cloned()
        .unwrap_or_default()
}

fn as_usize(v: &Value) -> Option<usize> {
    v.as_u64()
        .and_then(|n| usize::try_from(n).ok())
        .or_else(|| v.as_f64().filter(|f| f.is_finite()).map(|f| f as usize))
}

fn as_f64_num(v: &Value) -> Option<f64> {
    v.as_f64()
}

fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or("");
            if let Ok(n) = u8::from_str_radix(hex, 16) {
                out.push(n);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn resolve_buffers(
    doc: &Value,
    glb_bin: Option<&[u8]>,
    base_dir: Option<&Path>,
) -> Result<Vec<Vec<u8>>, GeomError> {
    let mut buffers = Vec::new();
    for (idx, buf) in get_array(doc, "buffers").iter().enumerate() {
        let declared = buf.get("byteLength").and_then(as_usize);
        let mut data: Vec<u8> = match buf.get("uri").and_then(|u| u.as_str()) {
            Some(uri) if uri.starts_with("data:") => {
                let payload = uri
                    .split_once(',')
                    .map(|(_, rest)| rest)
                    .ok_or_else(|| parse_err(format!("buffer {idx}: malformed data URI")))?;
                if !uri[..uri.find(',').unwrap_or(0)].contains("base64") {
                    return Err(parse_err(format!(
                        "buffer {idx}: only base64 data URIs are supported"
                    )));
                }
                base64_decode(payload)?
            }
            Some(uri) => {
                let name = uri
                    .strip_prefix("file://")
                    .unwrap_or(uri)
                    .trim_start_matches('/');
                // Keep plain relative names intact; only strip a
                // leading '/' left over from a bare file:// URI.
                let decoded = percent_decode(if uri.starts_with("file://") {
                    name
                } else {
                    uri
                });
                let p = Path::new(&decoded);
                let full = if p.is_absolute() {
                    p.to_path_buf()
                } else {
                    match base_dir {
                        Some(dir) => dir.join(p),
                        None => p.to_path_buf(),
                    }
                };
                std::fs::read(&full)?
            }
            None => glb_bin
                .ok_or_else(|| parse_err(format!("buffer {idx}: no uri and no GLB BIN chunk")))?
                .to_vec(),
        };
        if let Some(len) = declared {
            if len > data.len() {
                return Err(parse_err(format!(
                    "buffer {idx}: byteLength {len} exceeds data length {}",
                    data.len()
                )));
            }
            data.truncate(len);
        }
        buffers.push(data);
    }
    Ok(buffers)
}

fn read_accessor(doc: &Value, buffers: &[Vec<u8>], idx: usize) -> Result<Vec<f64>, GeomError> {
    let accessors = get_array(doc, "accessors");
    let accessor = accessors
        .get(idx)
        .ok_or_else(|| parse_err(format!("accessor {idx} out of range")))?;
    let view_idx = accessor
        .get("bufferView")
        .and_then(as_usize)
        .ok_or_else(|| parse_err(format!("accessor {idx}: missing bufferView")))?;
    let views = get_array(doc, "bufferViews");
    let view = views
        .get(view_idx)
        .ok_or_else(|| parse_err(format!("bufferView {view_idx} out of range")))?;
    let buffer_idx = view.get("buffer").and_then(as_usize).unwrap_or(0);
    let buffer = buffers
        .get(buffer_idx)
        .ok_or_else(|| parse_err(format!("buffer {buffer_idx} out of range")))?;

    let component_type: i64 = accessor
        .get("componentType")
        .and_then(|v| v.as_i64().or_else(|| v.as_u64().map(|n| n as i64)))
        .ok_or_else(|| parse_err(format!("accessor {idx}: missing componentType")))?;
    let comp_count: usize = match accessor.get("type").and_then(|v| v.as_str()) {
        Some("SCALAR") => 1,
        Some("VEC2") => 2,
        Some("VEC3") => 3,
        Some("VEC4") => 4,
        Some("MAT2") => 4,
        Some("MAT3") => 9,
        Some("MAT4") => 16,
        _ => 1,
    };
    let comp_size: usize = match component_type {
        5120 | 5121 => 1,
        5122 | 5123 => 2,
        5125 | 5126 => 4,
        _ => return Err(parse_err(format!("accessor {idx}: unsupported componentType {component_type}"))),
    };
    let normalized = accessor
        .get("normalized")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let count = accessor.get("count").and_then(as_usize).unwrap_or(0);
    let elem_size = comp_size * comp_count;
    let stride = view
        .get("byteStride")
        .and_then(as_usize)
        .filter(|s| *s >= elem_size)
        .unwrap_or(elem_size);
    let base = view.get("byteOffset").and_then(as_usize).unwrap_or(0)
        + accessor.get("byteOffset").and_then(as_usize).unwrap_or(0);

    let mut out: Vec<f64> = Vec::new();
    for i in 0..count {
        for c in 0..comp_count {
            let off = base + i * stride + c * comp_size;
            let slice = buffer
                .get(off..off + comp_size)
                .ok_or_else(|| parse_err(format!("accessor {idx}: data out of bounds")))?;
            let value: f64 = match component_type {
                5120 => f64::from(i8::from_le_bytes(slice.try_into().unwrap())),
                5121 => f64::from(slice[0]),
                5122 => f64::from(i16::from_le_bytes(slice.try_into().unwrap())),
                5123 => f64::from(u16::from_le_bytes(slice.try_into().unwrap())),
                5125 => f64::from(u32::from_le_bytes(slice.try_into().unwrap())),
                5126 => f64::from(f32::from_le_bytes(slice.try_into().unwrap())),
                _ => unreachable!(),
            };
            let value = if normalized && component_type != 5126 {
                match component_type {
                    5120 => (value / 127.0).clamp(-1.0, 1.0),
                    5121 => value / 255.0,
                    5122 => (value / 32767.0).clamp(-1.0, 1.0),
                    5123 => value / 65535.0,
                    _ => value,
                }
            } else {
                value
            };
            out.push(value);
        }
    }
    Ok(out)
}

// Column-major 4x4 (glTF order).
type Mat4 = [f64; 16];
const MAT_IDENTITY: Mat4 = [
    1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
];

fn mat_mul(a: &Mat4, b: &Mat4) -> Mat4 {
    let mut out = [0.0f64; 16];
    for col in 0..4 {
        for row in 0..4 {
            let mut sum = 0.0;
            for k in 0..4 {
                sum += a[k * 4 + row] * b[col * 4 + k];
            }
            out[col * 4 + row] = sum;
        }
    }
    out
}

fn node_transform(node: &Value) -> Mat4 {
    if let Some(m) = node.get("matrix").and_then(|v| v.as_array()) {
        if m.len() == 16 {
            let mut out = [0.0f64; 16];
            for (i, v) in m.iter().enumerate() {
                out[i] = as_f64_num(v).unwrap_or(0.0);
            }
            return out;
        }
    }
    let vec3 = |key: &str, fallback: [f64; 3]| -> [f64; 3] {
        let mut r = fallback;
        if let Some(a) = node.get(key).and_then(|v| v.as_array()) {
            for i in 0..3.min(a.len()) {
                r[i] = as_f64_num(&a[i]).unwrap_or(r[i]);
            }
        }
        r
    };
    let t = vec3("translation", [0.0, 0.0, 0.0]);
    let s = vec3("scale", [1.0, 1.0, 1.0]);
    let mut q = [0.0, 0.0, 0.0, 1.0];
    if let Some(a) = node.get("rotation").and_then(|v| v.as_array()) {
        for i in 0..4.min(a.len()) {
            q[i] = as_f64_num(&a[i]).unwrap_or(q[i]);
        }
    }
    let len = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
    let (x, y, z, w) = if len > 0.0 && len.is_finite() {
        (q[0] / len, q[1] / len, q[2] / len, q[3] / len)
    } else {
        (0.0, 0.0, 0.0, 1.0)
    };
    // Rotation rows.
    let r = [
        [1.0 - 2.0 * (y * y + z * z), 2.0 * (x * y - w * z), 2.0 * (x * z + w * y)],
        [2.0 * (x * y + w * z), 1.0 - 2.0 * (x * x + z * z), 2.0 * (y * z - w * x)],
        [2.0 * (x * z - w * y), 2.0 * (y * z + w * x), 1.0 - 2.0 * (x * x + y * y)],
    ];
    let mut out = [0.0f64; 16];
    for col in 0..3 {
        for row in 0..3 {
            out[col * 4 + row] = r[row][col] * s[col];
        }
    }
    out[12] = t[0];
    out[13] = t[1];
    out[14] = t[2];
    out[15] = 1.0;
    out
}

fn transform_point(m: &Mat4, p: [f32; 3]) -> [f32; 3] {
    let (x, y, z) = (f64::from(p[0]), f64::from(p[1]), f64::from(p[2]));
    [
        (m[0] * x + m[4] * y + m[8] * z + m[12]) as f32,
        (m[1] * x + m[5] * y + m[9] * z + m[13]) as f32,
        (m[2] * x + m[6] * y + m[10] * z + m[14]) as f32,
    ]
}

fn transform_normal(m: &Mat4, n: [f32; 3]) -> [f32; 3] {
    // A = upper 3x3; normal matrix = cofactor(A) / det(A).
    let a: [[f64; 3]; 3] = [
        [m[0], m[4], m[8]],
        [m[1], m[5], m[9]],
        [m[2], m[6], m[10]],
    ];
    let cof = [
        [
            a[1][1] * a[2][2] - a[1][2] * a[2][1],
            -(a[1][0] * a[2][2] - a[1][2] * a[2][0]),
            a[1][0] * a[2][1] - a[1][1] * a[2][0],
        ],
        [
            -(a[0][1] * a[2][2] - a[0][2] * a[2][1]),
            a[0][0] * a[2][2] - a[0][2] * a[2][0],
            -(a[0][0] * a[2][1] - a[0][1] * a[2][0]),
        ],
        [
            a[0][1] * a[1][2] - a[0][2] * a[1][1],
            -(a[0][0] * a[1][2] - a[0][2] * a[1][0]),
            a[0][0] * a[1][1] - a[0][1] * a[1][0],
        ],
    ];
    let det = a[0][0] * cof[0][0] + a[0][1] * cof[0][1] + a[0][2] * cof[0][2];
    let (nx, ny, nz) = (f64::from(n[0]), f64::from(n[1]), f64::from(n[2]));
    let (mut x, mut y, mut z) = if det.abs() > 1e-18 && det.is_finite() {
        (
            (cof[0][0] * nx + cof[0][1] * ny + cof[0][2] * nz) / det,
            (cof[1][0] * nx + cof[1][1] * ny + cof[1][2] * nz) / det,
            (cof[2][0] * nx + cof[2][1] * ny + cof[2][2] * nz) / det,
        )
    } else {
        (
            a[0][0] * nx + a[0][1] * ny + a[0][2] * nz,
            a[1][0] * nx + a[1][1] * ny + a[1][2] * nz,
            a[2][0] * nx + a[2][1] * ny + a[2][2] * nz,
        )
    };
    let len = (x * x + y * y + z * z).sqrt();
    if len > 0.0 && len.is_finite() {
        x /= len;
        y /= len;
        z /= len;
    }
    [x as f32, y as f32, z as f32]
}

fn visit_node(
    doc: &Value,
    nodes: &[Value],
    idx: usize,
    parent: &Mat4,
    depth: usize,
    out: &mut Vec<(usize, Mat4)>,
) {
    if depth > nodes.len() + 1 {
        return; // malformed cycle guard
    }
    let Some(node) = nodes.get(idx) else { return };
    let world = mat_mul(parent, &node_transform(node));
    if let Some(mesh_idx) = node.get("mesh").and_then(as_usize) {
        out.push((mesh_idx, world));
    }
    for child in get_array(node, "children") {
        if let Some(ci) = as_usize(&child) {
            visit_node(doc, nodes, ci, &world, depth + 1, out);
        }
    }
}

fn collect_instances(doc: &Value) -> Vec<(usize, Mat4)> {
    let nodes = get_array(doc, "nodes");
    let n_meshes = get_array(doc, "meshes").len();
    let has_ref = nodes.iter().any(|n| n.get("mesh").is_some());
    if !has_ref {
        return (0..n_meshes).map(|i| (i, MAT_IDENTITY)).collect();
    }
    let mut child_set: Vec<usize> = Vec::new();
    for node in &nodes {
        for child in get_array(node, "children") {
            if let Some(ci) = as_usize(&child) {
                child_set.push(ci);
            }
        }
    }
    let mut roots: Vec<usize> = Vec::new();
    let scene_idx = doc.get("scene").and_then(as_usize).unwrap_or(0);
    let scenes = get_array(doc, "scenes");
    if let Some(scene_nodes) = scenes
        .get(scene_idx)
        .and_then(|s| s.get("nodes"))
        .and_then(|n| n.as_array())
    {
        for n in scene_nodes {
            if let Some(i) = as_usize(n) {
                roots.push(i);
            }
        }
    }
    if roots.is_empty() {
        roots = (0..nodes.len()).filter(|i| !child_set.contains(i)).collect();
    }
    if roots.is_empty() {
        roots = (0..nodes.len()).collect();
    }
    let mut out = Vec::new();
    for r in roots {
        visit_node(doc, &nodes, r, &MAT_IDENTITY, 0, &mut out);
    }
    if out.is_empty() {
        return (0..n_meshes).map(|i| (i, MAT_IDENTITY)).collect();
    }
    out
}

fn import_document(
    doc: &Value,
    glb_bin: Option<&[u8]>,
    base_dir: Option<&Path>,
) -> Result<Vec<TriMesh>, GeomError> {
    let buffers = resolve_buffers(doc, glb_bin, base_dir)?;
    let gltf_meshes = get_array(doc, "meshes");
    let materials = get_array(doc, "materials");
    let mut result: Vec<TriMesh> = Vec::new();

    for (mesh_idx, transform) in collect_instances(doc) {
        let Some(mesh_json) = gltf_meshes.get(mesh_idx) else {
            continue;
        };
        let name = mesh_json
            .get("name")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| format!("Mesh{mesh_idx}"));
        let mut tri = TriMesh::new(name);
        if let Some(extras) = mesh_json.get("extras") {
            if let Some(layer) = extras.get("layer").and_then(|v| v.as_str()) {
                if !layer.is_empty() {
                    tri.layer = layer.to_string();
                }
            }
            if let Some(id) = extras.get("id").and_then(|v| v.as_str()) {
                if !id.is_empty() {
                    tri.id = id.to_string();
                }
            }
        }

        let identity = transform == MAT_IDENTITY;
        let mut normals_complete = true;
        let mut material_idx: Option<usize> = None;

        for prim in get_array(mesh_json, "primitives") {
            if material_idx.is_none() {
                material_idx = prim.get("material").and_then(as_usize);
            }
            let mode = prim.get("mode").and_then(as_usize).unwrap_or(4);
            if mode > 6 || mode == 0 || mode == 1 || mode == 2 || mode == 3 {
                // Points / lines / adjacency modes carry no triangles.
                if mode != 4 && mode != 5 && mode != 6 {
                    continue;
                }
            }
            let Some(attrs) = prim.get("attributes") else {
                continue;
            };
            let Some(pos_acc) = attrs.get("POSITION").and_then(as_usize) else {
                continue;
            };
            let raw = read_accessor(doc, &buffers, pos_acc)?;
            let mut positions: Vec<[f32; 3]> = raw
                .chunks_exact(3)
                .map(|c| [c[0] as f32, c[1] as f32, c[2] as f32])
                .collect();
            if !identity {
                positions = positions.iter().map(|p| transform_point(&transform, *p)).collect();
            }

            let prim_normals: Option<Vec<[f32; 3]>> =
                match attrs.get("NORMAL").and_then(as_usize) {
                    Some(na) => {
                        let nraw = read_accessor(doc, &buffers, na)?;
                        Some(
                            nraw.chunks_exact(3)
                                .map(|c| [c[0] as f32, c[1] as f32, c[2] as f32])
                                .collect(),
                        )
                    }
                    None => None,
                };
            let prim_normals: Option<Vec<[f32; 3]>> = prim_normals.map(|mut ns| {
                if !identity {
                    ns = ns.iter().map(|n| transform_normal(&transform, *n)).collect();
                }
                ns
            });

            let local_count = positions.len();
            let local_indices: Vec<u32> = match prim.get("indices").and_then(as_usize) {
                Some(ia) => {
                    let iraw = read_accessor(doc, &buffers, ia)?;
                    let seq: Vec<u32> = iraw
                        .iter()
                        .map(|v| if *v >= u32::MAX as f64 { u32::MAX } else { *v as u32 })
                        .filter(|i| (*i as usize) < local_count.max(1) || local_count == 0)
                        .collect();
                    match mode {
                        5 => {
                            // Triangle strip.
                            let mut tris = Vec::new();
                            for (i, w) in seq.windows(3).enumerate() {
                                let t = if i % 2 == 0 {
                                    [w[0], w[1], w[2]]
                                } else {
                                    [w[1], w[0], w[2]]
                                };
                                tris.extend_from_slice(&t);
                            }
                            tris
                        }
                        6 => {
                            // Triangle fan.
                            let mut tris = Vec::new();
                            for w in seq.windows(3).skip(1) {
                                tris.extend_from_slice(&[seq[0], w[0], w[1]]);
                            }
                            tris
                        }
                        _ => seq,
                    }
                }
                None => (0..local_count / 3 * 3).map(|i| i as u32).collect(),
            };

            let offset = tri.positions.len() as u32;
            match &prim_normals {
                Some(ns) if ns.len() == local_count => tri.normals.extend_from_slice(ns),
                _ => {
                    normals_complete = false;
                    tri.normals.extend(std::iter::repeat_n([0.0, 0.0, 1.0], local_count));
                }
            }
            tri.positions.extend_from_slice(&positions);
            tri.indices
                .extend(local_indices.iter().map(|i| i + offset));
        }

        if let Some(mi) = material_idx {
            if let Some(mat) = materials.get(mi) {
                let pbr = mat.get("pbrMetallicRoughness");
                let getf = |key: &str, default: f64| -> f64 {
                    pbr.and_then(|p| p.get(key))
                        .and_then(as_f64_num)
                        .filter(|v| v.is_finite())
                        .unwrap_or(default)
                };
                if let Some(bcf) = pbr
                    .and_then(|p| p.get("baseColorFactor"))
                    .and_then(|v| v.as_array())
                {
                    let comp = |i: usize, fallback: f64| -> f64 {
                        bcf.get(i)
                            .and_then(as_f64_num)
                            .filter(|v| v.is_finite())
                            .unwrap_or(fallback)
                            .clamp(0.0, 1.0)
                    };
                    tri.color = [
                        (comp(0, 1.0) * 255.0).round() as u8,
                        (comp(1, 1.0) * 255.0).round() as u8,
                        (comp(2, 1.0) * 255.0).round() as u8,
                    ];
                    tri.opacity = comp(3, 1.0) as f32;
                }
                tri.roughness = getf("roughnessFactor", 1.0) as f32;
                tri.metalness = getf("metallicFactor", 1.0) as f32;
                // Re-apply the crate's mesh invariant for opacity.
                if tri.opacity.is_finite() {
                    tri.opacity = tri.opacity.clamp(0.02, 1.0);
                } else {
                    tri.opacity = 1.0;
                }
                tri.roughness = if tri.roughness.is_finite() {
                    tri.roughness.clamp(0.0, 1.0)
                } else {
                    0.55
                };
                tri.metalness = if tri.metalness.is_finite() {
                    tri.metalness.clamp(0.0, 1.0)
                } else {
                    0.0
                };
            }
        }

        if !tri.positions.is_empty() && (!normals_complete || tri.normals.len() != tri.positions.len()) {
            if tri.indices.len() == tri.positions.len() && !tri.indices.is_empty() {
                tri.compute_flat_normals();
            } else if !tri.indices.is_empty() {
                tri.compute_smooth_normals();
            } else {
                tri.normals = vec![[0.0, 0.0, 1.0]; tri.positions.len()];
            }
        }
        result.push(tri);
    }
    Ok(result)
}

/// Imports meshes from a `.gltf` (embedded base64 or external
/// `.bin` buffer) or a binary `.glb` file. Detection is by the
/// `glTF` magic, not only by extension.
pub fn import_gltf_or_glb(path: &Path) -> Result<Vec<TriMesh>, GeomError> {
    let bytes = std::fs::read(path)?;
    let base_dir = path.parent().map(Path::to_path_buf);
    if bytes.len() >= 12 && &bytes[0..4] == b"glTF" {
        let version = u32::from_le_bytes(bytes[4..8].try_into().unwrap());
        if version != 2 {
            return Err(parse_err(format!("unsupported GLB version {version}")));
        }
        let declared = u32::from_le_bytes(bytes[8..12].try_into().unwrap()) as usize;
        if declared > bytes.len() {
            return Err(parse_err("GLB declared length exceeds file size"));
        }
        let limit = if declared >= 12 { declared } else { bytes.len() };
        let mut json_value: Option<Value> = None;
        let mut bin_chunk: Option<Vec<u8>> = None;
        let mut offset = 12usize;
        while offset + 8 <= limit {
            let chunk_len =
                u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap()) as usize;
            let chunk_type =
                u32::from_le_bytes(bytes[offset + 4..offset + 8].try_into().unwrap());
            let start = offset + 8;
            let end = start
                .checked_add(chunk_len)
                .filter(|e| *e <= limit)
                .ok_or_else(|| parse_err("GLB chunk exceeds file size"))?;
            let payload = &bytes[start..end];
            match chunk_type {
                0x4E4F_534A => {
                    // "JSON"
                    json_value = Some(
                        serde_json::from_slice::<Value>(payload)
                            .map_err(|e| parse_err(format!("invalid JSON chunk: {e}")))?,
                    );
                }
                0x004E_4942 => {
                    // "BIN\0"
                    bin_chunk = Some(payload.to_vec());
                }
                _ => {}
            }
            offset = end;
        }
        let doc = json_value.ok_or_else(|| parse_err("GLB missing JSON chunk"))?;
        import_document(&doc, bin_chunk.as_deref(), base_dir.as_deref())
    } else {
        let text = String::from_utf8(bytes)
            .map_err(|e| parse_err(format!("invalid UTF-8 glTF: {e}")))?;
        let doc: Value = serde_json::from_str(&text)
            .map_err(|e| parse_err(format!("invalid glTF JSON: {e}")))?;
        import_document(&doc, None, base_dir.as_deref())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{make_box, Vec3};

    fn temp_path(stem: &str, ext: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!(
            "openrhino_gltf_{}_{}.{}",
            std::process::id(),
            stem,
            ext
        ))
    }

    fn sample_meshes() -> Vec<TriMesh> {
        let mut a = make_box(2.0, 3.0, 4.0, Vec3::new(1.0, 2.0, 3.0));
        a.name = "Bronze Box".to_string();
        a.layer = "Metals".to_string();
        a.color = [184, 115, 51];
        a.opacity = 0.42;
        a.roughness = 0.3;
        a.metalness = 0.9;
        let mut b = make_box(1.0, 1.0, 1.0, Vec3::new(6.0, 0.0, 0.0));
        b.name = "Slate".to_string();
        b.layer = "Stone".to_string();
        b.color = [112, 128, 144];
        vec![a, b]
    }

    fn assert_meshes_close(got: &[TriMesh], expected: &[TriMesh]) {
        assert_eq!(got.len(), expected.len());
        for (g, e) in expected.iter().zip(got.iter()) {
            assert_eq!(g.name, e.name);
            assert_eq!(g.layer, e.layer);
            assert_eq!(g.color, e.color);
            assert_eq!(g.positions.len(), e.positions.len());
            assert_eq!(g.indices, e.indices);
            for (gp, ep) in g.positions.iter().zip(e.positions.iter()) {
                for c in 0..3 {
                    assert!((gp[c] - ep[c]).abs() < 1e-5, "pos {gp:?} vs {ep:?}");
                }
            }
            assert!((g.opacity - e.opacity).abs() < 1e-5, "opacity");
            assert!((g.roughness - e.roughness).abs() < 1e-5, "roughness");
            assert!((g.metalness - e.metalness).abs() < 1e-5, "metalness");
            assert_eq!(g.normals.len(), g.positions.len());
        }
    }

    #[test]
    fn gltf_json_structure_and_base64() {
        let meshes = sample_meshes();
        let text = to_gltf_json(&meshes).unwrap();
        let doc: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(doc["asset"]["version"], "2.0");
        assert_eq!(doc["meshes"].as_array().unwrap().len(), 2);
        let uri = doc["buffers"][0]["uri"].as_str().unwrap();
        assert!(uri.starts_with("data:application/octet-stream;base64,"), "{uri}");
        let decoded = base64_decode(uri.split(',').nth(1).unwrap()).unwrap();
        assert_eq!(decoded.len(), doc["buffers"][0]["byteLength"].as_u64().unwrap() as usize);
        // POSITION accessor carries min/max.
        let pos = &doc["accessors"][0];
        assert_eq!(pos["type"], "VEC3");
        assert_eq!(pos["componentType"], 5126);
        assert!(pos.get("min").is_some() && pos.get("max").is_some());
        // Translucent first material gets BLEND + PBR factors.
        let mat = &doc["materials"][0];
        assert_eq!(mat["alphaMode"], "BLEND");
        let pbr = &mat["pbrMetallicRoughness"];
        let bcf = pbr["baseColorFactor"].as_array().unwrap();
        assert!((bcf[0].as_f64().unwrap() - 184.0 / 255.0).abs() < 1e-9);
        assert!((bcf[3].as_f64().unwrap() - 0.42).abs() < 1e-6);
        assert!((pbr["metallicFactor"].as_f64().unwrap() - 0.9).abs() < 1e-6);
        assert!((pbr["roughnessFactor"].as_f64().unwrap() - 0.3).abs() < 1e-6);
    }

    #[test]
    fn gltf_file_round_trip() {
        let meshes = sample_meshes();
        let path = temp_path("roundtrip", "gltf");
        export_gltf(&meshes, &path).unwrap();
        let imported = import_gltf_or_glb(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_meshes_close(&imported, &meshes);
    }

    #[test]
    fn glb_round_trip_and_magic() {
        let meshes = sample_meshes();
        let path = temp_path("glb", "glb");
        export_glb(&meshes, &path).unwrap();
        let bytes = std::fs::read(&path).unwrap();
        assert_eq!(&bytes[0..4], b"glTF");
        assert_eq!(u32::from_le_bytes(bytes[4..8].try_into().unwrap()), 2);
        assert_eq!(
            u32::from_le_bytes(bytes[8..12].try_into().unwrap()) as usize,
            bytes.len()
        );
        // First chunk is JSON.
        let json_len = u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
        assert_eq!(&bytes[16..20], b"JSON");
        assert_eq!(json_len % 4, 0);
        let doc: Value =
            serde_json::from_slice(&bytes[20..20 + json_len]).unwrap();
        assert_eq!(doc["asset"]["version"], "2.0");
        // Second chunk is BIN when data present.
        let bin_at = 20 + json_len;
        assert_eq!(u32::from_le_bytes(bytes[bin_at + 4..bin_at + 8].try_into().unwrap()), 0x004E_4942);

        let imported = import_gltf_or_glb(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_meshes_close(&imported, &meshes);
    }

    #[test]
    fn glb_opaque_material_has_no_blend() {
        let mut mesh = make_box(1.0, 1.0, 1.0, Vec3::zero());
        mesh.opacity = 1.0;
        let text = to_gltf_json(&[mesh]).unwrap();
        let doc: Value = serde_json::from_str(&text).unwrap();
        assert!(doc["materials"][0].get("alphaMode").is_none());
        let bcf = doc["materials"][0]["pbrMetallicRoughness"]["baseColorFactor"]
            .as_array()
            .unwrap();
        assert!((bcf[3].as_f64().unwrap() - 1.0).abs() < 1e-9);
    }

    #[test]
    fn gltf_external_buffer_import() {
        // Hand-built .gltf referencing an external .bin with one
        // triangle: positions (0,0,0) (2,0,0) (0,3,0), normal +Y,
        // indices u16 0,1,2.
        let mut bin: Vec<u8> = Vec::new();
        for v in [0f32, 0.0, 0.0, 2.0, 0.0, 0.0, 0.0, 3.0, 0.0] {
            bin.extend_from_slice(&v.to_le_bytes());
        }
        for v in [0f32, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0] {
            bin.extend_from_slice(&v.to_le_bytes());
        }
        for v in [0u16, 1, 2] {
            bin.extend_from_slice(&v.to_le_bytes());
        }
        let bin_path = temp_path("external", "bin");
        std::fs::write(&bin_path, &bin).unwrap();
        // URI must name the actual sibling file (temp_path embeds the
        // pid), or import resolves it next to the .gltf and misses.
        let bin_name = bin_path
            .file_name()
            .unwrap()
            .to_str()
            .unwrap()
            .to_string();
        let doc = json!({
            "asset": {"version": "2.0"},
            "buffers": [{"byteLength": bin.len(), "uri": bin_name}],
            "bufferViews": [
                {"buffer": 0, "byteOffset": 0, "byteLength": 36},
                {"buffer": 0, "byteOffset": 36, "byteLength": 36},
                {"buffer": 0, "byteOffset": 72, "byteLength": 6}
            ],
            "accessors": [
                {"bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3",
                 "min": [0.0, 0.0, 0.0], "max": [2.0, 3.0, 0.0]},
                {"bufferView": 1, "componentType": 5126, "count": 3, "type": "VEC3"},
                {"bufferView": 2, "componentType": 5123, "count": 3, "type": "SCALAR"}
            ],
            "meshes": [{"name": "Tri", "primitives": [{
                "attributes": {"POSITION": 0, "NORMAL": 1}, "indices": 2
            }]}]
        });
        // File name on disk is referenced relatively; write the
        // gltf next to the bin in the temp dir.
        let path = temp_path("external", "gltf");
        std::fs::write(&path, serde_json::to_string(&doc).unwrap()).unwrap();
        let imported = import_gltf_or_glb(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(&bin_path);
        assert_eq!(imported.len(), 1);
        assert_eq!(imported[0].name, "Tri");
        assert_eq!(imported[0].positions, vec![[0.0, 0.0, 0.0], [2.0, 0.0, 0.0], [0.0, 3.0, 0.0]]);
        assert_eq!(imported[0].indices, vec![0, 1, 2]);
    }

    #[test]
    fn gltf_empty_round_trip() {
        let path = temp_path("empty", "gltf");
        export_gltf(&[], &path).unwrap();
        let imported = import_gltf_or_glb(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert!(imported.is_empty());

        let path = temp_path("emptyglb", "glb");
        export_glb(&[], &path).unwrap();
        let imported = import_gltf_or_glb(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert!(imported.is_empty());
    }

    #[test]
    fn gltf_import_rejects_garbage() {
        let path = temp_path("garbage", "gltf");
        std::fs::write(&path, "this is not json").unwrap();
        assert!(import_gltf_or_glb(&path).is_err());
        let _ = std::fs::remove_file(&path);
    }
}
