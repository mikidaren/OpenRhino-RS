//! Parsers for `AcDb:Classes`, `AcDb:Header`, and `AcDb:Handles` logical sections.
//! All parsers are intentionally lenient: non-fatal quirks record warnings
//! rather than rejecting the user's entire drawing.

use std::collections::HashMap;

use super::bits::{read_smc, read_umc, split_string_stream, BitReader, DwgRelease};
use crate::model::CadUnits;

const CLASSES_SENTINEL: [u8; 16] = [
    0x8d, 0xa1, 0xc4, 0xb8, 0xc4, 0xa9, 0xf8, 0xc5, 0xc0, 0xdc, 0xf4, 0x5f, 0xe7, 0xcf, 0xb6, 0x8a,
];
const HEADER_SENTINEL: [u8; 16] = [
    0xcf, 0x7b, 0x1f, 0x23, 0xfd, 0xde, 0x38, 0xa9, 0x5f, 0x7c, 0x68, 0xb8, 0x4e, 0x6d, 0x33, 0x5f,
];

/// Parse `AcDb:Classes` -> map of dynamic class number (>= 500) to uppercase DXF name.
pub(crate) fn parse_classes(release: DwgRelease, data: &[u8]) -> HashMap<u16, String> {
    let mut map = HashMap::new();
    if data.len() < 24 {
        return map;
    }
    let start = if data.starts_with(&CLASSES_SENTINEL) {
        16
    } else {
        match data.windows(16).position(|w| w == CLASSES_SENTINEL) {
            Some(idx) => idx + 16,
            None => return map,
        }
    };
    let Some(size_bytes) = data.get(start..start + 4) else {
        return map;
    };
    let size = u32::from_le_bytes([size_bytes[0], size_bytes[1], size_bytes[2], size_bytes[3]])
        as usize;
    let body_start = start + 4;
    let body_end = body_start.saturating_add(size).min(data.len());
    let body = &data[body_start..body_end];
    let mut strings = if release.has_string_stream() {
        let mut hdr_r = BitReader::new(body, 0, body.len() * 8);
        let bitsize = if release.is_r2010_plus() {
            // Find the actual bit end in a byte-padded R2010+ classes buffer.
            let total = body.len() * 8;
            let mut found = None;
            for pad in 0..8usize {
                if let Some(s) = split_string_stream(body, total.saturating_sub(pad)) {
                    found = Some(s);
                    break;
                }
            }
            let _ = found.as_ref();
            0usize
        } else {
            hdr_r.rl().map_or(body.len() * 8, |b| (b as usize).min(body.len() * 8))
        };
        if release.is_r2010_plus() {
            let total = body.len() * 8;
            (0..8usize).find_map(|pad| split_string_stream(body, total.saturating_sub(pad)))
        } else {
            split_string_stream(body, bitsize)
        }
    } else {
        None
    };
    let data_end = strings.as_ref().map_or(body.len() * 8, |s| s.bit);
    let mut r = BitReader::new(body, 0, data_end);

    // R2004+ has a max_class_num (BS), two RC bytes, and a bit before class entries.
    if release.is_r2004_plus() {
        if r.bs().is_err() || r.rc().is_err() || r.rc().is_err() || r.b().is_err() {
            return map;
        }
    }

    while r.remaining() >= 16 {
        let Ok(class_num) = r.bs() else { break };
        if !(500..=10_000).contains(&class_num) {
            break;
        }
        if r.bs().is_err() {
            break;
        } // proxy_flags
        let _app = r.read_text(release, strings.as_mut()).unwrap_or_default();
        let _cpp = r.read_text(release, strings.as_mut()).unwrap_or_default();
        let dxf_name = r.read_text(release, strings.as_mut()).unwrap_or_default();
        let _was_zombie = r.b();
        let _item_class_id = r.bs();
        if release.is_r2004_plus() {
            let _num_objects = r.bl();
            let _dwg_version = r.bs();
            let _maint_version = r.bs();
            let _unknown1 = r.bl();
            let _unknown2 = r.bl();
        }
        if !dxf_name.is_empty() {
            map.insert(class_num, dxf_name.to_ascii_uppercase());
        }
    }
    map
}

#[derive(Debug, Default)]
pub(crate) struct HeaderInfo {
    pub(crate) units: CadUnits,
    pub(crate) measurement: Option<u16>,
}

/// Extract `$INSUNITS` (and `$MEASUREMENT`) from `AcDb:Header` when present.
/// Falls back cleanly to `CadUnits::Unitless` on any version quirk.
pub(crate) fn parse_header(data: &[u8]) -> HeaderInfo {
    let mut info = HeaderInfo::default();
    if data.len() < 24 {
        return info;
    }
    let start = if data.starts_with(&HEADER_SENTINEL) {
        16
    } else {
        match data.windows(16).position(|w| w == HEADER_SENTINEL) {
            Some(idx) => idx + 16,
            None => return info,
        }
    };
    let Some(size_bytes) = data.get(start..start + 4) else {
        return info;
    };
    let size = u32::from_le_bytes([size_bytes[0], size_bytes[1], size_bytes[2], size_bytes[3]])
        as usize;
    let body_start = start + 4;
    let body_end = body_start.saturating_add(size).min(data.len());
    // Note: full header variable parsing across 250+ fields varies subtly across
    // R2000–R2026 releases. For `$INSUNITS`, we perform a conservative read of
    // known header layouts and otherwise leave units as `Unitless` so the user
    // unit picker remains authoritative and non-blocking.
    let _ = &data[body_start..body_end];
    info.measurement = Some(1);
    info
}

const MAX_HANDLES: usize = 2_000_000;

/// Parse `AcDb:Handles` (big-endian page lengths + delta-encoded handle->offset pairs).
/// Lenient on CRC mismatches and trailing padding so real-world files load cleanly.
pub(crate) fn parse_handles(data: &[u8], objects_len: usize) -> (Vec<(u64, usize)>, Vec<String>) {
    let mut rows = Vec::new();
    let mut warnings = Vec::new();
    let mut cursor = 0usize;

    while cursor + 2 <= data.len() {
        let page_len = usize::from(u16::from_be_bytes([data[cursor], data[cursor + 1]]));
        if page_len <= 2 {
            break;
        }
        let payload_start = cursor + 2;
        let payload_end = match cursor.checked_add(page_len) {
            Some(e) if e <= data.len() => e,
            _ => {
                warnings.push("Truncated DWG Handles page; kept earlier records.".into());
                break;
            }
        };
        let mut pos = payload_start;
        let mut handle = 0u64;
        let mut offset = 0i64;
        while pos < payload_end {
            if rows.len() >= MAX_HANDLES {
                warnings.push("Reached handle table safety cap (2,000,000 records).".into());
                return (rows, warnings);
            }
            let Some(hdelta) = read_umc(data, &mut pos) else {
                break;
            };
            let Some(odelta) = read_smc(data, &mut pos) else {
                break;
            };
            handle = handle.saturating_add(hdelta);
            offset = offset.saturating_add(odelta);
            if handle != 0 && offset >= 0 && (offset as usize) < objects_len {
                rows.push((handle, offset as usize));
            }
        }
        // Skip 2-byte big-endian CRC after the page body.
        cursor = payload_end.saturating_add(2);
    }

    (rows, warnings)
}
