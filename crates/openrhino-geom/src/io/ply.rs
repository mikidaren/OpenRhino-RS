//! PLY (Polygon File Format) interchange.
//!
//! Export writes ASCII PLY merging every mesh into a single
//! `vertex` element (positions, vertex normals, per-mesh RGB colors
//! as `uchar` properties) and a `face` element with one triangle per
//! line. Import supports ASCII, binary little-endian and binary
//! big-endian files with arbitrary vertex/face property types and
//! orders, point clouds (no faces) and polygon faces (fan
//! triangulated). A file with colors sets the imported mesh color
//! from its first colored vertex.

use std::path::Path;

use crate::{GeomError, TriMesh};

// ---------------------------------------------------------------------
// Export (ASCII)
// ---------------------------------------------------------------------

fn ply_fmt(value: f64) -> String {
    if !value.is_finite() {
        return "0".to_string();
    }
    let text = format!("{value:.6}");
    if text == "-0.000000" {
        "0.000000".to_string()
    } else {
        text
    }
}

fn mesh_normals(mesh: &TriMesh) -> Vec<[f32; 3]> {
    if mesh.normals.len() == mesh.positions.len() && !mesh.positions.is_empty() {
        return mesh.normals.clone();
    }
    if mesh.positions.is_empty() {
        return Vec::new();
    }
    let mut tmp = mesh.clone();
    if tmp.indices.is_empty() {
        tmp.normals = vec![[0.0, 0.0, 1.0]; tmp.positions.len()];
    } else {
        tmp.compute_flat_normals();
    }
    tmp.normals
}

/// Builds an ASCII PLY document merging all `meshes`: one `vertex`
/// element (`x y z nx ny nz red green blue`, colors from each mesh's
/// `color`) followed by a `face` element of triangles.
pub fn to_ply_ascii(meshes: &[TriMesh]) -> String {
    let vertex_count: usize = meshes.iter().map(|m| m.positions.len()).sum();
    let face_count: usize = meshes
        .iter()
        .map(|m| {
            m.indices
                .chunks_exact(3)
                .filter(|tri| tri.iter().all(|&i| (i as usize) < m.positions.len()))
                .count()
        })
        .sum();

    let mut out = String::from(
        "ply\nformat ascii 1.0\ncomment OpenRhino-RS\n",
    );
    out.push_str(&format!("element vertex {vertex_count}\n"));
    out.push_str("property float x\nproperty float y\nproperty float z\n");
    out.push_str("property float nx\nproperty float ny\nproperty float nz\n");
    out.push_str("property uchar red\nproperty uchar green\nproperty uchar blue\n");
    out.push_str(&format!("element face {face_count}\n"));
    out.push_str("property list uchar int vertex_indices\n");
    out.push_str("end_header\n");

    for mesh in meshes {
        let normals = mesh_normals(mesh);
        let [r, g, b] = mesh.color;
        for (index, p) in mesh.positions.iter().enumerate() {
            let n = normals.get(index).copied().unwrap_or([0.0, 0.0, 1.0]);
            out.push_str(&format!(
                "{} {} {} {} {} {} {} {} {}\n",
                ply_fmt(p[0] as f64),
                ply_fmt(p[1] as f64),
                ply_fmt(p[2] as f64),
                ply_fmt(n[0] as f64),
                ply_fmt(n[1] as f64),
                ply_fmt(n[2] as f64),
                r,
                g,
                b
            ));
        }
    }

    let mut offset = 0usize;
    for mesh in meshes {
        for tri in mesh.indices.chunks_exact(3) {
            if tri.iter().all(|&i| (i as usize) < mesh.positions.len()) {
                out.push_str(&format!(
                    "3 {} {} {}\n",
                    offset + tri[0] as usize,
                    offset + tri[1] as usize,
                    offset + tri[2] as usize
                ));
            }
        }
        offset += mesh.positions.len();
    }
    out
}

/// Writes [`to_ply_ascii`] to `path`.
pub fn export_ply(meshes: &[TriMesh], path: &Path) -> Result<(), GeomError> {
    std::fs::write(path, to_ply_ascii(meshes))?;
    Ok(())
}

// ---------------------------------------------------------------------
// Import (ASCII & binary)
// ---------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ScalarKind {
    Int8,
    UInt8,
    Int16,
    UInt16,
    Int32,
    UInt32,
    Float32,
    Float64,
}

impl ScalarKind {
    fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "char" | "int8" => Self::Int8,
            "uchar" | "uint8" => Self::UInt8,
            "short" | "int16" => Self::Int16,
            "ushort" | "uint16" => Self::UInt16,
            "int" | "int32" => Self::Int32,
            "uint" | "uint32" => Self::UInt32,
            "float" | "float32" => Self::Float32,
            "double" | "float64" => Self::Float64,
            _ => return None,
        })
    }
    fn size(self) -> usize {
        match self {
            Self::Int8 | Self::UInt8 => 1,
            Self::Int16 | Self::UInt16 => 2,
            Self::Int32 | Self::UInt32 | Self::Float32 => 4,
            Self::Float64 => 8,
        }
    }
    fn is_float(self) -> bool {
        matches!(self, Self::Float32 | Self::Float64)
    }
}

#[derive(Debug, Clone)]
enum Property {
    Scalar { kind: ScalarKind, name: String },
    List {
        count_kind: ScalarKind,
        item_kind: ScalarKind,
        name: String,
    },
}

#[derive(Debug, Clone)]
struct Element {
    name: String,
    count: usize,
    properties: Vec<Property>,
}

#[derive(Debug, Clone, Copy)]
enum PlyValue {
    Signed(i64),
    Unsigned(u64),
    Float(f64),
}

impl PlyValue {
    fn as_f64(self) -> f64 {
        match self {
            Self::Signed(v) => v as f64,
            Self::Unsigned(v) => v as f64,
            Self::Float(v) => v,
        }
    }
    fn as_usize(self) -> Option<usize> {
        match self {
            Self::Signed(v) if v >= 0 => Some(v as usize),
            Self::Unsigned(v) => usize::try_from(v).ok(),
            Self::Float(v) if v >= 0.0 && v.is_finite() => Some(v as usize),
            _ => None,
        }
    }
}

enum Reader<'a> {
    Ascii { tokens: Vec<&'a str>, pos: usize },
    Binary {
        bytes: &'a [u8],
        pos: usize,
        big_endian: bool,
    },
}

impl<'a> Reader<'a> {
    fn next_scalar(&mut self, kind: ScalarKind) -> Result<PlyValue, GeomError> {
        match self {
            Reader::Ascii { tokens, pos } => {
                let token = tokens.get(*pos).ok_or_else(|| {
                    GeomError::Parse("PLY: unexpected end of ASCII data".to_string())
                })?;
                *pos += 1;
                if kind.is_float() {
                    token
                        .parse::<f64>()
                        .map(PlyValue::Float)
                        .map_err(|_| GeomError::Parse(format!("PLY: bad number {token:?}")))
                } else {
                    match kind {
                        ScalarKind::Int8
                        | ScalarKind::Int16
                        | ScalarKind::Int32 => token
                            .parse::<i64>()
                            .map(PlyValue::Signed)
                            .or_else(|_| {
                                token.parse::<f64>().map(|v| PlyValue::Float(v))
                            })
                            .map_err(|_| {
                                GeomError::Parse(format!("PLY: bad integer {token:?}"))
                            }),
                        _ => token
                            .parse::<u64>()
                            .map(PlyValue::Unsigned)
                            .or_else(|_| {
                                token.parse::<f64>().map(|v| PlyValue::Float(v))
                            })
                            .map_err(|_| {
                                GeomError::Parse(format!("PLY: bad integer {token:?}"))
                            }),
                    }
                }
            }
            Reader::Binary {
                bytes,
                pos,
                big_endian,
            } => {
                let size = kind.size();
                let end = pos.saturating_add(size);
                if end > bytes.len() {
                    return Err(GeomError::Parse(
                        "PLY: unexpected end of binary data".to_string(),
                    ));
                }
                let raw = &bytes[*pos..end];
                *pos = end;
                let be = *big_endian;
                let value = match kind {
                    ScalarKind::Int8 => PlyValue::Signed(raw[0] as i8 as i64),
                    ScalarKind::UInt8 => PlyValue::Unsigned(raw[0] as u64),
                    ScalarKind::Int16 => PlyValue::Signed(if be {
                        i16::from_be_bytes([raw[0], raw[1]]) as i64
                    } else {
                        i16::from_le_bytes([raw[0], raw[1]]) as i64
                    }),
                    ScalarKind::UInt16 => PlyValue::Unsigned(if be {
                        u16::from_be_bytes([raw[0], raw[1]]) as u64
                    } else {
                        u16::from_le_bytes([raw[0], raw[1]]) as u64
                    }),
                    ScalarKind::Int32 => PlyValue::Signed(if be {
                        i32::from_be_bytes([raw[0], raw[1], raw[2], raw[3]]) as i64
                    } else {
                        i32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]]) as i64
                    }),
                    ScalarKind::UInt32 => PlyValue::Unsigned(if be {
                        u32::from_be_bytes([raw[0], raw[1], raw[2], raw[3]]) as u64
                    } else {
                        u32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]]) as u64
                    }),
                    ScalarKind::Float32 => {
                        let bits = if be {
                            u32::from_be_bytes([raw[0], raw[1], raw[2], raw[3]])
                        } else {
                            u32::from_le_bytes([raw[0], raw[1], raw[2], raw[3]])
                        };
                        PlyValue::Float(f32::from_bits(bits) as f64)
                    }
                    ScalarKind::Float64 => {
                        let bits = if be {
                            u64::from_be_bytes([
                                raw[0], raw[1], raw[2], raw[3], raw[4], raw[5], raw[6], raw[7],
                            ])
                        } else {
                            u64::from_le_bytes([
                                raw[0], raw[1], raw[2], raw[3], raw[4], raw[5], raw[6], raw[7],
                            ])
                        };
                        PlyValue::Float(f64::from_bits(bits))
                    }
                };
                Ok(value)
            }
        }
    }

    fn next_list(
        &mut self,
        count_kind: ScalarKind,
        item_kind: ScalarKind,
    ) -> Result<Vec<PlyValue>, GeomError> {
        let count_value = self.next_scalar(count_kind)?;
        let count = count_value.as_usize().ok_or_else(|| {
            GeomError::Parse("PLY: invalid list count".to_string())
        })?;
        let mut items = Vec::with_capacity(count.min(1_000_000));
        for _ in 0..count {
            items.push(self.next_scalar(item_kind)?);
        }
        Ok(items)
    }

    fn skip_property(&mut self, property: &Property) -> Result<(), GeomError> {
        match property {
            Property::Scalar { kind, .. } => {
                self.next_scalar(*kind)?;
            }
            Property::List {
                count_kind,
                item_kind,
                ..
            } => {
                self.next_list(*count_kind, *item_kind)?;
            }
        }
        Ok(())
    }
}

/// Converts a color channel value to `0..=255` according to its PLY
/// property type: floats are in `0..=1`, `uchar` is direct,
/// `ushort` and wider integers are scaled down from their range.
fn color_channel(value: PlyValue, kind: ScalarKind) -> u8 {
    match value {
        PlyValue::Float(f) => (f.clamp(0.0, 1.0) * 255.0).round() as u8,
        PlyValue::Unsigned(u) => match kind {
            ScalarKind::UInt8 => u.min(255) as u8,
            ScalarKind::UInt16 => ((u.max(0) as f64 / 65535.0) * 255.0).round() as u8,
            _ => {
                if u > 255 {
                    ((u as f64 / 65535.0) * 255.0).round().clamp(0.0, 255.0) as u8
                } else {
                    u as u8
                }
            }
        },
        PlyValue::Signed(i) => {
            let v = i.max(0) as u64;
            if kind == ScalarKind::UInt8 {
                v.min(255) as u8
            } else if v > 255 {
                ((v as f64 / 65535.0) * 255.0).round().clamp(0.0, 255.0) as u8
            } else {
                v as u8
            }
        }
    }
}

#[derive(Default, Clone)]
struct PlyVertex {
    x: f64,
    y: f64,
    z: f64,
    nx: Option<f64>,
    ny: Option<f64>,
    nz: Option<f64>,
    color: Option<[u8; 3]>,
}

/// Imports a PLY file (ASCII, binary little-endian or binary
/// big-endian) as a single mesh. Vertex properties may appear in any
/// order and include normals (`nx ny nz`) and RGB colors (`red
/// green blue` / `r g b`, `uchar` or `float`); face polygons are fan
/// triangulated. Missing normals are recomputed flat.
pub fn import_ply(path: &Path) -> Result<Vec<TriMesh>, GeomError> {
    let bytes = std::fs::read(path)?;
    import_ply_bytes(&bytes)
}

fn import_ply_bytes(bytes: &[u8]) -> Result<Vec<TriMesh>, GeomError> {
    // Header: everything up to and including the end_header line.
    let header_end_marker = b"end_header";
    let marker_pos = bytes
        .windows(header_end_marker.len())
        .position(|w| w == header_end_marker)
        .ok_or_else(|| GeomError::Parse("PLY: missing end_header".to_string()))?;
    let body_start = match bytes[marker_pos..].iter().position(|&b| b == b'\n') {
        Some(rel) => marker_pos + rel + 1,
        None => bytes.len(),
    };
    let header = String::from_utf8_lossy(&bytes[..marker_pos]).into_owned();
    let mut lines = header.lines();
    let magic = lines.next().unwrap_or("").trim();
    if magic != "ply" {
        return Err(GeomError::Parse(format!(
            "PLY: bad magic {magic:?}, expected \"ply\""
        )));
    }

    #[derive(PartialEq)]
    enum Format {
        Ascii,
        BinaryLittleEndian,
        BinaryBigEndian,
    }
    let mut format = Format::Ascii;
    let mut elements: Vec<Element> = Vec::new();
    for line in lines {
        let line = line.trim();
        if line.is_empty() || line == "end_header" {
            continue;
        }
        let tokens: Vec<&str> = line.split_whitespace().collect();
        match tokens.first().copied() {
            Some("format") => {
                format = match tokens.get(1).copied() {
                    Some("ascii") => Format::Ascii,
                    Some("binary_little_endian") => Format::BinaryLittleEndian,
                    Some("binary_big_endian") => Format::BinaryBigEndian,
                    other => {
                        return Err(GeomError::Parse(format!(
                            "PLY: unsupported format {other:?}"
                        )))
                    }
                };
            }
            Some("element") => {
                let name = tokens.get(1).copied().unwrap_or("").to_string();
                let count = tokens
                    .get(2)
                    .and_then(|t| t.parse::<usize>().ok())
                    .ok_or_else(|| {
                        GeomError::Parse(format!("PLY: bad element count in {line:?}"))
                    })?;
                elements.push(Element {
                    name,
                    count,
                    properties: Vec::new(),
                });
            }
            Some("property") => {
                let element = elements.last_mut().ok_or_else(|| {
                    GeomError::Parse("PLY: property before any element".to_string())
                })?;
                if tokens.get(1) == Some(&"list") {
                    let count_kind = tokens
                        .get(2)
                        .and_then(|t| ScalarKind::from_name(t))
                        .ok_or_else(|| {
                            GeomError::Parse(format!("PLY: bad list count type in {line:?}"))
                        })?;
                    let item_kind = tokens
                        .get(3)
                        .and_then(|t| ScalarKind::from_name(t))
                        .ok_or_else(|| {
                            GeomError::Parse(format!("PLY: bad list item type in {line:?}"))
                        })?;
                    let name = tokens.get(4).copied().unwrap_or("").to_string();
                    element.properties.push(Property::List {
                        count_kind,
                        item_kind,
                        name,
                    });
                } else {
                    let kind = tokens
                        .get(1)
                        .and_then(|t| ScalarKind::from_name(t))
                        .ok_or_else(|| {
                            GeomError::Parse(format!("PLY: bad property type in {line:?}"))
                        })?;
                    let name = tokens.get(2).copied().unwrap_or("").to_string();
                    element.properties.push(Property::Scalar { kind, name });
                }
            }
            _ => {} // comment / obj_info / unknown header lines.
        }
    }

    let body = &bytes[body_start.min(bytes.len())..];
    let mut reader = match format {
        Format::Ascii => {
            let text = String::from_utf8_lossy(body).into_owned();
            // Leak-free tokenization: keep the owned text alive via a
            // separate binding is impossible here, so store indices by
            // re-splitting with owned Strings boxed in the reader.
            // (Handled below by converting to an owned-token reader.)
            let _ = text;
            // Fall through to the owned implementation.
            return import_ascii_owned(body, &elements);
        }
        Format::BinaryLittleEndian => Reader::Binary {
            bytes: body,
            pos: 0,
            big_endian: false,
        },
        Format::BinaryBigEndian => Reader::Binary {
            bytes: body,
            pos: 0,
            big_endian: true,
        },
    };

    consume_elements(&elements, &mut reader)
}

/// ASCII path with owned tokens (the borrowed-token reader above is
/// only used for binary data).
fn import_ascii_owned(body: &[u8], elements: &[Element]) -> Result<Vec<TriMesh>, GeomError> {
    let text = String::from_utf8_lossy(body).into_owned();
    let tokens: Vec<String> = text.split_whitespace().map(str::to_string).collect();
    let token_refs: Vec<&str> = tokens.iter().map(String::as_str).collect();
    let mut reader = Reader::Ascii {
        tokens: token_refs,
        pos: 0,
    };
    consume_elements(elements, &mut reader)
}

fn consume_elements(elements: &[Element], reader: &mut Reader) -> Result<Vec<TriMesh>, GeomError> {
    let mut vertices: Vec<PlyVertex> = Vec::new();
    let mut faces: Vec<Vec<usize>> = Vec::new();

    for element in elements {
        match element.name.as_str() {
            "vertex" => {
                vertices.reserve(element.count);
                for _ in 0..element.count {
                    let mut vertex = PlyVertex::default();
                    let mut channels: [Option<(PlyValue, ScalarKind)>; 3] =
                        [None, None, None];
                    for property in &element.properties {
                        match property {
                            Property::Scalar { kind, name } => {
                                let value = reader.next_scalar(*kind)?;
                                match name.as_str() {
                                    "x" => vertex.x = value.as_f64(),
                                    "y" => vertex.y = value.as_f64(),
                                    "z" => vertex.z = value.as_f64(),
                                    "nx" | "normal_x" => vertex.nx = Some(value.as_f64()),
                                    "ny" | "normal_y" => vertex.ny = Some(value.as_f64()),
                                    "nz" | "normal_z" => vertex.nz = Some(value.as_f64()),
                                    "red" | "r" => channels[0] = Some((value, *kind)),
                                    "green" | "g" => channels[1] = Some((value, *kind)),
                                    "blue" | "b" => channels[2] = Some((value, *kind)),
                                    _ => {}
                                }
                            }
                            other => reader.skip_property(other)?,
                        }
                    }
                    if let (Some((r, rk)), Some((g, gk)), Some((b, bk))) =
                        (channels[0], channels[1], channels[2])
                    {
                        vertex.color = Some([
                            color_channel(r, rk),
                            color_channel(g, gk),
                            color_channel(b, bk),
                        ]);
                    }
                    vertices.push(vertex);
                }
            }
            "face" => {
                for _ in 0..element.count {
                    let mut indices: Option<Vec<usize>> = None;
                    for property in &element.properties {
                        match property {
                            Property::List {
                                count_kind,
                                item_kind,
                                name,
                            } => {
                                let items = reader.next_list(*count_kind, *item_kind)?;
                                if name.contains("vertex") {
                                    indices = Some(
                                        items
                                            .iter()
                                            .filter_map(|v| v.as_usize())
                                            .collect(),
                                    );
                                }
                            }
                            other => reader.skip_property(other)?,
                        }
                    }
                    if let Some(face) = indices {
                        faces.push(face);
                    }
                }
            }
            _ => {
                for _ in 0..element.count {
                    for property in &element.properties {
                        reader.skip_property(property)?;
                    }
                }
            }
        }
    }

    if vertices.is_empty() && faces.is_empty() {
        return Ok(Vec::new());
    }

    let mut mesh = TriMesh::new("Mesh");
    mesh.positions = vertices
        .iter()
        .map(|v| [v.x as f32, v.y as f32, v.z as f32])
        .collect();
    for face in &faces {
        if face.len() < 3 || face.iter().any(|&i| i >= vertices.len()) {
            continue;
        }
        for i in 1..face.len() - 1 {
            mesh.add_triangle_indices(
                face[0] as u32,
                face[i] as u32,
                face[i + 1] as u32,
            );
        }
    }
    let all_normals = !vertices.is_empty()
        && vertices
            .iter()
            .all(|v| v.nx.is_some() && v.ny.is_some() && v.nz.is_some());
    if all_normals {
        mesh.normals = vertices
            .iter()
            .map(|v| {
                [
                    v.nx.unwrap_or(0.0) as f32,
                    v.ny.unwrap_or(0.0) as f32,
                    v.nz.unwrap_or(1.0) as f32,
                ]
            })
            .collect();
    } else if !mesh.positions.is_empty() {
        mesh.compute_flat_normals();
    }
    if let Some(color) = vertices.iter().find_map(|v| v.color) {
        mesh.color = color;
    }
    Ok(vec![mesh])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{make_box, Vec3};
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn temp_path(stem: &str) -> PathBuf {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let n = NEXT.fetch_add(1, Ordering::SeqCst);
        std::env::temp_dir().join(format!(
            "openrhino_ply_{}_{}_{}.ply",
            std::process::id(),
            stem,
            n
        ))
    }

    fn assert_unit_normals(mesh: &TriMesh) {
        assert_eq!(mesh.normals.len(), mesh.positions.len());
        for n in &mesh.normals {
            let len = Vec3::from_f32(*n).length();
            assert!((len - 1.0).abs() < 1e-5, "normal length {len}");
        }
    }

    #[test]
    fn ply_ascii_round_trip_box_color_normals() {
        let mut mesh = make_box(2.0, 3.0, 4.0, Vec3::zero());
        mesh.color = [10, 20, 30];
        let path = temp_path("box");
        export_ply(&[mesh], &path).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.starts_with("ply\nformat ascii 1.0\n"), "{text}");
        assert!(text.contains("element vertex 24"), "{text}");
        assert!(text.contains("element face 12"), "{text}");
        assert!(text.contains("property float nx"), "{text}");
        assert!(text.contains("property uchar red"), "{text}");
        assert!(text.contains("property list uchar int vertex_indices"), "{text}");
        assert!(text.contains("end_header\n"));

        let imported = import_ply(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(imported.len(), 1);
        assert_eq!(imported[0].positions.len(), 24);
        assert_eq!(imported[0].triangle_count(), 12);
        assert_eq!(imported[0].color, [10, 20, 30]);
        assert_unit_normals(&imported[0]);
        let bbox = imported[0].bounding_box();
        assert!((bbox.max.x - 1.0).abs() < 1e-6);
        assert!((bbox.max.z - 2.0).abs() < 1e-6);
    }

    #[test]
    fn ply_point_cloud_ascii_import() {
        let text = "\
ply\nformat ascii 1.0\nelement vertex 3\n\
property float z\nproperty float y\nproperty float x\n\
property float nx\nproperty float ny\nproperty float nz\n\
property uchar red\nproperty uchar green\nproperty uchar blue\n\
element face 0\nproperty list uchar int vertex_indices\nend_header\n\
10 2 1 0 0 1 255 0 0\n\
11 4 3 0 1 0 0 255 0\n\
12 6 5 1 0 0 0 0 255\n";
        let path = temp_path("cloud");
        std::fs::write(&path, text).unwrap();
        let imported = import_ply(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(imported.len(), 1);
        let mesh = &imported[0];
        assert_eq!(mesh.positions.len(), 3);
        assert!(mesh.indices.is_empty());
        // Reordered properties: (z, y, x) = (10, 2, 1) -> position (1, 2, 10).
        assert_eq!(mesh.positions[0], [1.0, 2.0, 10.0]);
        assert_eq!(mesh.positions[1], [3.0, 4.0, 11.0]);
        assert_eq!(mesh.normals[0], [0.0, 0.0, 1.0]);
        assert_eq!(mesh.color, [255, 0, 0]);
    }

    #[test]
    fn ply_binary_little_endian_import() {
        let mut bytes: Vec<u8> = Vec::new();
        bytes.extend_from_slice(b"ply\nformat binary_little_endian 1.0\n");
        bytes.extend_from_slice(b"element vertex 3\n");
        bytes.extend_from_slice(b"property float x\nproperty float y\nproperty float z\n");
        bytes.extend_from_slice(b"property float nx\nproperty float ny\nproperty float nz\n");
        bytes.extend_from_slice(b"property uchar red\nproperty uchar green\nproperty uchar blue\n");
        bytes.extend_from_slice(b"element face 1\n");
        bytes.extend_from_slice(b"property list uchar int vertex_indices\n");
        bytes.extend_from_slice(b"end_header\n");
        let verts: [([f32; 3], [f32; 3], [u8; 3]); 3] = [
            ([0.0, 0.0, 0.0], [0.0, 0.0, 1.0], [200, 10, 20]),
            ([2.0, 0.0, 0.0], [0.0, 0.0, 1.0], [200, 10, 20]),
            ([0.0, 3.0, 5.0], [0.0, 0.0, 1.0], [200, 10, 20]),
        ];
        for (p, n, c) in verts {
            for v in p.iter().chain(n.iter()) {
                bytes.extend_from_slice(&v.to_le_bytes());
            }
            bytes.extend_from_slice(&c);
        }
        bytes.push(3u8);
        for i in [0u32, 1, 2] {
            bytes.extend_from_slice(&i.to_le_bytes());
        }

        let path = temp_path("binary");
        std::fs::write(&path, &bytes).unwrap();
        let imported = import_ply(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(imported.len(), 1);
        let mesh = &imported[0];
        assert_eq!(mesh.triangle_count(), 1);
        assert_eq!(mesh.indices, vec![0, 1, 2]);
        assert_eq!(mesh.positions[2], [0.0, 3.0, 5.0]);
        assert_eq!(mesh.normals[1], [0.0, 0.0, 1.0]);
        assert_eq!(mesh.color, [200, 10, 20]);
    }

    #[test]
    fn ply_multiple_meshes_merge_and_empty() {
        let a = make_box(2.0, 2.0, 2.0, Vec3::zero());
        let b = make_box(1.0, 1.0, 1.0, Vec3::new(10.0, 0.0, 0.0));
        let path = temp_path("pair");
        export_ply(&[a, b], &path).unwrap();
        let imported = import_ply(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(imported.len(), 1);
        assert_eq!(imported[0].triangle_count(), 24);
        assert_eq!(imported[0].positions.len(), 48);
        assert!((imported[0].bounding_box().max.x - 10.5).abs() < 1e-6);

        let empty = to_ply_ascii(&[]);
        assert!(empty.contains("element vertex 0"));
        assert!(empty.contains("element face 0"));
        let path = temp_path("empty");
        std::fs::write(&path, &empty).unwrap();
        let imported = import_ply(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert!(imported.is_empty());
    }

    #[test]
    fn ply_quad_face_fan_and_bad_magic() {
        let text = "\
ply\nformat ascii 1.0\nelement vertex 4\n\
property float x\nproperty float y\nproperty float z\n\
element face 1\nproperty list uchar int vertex_indices\nend_header\n\
0 0 0\n1 0 0\n1 1 2\n0 1 0\n4 0 1 2 3\n";
        let path = temp_path("quad");
        std::fs::write(&path, text).unwrap();
        let imported = import_ply(&path).unwrap();
        assert_eq!(imported[0].triangle_count(), 2);
        assert_eq!(imported[0].indices, vec![0, 1, 2, 0, 2, 3]);
        // No normals in file -> recomputed (flat Z for this face pair
        // is not exact for the slanted quad, but must be unit).
        assert_unit_normals(&imported[0]);

        std::fs::write(&path, "not a ply\nend_header\n").unwrap();
        assert!(import_ply(&path).is_err());
        let _ = std::fs::remove_file(&path);
    }
}
