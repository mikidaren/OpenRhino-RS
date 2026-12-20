//! Public, already-decompressed DWG **logical** object directory.
//! Does not open a DWG container, bootstrap sections, or attempt protected
//! data recovery. Source Header decoding belongs to the upstream container
//! admission layer; the unit number passed here is not a byte-position guess.
//!
//! ODA Open Design Specification, §20 (object framing), §23 (Handles).
//! Handles subpages use big-endian lengths and CRC, resetting the delta
//! accumulators per page (see also LibreDWG's public Handles decoder).
use super::{
    crc16, decode_records, object_record, DwgAnalyticCurve, DwgNativeError, DwgUnits, DwgVersion,
    PlainDwgRecord, PlainDwgSelection, Read,
};
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

const MAX_OBJECT_BYTES: usize = 16 * 1024 * 1024;
const MAX_HANDLES_BYTES: usize = 1024 * 1024;
const MAX_RECORDS: usize = 32768;
const MAX_HANDLE_PAGE: usize = 2040;
// Ordinary public-acdb logical section prefix, not an object.
const OBJECTS_PREFIX: [u8; 4] = [0xca, 0x0d, 0, 0];

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum LogicalAdmission {
    /// The caller has established that these standard logical sections are
    /// clear and were obtained without processing cryptographic protection.
    VerifiedUnprotected,
    Protected,
    Unverified,
}

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum DwgUnitsPolicy {
    RequireInsunits,
    /// May disambiguate missing or unitless source units. A nonzero known
    /// declaration must match this value, never be overridden.
    Explicit(DwgUnits),
}

pub struct PlainLogicalDirectoryInput<'a> {
    pub admission: LogicalAdmission,
    pub version: DwgVersion,
    pub handles: &'a [u8],
    pub objects: &'a [u8],
    /// Unchanged INSUNITS from a separately validated Header field, if any.
    pub source_insunits: Option<u16>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LogicalDirectoryError {
    ProtectedInput,
    UnverifiedInput,
    WholeFileNotSupported,
    UnitsRequired,
    UnsupportedInsunits(u16),
    ConflictingInsunits {
        declared: u16,
        explicit: DwgUnits,
    },
    Malformed(&'static str),
    InvalidIndex {
        handle: u64,
        offset: usize,
        source: DwgNativeError,
    },
    MapChecksum {
        page: usize,
    },
    ResourceLimit,
    RecordSet(DwgNativeError),
    /// The exact decoder did not reconcile this handle with one indexed record.
    DecoderAccounting {
        handle: u64,
    },
    /// Strict mode never returns a partial selection or a success flag for
    /// a set with unknown records or unaccounted logical bytes.
    Incomplete {
        excluded: usize,
        unindexed: usize,
    },
}
use LogicalDirectoryError::{Malformed as Bad, ResourceLimit};
type R<T> = Result<T, LogicalDirectoryError>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogicalObjectEntry {
    pub handle: u64,
    pub object_type: u16,
    pub byte_range: Range<usize>,
    pub disposition: LogicalObjectDisposition,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogicalObjectDisposition {
    ExactGeometry,
    LayerMetadata,
    Excluded,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogicalObjectExclusion {
    pub handle: u64,
    pub object_type: u16,
    pub byte_range: Range<usize>,
    pub reason: &'static str,
    pub related_layer_handle: Option<u64>,
}
/// Logical-only diagnostic, never evidence that a DWG container was loaded
/// or that unsupported model objects were reconstructed.
#[derive(Debug, PartialEq)]
pub struct LogicalDirectoryInventory {
    pub source_insunits: Option<u16>,
    pub objects: Vec<LogicalObjectEntry>,
    pub selected: PlainDwgSelection,
    pub excluded: Vec<LogicalObjectExclusion>,
    pub unindexed: Vec<Range<usize>>,
    pub coverage: LogicalObjectsCoverage,
}
#[derive(Debug, PartialEq)]
pub struct CompleteLogicalSelection {
    pub source_insunits: Option<u16>,
    pub objects: Vec<LogicalObjectEntry>,
    pub selected: PlainDwgSelection,
    pub coverage: LogicalObjectsCoverage,
}
/// Byte counts for supplied logical Objects alone, never full-file coverage.
/// Framed bytes include excluded records: their framing was verified, but
/// their geometry and semantics were not imported.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LogicalObjectsCoverage {
    pub section_bytes: usize,
    pub preamble_bytes: usize,
    pub framed_record_bytes: usize,
    pub unindexed_bytes: usize,
}
impl LogicalDirectoryInventory {
    pub fn is_complete(&self) -> bool {
        self.excluded.is_empty() && self.unindexed.is_empty()
    }
}

fn units(raw: Option<u16>, policy: DwgUnitsPolicy) -> R<DwgUnits> {
    use DwgUnits::*;
    let (declared, unit) = match raw {
        Some(1) => (1, Inches),
        Some(2) => (2, Feet),
        Some(4) => (4, Millimetres),
        Some(6) => (6, Metres),
        None | Some(0) => {
            return match policy {
                DwgUnitsPolicy::RequireInsunits => Err(LogicalDirectoryError::UnitsRequired),
                DwgUnitsPolicy::Explicit(x) => Ok(x),
            }
        }
        Some(v) => return Err(LogicalDirectoryError::UnsupportedInsunits(v)),
    };
    if let DwgUnitsPolicy::Explicit(explicit) = policy {
        if explicit != unit {
            return Err(LogicalDirectoryError::ConflictingInsunits { declared, explicit });
        }
    }
    Ok(unit)
}
fn raw_container(bytes: &[u8]) -> bool {
    bytes
        .get(..6)
        .is_some_and(|h| &h[..2] == b"AC" && h[2..].iter().all(u8::is_ascii_digit))
}

fn handle_delta(r: &mut Read<'_>) -> R<u64> {
    let start = r.i;
    let v = r
        .unsigned_modular()
        .map_err(|_| Bad("invalid handle delta"))?;
    if v == 0 {
        return Err(Bad("null or duplicate handle delta"));
    }
    if r.i - start > 1 && r.b[r.i - 1] & 0x7f == 0 {
        return Err(Bad("noncanonical handle delta"));
    }
    Ok(v)
}

/// Signed public modular character (sign/magnitude, terminal 0x40 flag).
/// The handle delta is a separate unsigned integer in the same map.
fn object_delta(r: &mut Read<'_>) -> R<(bool, usize)> {
    let mut v = 0u64;
    let mut previous = 0;
    for j in 0..10 {
        let byte = r
            .byte()
            .map_err(|_| Bad("unterminated object offset delta"))?;
        let last = byte & 0x80 == 0;
        let digit = u64::from(byte & if last { 0x3f } else { 0x7f });
        if j == 9 && (digit > 1 || !last) {
            return Err(Bad("object offset delta overflow"));
        }
        v |= digit << (j * 7);
        if last {
            let negative = byte & 0x40 != 0;
            if (v == 0 && negative) || (j > 0 && digit == 0 && previous & 0x40 == 0) {
                return Err(Bad("noncanonical signed object offset delta"));
            }
            // No admissible delta between two logical Objects addresses
            // can exceed the app-level section cap. Check in wire-width
            // arithmetic before narrowing, so native and WASM32 classify
            // oversized offsets identically.
            if v > MAX_OBJECT_BYTES as u64 {
                return Err(ResourceLimit);
            }
            return Ok((negative, v as usize));
        }
        previous = byte;
    }
    Err(Bad("unterminated object offset delta"))
}
/// Exact source positions of a row in the already-plain logical Handles
/// section. The page index is the checked native Handles map subpage, not
/// the externally supplied transport page. Never a raw-file offset.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct HandleMapRowReceipt {
    pub handle: u64,
    pub object_offset: usize,
    pub map_page_index: usize,
    pub encoded_range: Range<usize>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct HandleMapFrameReceipt {
    pub map_page_index: usize,
    pub length_range: Range<usize>,
    pub checksum_range: Range<usize>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct HandleMapReceipt {
    pub rows: Vec<HandleMapRowReceipt>,
    pub frames: Vec<HandleMapFrameReceipt>,
    pub map_page_count: usize,
    pub section_bytes: usize,
    pub framing_bytes: usize,
}
/// Role-specific logical limits, also usable before allocating/decompressing
/// verified public transport sections in the manifest admission path.
pub(super) fn check_logical_lengths(handles_len: usize, objects_len: usize) -> R<()> {
    if handles_len > MAX_HANDLES_BYTES || objects_len > MAX_OBJECT_BYTES {
        return Err(ResourceLimit);
    }
    Ok(())
}

pub(super) fn map_rows_with_receipt(bytes: &[u8], objects_len: usize) -> R<HandleMapReceipt> {
    if raw_container(bytes) {
        return Err(LogicalDirectoryError::WholeFileNotSupported);
    }
    check_logical_lengths(bytes.len(), objects_len)?;
    let mut cursor = 0;
    let mut page = 0;
    let mut rows = Vec::new();
    let mut frames = Vec::new();
    let mut handles = BTreeSet::new();
    loop {
        let length = usize::from(u16::from_be_bytes(
            bytes
                .get(cursor..)
                .and_then(|b| b.get(..2))
                .ok_or(Bad("missing object map terminator or page length"))?
                .try_into()
                .map_err(|_| Bad("invalid object map page length"))?,
        ));
        if !(2..=MAX_HANDLE_PAGE).contains(&length) {
            return Err(Bad("object map page size outside public profile"));
        }
        let end = cursor.checked_add(length).ok_or(ResourceLimit)?;
        let next = end.checked_add(2).ok_or(ResourceLimit)?;
        let checked = bytes
            .get(cursor..end)
            .ok_or(Bad("truncated object map page"))?;
        let expected = u16::from_be_bytes(
            bytes
                .get(end..next)
                .ok_or(Bad("truncated object map CRC"))?
                .try_into()
                .map_err(|_| Bad("invalid object map CRC width"))?,
        );
        if crc16(checked) != expected {
            return Err(LogicalDirectoryError::MapChecksum { page });
        }
        frames.push(HandleMapFrameReceipt {
            map_page_index: page,
            length_range: cursor..cursor + 2,
            checksum_range: end..next,
        });
        if length == 2 {
            if next != bytes.len() {
                return Err(Bad("extra data after complete object map"));
            }
            let map_page_count = page + 1;
            let encoded: usize = rows
                .iter()
                .map(|r: &HandleMapRowReceipt| r.encoded_range.len())
                .sum();
            let framing_bytes = bytes
                .len()
                .checked_sub(encoded)
                .ok_or(Bad("invalid Handles byte accounting"))?;
            if framing_bytes != 4 * map_page_count {
                return Err(Bad("invalid Handles page framing accounting"));
            }
            return Ok(HandleMapReceipt {
                rows,
                frames,
                map_page_count,
                section_bytes: bytes.len(),
                framing_bytes,
            });
        }
        let mut r = Read::new(&checked[2..]);
        let mut handle = 0u64;
        let mut offset = 0usize;
        while r.i < r.b.len() {
            if rows.len() == MAX_RECORDS {
                return Err(ResourceLimit);
            }
            let entry_start = cursor + 2 + r.i;
            handle = handle
                .checked_add(handle_delta(&mut r)?)
                .ok_or(Bad("handle delta overflows"))?;
            if !handles.insert(handle) {
                return Err(Bad("duplicate handle in object map"));
            }
            let (negative, delta) = object_delta(&mut r)?;
            offset = if negative {
                offset.checked_sub(delta)
            } else {
                offset.checked_add(delta)
            }
            .ok_or(Bad("object map address arithmetic outside section"))?;
            if offset >= objects_len {
                return Err(Bad("object map address outside logical Objects"));
            }
            rows.push(HandleMapRowReceipt {
                handle,
                object_offset: offset,
                map_page_index: page,
                encoded_range: entry_start..cursor + 2 + r.i,
            });
        }
        cursor = next;
        page += 1;
    }
}

// Keep the historic logical-selection entry point on the same parser.
fn map_rows(bytes: &[u8], objects_len: usize) -> R<Vec<(u64, usize)>> {
    Ok(map_rows_with_receipt(bytes, objects_len)?
        .rows
        .into_iter()
        .map(|r| (r.handle, r.object_offset))
        .collect())
}

/// Get an object's bounded span without scanning its payload or calculating
/// its CRC. Inspect *all* spans for overlap before doing any full-record
/// checksum, so colliding entries cannot multiply work on one giant record.
fn extent(objects: &[u8], offset: usize) -> R<Range<usize>> {
    let mut r = Read::new(objects.get(offset..).ok_or(Bad("mapped object offset"))?);
    let read_word = |r: &mut Read<'_>| -> R<u16> {
        Ok(u16::from_le_bytes(
            r.take(2)
                .map_err(|_| Bad("truncated modular object length"))?
                .try_into()
                .map_err(|_| Bad("invalid modular object length"))?,
        ))
    };
    let first = read_word(&mut r)?;
    let mut len = usize::from(first & 0x7fff);
    if first & 0x8000 != 0 {
        let high = read_word(&mut r)?;
        if high & 0x8000 != 0 || high == 0 {
            return Err(Bad("noncanonical or overlarge object length"));
        }
        len |= usize::from(high) << 15;
    }
    let tail = r
        .unsigned_modular()
        .map_err(|_| Bad("invalid object handle stream length"))?;
    if tail > (len as u64) * 8 || len == 0 {
        return Err(Bad("object handle stream exceeds its object body"));
    }
    let end = offset
        .checked_add(r.i)
        .and_then(|n| n.checked_add(len))
        .and_then(|n| n.checked_add(2))
        .ok_or(ResourceLimit)?;
    if end > objects.len() {
        return Err(Bad("mapped object extends beyond logical Objects"));
    }
    Ok(offset..end)
}
fn exclusions_reason(kind: u16, original: &'static str) -> &'static str {
    match (kind, original) {
        (0x07 | 0x08, "unsupported plain DWG object type") => {
            "native INSERT/MINSERT block hierarchy not decoded"
        }
        _ => original,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DecodeReceipt {
    ExactGeometry(u16),
    LayerMetadata,
    Excluded {
        kind: u16,
        reason: &'static str,
        related_layer_handle: Option<u64>,
    },
}
impl DecodeReceipt {
    fn object_type(self) -> u16 {
        match self {
            Self::ExactGeometry(kind) | Self::Excluded { kind, .. } => kind,
            Self::LayerMetadata => 51,
        }
    }
    fn disposition(self) -> LogicalObjectDisposition {
        match self {
            Self::ExactGeometry(_) => LogicalObjectDisposition::ExactGeometry,
            Self::LayerMetadata => LogicalObjectDisposition::LayerMetadata,
            Self::Excluded { .. } => LogicalObjectDisposition::Excluded,
        }
    }
}

fn note_receipt(
    receipts: &mut BTreeMap<u64, DecodeReceipt>,
    handle: u64,
    receipt: DecodeReceipt,
) -> R<()> {
    if receipts.insert(handle, receipt).is_some() {
        return Err(LogicalDirectoryError::DecoderAccounting { handle });
    }
    Ok(())
}

fn take_receipt(
    receipts: &mut BTreeMap<u64, DecodeReceipt>,
    handle: u64,
    indexed_type: u16,
) -> R<DecodeReceipt> {
    match receipts.remove(&handle) {
        Some(receipt) if receipt.object_type() == indexed_type => Ok(receipt),
        _ => Err(LogicalDirectoryError::DecoderAccounting { handle }),
    }
}

fn curve_object_type(curve: &DwgAnalyticCurve) -> u16 {
    match curve {
        DwgAnalyticCurve::Arc { .. } => 17,
        DwgAnalyticCurve::Circle { .. } => 18,
        DwgAnalyticCurve::Line { .. } => 19,
        DwgAnalyticCurve::Spline(_) => 0x24,
        DwgAnalyticCurve::LwPolyline(_) => 0x4d,
    }
}

/// All record boundaries, persistent identity and CRCs are checked. Only
/// known exact types are decoded; the omissions identify each unchecked
/// payload by type, handle and byte range. Unindexed spans do not pretend
/// to be geometry or permissible padding. Malformed known or unknown
/// record framing, unresolved layer references and resource limits are
/// errors, not omissions.
pub fn inspect_plain_logical_directory(
    input: PlainLogicalDirectoryInput<'_>,
    policy: DwgUnitsPolicy,
) -> R<LogicalDirectoryInventory> {
    match input.admission {
        LogicalAdmission::Protected => return Err(LogicalDirectoryError::ProtectedInput),
        LogicalAdmission::Unverified => return Err(LogicalDirectoryError::UnverifiedInput),
        LogicalAdmission::VerifiedUnprotected => {}
    }
    if raw_container(input.handles) || raw_container(input.objects) {
        return Err(LogicalDirectoryError::WholeFileNotSupported);
    }
    check_logical_lengths(input.handles.len(), input.objects.len())?;
    let source_units = units(input.source_insunits, policy)?;
    let rows = map_rows(input.handles, input.objects.len())?;
    let mut ranges = Vec::with_capacity(rows.len());
    for (handle, offset) in rows {
        let range = extent(input.objects, offset)?;
        ranges.push((handle, range));
    }
    let mut ordered = ranges.iter().map(|(_, r)| r.clone()).collect::<Vec<_>>();
    ordered.sort_unstable_by_key(|r| r.start);
    if ordered.windows(2).any(|r| r[0].end > r[1].start) {
        return Err(Bad("overlapping or aliased DWG object records"));
    }
    // Preserve any unindexed logical bytes in the diagnostic. Only the
    // explicitly documented four-byte preamble can be identified here.
    let preamble =
        input.objects.starts_with(&OBJECTS_PREFIX) && ordered.first().is_none_or(|r| r.start >= 4);
    let preamble_bytes = if preamble { OBJECTS_PREFIX.len() } else { 0 };
    let mut pos = preamble_bytes;
    let mut omitted_ranges = Vec::new();
    for r in ordered {
        if pos < r.start {
            omitted_ranges.push(pos..r.start)
        }
        pos = r.end;
    }
    if pos < input.objects.len() {
        omitted_ranges.push(pos..input.objects.len());
    }

    let mut records = Vec::with_capacity(ranges.len());
    let mut indexed = Vec::with_capacity(ranges.len());
    let mut framed_record_bytes = 0;
    for (handle, range) in ranges {
        let failed = |source| LogicalDirectoryError::InvalidIndex {
            handle,
            offset: range.start,
            source,
        };
        let (end, mut body, _) = object_record(input.objects, range.start).map_err(failed)?;
        if end != range.end || body.end == 0 {
            return Err(Bad("object framing disagrees with indexed extent"));
        }
        let object_type = body.ot().map_err(failed)?;
        if body.handle().map_err(failed)? != (0, handle) {
            return Err(Bad("object identity differs from map handle"));
        }
        records.push(PlainDwgRecord {
            handle,
            bytes: &input.objects[range.clone()],
        });
        framed_record_bytes += range.len();
        indexed.push((handle, object_type, range));
    }
    let report = decode_records(input.version, source_units, &records, true)
        .map_err(LogicalDirectoryError::RecordSet)?;
    // Cardinality alone cannot distinguish a repeated handle from an omitted
    // handle. Reconcile geometry, layers and omissions against the indexed
    // identity and native type before exposing any diagnostic result.
    let mut receipts = BTreeMap::new();
    for (handle, layer) in &report.selected.layers {
        if *handle != layer.handle {
            return Err(LogicalDirectoryError::DecoderAccounting { handle: *handle });
        }
        note_receipt(&mut receipts, *handle, DecodeReceipt::LayerMetadata)?;
    }
    for entity in &report.selected.entities {
        note_receipt(
            &mut receipts,
            entity.source.handle,
            DecodeReceipt::ExactGeometry(curve_object_type(&entity.source.curve)),
        )?;
    }
    let mut excluded = Vec::with_capacity(report.excluded.len());
    for e in report.excluded {
        note_receipt(
            &mut receipts,
            e.handle,
            DecodeReceipt::Excluded {
                kind: e.object_type,
                reason: e.reason,
                related_layer_handle: e.related_layer_handle,
            },
        )?;
    }
    let mut entries = Vec::with_capacity(indexed.len());
    for (handle, object_type, byte_range) in indexed {
        let receipt = take_receipt(&mut receipts, handle, object_type)?;
        if let DecodeReceipt::Excluded {
            reason,
            related_layer_handle,
            ..
        } = receipt
        {
            excluded.push(LogicalObjectExclusion {
                handle,
                object_type,
                byte_range: byte_range.clone(),
                reason: exclusions_reason(object_type, reason),
                related_layer_handle,
            });
        }
        entries.push(LogicalObjectEntry {
            handle,
            object_type,
            byte_range,
            disposition: receipt.disposition(),
        });
    }
    if let Some((&handle, _)) = receipts.first_key_value() {
        return Err(LogicalDirectoryError::DecoderAccounting { handle });
    }
    let unindexed_bytes: usize = omitted_ranges.iter().map(Range::len).sum();
    let coverage = LogicalObjectsCoverage {
        section_bytes: input.objects.len(),
        preamble_bytes,
        framed_record_bytes,
        unindexed_bytes,
    };
    if preamble_bytes + framed_record_bytes + unindexed_bytes != coverage.section_bytes {
        return Err(Bad("inconsistent logical Objects byte accounting"));
    }
    Ok(LogicalDirectoryInventory {
        source_insunits: input.source_insunits,
        objects: entries,
        selected: report.selected,
        excluded,
        unindexed: omitted_ranges,
        coverage,
    })
}

/// Atomic strict selection. Completeness refers solely to the supplied
/// logical sections and the explicitly supported types. This API does not
/// certify that a raw drawing container was read by an upstream caller.
pub fn read_plain_logical_directory(
    input: PlainLogicalDirectoryInput<'_>,
    policy: DwgUnitsPolicy,
) -> R<CompleteLogicalSelection> {
    let report = inspect_plain_logical_directory(input, policy)?;
    if !report.is_complete() {
        return Err(LogicalDirectoryError::Incomplete {
            excluded: report.excluded.len(),
            unindexed: report.unindexed.len(),
        });
    }
    Ok(CompleteLogicalSelection {
        source_insunits: report.source_insunits,
        objects: report.objects,
        selected: report.selected,
        coverage: report.coverage,
    })
}

#[cfg(test)]
#[path = "object_directory_tests.rs"]
mod tests;
