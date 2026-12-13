//! TOMO private `.3dm` exchange. The banner is shared with Rhino, not the payload.
//!
//! File layout, all integers little-endian:
//!
//! ```text
//! offset 0   32-byte header: "3D Geometry File Format       60"
//! offset 32  u32 format version (= 6), u32 reserved (= 0)
//! offset 40  sequence of TCODE chunks until EOF:
//!              u32 tcode    fourcc identifier (see below)
//!              u32 length   payload length in bytes
//!              u32 crc32    CRC32 (IEEE) of the payload
//!              u32 reserved (= 0)
//!              payload[length]
//! ```
//!
//! TCODEs: `LAYR` layer-name table, `MESH` one mesh object,
//! `VCOL` optional per-mesh vertex colors / heatmap legend,
//! `CURV` one curve object, `GRPS` optional object groups,
//! `TTBL` a structured chunk table with
//! `(tcode, offset, length, crc32)` for every preceding chunk.
//! Mesh payloads preserve name, layer, id, color, opacity,
//! roughness, metalness, positions, normals, indices and edges;
//! curve payloads preserve kind, closed flag and points.

use crate::math::Vec3;
use crate::{Curve, CurveKind, GeomError, HeatmapMetadata, TriMesh};
use std::path::Path;

/// OpenNURBS v6 file header text (exactly 32 bytes).
pub const HEADER_3DM: &str = "3D Geometry File Format       60";

const TCODE_LAYER: u32 = u32::from_le_bytes(*b"LAYR");
const TCODE_META: u32 = u32::from_le_bytes(*b"META");
const TCODE_MESH: u32 = u32::from_le_bytes(*b"MESH");
const TCODE_CURVE: u32 = u32::from_le_bytes(*b"CURV");
const TCODE_TABLE: u32 = u32::from_le_bytes(*b"TTBL");
const TCODE_VCOL: u32 = u32::from_le_bytes(*b"VCOL");
const TCODE_GRPS: u32 = u32::from_le_bytes(*b"GRPS");

const CHUNK_HEADER_LEN: usize = 16;
const FILE_PREAMBLE_LEN: usize = 40; // header (32) + version (4) + reserved (4)

/// Document metadata carried by a TOMO exchange chunk: unit system, layer
/// table (name + RGB color) and the layer of each object in file order.
/// A named object group carried by a `.3dm` file: a group name plus
/// the indices (in file order) of the mesh objects it contains.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ThreeDmGroup {
    pub name: String,
    pub object_indices: Vec<usize>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ThreeDmMetadata {
    pub unit_system: String,
    pub layers: Vec<(String, [u8; 3])>,
    pub object_layers: Vec<String>,
    pub groups: Vec<ThreeDmGroup>,
}

// ---------------------------------------------------------------- CRC32

fn crc32(data: &[u8]) -> u32 {
    // IEEE CRC32, table built on the fly.
    let mut table = [0u32; 256];
    for i in 0..256u32 {
        let mut c = i;
        for _ in 0..8 {
            c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
        }
        table[i as usize] = c;
    }
    let mut crc: u32 = 0xFFFF_FFFF;
    for &b in data {
        crc = table[((crc ^ u32::from(b)) & 0xff) as usize] ^ (crc >> 8);
    }
    crc ^ 0xFFFF_FFFF
}

// ---------------------------------------------------------------- writing

fn put_str(out: &mut Vec<u8>, s: &str) {
    out.extend_from_slice(&(s.len() as u32).to_le_bytes());
    out.extend_from_slice(s.as_bytes());
}

fn put_u32(out: &mut Vec<u8>, v: u32) {
    out.extend_from_slice(&v.to_le_bytes());
}
fn put_u64(out: &mut Vec<u8>, v: u64) {
    out.extend_from_slice(&v.to_le_bytes());
}
fn put_f32(out: &mut Vec<u8>, v: f32) {
    out.extend_from_slice(&v.to_le_bytes());
}
fn put_f64(out: &mut Vec<u8>, v: f64) {
    out.extend_from_slice(&v.to_le_bytes());
}

struct ChunkRecord {
    tcode: u32,
    offset: u64,
    length: u32,
    crc: u32,
}

fn write_chunk(out: &mut Vec<u8>, records: &mut Vec<ChunkRecord>, tcode: u32, payload: &[u8]) {
    let offset = out.len() as u64;
    let crc = crc32(payload);
    out.extend_from_slice(&tcode.to_le_bytes());
    out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    out.extend_from_slice(&crc.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(payload);
    records.push(ChunkRecord {
        tcode,
        offset,
        length: payload.len() as u32,
        crc,
    });
}

fn curve_kind_code(kind: &CurveKind) -> u8 {
    match kind {
        CurveKind::Polyline => 0,
        CurveKind::Line => 1,
        CurveKind::Circle => 2,
        CurveKind::Arc => 3,
        CurveKind::Rectangle => 4,
        CurveKind::Polygon => 5,
        CurveKind::Nurbs => 6,
        CurveKind::Helix => 7,
    }
}

fn curve_kind_from_code(code: u8) -> Result<CurveKind, GeomError> {
    Ok(match code {
        0 => CurveKind::Polyline,
        1 => CurveKind::Line,
        2 => CurveKind::Circle,
        3 => CurveKind::Arc,
        4 => CurveKind::Rectangle,
        5 => CurveKind::Polygon,
        6 => CurveKind::Nurbs,
        7 => CurveKind::Helix,
        other => {
            return Err(GeomError::Parse(format!(
                "3dm: unknown curve kind code {other}"
            )))
        }
    })
}

/// Exports meshes and curves to a TOMO exchange `.3dm` file (see module docs
/// for the exact chunk layout).
pub fn export_3dm(meshes: &[TriMesh], curves: &[Curve], path: &Path) -> Result<(), GeomError> {
    write_3dm(meshes, curves, None, path)
}

/// Exports meshes, curves and [`ThreeDmMetadata`] (unit system, layer
/// RGB colors and object layers). The file stays readable by
/// [`import_3dm`], which ignores the metadata chunk.
#[allow(dead_code)] // Public API: exercised by the module tests and external callers.
pub fn export_3dm_with_metadata(
    meshes: &[TriMesh],
    curves: &[Curve],
    metadata: &ThreeDmMetadata,
    path: &Path,
) -> Result<(), GeomError> {
    write_3dm(meshes, curves, Some(metadata), path)
}

fn write_3dm(
    meshes: &[TriMesh],
    curves: &[Curve],
    metadata: Option<&ThreeDmMetadata>,
    path: &Path,
) -> Result<(), GeomError> {
    let mut out: Vec<u8> = Vec::new();
    out.extend_from_slice(HEADER_3DM.as_bytes());
    put_u32(&mut out, 6); // TOMO exchange version 6
    put_u32(&mut out, 0); // reserved

    let mut records: Vec<ChunkRecord> = Vec::new();

    // LAYR: distinct layer names, first-appearance order. Metadata
    // layer names come first so their colors survive even when no
    // object uses the layer.
    let mut layers: Vec<&str> = Vec::new();
    if let Some(meta) = metadata {
        for (name, _) in &meta.layers {
            if !layers.contains(&name.as_str()) {
                layers.push(name.as_str());
            }
        }
    }
    for mesh in meshes {
        if !layers.contains(&mesh.layer.as_str()) {
            layers.push(mesh.layer.as_str());
        }
    }
    let mut payload: Vec<u8> = Vec::new();
    put_u32(&mut payload, layers.len() as u32);
    for layer in &layers {
        put_str(&mut payload, layer);
    }
    write_chunk(&mut out, &mut records, TCODE_LAYER, &payload);

    // META: unit system, layer colors and per-object layers.
    if let Some(meta) = metadata {
        let mut p: Vec<u8> = Vec::new();
        put_str(&mut p, &meta.unit_system);
        put_u32(&mut p, meta.layers.len() as u32);
        for (name, color) in &meta.layers {
            put_str(&mut p, name);
            p.extend_from_slice(color);
        }
        put_u32(&mut p, meta.object_layers.len() as u32);
        for layer in &meta.object_layers {
            put_str(&mut p, layer);
        }
        write_chunk(&mut out, &mut records, TCODE_META, &p);
    }

    // MESH: one chunk per mesh.
    for mesh in meshes {
        let mut p: Vec<u8> = Vec::new();
        put_str(&mut p, &mesh.name);
        put_str(&mut p, &mesh.layer);
        put_str(&mut p, &mesh.id);
        p.extend_from_slice(&mesh.color);
        p.push(0); // reserved / alpha slot keeps the record aligned
        put_f32(&mut p, mesh.opacity);
        put_f32(&mut p, mesh.roughness);
        put_f32(&mut p, mesh.metalness);
        put_u64(&mut p, mesh.positions.len() as u64);
        put_u64(&mut p, mesh.normals.len() as u64);
        put_u64(&mut p, mesh.indices.len() as u64);
        put_u64(&mut p, mesh.edges.len() as u64);
        for v in &mesh.positions {
            for c in v {
                put_f32(&mut p, *c);
            }
        }
        for v in &mesh.normals {
            for c in v {
                put_f32(&mut p, *c);
            }
        }
        for i in &mesh.indices {
            put_u32(&mut p, *i);
        }
        for v in &mesh.edges {
            for c in v {
                put_f32(&mut p, *c);
            }
        }
        write_chunk(&mut out, &mut records, TCODE_MESH, &p);

        // VCOL: optional per-vertex colors / heatmap legend for the
        // mesh just written. Emitted only when the mesh carries
        // colors or metadata, so uncolored meshes stay byte-identical
        // to the legacy layout.
        if !mesh.vertex_colors.is_empty() || mesh.heatmap_meta.is_some() {
            let mut p: Vec<u8> = Vec::new();
            put_u32(&mut p, mesh.vertex_colors.len() as u32);
            for &[r, g, b] in &mesh.vertex_colors {
                p.push(r);
                p.push(g);
                p.push(b);
            }
            match &mesh.heatmap_meta {
                Some(meta) => {
                    p.push(1);
                    put_str(&mut p, &meta.title);
                    put_str(&mut p, &meta.unit);
                    put_f64(&mut p, meta.min_value);
                    put_f64(&mut p, meta.max_value);
                    put_str(&mut p, &meta.palette);
                }
                None => p.push(0),
            }
            write_chunk(&mut out, &mut records, TCODE_VCOL, &p);
        }
    }

    // CURV: one chunk per curve.
    for curve in curves {
        let mut p: Vec<u8> = Vec::new();
        p.push(curve_kind_code(&curve.kind));
        p.push(u8::from(curve.closed));
        p.extend_from_slice(&0u16.to_le_bytes()); // reserved
        put_u32(&mut p, curve.points.len() as u32);
        for pt in &curve.points {
            put_f64(&mut p, pt.x);
            put_f64(&mut p, pt.y);
            put_f64(&mut p, pt.z);
        }
        write_chunk(&mut out, &mut records, TCODE_CURVE, &p);
    }

    // GRPS: optional named object groups, after the curves and
    // before the chunk table. Emitted only when groups exist.
    if let Some(meta) = metadata {
        if !meta.groups.is_empty() {
            let mut p: Vec<u8> = Vec::new();
            put_u32(&mut p, meta.groups.len() as u32);
            for group in &meta.groups {
                put_str(&mut p, &group.name);
                put_u32(&mut p, group.object_indices.len() as u32);
                for &idx in &group.object_indices {
                    put_u32(&mut p, idx as u32);
                }
            }
            write_chunk(&mut out, &mut records, TCODE_GRPS, &p);
        }
    }

    // TTBL: structured table of every preceding chunk.
    let mut table: Vec<u8> = Vec::new();
    put_u32(&mut table, records.len() as u32);
    for r in &records {
        put_u32(&mut table, r.tcode);
        put_u64(&mut table, r.offset);
        put_u32(&mut table, r.length);
        put_u32(&mut table, r.crc);
    }
    write_chunk(&mut out, &mut records, TCODE_TABLE, &table);

    std::fs::write(path, out)?;
    Ok(())
}

// ---------------------------------------------------------------- reading

fn parse_err(msg: impl Into<String>) -> GeomError {
    GeomError::Parse(format!("3dm: {}", msg.into()))
}

struct Cursor<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl<'a> Cursor<'a> {
    fn new(buf: &'a [u8]) -> Self {
        Self { buf, pos: 0 }
    }
    fn remaining(&self) -> usize {
        self.buf.len().saturating_sub(self.pos)
    }
    fn take(&mut self, n: usize) -> Result<&'a [u8], GeomError> {
        if self.remaining() < n {
            return Err(parse_err("unexpected end of chunk payload"));
        }
        let s = &self.buf[self.pos..self.pos + n];
        self.pos += n;
        Ok(s)
    }
    fn u8(&mut self) -> Result<u8, GeomError> {
        Ok(self.take(1)?[0])
    }
    fn u16(&mut self) -> Result<u16, GeomError> {
        Ok(u16::from_le_bytes(self.take(2)?.try_into().unwrap()))
    }
    fn u32(&mut self) -> Result<u32, GeomError> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }
    fn u64(&mut self) -> Result<u64, GeomError> {
        Ok(u64::from_le_bytes(self.take(8)?.try_into().unwrap()))
    }
    fn f32(&mut self) -> Result<f32, GeomError> {
        Ok(f32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }
    fn f64(&mut self) -> Result<f64, GeomError> {
        Ok(f64::from_le_bytes(self.take(8)?.try_into().unwrap()))
    }
    fn string(&mut self) -> Result<String, GeomError> {
        let len = self.u32()? as usize;
        let bytes = self.take(len)?;
        String::from_utf8(bytes.to_vec()).map_err(|e| parse_err(format!("invalid UTF-8 string: {e}")))
    }
    fn vec3f32s(&mut self, count: usize) -> Result<Vec<[f32; 3]>, GeomError> {
        // Bound the allocation by the bytes actually present.
        if self.remaining() < count.saturating_mul(12) {
            return Err(parse_err("unexpected end of chunk payload"));
        }
        let mut out = Vec::with_capacity(count);
        for _ in 0..count {
            out.push([self.f32()?, self.f32()?, self.f32()?]);
        }
        Ok(out)
    }
}

fn count_to_usize(n: u64) -> Result<usize, GeomError> {
    usize::try_from(n).map_err(|_| parse_err(format!("count {n} too large")))
}

fn parse_mesh(payload: &[u8]) -> Result<TriMesh, GeomError> {
    let mut cur = Cursor::new(payload);
    let name = cur.string()?;
    let layer = cur.string()?;
    let id = cur.string()?;
    let mut color = [0u8; 3];
    color.copy_from_slice(cur.take(3)?);
    let _reserved = cur.u8()?;
    let opacity = cur.f32()?;
    let roughness = cur.f32()?;
    let metalness = cur.f32()?;
    let n_pos = count_to_usize(cur.u64()?)?;
    let n_norm = count_to_usize(cur.u64()?)?;
    let n_idx = count_to_usize(cur.u64()?)?;
    let n_edge = count_to_usize(cur.u64()?)?;

    let positions = cur.vec3f32s(n_pos)?;
    let normals = cur.vec3f32s(n_norm)?;
    if cur.remaining() < n_idx.saturating_mul(4) {
        return Err(parse_err("unexpected end of chunk payload"));
    }
    let mut indices = Vec::with_capacity(n_idx);
    for _ in 0..n_idx {
        indices.push(cur.u32()?);
    }
    let edges = cur.vec3f32s(n_edge)?;

    let mut mesh = TriMesh::new(if name.is_empty() { "Mesh".to_string() } else { name });
    if !id.is_empty() {
        mesh.id = id;
    }
    mesh.layer = layer;
    mesh.color = color;
    mesh.opacity = opacity;
    mesh.roughness = roughness;
    mesh.metalness = metalness;
    mesh.positions = positions;
    mesh.normals = normals;
    mesh.indices = indices;
    mesh.edges = edges;
    Ok(mesh)
}

fn parse_curve(payload: &[u8]) -> Result<Curve, GeomError> {
    let mut cur = Cursor::new(payload);
    let kind = curve_kind_from_code(cur.u8()?)?;
    let closed = cur.u8()? != 0;
    let _reserved = cur.u16()?;
    let n = count_to_usize(u64::from(cur.u32()?))?;
    if cur.remaining() < n.saturating_mul(24) {
        return Err(parse_err("unexpected end of chunk payload"));
    }
    let mut points = Vec::with_capacity(n);
    for _ in 0..n {
        points.push(Vec3::new(cur.f64()?, cur.f64()?, cur.f64()?));
    }
    Ok(Curve {
        points,
        closed,
        kind,
    })
}

/// Imports meshes and curves from a TOMO exchange `.3dm` file written by
/// [`export_3dm`]. Layer table chunks are validated for shape;
/// mesh layers come from each mesh payload.
pub fn import_3dm(path: &Path) -> Result<(Vec<TriMesh>, Vec<Curve>), GeomError> {
    let (meshes, curves, _, _) = read_3dm(path)?;
    Ok((meshes, curves))
}

/// Imports meshes, curves and [`ThreeDmMetadata`] from a `.3dm` file.
/// Files written by [`export_3dm`] carry no metadata chunk, so their
/// layer table is returned with a zero RGB color and an empty unit
/// system.
#[allow(dead_code)] // Public API: exercised by the module tests and external callers.
pub fn import_3dm_with_metadata(
    path: &Path,
) -> Result<(Vec<TriMesh>, Vec<Curve>, ThreeDmMetadata), GeomError> {
    let (mut meshes, curves, metadata, layer_names) = read_3dm(path)?;
    let mut metadata = metadata.unwrap_or_default();
    if metadata.layers.is_empty() {
        metadata.layers = layer_names
            .into_iter()
            .map(|name| (name, [0u8; 3]))
            .collect();
    }
    if metadata.object_layers.len() == meshes.len() {
        for (mesh, layer) in meshes.iter_mut().zip(metadata.object_layers.iter()) {
            if !layer.is_empty() {
                mesh.layer = layer.clone();
            }
        }
    }
    Ok((meshes, curves, metadata))
}

fn read_3dm(
    path: &Path,
) -> Result<(Vec<TriMesh>, Vec<Curve>, Option<ThreeDmMetadata>, Vec<String>), GeomError> {
    let bytes = std::fs::read(path)?;
    if bytes.len() < FILE_PREAMBLE_LEN {
        return Err(parse_err("file too short for a 3dm header"));
    }
    // openNURBS archives start with TCODE_COMMENTBLOCK (1) after the
    // 32-byte banner. That word is not the TOMO payload version.
    if bytes.starts_with(b"3D Geometry File Format ") && bytes[32..36] == 1u32.to_le_bytes() {
        return Err(parse_err(
            "Native Rhino 3DM (openNURBS) is unsupported. Export DXF for basic geometry or OBJ for meshes.",
        ));
    }
    if &bytes[0..HEADER_3DM.len()] != HEADER_3DM.as_bytes() {
        return Err(parse_err("missing OpenNURBS v6 header"));
    }
    let version = u32::from_le_bytes(bytes[32..36].try_into().unwrap());
    if version != 6 {
        return Err(parse_err(format!("unsupported 3dm version {version}")));
    }

    let mut meshes: Vec<TriMesh> = Vec::new();
    let mut curves: Vec<Curve> = Vec::new();
    let mut records: Vec<ChunkRecord> = Vec::new();
    let mut table: Vec<(u32, u64, u32, u32)> = Vec::new();
    let mut layer_names: Vec<String> = Vec::new();
    let mut metadata: Option<ThreeDmMetadata> = None;

    let mut offset = FILE_PREAMBLE_LEN;
    while offset < bytes.len() {
        if bytes.len() - offset < CHUNK_HEADER_LEN {
            return Err(parse_err("truncated TCODE chunk header"));
        }
        let tcode = u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap());
        let length = u32::from_le_bytes(bytes[offset + 4..offset + 8].try_into().unwrap()) as usize;
        let crc = u32::from_le_bytes(bytes[offset + 8..offset + 12].try_into().unwrap());
        let start = offset + CHUNK_HEADER_LEN;
        let end = start
            .checked_add(length)
            .filter(|e| *e <= bytes.len())
            .ok_or_else(|| parse_err("TCODE chunk payload exceeds file size"))?;
        let payload = &bytes[start..end];
        if crc32(payload) != crc {
            return Err(parse_err(format!(
                "CRC32 mismatch in chunk at offset {offset}"
            )));
        }
        match tcode {
            TCODE_LAYER => {
                let mut cur = Cursor::new(payload);
                let count = count_to_usize(u64::from(cur.u32()?))?;
                layer_names.clear();
                for _ in 0..count {
                    layer_names.push(cur.string()?);
                }
            }
            TCODE_META => {
                let mut cur = Cursor::new(payload);
                let unit_system = cur.string()?;
                let layer_count = count_to_usize(u64::from(cur.u32()?))?;
                let mut layers = Vec::with_capacity(layer_count);
                for _ in 0..layer_count {
                    let name = cur.string()?;
                    let mut color = [0u8; 3];
                    color.copy_from_slice(cur.take(3)?);
                    layers.push((name, color));
                }
                let object_count = count_to_usize(u64::from(cur.u32()?))?;
                let mut object_layers = Vec::with_capacity(object_count);
                for _ in 0..object_count {
                    object_layers.push(cur.string()?);
                }
                metadata = Some(ThreeDmMetadata {
                    unit_system,
                    layers,
                    object_layers,
                    groups: Vec::new(),
                });
            }
            TCODE_MESH => meshes.push(parse_mesh(payload)?),
            TCODE_VCOL => {
                let mut cur = Cursor::new(payload);
                let count = count_to_usize(u64::from(cur.u32()?))?;
                if cur.remaining() < count.saturating_mul(3) {
                    return Err(parse_err("unexpected end of VCOL chunk payload"));
                }
                let mut vertex_colors = Vec::with_capacity(count);
                for _ in 0..count {
                    let raw = cur.take(3)?;
                    vertex_colors.push([raw[0], raw[1], raw[2]]);
                }
                let has_meta = cur.u8()? != 0;
                let heatmap_meta = if has_meta {
                    let title = cur.string()?;
                    let unit = cur.string()?;
                    let min_value = cur.f64()?;
                    let max_value = cur.f64()?;
                    let palette = cur.string()?;
                    Some(HeatmapMetadata {
                        title,
                        unit,
                        min_value,
                        max_value,
                        palette,
                    })
                } else {
                    None
                };
                if let Some(mesh) = meshes.last_mut() {
                    mesh.vertex_colors = vertex_colors;
                    mesh.heatmap_meta = heatmap_meta;
                }
            }
            TCODE_CURVE => curves.push(parse_curve(payload)?),
            TCODE_GRPS => {
                let mut cur = Cursor::new(payload);
                let group_count = count_to_usize(u64::from(cur.u32()?))?;
                let mut groups = Vec::with_capacity(group_count);
                for _ in 0..group_count {
                    let name = cur.string()?;
                    let index_count = count_to_usize(u64::from(cur.u32()?))?;
                    let mut object_indices = Vec::with_capacity(index_count);
                    for _ in 0..index_count {
                        object_indices.push(count_to_usize(u64::from(cur.u32()?))?);
                    }
                    groups.push(ThreeDmGroup {
                        name,
                        object_indices,
                    });
                }
                metadata.get_or_insert_with(ThreeDmMetadata::default).groups = groups;
            }
            TCODE_TABLE => {
                let mut cur = Cursor::new(payload);
                let count = count_to_usize(u64::from(cur.u32()?))?;
                table.clear();
                for _ in 0..count {
                    let t = cur.u32()?;
                    let off = cur.u64()?;
                    let len = cur.u32()?;
                    let c = cur.u32()?;
                    table.push((t, off, len, c));
                }
            }
            _ => {
                // Unknown TCODEs are skipped for forward compatibility.
            }
        }
        records.push(ChunkRecord {
            tcode,
            offset: offset as u64,
            length: length as u32,
            crc,
        });
        offset = end;
    }

    // Cross-check the structured chunk table against the chunks
    // actually read (the table chunk itself is never listed).
    let preceding: Vec<&ChunkRecord> = records.iter().filter(|r| r.tcode != TCODE_TABLE).collect();
    if !table.is_empty() {
        if preceding.len() != table.len() {
            return Err(parse_err("3dm chunk table length mismatch"));
        }
        for (rec, &(tcode, off, len, crc)) in preceding.iter().zip(table.iter()) {
            if rec.tcode != tcode || rec.offset != off || rec.length != len || rec.crc != crc {
                return Err(parse_err("3dm chunk table entry mismatch"));
            }
        }
    }
    Ok((meshes, curves, metadata, layer_names))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{make_box, Plane};

    fn temp_path(stem: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!(
            "openrhino_3dm70_{}_{}.3dm",
            std::process::id(),
            stem
        ))
    }

    fn sample() -> (Vec<TriMesh>, Vec<Curve>) {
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
        let curves = vec![
            Curve::line(Vec3::zero(), Vec3::new(3.0, 4.0, 0.0)),
            Curve::circle(Plane::xy(), 2.0, 8),
            Curve::rectangle(Plane::xy(), 4.0, 2.0),
            Curve::from_polyline(
                vec![Vec3::zero(), Vec3::unit_x(), Vec3::new(1.0, 1.0, 1.0)],
                false,
            ),
        ];
        (vec![a, b], curves)
    }

    #[test]
    fn header_and_tcode_chunks() {
        let (meshes, curves) = sample();
        let path = temp_path("header");
        export_3dm(&meshes, &curves, &path).unwrap();
        let bytes = std::fs::read(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(HEADER_3DM.len(), 32);
        assert!(bytes.starts_with(b"3D Geometry File Format       60"));
        assert_eq!(u32::from_le_bytes(bytes[32..36].try_into().unwrap()), 6);
        // First chunk right after the preamble is the layer table.
        assert_eq!(&bytes[40..44], b"LAYR");
        // CRC32 of an empty payload is 0; of "123456789" is the
        // standard CRC-32 check value.
        assert_eq!(crc32(b""), 0);
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
    }

    #[test]
    fn round_trip_preserves_meshes_curves_layers_colors() {
        let (meshes, curves) = sample();
        let path = temp_path("roundtrip");
        export_3dm(&meshes, &curves, &path).unwrap();
        let (got_meshes, got_curves) = import_3dm(&path).unwrap();
        let _ = std::fs::remove_file(&path);

        assert_eq!(got_meshes.len(), meshes.len());
        for (g, e) in got_meshes.iter().zip(meshes.iter()) {
            assert_eq!(g.name, e.name);
            assert_eq!(g.layer, e.layer);
            assert_eq!(g.id, e.id);
            assert_eq!(g.color, e.color);
            assert_eq!(g.positions, e.positions);
            assert_eq!(g.normals, e.normals);
            assert_eq!(g.indices, e.indices);
            assert_eq!(g.edges, e.edges);
            assert!((g.opacity - e.opacity).abs() < 1e-6);
            assert!((g.roughness - e.roughness).abs() < 1e-6);
            assert!((g.metalness - e.metalness).abs() < 1e-6);
        }
        // Distinct layers survived.
        assert_eq!(got_meshes[0].layer, "Metals");
        assert_eq!(got_meshes[1].layer, "Stone");

        assert_eq!(got_curves, curves);
        assert_eq!(got_curves[0].kind, CurveKind::Line);
        assert!(got_curves[1].closed);
        assert_eq!(got_curves[1].kind, CurveKind::Circle);
        assert_eq!(got_curves[2].kind, CurveKind::Rectangle);
        assert_eq!(got_curves[3].kind, CurveKind::Polyline);
    }

    #[test]
    fn round_trip_curve_kinds() {
        let curves = vec![
            Curve::arc(Plane::xy(), 3.0, 0.0, 180.0, 4),
            Curve::polygon(Plane::xy(), 1.0, 6),
            Curve::helix(Vec3::new(1.0, 2.0, 3.0), 2.0, 10.0, 2.0, 8),
            Curve::nurbs_cubic(
                &[Vec3::zero(), Vec3::new(0.0, 1.0, 0.0), Vec3::new(1.0, 1.0, 0.0)],
                7,
                false,
            ),
        ];
        let path = temp_path("kinds");
        export_3dm(&[], &curves, &path).unwrap();
        let (meshes, got) = import_3dm(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert!(meshes.is_empty());
        assert_eq!(got, curves);
    }

    #[test]
    fn empty_round_trip() {
        let path = temp_path("empty");
        export_3dm(&[], &[], &path).unwrap();
        let bytes = std::fs::read(&path).unwrap();
        assert!(bytes.starts_with(HEADER_3DM.as_bytes()));
        let (meshes, curves) = import_3dm(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert!(meshes.is_empty());
        assert!(curves.is_empty());
    }

    #[test]
    fn crc_corruption_is_detected() {
        let (meshes, curves) = sample();
        let path = temp_path("crc");
        export_3dm(&meshes, &curves, &path).unwrap();
        let mut bytes = std::fs::read(&path).unwrap();
        // Flip a byte well inside the first mesh payload.
        let mid = bytes.len() / 2;
        bytes[mid] ^= 0xFF;
        std::fs::write(&path, &bytes).unwrap();
        let result = import_3dm(&path);
        let _ = std::fs::remove_file(&path);
        assert!(result.is_err(), "corrupted 3dm must fail CRC check");
    }

    #[test]
    fn native_rhino_start_chunk_is_not_a_tomo_version() {
        // First 44 bytes of a rhino3dm v6 archive (one triangle and one line).
        let path = temp_path("native_v6");
        let prefix = b"3D Geometry File Format       60\x01\0\0\0\x7e\0\0\0\0\0\0\0";
        std::fs::write(&path, prefix).unwrap();
        let error = import_3dm(&path).unwrap_err().to_string();
        let _ = std::fs::remove_file(&path);
        assert!(error.contains("Native Rhino 3DM (openNURBS)"), "{error}");
    }

    #[test]
    fn bad_header_is_rejected() {
        let path = temp_path("badheader");
        std::fs::write(&path, b"not a rhino file at all........").unwrap();
        assert!(import_3dm(&path).is_err());
        let _ = std::fs::remove_file(&path);
    }

    fn sample_metadata() -> ThreeDmMetadata {
        ThreeDmMetadata {
            unit_system: "millimeters".to_string(),
            layers: vec![
                ("Metals".to_string(), [184, 115, 51]),
                ("Stone".to_string(), [112, 128, 144]),
            ],
            object_layers: vec!["Metals".to_string(), "Stone".to_string()],
            groups: Vec::new(),
        }
    }

    #[test]
    fn metadata_round_trip_preserves_units_layers_colors_objects() {
        let (meshes, curves) = sample();
        let metadata = sample_metadata();
        let path = temp_path("metadata");
        export_3dm_with_metadata(&meshes, &curves, &metadata, &path).unwrap();
        let (got_meshes, got_curves, got_metadata) = import_3dm_with_metadata(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(got_metadata, metadata);
        assert_eq!(got_meshes.len(), meshes.len());
        assert_eq!(got_meshes[0].name, "Bronze Box");
        assert_eq!(got_meshes[0].layer, "Metals");
        assert_eq!(got_meshes[1].layer, "Stone");
        assert_eq!(got_curves, curves);
    }

    #[test]
    fn metadata_export_stays_readable_by_legacy_import() {
        let (meshes, curves) = sample();
        let path = temp_path("metadata_legacy");
        export_3dm_with_metadata(&meshes, &curves, &sample_metadata(), &path).unwrap();
        let (got_meshes, got_curves) = import_3dm(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(got_meshes.len(), meshes.len());
        assert_eq!(got_meshes[1].layer, "Stone");
        assert_eq!(got_curves, curves);
    }

    #[test]
    fn legacy_export_imports_with_empty_metadata() {
        let (meshes, curves) = sample();
        let path = temp_path("legacy_metadata");
        export_3dm(&meshes, &curves, &path).unwrap();
        let (got_meshes, got_curves, metadata) = import_3dm_with_metadata(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(got_meshes.len(), meshes.len());
        assert_eq!(got_curves, curves);
        assert_eq!(metadata.unit_system, "");
        assert!(metadata.object_layers.is_empty());
        assert_eq!(
            metadata.layers,
            vec![
                ("Metals".to_string(), [0, 0, 0]),
                ("Stone".to_string(), [0, 0, 0]),
            ]
        );
    }

    #[test]
    fn metadata_chunk_is_listed_in_chunk_table() {
        let (meshes, curves) = sample();
        let path = temp_path("metadata_table");
        export_3dm_with_metadata(&meshes, &curves, &sample_metadata(), &path).unwrap();
        let bytes = std::fs::read(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        let meta = bytes
            .windows(4)
            .position(|window| window == b"META")
            .expect("META chunk header");
        let tcode = u32::from_le_bytes(bytes[meta..meta + 4].try_into().unwrap());
        assert_eq!(tcode, TCODE_META);
        let length = u32::from_le_bytes(bytes[meta + 4..meta + 8].try_into().unwrap()) as usize;
        let crc = u32::from_le_bytes(bytes[meta + 8..meta + 12].try_into().unwrap());
        let payload = &bytes[meta + CHUNK_HEADER_LEN..meta + CHUNK_HEADER_LEN + length];
        assert_eq!(crc32(payload), crc);

        let table_tcode = bytes
            .windows(4)
            .rposition(|window| window == b"TTBL")
            .expect("TTBL chunk header");
        let table_len =
            u32::from_le_bytes(bytes[table_tcode + 4..table_tcode + 8].try_into().unwrap()) as usize;
        let table = &bytes[table_tcode + CHUNK_HEADER_LEN..table_tcode + CHUNK_HEADER_LEN + table_len];
        let count = u32::from_le_bytes(table[0..4].try_into().unwrap()) as usize;
        let mut listed_meta = false;
        for index in 0..count {
            let base = 4 + index * 20; // tcode(4) + offset(8) + length(4) + crc(4)
            let listed = u32::from_le_bytes(table[base..base + 4].try_into().unwrap());
            if listed == TCODE_META {
                listed_meta = true;
            }
        }
        assert!(listed_meta, "TTBL must list the META chunk");
    }

    fn sample_heatmap_meta() -> HeatmapMetadata {
        HeatmapMetadata {
            title: "UNA Gravity Accessibility".to_string(),
            unit: "idx".to_string(),
            min_value: 0.25,
            max_value: 9.5,
            palette: "depthmapx".to_string(),
        }
    }

    #[test]
    fn vertex_colors_and_heatmap_meta_round_trip() {
        let (mut meshes, curves) = sample();
        meshes[0].vertex_colors = vec![[12, 34, 56]; meshes[0].positions.len()];
        meshes[0].heatmap_meta = Some(sample_heatmap_meta());
        let path = temp_path("vcol_roundtrip");
        export_3dm_with_metadata(&meshes, &curves, &sample_metadata(), &path).unwrap();
        let (got_meshes, got_curves, _) = import_3dm_with_metadata(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(got_meshes[0].vertex_colors, meshes[0].vertex_colors);
        assert_eq!(got_meshes[0].heatmap_meta, Some(sample_heatmap_meta()));
        // The uncolored second mesh gains no colors.
        assert!(got_meshes[1].vertex_colors.is_empty());
        assert!(got_meshes[1].heatmap_meta.is_none());
        assert_eq!(got_curves, curves);
    }

    #[test]
    fn heatmap_meta_without_vertex_colors_round_trip() {
        let (mut meshes, curves) = sample();
        meshes[1].heatmap_meta = Some(sample_heatmap_meta());
        let path = temp_path("vcol_meta_only");
        export_3dm_with_metadata(&meshes, &curves, &sample_metadata(), &path).unwrap();
        let (got_meshes, _, _) = import_3dm_with_metadata(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert!(got_meshes[1].vertex_colors.is_empty());
        assert_eq!(got_meshes[1].heatmap_meta, Some(sample_heatmap_meta()));
    }

    #[test]
    fn groups_round_trip_preserves_names_and_object_indices() {
        let (meshes, curves) = sample();
        let mut metadata = sample_metadata();
        metadata.groups = vec![
            ThreeDmGroup {
                name: "BronzeWorks".to_string(),
                object_indices: vec![0],
            },
            ThreeDmGroup {
                name: "AllObjects".to_string(),
                object_indices: vec![0, 1],
            },
            ThreeDmGroup::default(),
        ];
        let path = temp_path("groups_roundtrip");
        export_3dm_with_metadata(&meshes, &curves, &metadata, &path).unwrap();
        let (got_meshes, got_curves, got_metadata) = import_3dm_with_metadata(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(got_metadata, metadata);
        assert_eq!(got_metadata.groups.len(), 3);
        assert_eq!(got_meshes.len(), meshes.len());
        assert_eq!(got_curves, curves);
    }

    #[test]
    fn uncolored_legacy_export_has_no_vcol_or_grps_chunks() {
        let (meshes, curves) = sample();
        let path = temp_path("vcol_absent");
        export_3dm(&meshes, &curves, &path).unwrap();
        let bytes = std::fs::read(&path).unwrap();
        let (got_meshes, _, metadata) = import_3dm_with_metadata(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert!(
            bytes.windows(4).all(|w| w != b"VCOL"),
            "uncolored meshes must not emit a VCOL chunk"
        );
        assert!(
            bytes.windows(4).all(|w| w != b"GRPS"),
            "empty groups must not emit a GRPS chunk"
        );
        assert!(got_meshes.iter().all(|m| m.vertex_colors.is_empty()));
        assert!(got_meshes.iter().all(|m| m.heatmap_meta.is_none()));
        assert!(metadata.groups.is_empty());
    }

    #[test]
    fn vcol_and_grps_chunks_are_listed_in_chunk_table() {
        let (mut meshes, curves) = sample();
        meshes[0].vertex_colors = vec![[1, 2, 3]; meshes[0].positions.len()];
        meshes[0].heatmap_meta = Some(sample_heatmap_meta());
        let mut metadata = sample_metadata();
        metadata.groups = vec![ThreeDmGroup {
            name: "Pair".to_string(),
            object_indices: vec![0, 1],
        }];
        let path = temp_path("vcol_grps_table");
        export_3dm_with_metadata(&meshes, &curves, &metadata, &path).unwrap();
        let bytes = std::fs::read(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        let table_tcode = bytes
            .windows(4)
            .rposition(|window| window == b"TTBL")
            .expect("TTBL chunk header");
        let table_len =
            u32::from_le_bytes(bytes[table_tcode + 4..table_tcode + 8].try_into().unwrap()) as usize;
        let table = &bytes[table_tcode + CHUNK_HEADER_LEN..table_tcode + CHUNK_HEADER_LEN + table_len];
        let count = u32::from_le_bytes(table[0..4].try_into().unwrap()) as usize;
        let mut listed_vcol = false;
        let mut listed_grps = false;
        for index in 0..count {
            let base = 4 + index * 20;
            let listed = u32::from_le_bytes(table[base..base + 4].try_into().unwrap());
            if listed == TCODE_VCOL {
                listed_vcol = true;
            }
            if listed == TCODE_GRPS {
                listed_grps = true;
            }
        }
        assert!(listed_vcol, "TTBL must list the VCOL chunk");
        assert!(listed_grps, "TTBL must list the GRPS chunk");
    }
}
