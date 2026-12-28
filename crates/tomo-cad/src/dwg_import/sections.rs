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

#[inline]
fn u32_le(b: &[u8], off: usize) -> Option<u32> {
    Some(u32::from_le_bytes([
        *b.get(off)?,
        *b.get(off + 1)?,
        *b.get(off + 2)?,
        *b.get(off + 3)?,
    ]))
}

/// Locate the body slice of a sentinel-framed section (`AcDb:Classes` / `AcDb:Header`),
/// handling the extra 4-byte `RL` field inserted by R2010+ (`maint_version > 3`).
fn sentinel_body<'a>(
    release: DwgRelease,
    maint_version: u8,
    data: &'a [u8],
    sentinel: &[u8; 16],
) -> Option<&'a [u8]> {
    if data.len() < 24 {
        return None;
    }
    let start = if data.starts_with(sentinel) {
        16
    } else {
        data.windows(16).position(|w| w == sentinel)? + 16
    };
    let size = u32_le(data, start)? as usize;
    let total_bits = size.saturating_mul(8);
    let has_r2010_extra = release.has_string_stream()
        && start + 8 + size <= data.len()
        && ((release.is_r2010_plus() && maint_version > 3)
            || (u32_le(data, start + 4) == Some(0)
                && u32_le(data, start + 8)
                    .map(|bs| {
                        let b = bs as usize;
                        b >= total_bits.saturating_sub(64) && b <= total_bits
                    })
                    .unwrap_or(false)));
    let body_start = if has_r2010_extra { start + 8 } else { start + 4 };
    let body_end = body_start.saturating_add(size).min(data.len());
    (body_start < body_end).then_some(&data[body_start..body_end])
}

#[derive(Debug, Clone)]
pub(crate) struct DwgClassInfo {
    pub(crate) dxf_name: String,
    pub(crate) is_entity: bool,
}

/// Parse `AcDb:Classes` -> map of dynamic class number (>= 500) to DXF class metadata.
pub(crate) fn parse_classes(
    release: DwgRelease,
    maint_version: u8,
    data: &[u8],
    codepage: Option<u16>,
) -> HashMap<u16, DwgClassInfo> {
    let mut map = HashMap::new();
    let Some(body) = sentinel_body(release, maint_version, data, &CLASSES_SENTINEL) else {
        return map;
    };

    let (start_bit, mut strings) = if release.has_string_stream() {
        let bitsize = u32_le(body, 0).unwrap_or(0) as usize;
        if bitsize > 32 && bitsize <= body.len() * 8 {
            if let Some(s) = split_string_stream(body, bitsize) {
                (32usize, Some(s))
            } else {
                // Real R2010+ sections always start with RL bitsize even without a string stream.
                let total = body.len() * 8;
                let fallback =
                    (0..8usize).find_map(|pad| split_string_stream(body, total.saturating_sub(pad)));
                if fallback.is_some() {
                    (0usize, fallback)
                } else {
                    (32usize, None)
                }
            }
        } else {
            let total = body.len() * 8;
            let fallback =
                (0..8usize).find_map(|pad| split_string_stream(body, total.saturating_sub(pad)));
            (0usize, fallback)
        }
    } else {
        (0usize, None)
    };

    let data_end = strings.as_ref().map_or(body.len() * 8, |s| s.bit);
    let mut r = BitReader::new(body, start_bit, data_end);
    r.codepage = codepage;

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
        let item_class_id = r.bs().unwrap_or(0);
        if release.is_r2004_plus() {
            let _num_objects = r.bl();
            let _dwg_version = r.bs();
            let _maint_version = r.bs();
            let _unknown1 = r.bl();
            let _unknown2 = r.bl();
        }
        if !dxf_name.is_empty() {
            map.insert(
                class_num,
                DwgClassInfo {
                    dxf_name: dxf_name.to_ascii_uppercase(),
                    // Per ODA §14: 0x1f2 (498) = AcDbEntity (graphical), 0x1f3 (499) = AcDbObject.
                    is_entity: item_class_id == 0x1f2,
                },
            );
        }
    }
    map
}

#[derive(Debug, Default)]
pub(crate) struct HeaderInfo {
    pub(crate) units: CadUnits,
    pub(crate) insunits_code: Option<u16>,
    pub(crate) measurement: Option<u16>,
    pub(crate) dim_scale_factor: Option<f64>,
    pub(crate) dim_post: Option<String>,
    pub(crate) extmin: Option<[f64; 3]>,
    pub(crate) extmax: Option<[f64; 3]>,
}

/// Extract `$INSUNITS`, `$DIMLFAC`, `$DIMPOST`, `$EXTMIN`, `$EXTMAX` from `AcDb:Header`
/// (ODA §15). Falls back cleanly to `CadUnits::Unitless` on any version quirk.
pub(crate) fn parse_header(
    release: DwgRelease,
    maint_version: u8,
    data: &[u8],
    _template: &[u8],
    codepage: Option<u16>,
) -> HeaderInfo {
    let mut info = HeaderInfo::default();
    let Some(body) = sentinel_body(release, maint_version, data, &HEADER_SENTINEL) else {
        return info;
    };

    let (start_bit, strings) = if release.has_string_stream() {
        let bitsize = u32_le(body, 0).unwrap_or(0) as usize;
        if bitsize <= 32 || bitsize > body.len() * 8 {
            return info;
        }
        let s = split_string_stream(body, bitsize);
        (32usize, s)
    } else {
        (32usize, None)
    };

    let data_end = strings.as_ref().map_or(body.len() * 8, |s| s.bit);
    let mut r = BitReader::new(body, start_bit, data_end);
    r.codepage = codepage;
    let mut s = strings;

    let parsed = (|| -> Result<HeaderInfo, &'static str> {
        // R2013+ may include a BLL required_versions field before the 4 header BDs.
        if release.is_r2013_plus() {
            let save = r.bit;
            let first = r.bd()?;
            if (first - 412_148_564_080.0).abs() > 1.0 {
                r.bit = save;
                let _req_versions = r.bll()?;
                let _ = r.bd()?;
            }
        } else {
            let _ = r.bd()?; // 412148564080.0
        }
        let _ = r.bd()?; // 1.0
        let _ = r.bd()?; // 1.0
        let _ = r.bd()?; // 1.0
        for _ in 0..4 {
            let _ = r.read_text(release, s.as_mut())?;
        }
        let _ = r.bl()?;
        let _ = r.bl()?;

        if !release.is_r2004_plus() {
            return Ok(HeaderInfo::default());
        }

        // DIMASO..PELLIPSE + R2004+ unknown bit
        for _ in 0..21 {
            let _ = r.b()?;
        }
        let _proxy_graphics = r.bs()?;
        // TREEDEPTH..PDMODE
        for _ in 0..7 {
            let _ = r.bs()?;
        }
        // R2004+ 3x unknown BL
        for _ in 0..3 {
            let _ = r.bl()?;
        }
        // USERI1..5, SPLINESEGS..TEXTQLTY
        for _ in 0..19 {
            let _ = r.bs()?;
        }
        // LTSCALE..CELTSCALE
        for _ in 0..21 {
            let _ = r.bd()?;
        }
        let _menuname = r.read_text(release, s.as_mut())?;
        // TDCREATE(2), TDUPDATE(2), 3x unknown, TDINDWG(2), TDUSRTIMER(2)
        for _ in 0..11 {
            let _ = r.bl()?;
        }
        let _cecolor = r.cmc(release, s.as_mut())?;
        let _handseed = r.handle()?;
        let _psvpscale = r.bd()?;

        // Paper-space extents & UCS
        let _pinsbase = r.bd3()?;
        let _pextmin = r.bd3()?;
        let _pextmax = r.bd3()?;
        let _plimmin = r.rd2()?;
        let _plimmax = r.rd2()?;
        let _pelev = r.bd()?;
        let _pucsorg = r.bd3()?;
        let _pucsx = r.bd3()?;
        let _pucsy = r.bd3()?;
        let _pucsov = r.bs()?;
        for _ in 0..6 {
            let _ = r.bd3()?;
        }

        // Model-space extents & UCS
        let _insbase = r.bd3()?;
        let extmin = r.bd3()?;
        let extmax = r.bd3()?;
        let _limmin = r.rd2()?;
        let _limmax = r.rd2()?;
        let _elev = r.bd()?;
        let _ucsorg = r.bd3()?;
        let _ucsx = r.bd3()?;
        let _ucsy = r.bd3()?;
        let _ucsov = r.bs()?;
        for _ in 0..6 {
            let _ = r.bd3()?;
        }

        // Dimension variables block
        let dimpost = r.read_text(release, s.as_mut())?;
        let _dimapost = r.read_text(release, s.as_mut())?;
        // DIMSCALE..DIMTM
        for _ in 0..9 {
            let _ = r.bd()?;
        }
        if release.has_string_stream() {
            let _dimfxl = r.bd()?;
            let _dimjogang = r.bd()?;
            let _dimtfill = r.bs()?;
            let _dimtfillclr = r.cmc(release, s.as_mut())?;
        }
        // DIMTOL..DIMSE2
        for _ in 0..6 {
            let _ = r.b()?;
        }
        // DIMTAD, DIMZIN, DIMAZIN
        for _ in 0..3 {
            let _ = r.bs()?;
        }
        if release.has_string_stream() {
            let _dimarcsym = r.bs()?;
        }
        // DIMTXT, DIMCEN, DIMTSZ, DIMALTF
        for _ in 0..4 {
            let _ = r.bd()?;
        }
        let dimlfac = r.bd()?;
        // DIMTVP, DIMTFAC, DIMGAP, DIMALTRND
        for _ in 0..4 {
            let _ = r.bd()?;
        }
        let _dimalt = r.b()?;
        let _dimaltd = r.bs()?;
        // DIMTOFL, DIMSAH, DIMTIX, DIMSOXD
        for _ in 0..4 {
            let _ = r.b()?;
        }
        // DIMCLRD, DIMCLRE, DIMCLRT
        for _ in 0..3 {
            let _ = r.cmc(release, s.as_mut())?;
        }
        // DIMADEC..DIMJUST
        for _ in 0..11 {
            let _ = r.bs()?;
        }
        // DIMSD1, DIMSD2
        let _ = r.b()?;
        let _ = r.b()?;
        // DIMTOLJ, DIMTZIN, DIMALTZ, DIMALTTZ
        for _ in 0..4 {
            let _ = r.bs()?;
        }
        let _dimupt = r.b()?;
        let _dimatfit = r.bs()?;
        if release.has_string_stream() {
            let _dimfxlon = r.b()?;
        }
        if release.is_r2010_plus() {
            let _dimtxtdirection = r.b()?;
            let _dimaltmzf = r.bd()?;
            let _dimaltmzs = r.read_text(release, s.as_mut())?;
            let _dimmzf = r.bd()?;
            let _dimmzs = r.read_text(release, s.as_mut())?;
        }
        let _dimlwd = r.bs()?;
        let _dimlwe = r.bs()?;

        // Post-DIM block
        let tstackalign = r.bs()?;
        let tstacksize = r.bs()?;
        let _flags = r.bl()?;
        let insunits = r.bs()?;
        let _cepsntype = r.bs()?;

        if tstackalign > 2 || !(25..=125).contains(&tstacksize) || insunits > 24 {
            return Err("header sanity check failed");
        }

        let mut out = HeaderInfo::default();
        out.units = CadUnits::from_insunits(i32::from(insunits));
        out.insunits_code = Some(insunits);
        if dimlfac.is_finite() && dimlfac > 0.0 {
            out.dim_scale_factor = Some(dimlfac);
        }
        let dimpost_trim = dimpost.trim();
        if !dimpost_trim.is_empty() {
            out.dim_post = Some(dimpost_trim.to_string());
        }
        if extmin.iter().all(|v| v.is_finite() && v.abs() < 1e18)
            && extmax.iter().all(|v| v.is_finite() && v.abs() < 1e18)
        {
            out.extmin = Some(extmin);
            out.extmax = Some(extmax);
        }
        if out.dim_post.as_deref() == Some("m")
            || out
                .dim_scale_factor
                .is_some_and(|f| (f - 0.001).abs() < 1e-4)
        {
            out.measurement = Some(1);
        }
        Ok(out)
    })();

    if let Ok(ok) = parsed {
        info = ok;
    }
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
