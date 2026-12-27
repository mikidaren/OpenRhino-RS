//! Wide native OpenNURBS archive framing for Rhino 7 and 8.
//!
//! On this wire a CRC32 belongs to bytes written directly in one active
//! long chunk. An entire nested chunk, including its header and own CRC,
//! is deliberately excluded. This is a non-cryptographic integrity check.
//! See McNeel opennurbs_archive.cpp (wide chunk begin/end, start and EOF)
//! and opennurbs_3dm.h (public TCODE definitions).
use super::{bad, unsupported, R};

const SHORT: u32 = 0x8000_0000;
const CRC: u32 = 0x8000;
const TABLE_END: u32 = u32::MAX;
const START_COMMENT: u32 = 1;
const EOF: u32 = 0x7fff;
const WIDE_HEADER: usize = 12;
const CLASS: u32 = 0x0002_7ffa;
const CLASS_UUID: u32 = 0x0002_fffb;
const CLASS_DATA: u32 = 0x0002_fffc;
const CLASS_END: u32 = 0x8002_7fff;
const MAX_DEPTH: usize = 32;
const MAX_COMMENT: usize = 4096;

/// Logical output-byte bound. A 64-bit chunk length is not permission to
/// allocate an unbounded archive, especially on wasm32.
pub(super) const MAX_ARCHIVE_BYTES: usize = 256 * 1024 * 1024;
pub(super) const PROPERTIES_TABLE: u32 = 0x1000_0014;
pub(super) const SETTINGS_TABLE: u32 = 0x1000_0015;
pub(super) const MATERIAL_TABLE: u32 = 0x1000_0010;
pub(super) const LAYER_TABLE: u32 = 0x1000_0011;
pub(super) const GROUP_TABLE: u32 = 0x1000_0018;
pub(super) const DEFINITION_TABLE: u32 = 0x1000_0021;
pub(super) const OBJECT_TABLE: u32 = 0x1000_0013;
pub(super) const OPENNURBS_VERSION: u32 = 0xa000_0026;
pub(super) const UNITS_AND_TOLERANCES: u32 = 0x2000_8031;

// Standard V70/V80 order, including mandatory empty framing tables. Rhino
// desktop expects the bitmap and other ancillary tables even when the model
// contains no such data. Their only payload is a zero-valued TABLE_END.
pub(super) const EMPTY_COMPAT_TABLES: [u32; 7] = [
    0x1000_0016, // bitmap
    0x1000_0025, // texture mapping
    0x1000_0023, // linetype
    0x1000_0019, // text style
    0x1000_0020, // dimension style
    0x1000_0012, // light
    0x1000_0022, // hatch pattern
];
const AUTHORED_TABLES: [u32; 7] = [
    PROPERTIES_TABLE, SETTINGS_TABLE, MATERIAL_TABLE, LAYER_TABLE,
    GROUP_TABLE, DEFINITION_TABLE, OBJECT_TABLE,
];
const TABLES: [u32; 14] = [
    PROPERTIES_TABLE, SETTINGS_TABLE,
    EMPTY_COMPAT_TABLES[0], EMPTY_COMPAT_TABLES[1],
    MATERIAL_TABLE, EMPTY_COMPAT_TABLES[2], LAYER_TABLE, GROUP_TABLE,
    EMPTY_COMPAT_TABLES[3], EMPTY_COMPAT_TABLES[4], EMPTY_COMPAT_TABLES[5],
    EMPTY_COMPAT_TABLES[6], DEFINITION_TABLE, OBJECT_TABLE,
];
const REQUIRED_TABLES: u16 = (1 << 0) | (1 << 1) | (1 << 6) | (1 << 13);
const HISTORY_TABLE: u32 = 0x1000_0026;

/// Compatibility marker emitted by McNeel's V70 and V80 archive fixtures.
/// It declares a record-reader epoch, not preservation of source properties.
pub(super) const NATIVE_COMPAT_VERSION: u64 = 2_450_037_360;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ArchiveVersion {
    V7,
    V8,
}
impl ArchiveVersion {
    pub(super) fn number(self) -> u32 {
        match self {
            Self::V7 => 70,
            Self::V8 => 80,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct EncodedChunk {
    bytes: Vec<u8>,
    depth: usize,
}
impl EncodedChunk {
    pub(super) fn as_bytes(&self) -> &[u8] {
        &self.bytes
    }
    #[cfg(test)]
    pub(super) fn into_bytes(self) -> Vec<u8> {
        self.bytes
    }
    fn tag(&self) -> u32 {
        // Invariant from the only two constructors, encode_chunk/class.
        u32::from_le_bytes([self.bytes[0], self.bytes[1], self.bytes[2], self.bytes[3]])
    }
}

const fn crc_table() -> [u32; 256] {
    let mut table = [0; 256];
    let mut i = 0;
    while i < table.len() {
        let mut p = i as u32;
        let mut k = 0;
        while k < 8 {
            p = (p >> 1) ^ ((0u32.wrapping_sub(p & 1)) & 0xedb8_8320);
            k += 1;
        }
        table[i] = p;
        i += 1;
    }
    table
}
const CRC_TABLE: [u32; 256] = crc_table();

fn bounds(limit: usize) -> R<usize> {
    if !(WIDE_HEADER..=MAX_ARCHIVE_BYTES).contains(&limit) {
        return Err(bad(
            "native 3DM writer byte budget is outside admissible bounds",
        ));
    }
    Ok(limit)
}
fn append(buf: &mut Vec<u8>, data: &[u8], limit: usize) -> R<()> {
    let n = buf
        .len()
        .checked_add(data.len())
        .filter(|n| *n <= limit)
        .ok_or_else(|| bad("native 3DM writer exceeded its byte budget"))?;
    if n > buf.capacity() {
        let cap = buf.capacity().saturating_mul(2).max(64).max(n).min(limit);
        buf.try_reserve_exact(cap - buf.len())
            .map_err(|_| bad("native 3DM writer could not reserve output bytes"))?;
    }
    buf.extend_from_slice(data);
    Ok(())
}
fn header(tag: u32, value: u64) -> [u8; WIDE_HEADER] {
    let mut result = [0; WIDE_HEADER];
    result[..4].copy_from_slice(&tag.to_le_bytes());
    result[4..].copy_from_slice(&value.to_le_bytes());
    result
}

#[derive(Clone, Copy)]
struct TableGuard {
    tag: u32,
    required_record: bool,
}
impl TableGuard {
    fn contains(self, tag: u32, value: Option<u64>) -> bool {
        match self.tag {
            PROPERTIES_TABLE => {
                tag == OPENNURBS_VERSION
                    && !self.required_record
                    && value == Some(NATIVE_COMPAT_VERSION)
            }
            SETTINGS_TABLE => {
                tag == UNITS_AND_TOLERANCES && !self.required_record && value.is_none()
            }
            MATERIAL_TABLE => tag == 0x2000_8040 && value.is_none(),
            LAYER_TABLE => tag == 0x2000_8050 && value.is_none(),
            GROUP_TABLE => tag == 0x2000_8073 && value.is_none(),
            DEFINITION_TABLE => tag == 0x2000_8076 && value.is_none(),
            OBJECT_TABLE => tag == 0x2000_8070 && value.is_none(),
            _ => false,
        }
    }
    fn note(&mut self, tag: u32) {
        if matches!(tag, OPENNURBS_VERSION | UNITS_AND_TOLERANCES) {
            self.required_record = true;
        }
    }
    fn check_required(self) -> R<()> {
        if matches!(self.tag, PROPERTIES_TABLE | SETTINGS_TABLE) && !self.required_record {
            return Err(bad(
                "native 3DM properties marker or units record is missing",
            ));
        }
        Ok(())
    }
}

pub(super) struct ChunkWriter<'a> {
    buf: &'a mut Vec<u8>,
    limit: usize,
    depth: usize,
    deepest: usize,
    crc: Option<u32>,
    table: Option<TableGuard>,
}
impl ChunkWriter<'_> {
    fn at_root(buf: &mut Vec<u8>, limit: usize) -> ChunkWriter<'_> {
        ChunkWriter {
            buf,
            limit,
            depth: 0,
            deepest: 0,
            crc: None,
            table: None,
        }
    }
    fn check_child(&self, levels: usize, tag: u32, value: Option<u64>) -> R<usize> {
        if self.table.is_some_and(|table| !table.contains(tag, value)) {
            return Err(bad(
                "native 3DM record is unexpected or duplicated in this table",
            ));
        }
        self.depth
            .checked_add(levels)
            .filter(|&d| d <= MAX_DEPTH)
            .ok_or_else(|| bad("native 3DM writer exceeded its chunk nesting budget"))
    }
    fn note_child(&mut self, deepest: usize, tag: u32) {
        self.deepest = self.deepest.max(deepest);
        if let Some(table) = &mut self.table {
            table.note(tag);
        }
    }
    /// Append directly authored fields to this chunk and update only its CRC.
    pub(super) fn raw(&mut self, bytes: &[u8]) -> R<()> {
        if self.table.is_some() {
            return Err(bad(
                "native 3DM tables accept framed records, not raw bytes",
            ));
        }
        append(self.buf, bytes, self.limit)?;
        if let Some(c) = &mut self.crc {
            for &b in bytes {
                *c = (*c >> 8) ^ CRC_TABLE[((*c ^ u32::from(b)) & 255) as usize];
            }
        }
        Ok(())
    }
    /// Append a checked framed child. This cannot take arbitrary bytes.
    pub(super) fn child(&mut self, child: &EncodedChunk) -> R<()> {
        let tag = child.tag();
        let deepest = self.check_child(child.depth, tag, None)?;
        append(self.buf, child.as_bytes(), self.limit)?;
        self.note_child(deepest, tag);
        Ok(())
    }
    /// Append an already-complete short record with its exact on-wire bits.
    pub(super) fn short(&mut self, tag: u32, value: u64) -> R<()> {
        // The sentinel uses all bits including CRC. It is a short marker,
        // has zero value, never includes a CRC, and is owned by table().
        if tag & SHORT == 0 || tag == TABLE_END || tag & CRC != 0 {
            return Err(bad("invalid native 3DM short record type"));
        }
        let deepest = self.check_child(1, tag, Some(value))?;
        append(self.buf, &header(tag, value), self.limit)?;
        self.note_child(deepest, tag);
        Ok(())
    }
    /// Write a long record in place; drop the entire record on any failure.
    /// Descendants use fresh per-chunk CRC state and never touch the parent's.
    pub(super) fn long(
        &mut self,
        tag: u32,
        body: impl FnOnce(&mut ChunkWriter<'_>) -> R<()>,
    ) -> R<()> {
        if tag == 0 || tag & SHORT != 0 {
            return Err(bad("invalid native 3DM long record type"));
        }
        let depth = self.check_child(1, tag, None)?;
        let start = self.buf.len();
        append(self.buf, &header(tag, 0), self.limit)?;
        let result = (|| {
            let mut child = ChunkWriter {
                buf: self.buf,
                limit: self.limit,
                depth,
                deepest: depth,
                crc: (tag & CRC != 0).then_some(u32::MAX),
                table: None,
            };
            body(&mut child)?;
            if let Some(c) = child.crc {
                // Patch after the body so the stored length includes the CRC.
                append(child.buf, &(!c).to_le_bytes(), child.limit)?;
            }
            let len = u64::try_from(child.buf.len() - start - WIDE_HEADER)
                .map_err(|_| bad("native 3DM chunk length exceeds 64-bit wire width"))?;
            child.buf[start + 4..start + WIDE_HEADER].copy_from_slice(&len.to_le_bytes());
            Ok(child.deepest)
        })();
        match result {
            Ok(deepest) => {
                self.note_child(deepest, tag);
                Ok(())
            }
            Err(error) => {
                self.buf.truncate(start);
                Err(error)
            }
        }
    }
    /// Native class envelope, without manufacturing class user data.
    /// UUID is in native archive byte order, not network UUID order.
    pub(super) fn class(
        &mut self,
        id: [u8; 16],
        data: impl FnOnce(&mut ChunkWriter<'_>) -> R<()>,
    ) -> R<()> {
        if id == [0; 16] {
            return Err(bad("native 3DM class requires a nonnil class UUID"));
        }
        self.long(CLASS, |c| {
            c.long(CLASS_UUID, |u| u.raw(&id))?;
            c.long(CLASS_DATA, data)?;
            c.short(CLASS_END, 0)
        })
    }
}

#[cfg(test)]
pub(super) fn encode_chunk(
    tag: u32,
    limit: usize,
    body: impl FnOnce(&mut ChunkWriter<'_>) -> R<()>,
) -> R<EncodedChunk> {
    let mut bytes = Vec::new();
    let mut w = ChunkWriter::at_root(&mut bytes, bounds(limit)?);
    w.long(tag, body)?;
    let depth = w.deepest;
    Ok(EncodedChunk { bytes, depth })
}
pub(super) fn encode_class(
    id: [u8; 16],
    limit: usize,
    data: impl FnOnce(&mut ChunkWriter<'_>) -> R<()>,
) -> R<EncodedChunk> {
    let mut bytes = Vec::new();
    let mut w = ChunkWriter::at_root(&mut bytes, bounds(limit)?);
    w.class(id, data)?;
    let depth = w.deepest;
    Ok(EncodedChunk { bytes, depth })
}

pub(super) struct ArchiveWriter {
    bytes: Vec<u8>,
    limit: usize,
    seen: u16,
    last_table: Option<usize>,
}
impl ArchiveWriter {
    pub(super) fn new(version: ArchiveVersion, comment: &str, limit: usize) -> R<Self> {
        let limit = bounds(limit)?;
        if comment.len() > MAX_COMMENT
            || comment
                .chars()
                .any(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t'))
        {
            return Err(bad("invalid native 3DM archive comment"));
        }
        let preamble = format!("3D Geometry File Format {:>8}", version.number());
        let mut bytes = Vec::new();
        append(&mut bytes, preamble.as_bytes(), limit)?;
        ChunkWriter::at_root(&mut bytes, limit).long(START_COMMENT, |c| {
            c.raw(comment.as_bytes())?;
            c.raw(&[0x1a, 0])
        })?;
        Ok(Self {
            bytes,
            limit,
            seen: 0,
            last_table: None,
        })
    }
    fn empty_table(&mut self, tag: u32) -> R<()> {
        ChunkWriter::at_root(&mut self.bytes, self.limit).long(tag, |t| {
            append(t.buf, &header(TABLE_END, 0), t.limit)
        })
    }
    /// Write one supported top-level table in canonical OpenNURBS order.
    /// The body closure writes record chunks; the table sentinel is automatic.
    pub(super) fn table(
        &mut self,
        tag: u32,
        records: impl FnOnce(&mut ChunkWriter<'_>) -> R<()>,
    ) -> R<()> {
        if !AUTHORED_TABLES.contains(&tag) {
            return Err(unsupported("native 3DM writer does not author this archive table"));
        }
        let index = TABLES
            .iter()
            .position(|&t| t == tag)
            .ok_or_else(|| unsupported("native 3DM writer does not author this archive table"))?;
        if self.last_table.is_some_and(|last| last >= index)
            || REQUIRED_TABLES & ((1 << index) - 1) & !self.seen != 0
        {
            return Err(bad(
                "native 3DM table order, prerequisite or uniqueness is invalid",
            ));
        }
        let first = self.last_table.map_or(0, |last| last + 1);
        let start = self.bytes.len();
        let result = (|| -> R<()> {
            // A skipped optional authored table is also an ordinary empty
            // table. Required tables were checked before making any writes.
            for &missing in &TABLES[first..index] {
                self.empty_table(missing)?;
            }
            ChunkWriter::at_root(&mut self.bytes, self.limit).long(tag, |table| {
                table.table = Some(TableGuard {
                    tag,
                    required_record: false,
                });
                records(table)?;
                table
                    .table
                    .take()
                    .ok_or_else(|| bad("missing native 3DM table state"))?
                    .check_required()?;
                append(table.buf, &header(TABLE_END, 0), table.limit)
            })
        })();
        if let Err(error) = result {
            // The inserted framing and the requested record table are one
            // operation; a failed record callback cannot leave early tables.
            self.bytes.truncate(start);
            return Err(error);
        }
        for written in first..=index {
            self.seen |= 1 << written;
        }
        self.last_table = Some(index);
        Ok(())
    }
    pub(super) fn finish(mut self) -> R<Vec<u8>> {
        if self.seen & REQUIRED_TABLES != REQUIRED_TABLES {
            return Err(bad("native 3DM writer is missing required archive tables"));
        }
        self.empty_table(HISTORY_TABLE)?;
        let size = self
            .bytes
            .len()
            .checked_add(WIDE_HEADER + 8)
            .and_then(|n| u64::try_from(n).ok())
            .ok_or_else(|| bad("native 3DM EOF size overflow"))?;
        ChunkWriter::at_root(&mut self.bytes, self.limit)
            .long(EOF, |c| c.raw(&size.to_le_bytes()))?;
        Ok(self.bytes)
    }
}

#[cfg(test)]
#[path = "write_container_tests.rs"]
mod tests;
