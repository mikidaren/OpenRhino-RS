//! Whole-file binary DWG container unpacking for R2000 (AC1015),
//! R2004/R2010/R2013/R2018 (AC1018/AC1024/AC1027/AC1032), and R2007 (AC1021).
//! Implements the publicly documented Open Design Specification for .dwg files.

use std::{borrow::Cow, collections::HashMap};

use super::bits::DwgRelease;
use super::lz::{decompress_ac18, decompress_ac21, rs_deinterleave};

const MAX_SECTION_BYTES: usize = 256 * 1024 * 1024;
const SYS_PAGE_MAP_TYPE: u32 = 0x4163_0e3b;
const SYS_SECTION_MAP_TYPE: u32 = 0x4163_003b;

pub(crate) struct UnpackedDwg<'a> {
    pub(crate) release: DwgRelease,
    pub(crate) maint_version: u8,
    pub(crate) version_code: &'static str,
    pub(crate) codepage: Option<u16>,
    pub(crate) header: Vec<u8>,
    pub(crate) classes: Vec<u8>,
    pub(crate) handles: Vec<u8>,
    pub(crate) objects: Cow<'a, [u8]>,
    pub(crate) template: Vec<u8>,
    pub(crate) warnings: Vec<String>,
}

#[inline]
fn u16_le(b: &[u8], off: usize) -> Option<u16> {
    Some(u16::from_le_bytes([*b.get(off)?, *b.get(off + 1)?]))
}

#[inline]
fn u32_le(b: &[u8], off: usize) -> Option<u32> {
    Some(u32::from_le_bytes([
        *b.get(off)?,
        *b.get(off + 1)?,
        *b.get(off + 2)?,
        *b.get(off + 3)?,
    ]))
}

#[inline]
fn i32_le(b: &[u8], off: usize) -> Option<i32> {
    Some(i32::from_le_bytes([
        *b.get(off)?,
        *b.get(off + 1)?,
        *b.get(off + 2)?,
        *b.get(off + 3)?,
    ]))
}

#[inline]
fn u64_le(b: &[u8], off: usize) -> Option<u64> {
    let mut a = [0u8; 8];
    a.copy_from_slice(b.get(off..off + 8)?);
    Some(u64::from_le_bytes(a))
}

/// Unmask the 108-byte ODA R2004+ file header metadata block at offset 0x80.
/// Standard public linear congruential generator from ODA specification §4.1.
fn unmask_ac18_header(enc: &[u8]) -> [u8; 108] {
    let mut out = [0u8; 108];
    let mut seed: u32 = 1;
    for (i, dst) in out.iter_mut().enumerate() {
        seed = seed.wrapping_mul(0x343f_d).wrapping_add(0x26_9ec3);
        let b = enc.get(i).copied().unwrap_or(0);
        *dst = b ^ ((seed >> 16) as u8);
    }
    out
}

/// Unmask a 32-byte R2004+ data section page header using its file offset.
fn unmask_data_page_header(raw: &[u8], file_offset: usize) -> [u8; 32] {
    let mask = 0x4164_536b_u32 ^ (file_offset as u32);
    let mask_bytes = mask.to_le_bytes();
    let mut out = [0u8; 32];
    for i in 0..32 {
        out[i] = raw.get(i).copied().unwrap_or(0) ^ mask_bytes[i & 3];
    }
    out
}

pub(crate) fn unpack_dwg(bytes: &[u8]) -> Result<UnpackedDwg<'_>, String> {
    let (release, version_code) = DwgRelease::from_signature(bytes)
        .ok_or_else(|| "Unrecognized DWG version signature.".to_string())?;
    let codepage = u16_le(bytes, 0x13);
    let maint_version = bytes.get(0x0b).copied().unwrap_or(0);

    match release {
        DwgRelease::R2000 => unpack_r2000(bytes, release, maint_version, version_code, codepage),
        DwgRelease::R2007 => unpack_r2007(bytes, release, maint_version, version_code, codepage),
        DwgRelease::R2004 | DwgRelease::R2010 | DwgRelease::R2013 | DwgRelease::R2018 => {
            unpack_r2004_family(bytes, release, maint_version, version_code, codepage)
        }
    }
}

/// R2000 (AC1015): direct uncompressed section locator table (ODA §3).
fn unpack_r2000<'a>(
    bytes: &'a [u8],
    release: DwgRelease,
    maint_version: u8,
    version_code: &'static str,
    codepage: Option<u16>,
) -> Result<UnpackedDwg<'a>, String> {
    let num_records = u32_le(bytes, 0x15).ok_or("truncated R2000 header")? as usize;
    let mut header = Vec::new();
    let mut classes = Vec::new();
    let mut handles = Vec::new();
    let warnings = Vec::new();

    for i in 0..num_records.min(16) {
        let base = 0x19 + i * 9;
        let rec_no = *bytes.get(base).ok_or("truncated R2000 section locator")?;
        let offset = u32_le(bytes, base + 1).ok_or("truncated R2000 section offset")? as usize;
        let size = u32_le(bytes, base + 5).ok_or("truncated R2000 section size")? as usize;
        if size > MAX_SECTION_BYTES {
            return Err("R2000 section exceeds size limit".into());
        }
        let end = offset
            .checked_add(size)
            .filter(|&e| e <= bytes.len())
            .ok_or("R2000 section extends beyond file")?;
        let slice = &bytes[offset..end];
        match rec_no {
            0 => header = slice.to_vec(),
            1 => classes = slice.to_vec(),
            2 => handles = slice.to_vec(),
            _ => {}
        }
    }

    Ok(UnpackedDwg {
        release,
        maint_version,
        version_code,
        codepage,
        header,
        classes,
        handles,
        // R2000 handle offsets are file-relative: borrow the open source
        // directly rather than copying an entire large drawing.
        objects: Cow::Borrowed(bytes),
        template: Vec::new(),
        warnings,
    })
}

/// Read an R2004+ system section page (20-byte header + optional AC18 LZ77 payload).
fn read_system_page(bytes: &[u8], file_offset: usize, expected_type: u32) -> Result<Vec<u8>, String> {
    let hdr = bytes
        .get(file_offset..)
        .and_then(|tail| tail.get(..20))
        .ok_or("truncated DWG system section page header")?;
    let page_type = u32_le(hdr, 0).ok_or("truncated page type")?;
    if page_type != expected_type {
        return Err(format!(
            "unexpected DWG system page type {page_type:#x} (expected {expected_type:#x})"
        ));
    }
    let decomp_size = u32_le(hdr, 4).ok_or("truncated decomp size")? as usize;
    let comp_size = u32_le(hdr, 8).ok_or("truncated comp size")? as usize;
    let compression = u32_le(hdr, 12).ok_or("truncated compression type")?;
    if decomp_size > MAX_SECTION_BYTES {
        return Err("DWG system page exceeds size limit".into());
    }
    let payload_start = file_offset + 20;
    let payload_end = payload_start
        .checked_add(comp_size)
        .filter(|&e| e <= bytes.len())
        .ok_or("truncated DWG system page payload")?;
    let payload = &bytes[payload_start..payload_end];
    if compression == 2 {
        decompress_ac18(payload, decomp_size)
    } else {
        Ok(payload[..payload.len().min(decomp_size)].to_vec())
    }
}

struct Ac18SectionDesc {
    name: String,
    size: usize,
    max_decomp_size: usize,
    compressed: bool,
    pages: Vec<(u32, usize, u64)>, // (page_number, desc_data_size, data_offset)
}

/// R2004 / R2010 / R2013 / R2018 (AC1018/AC1024/AC1027/AC1032) container unpacker.
fn unpack_r2004_family<'a>(
    bytes: &'a [u8],
    release: DwgRelease,
    maint_version: u8,
    version_code: &'static str,
    codepage: Option<u16>,
) -> Result<UnpackedDwg<'a>, String> {
    if bytes.len() < 0x100 {
        return Err("truncated DWG file header (need at least 256 bytes)".into());
    }
    let security_type = u32_le(bytes, 0x18).unwrap_or(0);
    if security_type & 1 != 0 {
        return Err(
            "This DWG file is password-encrypted. Remove the password or convert it with a local converter (ODA File Converter / dwg2dxf)."
                .into(),
        );
    }

    let hdr = unmask_ac18_header(&bytes[0x80..0xec]);
    // Per ODA §4.1: section page map offset is at 0x54 (u64 LE), section map ID at 0x5c (u32 LE).
    let page_map_addr = u64_le(&hdr, 0x54).ok_or("missing section page map address")?;
    let section_map_id = u32_le(&hdr, 0x5c).ok_or("missing section map ID")?;
    let page_map_offset = usize::try_from(page_map_addr.saturating_add(0x100))
        .map_err(|_| "section page map offset overflow")?;

    // 1. Parse Section Page Map (id -> (file_offset, size)).
    let page_map_data = read_system_page(bytes, page_map_offset, SYS_PAGE_MAP_TYPE)?;
    let mut page_map: HashMap<u32, (usize, usize)> = HashMap::new();
    let mut cursor = 0x100usize;
    let mut pos = 0usize;
    while pos + 8 <= page_map_data.len() {
        let page_num = i32_le(&page_map_data, pos).unwrap_or(0);
        let page_size = u32_le(&page_map_data, pos + 4).unwrap_or(0) as usize;
        pos += 8;
        if page_num > 0 {
            page_map.insert(page_num as u32, (cursor, page_size));
        } else if page_num < 0 {
            // Negative page number is a free-space gap record with 4 extra i32s (16 bytes).
            pos = pos.saturating_add(16);
        }
        cursor = cursor.saturating_add(page_size);
    }

    // 2. Parse Section Map (names, compression, page lists).
    let &(sec_map_off, _) = page_map
        .get(&section_map_id)
        .ok_or_else(|| format!("section map page {section_map_id} missing from page map"))?;
    let sec_map_data = read_system_page(bytes, sec_map_off, SYS_SECTION_MAP_TYPE)?;
    let mut warnings = Vec::new();
    let mut sections: HashMap<String, Ac18SectionDesc> = HashMap::new();

    if sec_map_data.len() >= 20 {
        let num_descs = u32_le(&sec_map_data, 0).unwrap_or(0) as usize;
        let mut p = 20usize;
        for _ in 0..num_descs.min(256) {
            if p + 96 > sec_map_data.len() {
                break;
            }
            let size = u64_le(&sec_map_data, p).unwrap_or(0) as usize;
            let page_count = u32_le(&sec_map_data, p + 8).unwrap_or(0) as usize;
            let max_decomp = u32_le(&sec_map_data, p + 12).unwrap_or(0x7400) as usize;
            let compressed = u32_le(&sec_map_data, p + 20).unwrap_or(1) == 2;
            let _sec_id = u32_le(&sec_map_data, p + 24).unwrap_or(0);
            let _encrypted = u32_le(&sec_map_data, p + 28).unwrap_or(0);
            let name_bytes = &sec_map_data[p + 32..p + 96];
            let name_end = name_bytes.iter().position(|&b| b == 0).unwrap_or(name_bytes.len());
            let name = String::from_utf8_lossy(&name_bytes[..name_end]).to_string();
            p += 96;

            let mut pages = Vec::with_capacity(page_count.min(65_536));
            for _ in 0..page_count.min(65_536) {
                if p + 16 > sec_map_data.len() {
                    break;
                }
                let pnum = u32_le(&sec_map_data, p).unwrap_or(0);
                let dsize = u32_le(&sec_map_data, p + 4).unwrap_or(0) as usize;
                let data_off = u64_le(&sec_map_data, p + 8).unwrap_or(0);
                pages.push((pnum, dsize, data_off));
                p += 16;
            }

            if !name.is_empty() {
                sections.insert(
                    name.clone(),
                    Ac18SectionDesc {
                        name,
                        size,
                        max_decomp_size: max_decomp,
                        compressed,
                        pages,
                    },
                );
            }
        }
    }

    let read_named = |name: &str, warnings: &mut Vec<String>| -> Result<Vec<u8>, String> {
        let Some(desc) = sections.get(name) else {
            return Ok(Vec::new());
        };
        let target_len = desc.size;
        if target_len > MAX_SECTION_BYTES {
            return Err(format!("DWG section {} exceeds size limit", desc.name));
        }
        let mut out = Vec::new();
        out.try_reserve_exact(target_len)
            .map_err(|_| format!("cannot allocate DWG section {}", desc.name))?;
        out.resize(target_len, 0);
        for &(pnum, desc_data_size, data_off) in &desc.pages {
            let Some(&(file_off, _file_sz)) = page_map.get(&pnum) else {
                continue;
            };
            let Some(raw_hdr) = bytes.get(file_off..file_off + 32) else {
                continue;
            };
            let hdr = unmask_data_page_header(raw_hdr, file_off);
            // Per ODA §4.5: hdr[8..12] is the actual stored/compressed payload size.
            let hdr_data_size = u32_le(&hdr, 8).unwrap_or(0) as usize;
            let start_off = usize::try_from(data_off).unwrap_or(0);
            let payload_start = file_off + 32;
            let payload_len = if hdr_data_size > 0 {
                hdr_data_size
            } else {
                desc_data_size
            };
            let Some(payload) = bytes.get(payload_start..payload_start.saturating_add(payload_len))
            else {
                warnings.push(format!("Truncated page {pnum} in section {}", desc.name));
                continue;
            };
            let decoded = if desc.compressed {
                let want = desc
                    .max_decomp_size
                    .min(target_len.saturating_sub(start_off))
                    .min(MAX_SECTION_BYTES);
                match decompress_ac18(payload, want) {
                    Ok(v) => Cow::Owned(v),
                    Err(e) => {
                        warnings.push(format!("Decompress failed for {} page {pnum}: {e}", desc.name));
                        continue;
                    }
                }
            } else {
                Cow::Borrowed(payload)
            };
            let write_end = start_off.saturating_add(decoded.len()).min(out.len());
            if start_off < write_end {
                out[start_off..write_end].copy_from_slice(&decoded[..write_end - start_off]);
            }
        }
        Ok(out)
    };

    let header = read_named("AcDb:Header", &mut warnings)?;
    let classes = read_named("AcDb:Classes", &mut warnings)?;
    let handles = read_named("AcDb:Handles", &mut warnings)?;
    let objects = read_named("AcDb:AcDbObjects", &mut warnings)?;
    let template = read_named("AcDb:Template", &mut warnings)?;

    if objects.is_empty() {
        return Err("DWG container decoded no AcDb:AcDbObjects section.".into());
    }

    Ok(UnpackedDwg {
        release,
        maint_version,
        version_code,
        codepage,
        header,
        classes,
        handles,
        objects: Cow::Owned(objects),
        template,
        warnings,
    })
}

/// R2007 (AC1021): Reed-Solomon RS(255,239)/RS(255,251) + AC21 LZ77 container.
fn unpack_r2007<'a>(
    bytes: &'a [u8],
    release: DwgRelease,
    maint_version: u8,
    version_code: &'static str,
    codepage: Option<u16>,
) -> Result<UnpackedDwg<'a>, String> {
    if bytes.len() < 0x480 {
        return Err("truncated R2007 DWG header".into());
    }
    let security_type = u32_le(bytes, 0x18).unwrap_or(0);
    if security_type & 1 != 0 {
        return Err(
            "This R2007 DWG file is password-encrypted. Remove the password or use a local converter."
                .into(),
        );
    }

    // Header metadata at 0x80: 3 interleaved RS(255,239) blocks carrying 0x110 bytes.
    let rs_hdr = rs_deinterleave(&bytes[0x80..], 3, 239, 0x110);
    let _hdr_size = u64_le(&rs_hdr, 0x00).unwrap_or(0);
    let _file_size = u64_le(&rs_hdr, 0x08).unwrap_or(0);
    let page_map_off = u64_le(&rs_hdr, 0x40).unwrap_or(0).saturating_add(0x480) as usize;
    let sec_map_id = u32_le(&rs_hdr, 0x60).unwrap_or(0);

    let read_ac21_rs_block = |file_off: usize, factor: usize, decomp_size: usize, comp_size: usize| -> Result<Vec<u8>, String> {
        let block_count = if factor > 0 { factor } else { 1 };
        let encoded_len = block_count.saturating_mul(255);
        let raw = bytes
            .get(file_off..file_off.saturating_add(encoded_len))
            .ok_or("truncated R2007 RS data page")?;
        let plain = rs_deinterleave(raw, block_count, 251, comp_size.max(decomp_size));
        if comp_size > 0 && comp_size < decomp_size {
            decompress_ac21(&plain[..comp_size.min(plain.len())], decomp_size)
        } else {
            Ok(plain[..plain.len().min(decomp_size)].to_vec())
        }
    };

    // Attempt R2007 Page Map & Section Map decoding.
    let mut warnings = Vec::new();
    let mut page_map: HashMap<u32, (usize, usize)> = HashMap::new();
    if let Some(pm_hdr) = bytes.get(page_map_off..).and_then(|tail| tail.get(..20)) {
        let decomp = u32_le(pm_hdr, 4).unwrap_or(0) as usize;
        let comp = u32_le(pm_hdr, 8).unwrap_or(0) as usize;
        let factor = ((comp + 250) / 251).max(1);
        if let Ok(pm_data) = read_ac21_rs_block(page_map_off + 20, factor, decomp, comp) {
            let mut cursor = 0x480usize;
            let mut p = 0usize;
            while p + 16 <= pm_data.len() {
                let psize = u64_le(&pm_data, p).unwrap_or(0) as usize;
                let pid = i32_le(&pm_data, p + 8).unwrap_or(0);
                p += 16;
                if pid > 0 {
                    page_map.insert(pid as u32, (cursor, psize));
                }
                cursor = cursor.saturating_add(psize);
            }
        }
    }

    let mut header = Vec::new();
    let mut classes = Vec::new();
    let mut handles = Vec::new();
    let mut objects = Vec::new();
    let mut template = Vec::new();

    if let Some(&(sm_off, _)) = page_map.get(&sec_map_id) {
        if let Some(sm_hdr) = bytes.get(sm_off..sm_off + 20) {
            let decomp = u32_le(sm_hdr, 4).unwrap_or(0) as usize;
            let comp = u32_le(sm_hdr, 8).unwrap_or(0) as usize;
            let factor = ((comp + 250) / 251).max(1);
            if let Ok(sm_data) = read_ac21_rs_block(sm_off + 20, factor, decomp, comp) {
                let mut p = 0usize;
                while p + 64 <= sm_data.len() {
                    let data_size = u64_le(&sm_data, p).unwrap_or(0) as usize;
                    let max_size = u64_le(&sm_data, p + 8).unwrap_or(0) as usize;
                    let num_pages = u32_le(&sm_data, p + 24).unwrap_or(0) as usize;
                    let name_len = u32_le(&sm_data, p + 48).unwrap_or(0) as usize;
                    p += 64;
                    let name_end = p.saturating_add(name_len).min(sm_data.len());
                    let u16s: Vec<u16> = sm_data[p..name_end]
                        .chunks_exact(2)
                        .map(|c| u16::from_le_bytes([c[0], c[1]]))
                        .collect();
                    let name = String::from_utf16_lossy(&u16s)
                        .trim_end_matches('\0')
                        .to_string();
                    p = name_end;

                    let wanted = matches!(name.as_str(),
                        "AcDb:Header" | "AcDb:Classes" | "AcDb:Handles" | "AcDb:AcDbObjects" | "AcDb:Template"
                    );
                    let mut sec_buf = Vec::new();
                    if wanted {
                        if data_size > MAX_SECTION_BYTES {
                            return Err(format!("DWG section {name} exceeds size limit"));
                        }
                        sec_buf.try_reserve_exact(data_size)
                            .map_err(|_| format!("cannot allocate DWG section {name}"))?;
                        sec_buf.resize(data_size, 0);
                    }
                    for _ in 0..num_pages.min(65_536) {
                        if p + 32 > sm_data.len() {
                            break;
                        }
                        let data_off = u64_le(&sm_data, p).unwrap_or(0) as usize;
                        let page_size = u64_le(&sm_data, p + 8).unwrap_or(0) as usize;
                        let pid = u32_le(&sm_data, p + 16).unwrap_or(0);
                        let p_decomp = u64_le(&sm_data, p + 24).unwrap_or(0) as usize;
                        p += 32;
                        if !wanted {
                            continue;
                        }
                        let Some(&(foff, _)) = page_map.get(&pid) else {
                            continue;
                        };
                        let factor = ((page_size + 250) / 251).max(1);
                        let want = p_decomp.max(max_size).min(MAX_SECTION_BYTES);
                        match read_ac21_rs_block(foff, factor, want, page_size) {
                            Ok(decoded) => {
                                let end = data_off.saturating_add(decoded.len()).min(sec_buf.len());
                                if data_off < end {
                                    sec_buf[data_off..end].copy_from_slice(&decoded[..end - data_off]);
                                }
                            }
                            Err(e) => warnings.push(format!("R2007 {name} page {pid}: {e}")),
                        }
                    }

                    match name.as_str() {
                        "AcDb:Header" => header = sec_buf,
                        "AcDb:Classes" => classes = sec_buf,
                        "AcDb:Handles" => handles = sec_buf,
                        "AcDb:AcDbObjects" => objects = sec_buf,
                        "AcDb:Template" => template = sec_buf,
                        _ => {}
                    }
                }
            }
        }
    }

    if objects.is_empty() {
        return Err(
            "R2007 (AC1021) container could not be unpacked directly. Use a local converter (ODA File Converter / dwg2dxf) or re-save as R2010/R2018 DWG/DXF."
                .into(),
        );
    }

    Ok(UnpackedDwg {
        release,
        maint_version,
        version_code,
        codepage,
        header,
        classes,
        handles,
        objects: Cow::Owned(objects),
        template,
        warnings,
    })
}
