//! Bit-level reader, version tags, object stream splitting, OCS basis, and text
//! decoding for binary DWG files (R2000–R2026).

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DwgRelease {
    R2000, // AC1015
    R2004, // AC1018
    R2007, // AC1021
    R2010, // AC1024
    R2013, // AC1027
    R2018, // AC1032
}

impl DwgRelease {
    pub(crate) fn from_signature(bytes: &[u8]) -> Option<(Self, &'static str)> {
        match bytes.get(..6)? {
            b"AC1015" => Some((Self::R2000, "AC1015")),
            b"AC1018" => Some((Self::R2004, "AC1018")),
            b"AC1021" => Some((Self::R2007, "AC1021")),
            b"AC1024" => Some((Self::R2010, "AC1024")),
            b"AC1027" => Some((Self::R2013, "AC1027")),
            b"AC1032" => Some((Self::R2018, "AC1032")),
            _ => None,
        }
    }

    #[inline]
    pub(crate) fn has_string_stream(self) -> bool {
        matches!(self, Self::R2007 | Self::R2010 | Self::R2013 | Self::R2018)
    }

    #[inline]
    pub(crate) fn is_r2010_plus(self) -> bool {
        matches!(self, Self::R2010 | Self::R2013 | Self::R2018)
    }

    #[inline]
    pub(crate) fn is_r2004_plus(self) -> bool {
        !matches!(self, Self::R2000)
    }

    #[inline]
    pub(crate) fn is_r2013_plus(self) -> bool {
        matches!(self, Self::R2013 | Self::R2018)
    }
}

#[derive(Clone)]
pub(crate) struct BitReader<'a> {
    pub(crate) data: &'a [u8],
    pub(crate) bit: usize,
    pub(crate) end: usize,
    pub(crate) codepage: Option<u16>,
}

impl<'a> BitReader<'a> {
    pub(crate) fn new(data: &'a [u8], start_bit: usize, end_bit: usize) -> Self {
        let max = data.len().saturating_mul(8);
        Self {
            data,
            bit: start_bit.min(max),
            end: end_bit.min(max),
            codepage: None,
        }
    }

    #[inline]
    pub(crate) fn remaining(&self) -> usize {
        self.end.saturating_sub(self.bit)
    }

    #[inline]
    pub(crate) fn b(&mut self) -> Result<bool, &'static str> {
        if self.bit >= self.end {
            return Err("bit stream exhausted");
        }
        let v = (self.data[self.bit >> 3] >> (7 - (self.bit & 7))) & 1;
        self.bit += 1;
        Ok(v != 0)
    }

    #[inline]
    pub(crate) fn bits(&mut self, n: usize) -> Result<u64, &'static str> {
        if n > 64 || n > self.remaining() {
            return Err("bit stream exhausted");
        }
        let mut v = 0u64;
        for _ in 0..n {
            let b = (self.data[self.bit >> 3] >> (7 - (self.bit & 7))) & 1;
            v = (v << 1) | u64::from(b);
            self.bit += 1;
        }
        Ok(v)
    }

    #[inline]
    pub(crate) fn bb(&mut self) -> Result<u8, &'static str> {
        Ok(self.bits(2)? as u8)
    }

    #[inline]
    pub(crate) fn b3(&mut self) -> Result<u8, &'static str> {
        Ok(self.bits(3)? as u8)
    }

    #[inline]
    pub(crate) fn rc(&mut self) -> Result<u8, &'static str> {
        Ok(self.bits(8)? as u8)
    }

    pub(crate) fn bytes<const N: usize>(&mut self) -> Result<[u8; N], &'static str> {
        if N * 8 > self.remaining() {
            return Err("bit stream exhausted");
        }
        let mut out = [0u8; N];
        for b in &mut out {
            *b = self.rc()?;
        }
        Ok(out)
    }

    pub(crate) fn read_vec(&mut self, n: usize) -> Result<Vec<u8>, &'static str> {
        if n.saturating_mul(8) > self.remaining() {
            return Err("bit stream exhausted");
        }
        let mut out = Vec::with_capacity(n);
        for _ in 0..n {
            out.push(self.rc()?);
        }
        Ok(out)
    }

    #[inline]
    pub(crate) fn rs(&mut self) -> Result<u16, &'static str> {
        Ok(u16::from_le_bytes(self.bytes()?))
    }

    #[inline]
    pub(crate) fn rl(&mut self) -> Result<u32, &'static str> {
        Ok(u32::from_le_bytes(self.bytes()?))
    }

    #[inline]
    pub(crate) fn rd(&mut self) -> Result<f64, &'static str> {
        let v = f64::from_le_bytes(self.bytes()?);
        if v.is_finite() {
            Ok(v)
        } else {
            Err("non-finite double")
        }
    }

    #[inline]
    pub(crate) fn bs(&mut self) -> Result<u16, &'static str> {
        Ok(match self.bb()? {
            0 => self.rs()?,
            1 => u16::from(self.rc()?),
            2 => 0,
            _ => 256,
        })
    }

    #[inline]
    pub(crate) fn bl(&mut self) -> Result<u32, &'static str> {
        Ok(match self.bb()? {
            0 => self.rl()?,
            1 => u32::from(self.rc()?),
            2 => 0,
            _ => 0, // Tolerate reserved BL=3 from quirky writers.
        })
    }

    pub(crate) fn bll(&mut self) -> Result<u64, &'static str> {
        let len = self.b3()? as usize;
        let mut v = 0u64;
        for i in 0..len {
            let b = u64::from(self.rc()?);
            v |= b << (i * 8);
        }
        Ok(v)
    }

    #[inline]
    pub(crate) fn bd(&mut self) -> Result<f64, &'static str> {
        Ok(match self.bb()? {
            0 => self.rd()?,
            1 => 1.0,
            2 => 0.0,
            _ => 0.0,
        })
    }

    pub(crate) fn dd(&mut self, default: f64) -> Result<f64, &'static str> {
        let mut a = default.to_le_bytes();
        match self.bb()? {
            0 => {}
            1 => {
                let b = self.bytes::<4>()?;
                a[..4].copy_from_slice(&b);
            }
            2 => {
                let hi = self.bytes::<2>()?;
                let lo = self.bytes::<4>()?;
                a[4..6].copy_from_slice(&hi);
                a[..4].copy_from_slice(&lo);
            }
            _ => {
                a = self.bytes()?;
            }
        }
        let v = f64::from_le_bytes(a);
        if v.is_finite() {
            Ok(v)
        } else {
            Ok(default)
        }
    }

    /// BitThickness (BT): in R2000+ a single 1-bit means 0.0, else BD.
    #[inline]
    pub(crate) fn bt(&mut self, release: DwgRelease) -> Result<f64, &'static str> {
        if release.is_r2004_plus() || matches!(release, DwgRelease::R2000) {
            if self.b()? {
                Ok(0.0)
            } else {
                self.bd()
            }
        } else {
            self.bd()
        }
    }

    /// BitExtrusion (BE): 1-bit means (0, 0, 1), else 3x BD.
    #[inline]
    pub(crate) fn be(&mut self) -> Result<[f64; 3], &'static str> {
        if self.b()? {
            Ok([0.0, 0.0, 1.0])
        } else {
            Ok([self.bd()?, self.bd()?, self.bd()?])
        }
    }

    #[allow(dead_code)]
    #[inline]
    pub(crate) fn bd2(&mut self) -> Result<[f64; 2], &'static str> {
        Ok([self.bd()?, self.bd()?])
    }

    #[inline]
    pub(crate) fn bd3(&mut self) -> Result<[f64; 3], &'static str> {
        Ok([self.bd()?, self.bd()?, self.bd()?])
    }

    #[inline]
    pub(crate) fn rd2(&mut self) -> Result<[f64; 2], &'static str> {
        Ok([self.rd()?, self.rd()?])
    }

    #[inline]
    pub(crate) fn rd3(&mut self) -> Result<[f64; 3], &'static str> {
        Ok([self.rd()?, self.rd()?, self.rd()?])
    }

    /// Object type: BS for R2000/R2004/R2007, OT for R2010+.
    #[inline]
    pub(crate) fn ot(&mut self, release: DwgRelease) -> Result<u16, &'static str> {
        if release.is_r2010_plus() {
            Ok(match self.bb()? {
                0 => u16::from(self.rc()?),
                1 => 0x1f0u16 + u16::from(self.rc()?),
                _ => self.rs()?,
            })
        } else {
            self.bs()
        }
    }

    /// Raw handle reference `(code, value)`.
    pub(crate) fn handle(&mut self) -> Result<(u8, u64), &'static str> {
        let t = self.rc()?;
        let code = t >> 4;
        let len = (t & 0x0f) as usize;
        if len > 8 {
            return Err("invalid handle size");
        }
        let val = self.bits(len * 8)?;
        Ok((code, val))
    }

    /// Resolve a handle reference relative to `self_handle` (ODA §2.6).
    pub(crate) fn resolve_handle(&mut self, self_handle: u64) -> Result<(u8, u64), &'static str> {
        let (code, val) = self.handle()?;
        let target = match code {
            0x6 => self_handle.wrapping_add(1),
            0x8 => self_handle.wrapping_sub(1),
            0xA => self_handle.wrapping_add(val),
            0xC => self_handle.wrapping_sub(val),
            _ => val,
        };
        Ok((code, target))
    }

    /// Read a TV string (R2000/R2004) or TU string (R2007+ string stream).
    pub(crate) fn tv(&mut self) -> Result<String, &'static str> {
        let len = self.bs()? as usize;
        let raw = self.read_vec(len)?;
        Ok(decode_dwg_ansi_bytes(&raw, self.codepage))
    }

    /// Read a UTF-16LE TU string (used inside R2007+ string streams).
    pub(crate) fn tu(&mut self) -> Result<String, &'static str> {
        let len = self.bs()? as usize;
        let mut units = Vec::with_capacity(len);
        for _ in 0..len {
            units.push(self.rs()?);
        }
        // Strip trailing NULs.
        while units.last() == Some(&0) {
            units.pop();
        }
        Ok(decode_dxf_unicode_escapes(&String::from_utf16_lossy(&units)))
    }

    /// Read a text string from `self` (R2000/R2004) or `strings` (R2007+ string stream).
    pub(crate) fn read_text(
        &mut self,
        release: DwgRelease,
        strings: Option<&mut BitReader<'_>>,
    ) -> Result<String, &'static str> {
        if release.has_string_stream() {
            if let Some(s) = strings {
                if s.remaining() >= 2 {
                    return s.tu();
                }
            }
            Ok(String::new())
        } else {
            self.tv()
        }
    }

    /// Read a CMC color (returns ACI color index, or `None` for ByLayer/default).
    pub(crate) fn cmc(
        &mut self,
        release: DwgRelease,
        mut strings: Option<&mut BitReader<'_>>,
    ) -> Result<Option<i32>, &'static str> {
        let mut index = self.bs()? as i16 as i32;
        if release.is_r2004_plus() {
            let rgb = self.bl()?;
            let byte = self.rc()?;
            if index == 0 && (rgb >> 24) == 0xc3 {
                index = (rgb & 0xff) as i32;
            } else if index == 0 && (rgb >> 24) == 0xc2 {
                // True-color encoded without an explicit ACI index; preserve visible fallback.
                index = 7;
            }
            if byte & 1 != 0 {
                let _name = self.read_text(release, strings.as_deref_mut())?;
            }
            if byte & 2 != 0 {
                let _book = self.read_text(release, strings.as_deref_mut())?;
            }
        }
        if index == 256 || index == 0 {
            Ok(None)
        } else {
            Ok(Some(index))
        }
    }

    /// Read ENC (entity color encoding, R2004+). Returns `(optional_aci, has_color_handle)`.
    pub(crate) fn enc(
        &mut self,
        release: DwgRelease,
        strings: Option<&mut BitReader<'_>>,
    ) -> Result<(Option<i32>, bool), &'static str> {
        if !release.is_r2004_plus() {
            return Ok((self.cmc(release, strings)?, false));
        }
        let val = self.bs()?;
        let aci = (val & 0x00ff) as i32;
        let flags = val >> 8;
        if flags & 0x80 != 0 {
            let _rgb = self.bl()?;
        }
        let has_color_handle = (flags & 0x40) != 0;
        if flags & 0x20 != 0 {
            let _alpha = self.bl()?;
        }
        let color = if aci == 256 || aci == 0 {
            None
        } else {
            Some(aci)
        };
        Ok((color, has_color_handle))
    }
}

/// Read an unsigned modular char (UMC) from a byte slice.
pub(crate) fn read_umc(data: &[u8], pos: &mut usize) -> Option<u64> {
    let mut v = 0u64;
    for i in 0..10 {
        let b = *data.get(*pos)?;
        *pos += 1;
        v |= u64::from(b & 0x7f) << (7 * i);
        if b & 0x80 == 0 {
            return Some(v);
        }
    }
    None
}

/// Read a signed modular char (SMC) from a byte slice (sign-magnitude, bit 0x40 on last byte).
pub(crate) fn read_smc(data: &[u8], pos: &mut usize) -> Option<i64> {
    let mut v = 0u64;
    for i in 0..10 {
        let b = *data.get(*pos)?;
        *pos += 1;
        let last = b & 0x80 == 0;
        let digit = u64::from(b & if last { 0x3f } else { 0x7f });
        v |= digit << (7 * i);
        if last {
            let neg = b & 0x40 != 0;
            let signed = i64::try_from(v).ok()?;
            return Some(if neg { -signed } else { signed });
        }
    }
    None
}

/// Read a modular short (MS) object size from a byte slice.
pub(crate) fn read_ms(data: &[u8], pos: &mut usize) -> Option<usize> {
    let lo = u16::from_le_bytes([*data.get(*pos)?, *data.get(*pos + 1)?]);
    *pos += 2;
    let mut n = usize::from(lo & 0x7fff);
    if lo & 0x8000 != 0 {
        let hi = u16::from_le_bytes([*data.get(*pos)?, *data.get(*pos + 1)?]);
        *pos += 2;
        n |= usize::from(hi & 0x7fff) << 15;
    }
    Some(n)
}

/// Split an object record into `(object_type, data_reader, string_reader, handle_reader)`.
pub(crate) struct ObjectStreams<'a> {
    pub(crate) object_type: u16,
    pub(crate) data: BitReader<'a>,
    pub(crate) strings: Option<BitReader<'a>>,
    pub(crate) handles: BitReader<'a>,
}

/// Locate the R2007+ string sub-stream ending at `end_bit`.
/// Length word immediately before the `has_string_stream` flag bit is little-endian `u16`.
pub(crate) fn split_string_stream<'a>(body: &'a [u8], end_bit: usize) -> Option<BitReader<'a>> {
    if end_bit == 0 || end_bit > body.len() * 8 {
        return None;
    }
    let flag_bit = end_bit - 1;
    let has = ((body[flag_bit >> 3] >> (7 - (flag_bit & 7))) & 1) != 0;
    if !has || flag_bit < 16 {
        return None;
    }
    let read_byte_at = |start: usize| -> u8 {
        let mut b = 0u8;
        for i in 0..8 {
            let bit = (body[(start + i) >> 3] >> (7 - ((start + i) & 7))) & 1;
            b = (b << 1) | bit;
        }
        b
    };
    let read_u16_le_at = |start: usize| -> u16 {
        u16::from_le_bytes([read_byte_at(start), read_byte_at(start + 8)])
    };
    let s1 = read_u16_le_at(flag_bit - 16);
    let (stream_len, header_bits) = if s1 & 0x8000 != 0 {
        if flag_bit < 32 {
            return None;
        }
        let s2 = read_u16_le_at(flag_bit - 32);
        // The final word carries the low 15 bits plus the extension flag.
        // The preceding word carries the high bits.
        let len = (usize::from(s2) << 15) | usize::from(s1 & 0x7fff);
        (len, 32usize)
    } else {
        (usize::from(s1), 16usize)
    };
    let s_end = flag_bit - header_bits;
    let s_start = s_end.checked_sub(stream_len)?;
    Some(BitReader::new(body, s_start, s_end))
}

pub(crate) fn split_object_record<'a>(
    release: DwgRelease,
    objects: &'a [u8],
    offset: usize,
) -> Option<ObjectStreams<'a>> {
    let mut pos = offset;
    let size = read_ms(objects, &mut pos)?;
    if size == 0 {
        return None;
    }
    if release.is_r2010_plus() {
        let handle_bits = read_umc(objects, &mut pos)? as usize;
        let body = objects.get(pos..pos.checked_add(size)?)?;
        let total_bits = body.len() * 8;
        if handle_bits > total_bits {
            return None;
        }
        let data_end = total_bits - handle_bits;
        let mut data = BitReader::new(body, 0, data_end);
        let object_type = data.ot(release).ok()?;
        let strings = split_string_stream(body, data_end);
        let data_limit = strings.as_ref().map_or(data_end, |s| s.bit);
        data.end = data_limit;
        let handles = BitReader::new(body, data_end, total_bits);
        Some(ObjectStreams {
            object_type,
            data,
            strings,
            handles,
        })
    } else {
        let body = objects.get(pos..pos.checked_add(size)?)?;
        let total_bits = body.len() * 8;
        let mut data = BitReader::new(body, 0, total_bits);
        let object_type = data.bs().ok()?;
        let bitsize = data.rl().ok()? as usize;
        let handle_start = bitsize.min(total_bits);
        let strings = if release.has_string_stream() {
            split_string_stream(body, handle_start)
        } else {
            None
        };
        let data_limit = strings.as_ref().map_or(handle_start, |s| s.bit);
        data.end = data_limit;
        let handles = BitReader::new(body, handle_start, total_bits);
        Some(ObjectStreams {
            object_type,
            data,
            strings,
            handles,
        })
    }
}

/// AutoCAD arbitrary-axis OCS basis vectors `(ax, ay)`.
pub(crate) fn ocs_basis(normal: [f64; 3]) -> ([f64; 3], [f64; 3]) {
    let len = (normal[0] * normal[0] + normal[1] * normal[1] + normal[2] * normal[2]).sqrt();
    if !len.is_finite() || len < 1e-12 {
        return ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
    }
    let n = [normal[0] / len, normal[1] / len, normal[2] / len];
    if n[0].abs() < 1e-12 && n[1].abs() < 1e-12 && n[2] >= 0.0 {
        return ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
    }
    let ref_axis = if n[0].abs() < 1.0 / 64.0 && n[1].abs() < 1.0 / 64.0 {
        [0.0, 1.0, 0.0]
    } else {
        [0.0, 0.0, 1.0]
    };
    let cross = |a: [f64; 3], b: [f64; 3]| -> [f64; 3] {
        [
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ]
    };
    let norm = |v: [f64; 3]| -> [f64; 3] {
        let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
        if l > 1e-12 {
            [v[0] / l, v[1] / l, v[2] / l]
        } else {
            [1.0, 0.0, 0.0]
        }
    };
    let ax = norm(cross(ref_axis, n));
    let ay = norm(cross(n, ax));
    (ax, ay)
}

/// Transform a point from OCS to WCS given extrusion normal.
pub(crate) fn ocs_to_wcs(pt: [f64; 3], normal: [f64; 3]) -> [f64; 3] {
    let len = (normal[0] * normal[0] + normal[1] * normal[1] + normal[2] * normal[2]).sqrt();
    if !len.is_finite() || len < 1e-12 {
        return pt;
    }
    let n = [normal[0] / len, normal[1] / len, normal[2] / len];
    if n[0].abs() < 1e-12 && n[1].abs() < 1e-12 && n[2] >= 0.0 {
        return pt;
    }
    let (ax, ay) = ocs_basis(n);
    [
        pt[0] * ax[0] + pt[1] * ay[0] + pt[2] * n[0],
        pt[0] * ax[1] + pt[1] * ay[1] + pt[2] * n[1],
        pt[0] * ax[2] + pt[1] * ay[2] + pt[2] * n[2],
    ]
}

/// Decode `\U+XXXX` AutoCAD Unicode escapes and `%%P`/`%%C`/`%%D` special codes.
pub(crate) fn decode_dxf_unicode_escapes(s: &str) -> String {
    if !s.contains("\\U+") && !s.contains("\\u+") && !s.contains("%%") {
        return s.to_string();
    }
    let bytes = s.as_bytes();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while i < bytes.len() {
        if i + 3 <= bytes.len() && bytes[i] == b'%' && bytes[i + 1] == b'%' {
            let sym = match bytes[i + 2] {
                b'P' | b'p' => Some('±'),
                b'C' | b'c' => Some('Ø'),
                b'D' | b'd' => Some('°'),
                _ => None,
            };
            if let Some(ch) = sym {
                out.push(ch);
                i += 3;
                continue;
            }
        }
        if i + 7 <= bytes.len()
            && bytes[i] == b'\\'
            && (bytes[i + 1] == b'U' || bytes[i + 1] == b'u')
            && bytes[i + 2] == b'+'
        {
            if let Ok(hex) = std::str::from_utf8(&bytes[i + 3..i + 7]) {
                if let Ok(code) = u32::from_str_radix(hex, 16) {
                    if let Some(ch) = char::from_u32(code) {
                        out.push(ch);
                        i += 7;
                        continue;
                    }
                }
            }
        }
        let ch = s[i..].chars().next().unwrap_or('\0');
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

/// Decode pre-R2007 TV bytes using the original file's declared codepage.
/// Unknown legacy bytes remain reversible escaped bytes rather than invented Unicode.
pub(crate) fn decode_dwg_ansi_bytes(raw: &[u8], codepage: Option<u16>) -> String {
    let trimmed = match raw.iter().position(|&b| b == 0) {
        Some(idx) => &raw[..idx],
        None => raw,
    };
    // ODA DWG header codepage IDs: 31 = GB2312, 39 = ANSI-936.
    // Decode first, before MTEXT controls: trail bytes may equal ASCII punctuation.
    if matches!(codepage, Some(31 | 39)) {
        if let Some(text) =
            encoding_rs::GBK.decode_without_bom_handling_and_without_replacement(trimmed)
        {
            return decode_dxf_unicode_escapes(&text);
        }
    } else if trimmed.is_ascii() || matches!(codepage, None | Some(0)) {
        if let Ok(s) = std::str::from_utf8(trimmed) {
            return decode_dxf_unicode_escapes(s);
        }
    }
    let mut out = String::with_capacity(trimmed.len() * 2);
    for &b in trimmed {
        if b < 0x80 {
            out.push(b as char);
        } else {
            use std::fmt::Write;
            let _ = write!(out, "\\X+{b:02X}");
        }
    }
    out
}
