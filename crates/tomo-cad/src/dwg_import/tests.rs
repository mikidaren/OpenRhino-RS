//! End-to-end binary DWG container & entity decoder tests.
//! Builds real binary R2000/R2004/R2010/R2013/R2018 DWG files from scratch
//! using the public Open Design Specification layout.

use super::bits::DwgRelease;
use super::lz::{compress_ac18_literals, decompress_ac18};
use super::parse_dwg_bytes;
use crate::model::CadEntity;

/// Minimal bit-stream writer mirroring `BitReader` for test fixture construction.
#[derive(Default)]
struct BitWriter {
    bytes: Vec<u8>,
    bit_pos: usize,
}

impl BitWriter {
    fn b(&mut self, v: bool) {
        if self.bit_pos & 7 == 0 {
            self.bytes.push(0);
        }
        if v {
            let idx = self.bit_pos >> 3;
            self.bytes[idx] |= 1 << (7 - (self.bit_pos & 7));
        }
        self.bit_pos += 1;
    }

    fn bits(&mut self, v: u64, n: usize) {
        for i in (0..n).rev() {
            self.b(((v >> i) & 1) != 0);
        }
    }

    fn bb(&mut self, v: u8) {
        self.bits(u64::from(v & 3), 2);
    }

    fn rc(&mut self, v: u8) {
        let shift = self.bit_pos % 8;
        if shift == 0 {
            self.bytes.push(v);
        } else {
            self.bytes[self.bit_pos / 8] |= v >> shift;
            self.bytes.push(v << (8 - shift));
        }
        self.bit_pos += 8;
    }

    fn rs(&mut self, v: u16) {
        for b in v.to_le_bytes() {
            self.rc(b);
        }
    }

    fn rl(&mut self, v: u32) {
        for b in v.to_le_bytes() {
            self.rc(b);
        }
    }

    fn rd(&mut self, v: f64) {
        for b in v.to_le_bytes() {
            self.rc(b);
        }
    }

    fn bs(&mut self, v: u16) {
        if v == 0 {
            self.bb(2);
        } else if v == 256 {
            self.bb(3);
        } else if v <= 255 {
            self.bb(1);
            self.rc(v as u8);
        } else {
            self.bb(0);
            self.rs(v);
        }
    }

    fn bl(&mut self, v: u32) {
        if v == 0 {
            self.bb(2);
        } else if v <= 255 {
            self.bb(1);
            self.rc(v as u8);
        } else {
            self.bb(0);
            self.rl(v);
        }
    }

    fn bd(&mut self, v: f64) {
        if v == 0.0 {
            self.bb(2);
        } else if v == 1.0 {
            self.bb(1);
        } else {
            self.bb(0);
            self.rd(v);
        }
    }

    fn bd3(&mut self, p: [f64; 3]) {
        self.bd(p[0]);
        self.bd(p[1]);
        self.bd(p[2]);
    }

    fn dd(&mut self, v: f64, default: f64) {
        if v == default {
            self.bb(0);
        } else {
            self.bb(3);
            self.rd(v);
        }
    }

    fn ot(&mut self, release: DwgRelease, v: u16) {
        if release.is_r2010_plus() {
            if v <= 255 {
                self.bb(0);
                self.rc(v as u8);
            } else {
                self.bb(2);
                self.rs(v);
            }
        } else {
            self.bs(v);
        }
    }

    fn handle(&mut self, code: u8, val: u64) {
        let mut len = 0usize;
        let mut tmp = val;
        while tmp > 0 {
            tmp >>= 8;
            len += 1;
        }
        self.rc((code << 4) | (len as u8));
        if len > 0 {
            self.bits(val, len * 8);
        }
    }

    fn tv(&mut self, s: &str) {
        let b = s.as_bytes();
        self.bs(b.len() as u16);
        for &ch in b {
            self.rc(ch);
        }
    }

    fn tu(&mut self, s: &str) {
        let units: Vec<u16> = s.encode_utf16().collect();
        self.bs(units.len() as u16);
        for u in units {
            self.rs(u);
        }
    }

    fn append_bits(&mut self, other: &BitWriter) {
        let whole = other.bit_pos / 8;
        for &byte in &other.bytes[..whole] {
            self.rc(byte);
        }
        for i in whole * 8..other.bit_pos {
            self.b(other.bytes[i / 8] & (128 >> (i % 8)) != 0);
        }
    }

    fn finish_bytes(mut self) -> Vec<u8> {
        let padded = (self.bit_pos + 7) >> 3;
        self.bytes.resize(padded, 0);
        self.bytes
    }
}

fn write_umc(out: &mut Vec<u8>, mut v: u64) {
    loop {
        let mut b = (v & 0x7f) as u8;
        v >>= 7;
        if v != 0 {
            b |= 0x80;
        }
        out.push(b);
        if v == 0 {
            break;
        }
    }
}

fn write_smc(out: &mut Vec<u8>, v: i64) {
    let neg = v < 0;
    let mut mag = v.unsigned_abs();
    loop {
        if mag <= 0x3f {
            let mut b = mag as u8;
            if neg {
                b |= 0x40;
            }
            out.push(b);
            break;
        }
        out.push((mag & 0x7f) as u8 | 0x80);
        mag >>= 7;
    }
}

/// Pack a complete object record matching `split_object_record`.
fn pack_record(
    release: DwgRelease,
    object_type: u16,
    data: &BitWriter,
    strings: Option<&BitWriter>,
    handles: &BitWriter,
) -> Vec<u8> {
    let mut body = BitWriter::default();
    if release.is_r2010_plus() {
        body.ot(release, object_type);
        body.append_bits(data);
    if let Some(s) = strings {
            let s_len = (s.bit_pos as u16).to_le_bytes();
            body.append_bits(s);
            body.rc(s_len[0]);
            body.rc(s_len[1]);
            body.b(true);
        } else if release.has_string_stream() {
            body.b(false);
        }
        let handle_bits = handles.bit_pos;
        body.append_bits(handles);
        let raw = body.finish_bytes();
        // Ensure exact handle_bits accounting from end of padded bytes.
        let mut out = Vec::new();
        let size = raw.len() as u16;
        out.extend_from_slice(&size.to_le_bytes());
        let actual_handle_bits = (raw.len() * 8) - (data_end_bits(release, object_type, data, strings));
        let _ = handle_bits;
        write_umc(&mut out, actual_handle_bits as u64);
        out.extend_from_slice(&raw);
        out.extend_from_slice(&[0x00, 0x00]); // placeholder CRC
        out
    } else {
        // R2000 / R2004: type (BS), bitsize (RL), data, handles.
        let mut tmp = BitWriter::default();
        tmp.bs(object_type);
        tmp.rl(0); // placeholder bitsize
        let header_bits = tmp.bit_pos;
        let bitsize = (header_bits + data.bit_pos) as u32;

        body.bs(object_type);
        body.rl(bitsize);
        body.append_bits(data);
        body.append_bits(handles);
        let raw = body.finish_bytes();
        let mut out = Vec::new();
        out.extend_from_slice(&(raw.len() as u16).to_le_bytes());
        out.extend_from_slice(&raw);
        out.extend_from_slice(&[0x00, 0x00]);
        out
    }
}

fn data_end_bits(
    release: DwgRelease,
    object_type: u16,
    data: &BitWriter,
    strings: Option<&BitWriter>,
) -> usize {
    let mut tmp = BitWriter::default();
    tmp.ot(release, object_type);
    tmp.bit_pos + data.bit_pos + strings.map_or(if release.has_string_stream() { 1 } else { 0 }, |s| s.bit_pos + 17)
}

fn write_common_object(w: &mut BitWriter, release: DwgRelease, handle: u64) {
    w.handle(0, handle);
    w.bs(0); // no EED
    w.bl(0); // no reactors
    if release.is_r2004_plus() {
        w.b(true); // xdic missing
    }
    if release.is_r2013_plus() {
        w.b(false); // no ds
    }
}

fn write_common_entity(
    w: &mut BitWriter,
    h: &mut BitWriter,
    release: DwgRelease,
    handle: u64,
    entmode: u8,
    owner: Option<u64>,
    layer_handle: u64,
    aci: u16,
) {
    w.handle(0, handle);
    w.bs(0); // no EED
    w.b(false); // no graphics preview
    w.bb(entmode);
    w.bl(0); // no reactors
    if release.is_r2004_plus() {
        w.b(true); // xdic missing
    }
    if release.is_r2013_plus() {
        w.b(false); // no ds
    }
    if !release.is_r2004_plus() {
        w.b(true); // no_links
    }
    if release.is_r2004_plus() {
        w.bs(aci); // ENC simple ACI
    } else {
        w.bs(aci); // CMC simple ACI
    }
    w.bd(1.0); // ltscale
    w.bb(0); // lt flags
    w.bb(0); // ps flags
    if !matches!(release, DwgRelease::R2000 | DwgRelease::R2004) {
        w.bb(0); // mat flags
        w.rc(0); // shadow
    }
    if release.is_r2010_plus() {
        w.b(false); // has_full_vs
        w.b(false); // has_face_vs
        w.b(false); // has_edge_vs
    }
    w.bs(0); // invisible
    w.rc(0); // lineweight

    if entmode == 0 {
        h.handle(4, owner.unwrap_or(0));
    }
    if !release.is_r2004_plus() {
        h.handle(3, 0); // R2000 always writes XDICOBJHANDLE (null when absent)
    }
    h.handle(5, layer_handle);
}

fn build_handles_section(entries: &[(u64, usize)]) -> Vec<u8> {
    let mut sorted = entries.to_vec();
    sorted.sort_by_key(|&(h, _)| h);
    let mut out = Vec::new();
    // Native Handles pages reset both delta accumulators.
    for entries in sorted.chunks(128) {
        let mut body = Vec::new();
        let mut prev_h = 0u64;
        let mut prev_o = 0i64;
        for &(h, off) in entries {
            write_umc(&mut body, h - prev_h);
            write_smc(&mut body, off as i64 - prev_o);
            prev_h = h;
            prev_o = off as i64;
        }
        let page_len = (body.len() + 2) as u16;
        out.extend_from_slice(&page_len.to_be_bytes());
        out.extend_from_slice(&body);
        out.extend_from_slice(&[0x00, 0x00]); // CRC placeholder
    }
    out.extend_from_slice(&[0, 2, 0, 0]); // terminator page
    out
}

fn mask_ac18_header(plain: &[u8; 108]) -> [u8; 108] {
    let mut out = [0u8; 108];
    let mut seed: u32 = 1;
    for (i, dst) in out.iter_mut().enumerate() {
        seed = seed.wrapping_mul(0x343f_d).wrapping_add(0x26_9ec3);
        *dst = plain[i] ^ ((seed >> 16) as u8);
    }
    out
}

fn mask_data_page_header(plain: &[u8; 32], file_offset: usize) -> [u8; 32] {
    let mask = (0x4164_536b_u32 ^ (file_offset as u32)).to_le_bytes();
    let mut out = [0u8; 32];
    for i in 0..32 {
        out[i] = plain[i] ^ mask[i & 3];
    }
    out
}

fn pack_dwg_file(
    release: DwgRelease,
    sig: &[u8; 6],
    objects: Vec<u8>,
    handles: Vec<u8>,
    compressed: bool,
) -> Vec<u8> {
    pack_dwg_file_with_classes(release, sig, objects, handles, compressed, None)
}

fn pack_dwg_file_with_classes(
    release: DwgRelease,
    sig: &[u8; 6],
    objects: Vec<u8>,
    handles: Vec<u8>,
    compressed: bool,
    classes: Option<Vec<u8>>,
) -> Vec<u8> {
    if release == DwgRelease::R2000 {
        let mut file = vec![0u8; 0x100];
        file[..6].copy_from_slice(sig);
        file[0x15..0x19].copy_from_slice(&3u32.to_le_bytes());
        let obj_off = file.len();
        file.extend_from_slice(&objects);
        let h_off = file.len();
        file.extend_from_slice(&handles);
        let _ = obj_off;
        // Record 2 = handles
        let b = 0x19 + 2 * 9;
        file[b] = 2;
        file[b + 1..b + 5].copy_from_slice(&(h_off as u32).to_le_bytes());
        file[b + 5..b + 9].copy_from_slice(&(handles.len() as u32).to_le_bytes());
        return file;
    }

    // R2004 / R2010 / R2013 / R2018 container.
    let mut file = vec![0u8; 0x100];
    file[..6].copy_from_slice(sig);

    let mut page_map_entries: Vec<(i32, u32)> = Vec::new();
    let append_data_section =
        |file: &mut Vec<u8>, data: &[u8], page_id: i32, page_map_entries: &mut Vec<(i32, u32)>| {
            let file_off = file.len();
            let payload = if compressed {
                compress_ac18_literals(data)
            } else {
                data.to_vec()
            };
            let mut plain_hdr = [0u8; 32];
            // Per ODA §4.5: hdr[8..12] is actual stored/compressed payload size.
            plain_hdr[8..12].copy_from_slice(&(payload.len() as u32).to_le_bytes());
            plain_hdr[12..16].copy_from_slice(&(payload.len() as u32).to_le_bytes());
            file.extend_from_slice(&mask_data_page_header(&plain_hdr, file_off));
            file.extend_from_slice(&payload);
            let total = 32 + payload.len();
            page_map_entries.push((page_id, total as u32));
        };

    append_data_section(&mut file, &handles, 1, &mut page_map_entries);
    append_data_section(&mut file, &objects, 2, &mut page_map_entries);

    if let Some(classes) = &classes {
        append_data_section(&mut file, classes, 5, &mut page_map_entries);
    }

    // Section Map (system page 3).
    let mut sec_map = vec![0u8; 20];
    sec_map[0..4].copy_from_slice(&(2u32 + u32::from(classes.is_some())).to_le_bytes());
    let push_sec = |buf: &mut Vec<u8>, name: &str, size: usize, page_id: u32| {
        let mut desc = vec![0u8; 96 + 16];
        desc[0..8].copy_from_slice(&(size as u64).to_le_bytes());
        desc[8..12].copy_from_slice(&1u32.to_le_bytes()); // page_count
        desc[12..16].copy_from_slice(&(size.max(0x100) as u32).to_le_bytes());
        desc[20..24].copy_from_slice(&(if compressed { 2u32 } else { 1u32 }).to_le_bytes());
        let nb = name.as_bytes();
        desc[32..32 + nb.len()].copy_from_slice(nb);
        desc[96..100].copy_from_slice(&page_id.to_le_bytes());
        desc[100..104].copy_from_slice(&(size as u32).to_le_bytes());
        desc[104..112].copy_from_slice(&0u64.to_le_bytes());
        buf.extend_from_slice(&desc);
    };
    push_sec(&mut sec_map, "AcDb:Handles", handles.len(), 1);
    push_sec(&mut sec_map, "AcDb:AcDbObjects", objects.len(), 2);
    if let Some(classes) = &classes { push_sec(&mut sec_map, "AcDb:Classes", classes.len(), 5); }

    let sec_map_off = file.len();
    let sec_map_payload = compress_ac18_literals(&sec_map);
    file.extend_from_slice(&0x4163_003b_u32.to_le_bytes());
    file.extend_from_slice(&(sec_map.len() as u32).to_le_bytes());
    file.extend_from_slice(&(sec_map_payload.len() as u32).to_le_bytes());
    file.extend_from_slice(&2u32.to_le_bytes());
    file.extend_from_slice(&0u32.to_le_bytes());
    file.extend_from_slice(&sec_map_payload);
    page_map_entries.push((3, (20 + sec_map_payload.len()) as u32));
    let _ = sec_map_off;

    // Page Map (system page 4).
    let mut pm_data = Vec::new();
    for (id, sz) in &page_map_entries {
        pm_data.extend_from_slice(&id.to_le_bytes());
        pm_data.extend_from_slice(&sz.to_le_bytes());
    }
    let pm_off = file.len();
    let pm_payload = compress_ac18_literals(&pm_data);
    file.extend_from_slice(&0x4163_0e3b_u32.to_le_bytes());
    file.extend_from_slice(&(pm_data.len() as u32).to_le_bytes());
    file.extend_from_slice(&(pm_payload.len() as u32).to_le_bytes());
    file.extend_from_slice(&2u32.to_le_bytes());
    file.extend_from_slice(&0u32.to_le_bytes());
    file.extend_from_slice(&pm_payload);

    let mut plain_hdr = [0u8; 108];
    let pm_addr = (pm_off - 0x100) as u64;
    plain_hdr[0x54..0x5c].copy_from_slice(&pm_addr.to_le_bytes());
    plain_hdr[0x5c..0x60].copy_from_slice(&3u32.to_le_bytes());
    file[0x80..0xec].copy_from_slice(&mask_ac18_header(&plain_hdr));
    file
}

fn build_rich_drawing(release: DwgRelease, sig: &[u8; 6], compressed: bool) -> Vec<u8> {
    build_rich_drawing_with_lines(release, sig, compressed, 0)
}
fn build_rich_drawing_with_lines(
    release: DwgRelease,
    sig: &[u8; 6],
    compressed: bool,
    extra: usize,
) -> Vec<u8> {
    let mut objects = Vec::new();
    let mut map = Vec::new();

    let mut push_obj = |handle: u64, rec: Vec<u8>| {
        map.push((handle, objects.len()));
        objects.extend_from_slice(&rec);
    };

    // 1. Layer "建筑-墙体" (handle 10)
    {
        let mut d = BitWriter::default();
        let mut s = BitWriter::default();
        let h = BitWriter::default();
        write_common_object(&mut d, release, 10);
        if release.has_string_stream() {
            d.bs(0); // xref_index
            s.tu("建筑-墙体");
        } else {
            d.tv("Wall");
            d.b(false); // flag64
            d.bs(0); // xref_index
            d.b(false); // xref_dep
        }
        d.bs(0); // flags: visible, unlocked, thawed
        if release.is_r2004_plus() {
            d.bs(1); // red ACI
            d.bl(0); // CMC rgb (BL)
            d.rc(0); // CMC color byte
        } else {
            d.bs(1);
        }
        push_obj(
            10,
            pack_record(release, 51, &d, release.has_string_stream().then_some(&s), &h),
        );
    }

    // 2. Model Space BLOCK_HEADER (handle 20)
    {
        let mut d = BitWriter::default();
        let mut s = BitWriter::default();
        let mut h = BitWriter::default();
        write_common_object(&mut d, release, 20);
        if release.has_string_stream() {
            d.bs(0); // xref_index
            s.tu("*Model_Space");
            s.tu("");
        } else {
            d.tv("*Model_Space");
            d.b(false); // flag64
            d.bs(0); // xref_index
            d.b(false); // xref_dep
        }
        d.b(false); // anon
        d.b(false); // has_attrs
        d.b(false); // is_xref
        d.b(false); // xref_over
        d.b(false); // loaded
        if release.is_r2004_plus() {
            d.bl(0); // owned count (reverse owner handles used)
        }
        d.bd3([0.0, 0.0, 0.0]);
        if !release.has_string_stream() {
            d.tv("");
        }
        h.handle(4, 1); // owner
        h.handle(5, 0); // block entity
        push_obj(
            20,
            pack_record(release, 49, &d, release.has_string_stream().then_some(&s), &h),
        );
    }

    // 3. User block "CHAIR" (handle 30)
    {
        let mut d = BitWriter::default();
        let mut s = BitWriter::default();
        let mut h = BitWriter::default();
        write_common_object(&mut d, release, 30);
        if release.has_string_stream() {
            d.bs(0); // xref_index
            s.tu("CHAIR");
            s.tu("");
        } else {
            d.tv("CHAIR");
            d.b(false); // flag64
            d.bs(0); // xref_index
            d.b(false); // xref_dep
        }
        d.b(false);
        d.b(false);
        d.b(false);
        d.b(false);
        d.b(false);
        if release.is_r2004_plus() {
            d.bl(0);
        }
        d.bd3([0.0, 0.0, 0.0]);
        if !release.has_string_stream() {
            d.tv("");
        }
        h.handle(4, 1);
        h.handle(5, 0);
        push_obj(
            30,
            pack_record(release, 49, &d, release.has_string_stream().then_some(&s), &h),
        );
    }

    // 4. LINE inside Model Space (handle 100)
    {
        let mut d = BitWriter::default();
        let mut h = BitWriter::default();
        write_common_entity(&mut d, &mut h, release, 100, 2, None, 10, 256);
        d.b(true); // z_is_zero
        d.rd(0.0);
        d.dd(6000.0, 0.0);
        d.rd(0.0);
        d.dd(0.0, 0.0);
        push_obj(100, pack_record(release, 19, &d, None, &h));
    }

    // 5. CIRCLE inside Model Space (handle 101)
    {
        let mut d = BitWriter::default();
        let mut h = BitWriter::default();
        write_common_entity(&mut d, &mut h, release, 101, 2, None, 10, 256);
        d.bd3([1000.0, 2000.0, 0.0]);
        d.bd(500.0);
        d.b(true); // thickness 0
        d.b(true); // extrusion +Z
        push_obj(101, pack_record(release, 18, &d, None, &h));
    }

    // 6. Bulged LWPOLYLINE (handle 102)
    {
        let mut d = BitWriter::default();
        let mut h = BitWriter::default();
        write_common_entity(&mut d, &mut h, release, 102, 2, None, 10, 256);
        d.bs(512 | 16); // closed + has_bulges
        d.bl(2); // 2 vertices
        d.bl(2); // 2 bulges
        d.rd(0.0);
        d.rd(0.0);
        d.dd(100.0, 0.0);
        d.dd(0.0, 0.0);
        d.bd(1.0); // semicircle bulge
        d.bd(0.0);
        push_obj(102, pack_record(release, 77, &d, None, &h));
    }

    // 7. MTEXT (handle 103)
    {
        let mut d = BitWriter::default();
        let mut s = BitWriter::default();
        let mut h = BitWriter::default();
        write_common_entity(&mut d, &mut h, release, 103, 2, None, 10, 256);
        d.bd3([500.0, 500.0, 0.0]);
        d.bd3([0.0, 0.0, 1.0]);
        d.bd3([1.0, 0.0, 0.0]);
        d.bd(1000.0);
        if release != DwgRelease::R2000 && release != DwgRelease::R2004 {
            d.bd(200.0);
        }
        d.bd(300.0);
        d.bs(1);
        d.bs(1);
        d.bd(0.0);
        d.bd(0.0);
        if release.has_string_stream() {
            s.tu("{\\fSimSun;客厅}\\P30㎡");
        } else {
            d.tv("Living\\PRoom");
        }
        push_obj(
            103,
            pack_record(release, 44, &d, release.has_string_stream().then_some(&s), &h),
        );
    }

    // 8. HATCH solid with outer rectangle + hole (handle 104)
    {
        let mut d = BitWriter::default();
        let mut s = BitWriter::default();
        let mut h = BitWriter::default();
        write_common_entity(&mut d, &mut h, release, 104, 2, None, 10, 256);
        if release.is_r2004_plus() {
            d.bl(0); // is_gradient
            d.bl(0); // reserved
            d.bd(0.0); // gradient_angle
            d.bd(0.0); // gradient_shift
            d.bl(0); // single_color
            d.bd(0.0); // gradient_tint
            d.bl(0); // num_colors
            if release.has_string_stream() {
                s.tu(""); // gradient_name
            } else {
                d.tv("");
            }
        }
        d.bd(0.0); // elevation
        d.bd3([0.0, 0.0, 1.0]); // extrusion
        if release.has_string_stream() {
            s.tu("SOLID");
        } else {
            d.tv("SOLID");
        }
        d.b(true); // solid fill
        d.b(false); // associative
        d.bl(2); // 2 loops: outer + hole
        // Loop 1: outer
        d.bl(2); // polyline
        d.b(false); // no bulge
        d.b(true); // closed
        d.bl(4);
        for [x, y] in [[0.0, 0.0], [1000.0, 0.0], [1000.0, 1000.0], [0.0, 1000.0]] {
            d.rd(x);
            d.rd(y);
        }
        d.bl(0);
        // Loop 2: hole
        d.bl(2);
        d.b(false);
        d.b(true);
        d.bl(4);
        for [x, y] in [[200.0, 200.0], [400.0, 200.0], [400.0, 400.0], [200.0, 400.0]] {
            d.rd(x);
            d.rd(y);
        }
        d.bl(0);
        push_obj(
            104,
            pack_record(release, 78, &d, release.has_string_stream().then_some(&s), &h),
        );
    }

    // 9. LINE owned by block CHAIR (handle 105, entmode=0, owner=30)
    {
        let mut d = BitWriter::default();
        let mut h = BitWriter::default();
        write_common_entity(&mut d, &mut h, release, 105, 0, Some(30), 10, 256);
        d.b(true);
        d.rd(0.0);
        d.dd(400.0, 0.0);
        d.rd(0.0);
        d.dd(400.0, 0.0);
        push_obj(105, pack_record(release, 19, &d, None, &h));
    }

    // 10. INSERT referencing CHAIR (handle 106)
    {
        let mut d = BitWriter::default();
        let mut h = BitWriter::default();
        write_common_entity(&mut d, &mut h, release, 106, 2, None, 10, 256);
        d.bd3([2000.0, 3000.0, 0.0]);
        d.bb(3); // scale (1,1,1)
        d.bd(std::f64::consts::FRAC_PI_2); // 90 deg
        d.bd3([0.0, 0.0, 1.0]);
        d.b(false); // no attribs
        h.handle(5, 30); // CHAIR block header
        push_obj(106, pack_record(release, 7, &d, None, &h));
    }

    // 11. GROUP grouping LINE (100) and CIRCLE (101) (handle 200)
    {
        let mut d = BitWriter::default();
        let mut s = BitWriter::default();
        let mut h = BitWriter::default();
        write_common_object(&mut d, release, 200);
        if release.has_string_stream() {
            s.tu("核心墙组");
        } else {
            d.tv("CoreGroup");
        }
        d.bs(0); // unnamed
        d.bs(1); // selectable
        d.bl(2); // 2 members
        h.handle(4, 1); // owner
        h.handle(5, 100);
        h.handle(5, 101);
        push_obj(
            200,
            pack_record(release, 72, &d, release.has_string_stream().then_some(&s), &h),
        );
    }

    // 12. Paper-space LINE (handle 107, entmode=1) — should be skipped cleanly.
    {
        let mut d = BitWriter::default();
        let mut h = BitWriter::default();
        write_common_entity(&mut d, &mut h, release, 107, 1, None, 10, 256);
        d.b(true);
        d.rd(0.0);
        d.dd(10.0, 0.0);
        d.rd(0.0);
        d.dd(0.0, 0.0);
        push_obj(107, pack_record(release, 19, &d, None, &h));
    }

    // 13. Unknown TianZheng-style proxy object (type 505) — should be skipped with warning.
    {
        let mut d = BitWriter::default();
        let h = BitWriter::default();
        write_common_object(&mut d, release, 300);
        d.rl(0xdead_beef);
        push_obj(300, pack_record(release, 505, &d, None, &h));
    }

    for i in 0..extra {
        let handle = 1000 + i as u64;
        let mut d = BitWriter::default();
        let mut h = BitWriter::default();
        write_common_entity(&mut d, &mut h, release, handle, 2, None, 10, 256);
        d.b(true);
        let y = i as f64 * 10.0 + 100.0;
        d.rd(0.0);
        d.dd(6000.0, 0.0);
        d.rd(y);
        d.dd(y, y);
        push_obj(handle, pack_record(release, 19, &d, None, &h));
    }
    let handles = if release == DwgRelease::R2000 {
        // R2000 object map stores file-relative offsets (objects start at 0x100).
        let shifted: Vec<(u64, usize)> = map.iter().map(|&(h, off)| (h, off + 0x100)).collect();
        build_handles_section(&shifted)
    } else {
        build_handles_section(&map)
    };
    pack_dwg_file(release, sig, objects, handles, compressed)
}

#[test]
fn lz18_literal_roundtrip() {
    let payload: Vec<u8> = (0..512).map(|i| (i * 37) as u8).collect();
    let enc = compress_ac18_literals(&payload);
    let dec = decompress_ac18(&enc, payload.len()).unwrap();
    assert_eq!(dec, payload);
}

#[test]
fn parses_r2018_compressed_dwg_with_blocks_text_hatch_groups_and_proxy() {
    let bytes = build_rich_drawing(DwgRelease::R2018, b"AC1032", true);
    let doc = parse_dwg_bytes(&bytes).expect("R2018 DWG should parse");

    assert_eq!(doc.acad_version, "AC1032");
    assert!(doc.layers.iter().any(|l| l.name == "建筑-墙体"));
    assert!(doc.blocks.contains_key("CHAIR"));
    assert_eq!(doc.blocks["CHAIR"].entities.len(), 1);
    assert_eq!(doc.groups.len(), 1);
    assert_eq!(doc.groups[0].name, "核心墙组");
    assert_eq!(doc.groups[0].entity_indices.len(), 2);

    // 6 model-space entities: LINE, CIRCLE, LWPOLYLINE, MTEXT, HATCH, INSERT
    // (paper-space LINE skipped, proxy object skipped with warning).
    assert_eq!(doc.entities.len(), 6, "entities: {:?}", doc.entities);
    assert!(doc.entities.iter().any(|e| matches!(e, CadEntity::Line { .. })));
    assert!(doc.entities.iter().any(|e| matches!(e, CadEntity::Circle { .. })));
    assert!(doc.entities.iter().any(|e| matches!(e, CadEntity::Polyline { closed: true, points, .. } if points.len() > 4)));
    assert!(doc.entities.iter().any(|e| matches!(e, CadEntity::Text { text, .. } if text.contains("客厅"))));
    assert!(doc.entities.iter().any(|e| matches!(e, CadEntity::Hatch { solid: true, loops, .. } if loops.len() == 2)));
    assert!(doc.entities.iter().any(|e| matches!(e, CadEntity::Insert { block_name, .. } if block_name == "CHAIR")));
    assert!(doc.warnings.iter().any(|w| w.contains("unsupported/proxy")));
}

#[test]
fn parses_r2000_r2004_r2010_r2013_dwg_files() {
    for (release, sig, comp) in [
        (DwgRelease::R2000, *b"AC1015", false),
        (DwgRelease::R2004, *b"AC1018", false),
        (DwgRelease::R2010, *b"AC1024", true),
        (DwgRelease::R2013, *b"AC1027", true),
    ] {
        let bytes = build_rich_drawing(release, &sig, comp);
        let doc = parse_dwg_bytes(&bytes).unwrap_or_else(|e| {
            panic!("failed for {}: {e}", std::str::from_utf8(&sig).unwrap())
        });
        assert_eq!(doc.acad_version, std::str::from_utf8(&sig).unwrap());
        assert_eq!(doc.entities.len(), 6, "entities for {release:?}");
        assert!(doc.blocks.contains_key("CHAIR"));
        assert_eq!(doc.groups.len(), 1);
    }
}

#[test]
fn encrypted_dwg_returns_clear_error() {
    let mut bytes = vec![0u8; 0x100];
    bytes[..6].copy_from_slice(b"AC1032");
    bytes[0x18..0x1c].copy_from_slice(&1u32.to_le_bytes());
    let err = parse_dwg_bytes(&bytes).unwrap_err().to_string();
    assert!(err.contains("encrypted"), "unexpected error: {err}");
}

#[test]
fn truncated_dwg_returns_err() {
    assert!(parse_dwg_bytes(b"AC1027").is_err());
    assert!(parse_dwg_bytes(b"").is_err());
}

#[test]
fn parses_r2018_dynamic_classes_and_c3_layer_color() {
    use super::sections::parse_classes;

    const CLASSES_SENTINEL: [u8; 16] = [
        0x8d, 0xa1, 0xc4, 0xb8, 0xc4, 0xa9, 0xf8, 0xc5, 0xc0, 0xdc, 0xf4, 0x5f, 0xe7, 0xcf, 0xb6, 0x8a,
    ];
    let mut d = BitWriter::default();
    let mut s = BitWriter::default();
    d.bs(501); // max_class_num
    d.rc(0);
    d.rc(0);
    d.b(false);
    // Class 500 -> LWPOLYLINE
    d.bs(500);
    d.bs(0);
    s.tu("AcDb");
    s.tu("AcDbPolyline");
    s.tu("LWPOLYLINE");
    d.b(false);
    d.bs(0x1f2);
    d.bl(1);
    d.bs(23);
    d.bs(0);
    d.bl(0);
    d.bl(0);
    // Class 501 -> HATCH
    d.bs(501);
    d.bs(0);
    s.tu("AcDb");
    s.tu("AcDbHatch");
    s.tu("HATCH");
    d.b(false);
    d.bs(0x1f2);
    d.bl(1);
    d.bs(23);
    d.bs(0);
    d.bl(0);
    d.bl(0);

    let s_len = (s.bit_pos as u16).to_le_bytes();
    d.append_bits(&s);
    d.rc(s_len[0]);
    d.rc(s_len[1]);
    d.b(true);
    let body = d.finish_bytes();

    let mut sec = Vec::new();
    sec.extend_from_slice(&CLASSES_SENTINEL);
    sec.extend_from_slice(&(body.len() as u32).to_le_bytes());
    sec.extend_from_slice(&body);

    let map = parse_classes(DwgRelease::R2018, 0, &sec, None);
    assert_eq!(map.get(&500).map(|c| c.dxf_name.as_str()), Some("LWPOLYLINE"));
    assert_eq!(map.get(&501).map(|c| c.dxf_name.as_str()), Some("HATCH"));
    assert!(map[&500].is_entity);
    assert!(map[&501].is_entity);

    // Verify 0xc3000007 ACI decoding and flags=0x3f0 staying visible (lineweight bits are NOT off!).
    let mut ld = BitWriter::default();
    let mut ls = BitWriter::default();
    write_common_object(&mut ld, DwgRelease::R2018, 10);
    ld.bs(0); // xref_index
    ls.tu("A-WALL");
    ld.bs(0x3f0); // default lineweight 31 (includes bit 0x0200)
    ld.bs(0); // color_index = 0
    ld.bl(0xc300_0007); // ACI 7 encoded in rgb
    ld.rc(0);
    let mut obj = Vec::new();
    let rec = pack_record(DwgRelease::R2018, 51, &ld, Some(&ls), &BitWriter::default());
    obj.extend_from_slice(&rec);
    let handles = build_handles_section(&[(10, 0)]);
    let file = pack_dwg_file(DwgRelease::R2018, b"AC1032", obj, handles, true);
    let doc = parse_dwg_bytes(&file).expect("R2018 C3 layer should parse");
    let wall = doc.layers.iter().find(|l| l.name == "A-WALL").expect("layer A-WALL");
    assert_eq!(wall.aci_color, 7);
    assert!(wall.visible, "layer with flags=0x3f0 must remain visible");
}

#[test]
fn decodes_r2010_extra_rl_classes_and_special_text_codes() {
    use super::bits::decode_dxf_unicode_escapes;
    use super::sections::parse_classes;

    const CLASSES_SENTINEL: [u8; 16] = [
        0x8d, 0xa1, 0xc4, 0xb8, 0xc4, 0xa9, 0xf8, 0xc5, 0xc0, 0xdc, 0xf4, 0x5f, 0xe7, 0xcf, 0xb6, 0x8a,
    ];
    let mut d = BitWriter::default();
    let mut s = BitWriter::default();
    d.rl(0); // placeholder bitsize
    d.bs(500);
    d.rc(0);
    d.rc(0);
    d.b(true);
    d.bs(500);
    d.bs(0);
    s.tu("AcDb");
    s.tu("AcDbHatch");
    s.tu("HATCH");
    d.b(false);
    d.bs(0x1f2);
    d.bl(1);
    d.bs(23);
    d.bs(6);
    d.bl(0);
    d.bl(0);
    let bitsize = d.bit_pos + s.bit_pos + 17;
    let s_len = (s.bit_pos as u16).to_le_bytes();
    d.append_bits(&s);
    d.rc(s_len[0]);
    d.rc(s_len[1]);
    d.b(true);
    let mut body = d.finish_bytes();
    body[0..4].copy_from_slice(&(bitsize as u32).to_le_bytes());

    let mut sec = Vec::new();
    sec.extend_from_slice(&CLASSES_SENTINEL);
    sec.extend_from_slice(&(body.len() as u32).to_le_bytes());
    sec.extend_from_slice(&0u32.to_le_bytes()); // R2010 maint_ver > 3 extra RL
    sec.extend_from_slice(&body);

    let map = parse_classes(DwgRelease::R2010, 6, &sec, None);
    assert_eq!(map.get(&500).map(|c| c.dxf_name.as_str()), Some("HATCH"));
    assert!(map[&500].is_entity);

    assert_eq!(decode_dxf_unicode_escapes("(%%P0.000)"), "(±0.000)");
    assert_eq!(decode_dxf_unicode_escapes("%%C120 %%D90"), "Ø120 °90");
}

#[test]
fn disambiguates_duplicate_dimension_blocks_and_counts_block_leaf_layers() {
    let mut objects = Vec::new();
    let mut map = Vec::new();
    let mut push_obj = |handle: u64, rec: Vec<u8>| {
        map.push((handle, objects.len()));
        objects.extend_from_slice(&rec);
    };

    let release = DwgRelease::R2010;
    // Layer "DIMS" (handle 10)
    {
        let mut d = BitWriter::default();
        let mut s = BitWriter::default();
        write_common_object(&mut d, release, 10);
        d.bs(0);
        s.tu("DIMS");
        d.bs(0x3f0);
        d.bs(0);
        d.bl(0xc300_0003);
        d.rc(0);
        push_obj(10, pack_record(release, 51, &d, Some(&s), &BitWriter::default()));
    }
    // Two distinct "*D" BLOCK_HEADERs (handles 20, 21)
    for bh_h in [20u64, 21u64] {
        let mut d = BitWriter::default();
        let mut s = BitWriter::default();
        let mut h = BitWriter::default();
        write_common_object(&mut d, release, bh_h);
        d.bs(0);
        s.tu("*D");
        s.tu("");
        for _ in 0..5 {
            d.b(false);
        }
        d.bl(0);
        d.bd3([0.0, 0.0, 0.0]);
        h.handle(4, 1);
        h.handle(5, 0);
        push_obj(bh_h, pack_record(release, 49, &d, Some(&s), &h));
    }
    // Empty metadata BLOCK_HEADER "AVE_RENDER" (handle 22)
    {
        let mut d = BitWriter::default();
        let mut s = BitWriter::default();
        let mut h = BitWriter::default();
        write_common_object(&mut d, release, 22);
        d.bs(0);
        s.tu("AVE_RENDER");
        s.tu("");
        for _ in 0..5 {
            d.b(false);
        }
        d.bl(0);
        d.bd3([0.0, 0.0, 0.0]);
        h.handle(4, 1);
        h.handle(5, 0);
        push_obj(22, pack_record(release, 49, &d, Some(&s), &h));
    }
    // LINE in each "*D" block (handles 100, 101)
    for (lh, owner, x0) in [(100u64, 20u64, 1000.0), (101u64, 21u64, 2000.0)] {
        let mut d = BitWriter::default();
        let mut h = BitWriter::default();
        write_common_entity(&mut d, &mut h, release, lh, 0, Some(owner), 10, 256);
        d.b(true);
        d.rd(x0);
        d.dd(x0 + 500.0, x0);
        d.rd(0.0);
        d.dd(0.0, 0.0);
        push_obj(lh, pack_record(release, 19, &d, None, &h));
    }
    // The first dimension's graphical label is a real decoded DWG TEXT,
    // deliberately unlike the 500 raw-unit line length. No measurement inferred.
    {
        let mut d = BitWriter::default();
        let mut s = BitWriter::default();
        let mut h = BitWriter::default();
        write_common_entity(&mut d, &mut h, release, 102, 0, Some(20), 10, 256);
        d.rc(0xff);
        d.rd(1250.);
        d.rd(0.);
        d.b(true);
        d.b(true);
        d.rd(2.5);
        s.tu("2500");
        push_obj(102, pack_record(release, 1, &d, Some(&s), &h));
    }
    // Two DIMENSION_ALIGNED entities (handles 200, 201) referencing *D blocks 20 and 21
    for (dh, bh) in [(200u64, 20u64), (201u64, 21u64)] {
        let mut d = BitWriter::default();
        let mut h = BitWriter::default();
        write_common_entity(&mut d, &mut h, release, dh, 2, None, 10, 256);
        h.handle(5, 999); // dimstyle handle 0
        h.handle(5, bh); // anon *D block handle 1
        push_obj(dh, pack_record(release, 22, &d, None, &h));
    }
    // Empty INSERT referencing AVE_RENDER at [0, 0, 0] — must be dropped so bounds stay [1000..2500]
    {
        let mut d = BitWriter::default();
        let mut h = BitWriter::default();
        write_common_entity(&mut d, &mut h, release, 202, 2, None, 10, 256);
        d.bd3([0.0, 0.0, 0.0]);
        d.bb(3);
        d.bd(0.0);
        d.bd3([0.0, 0.0, 1.0]);
        d.b(false);
        h.handle(5, 22);
        push_obj(202, pack_record(release, 7, &d, None, &h));
    }

    let handles = build_handles_section(&map);
    let file = pack_dwg_file(release, b"AC1024", objects, handles, true);
    let doc = parse_dwg_bytes(&file).expect("dimension & empty insert test should parse");
    assert_eq!(doc.blocks.len(), 2, "two distinct *D blocks expected");
    assert_eq!(doc.entities.len(), 2, "empty AVE_RENDER insert should be dropped");
    assert!((doc.bounds.min[0] - 1000.0).abs() < 1e-6, "min.x={}", doc.bounds.min[0]);
    assert!((doc.bounds.max[0] - 2500.0).abs() < 1e-6, "max.x={}", doc.bounds.max[0]);
    let dims = doc.layers.iter().find(|l| l.name == "DIMS").expect("layer DIMS");
    assert_eq!(dims.entity_count, 3, "leaf entities inside *D blocks should be counted");
    let page = super::query_dwg_source_evidence(
        &file, Some([999., -1., 1501., 1.]), None, Some(200), super::DwgEvidenceKind::Dimension, 0, 64
    ).unwrap();
    assert!(!page.native_dimension_measurements_decoded);
    assert_eq!(page.indexed_builtin_dimension_records, 2);
    assert_eq!(page.decoded_builtin_dimension_graph_links, 2);
    assert_eq!(page.eligible_region_rows, 2);
    let rows = &page.rows;
    assert_eq!(rows[0].source_handle_path_hex, ["c8","64"]);
    assert_eq!(rows[0].insert_factors[0].block_handle_hex, "14");
    let dimension = rows[0].insert_factors[0].dimension.as_ref().unwrap();
    assert_eq!(dimension.subtype, "aligned");
    assert_eq!(dimension.dimension_style_handle_hex, "3e7");
    assert_eq!(rows[0].source_local_curve, Some(super::DwgSourceCurve::Line { start: [1000.,0.,0.], end: [1500.,0.,0.] }));
    assert_eq!(rows[0].bounds_xy, [1000.,0.,1500.,0.]);
    assert_eq!(rows[1].source_handle_path_hex, ["c8","66"]);
    let annotation = rows[1].decoded_annotation.as_ref().unwrap();
    assert_eq!(annotation.decoded_display_text, "2500");
    assert_eq!(annotation.source_world_anchor, [1250.,0.,0.]);
    let second = super::query_dwg_source_evidence(&file, None, None, Some(201), super::DwgEvidenceKind::Dimension, 0, 64).unwrap();
    assert_eq!(second.rows[0].source_handle_path_hex, ["c9","65"]);
    assert_eq!(second.rows[0].insert_factors[0].block_handle_hex, "15");
}

#[test]
fn large_radius_arc_uses_actual_endpoints_and_nested_attrib_stays_in_block() {
    let mut objects = Vec::new();
    let mut map = Vec::new();
    let mut push_obj = |handle: u64, rec: Vec<u8>| {
        map.push((handle, objects.len()));
        objects.extend_from_slice(&rec);
    };

    let release = DwgRelease::R2010;
    // Layer "0" (handle 10)
    {
        let mut d = BitWriter::default();
        let mut s = BitWriter::default();
        write_common_object(&mut d, release, 10);
        d.bs(0);
        s.tu("0");
        d.bs(0x3f0);
        d.bs(0);
        d.bl(0xc300_0007);
        d.rc(0);
        push_obj(10, pack_record(release, 51, &d, Some(&s), &BitWriter::default()));
    }
    // Parent BLOCK_HEADER "PANEL" (handle 20)
    {
        let mut d = BitWriter::default();
        let mut s = BitWriter::default();
        let mut h = BitWriter::default();
        write_common_object(&mut d, release, 20);
        d.bs(0);
        s.tu("PANEL");
        s.tu("");
        for _ in 0..5 {
            d.b(false);
        }
        d.bl(0);
        d.bd3([0.0, 0.0, 0.0]);
        h.handle(4, 1);
        h.handle(5, 0);
        push_obj(20, pack_record(release, 49, &d, Some(&s), &h));
    }
    // Nested INSERT inside PANEL (handle 100, entmode=0, owner=20)
    {
        let mut d = BitWriter::default();
        let mut h = BitWriter::default();
        write_common_entity(&mut d, &mut h, release, 100, 0, Some(20), 10, 256);
        d.bd3([10.0, 20.0, 0.0]);
        d.bb(3);
        d.bd(0.0);
        d.bd3([0.0, 0.0, 1.0]);
        d.b(true); // has attribs
        d.bl(1); // owned_obj_count
        h.handle(5, 999);
        push_obj(100, pack_record(release, 7, &d, None, &h));
    }
    // ATTRIB owned by the nested INSERT (handle 101, entmode=0, owner=100)
    {
        let mut d = BitWriter::default();
        let mut s = BitWriter::default();
        let mut h = BitWriter::default();
        write_common_entity(&mut d, &mut h, release, 101, 0, Some(100), 10, 256);
        d.rc(0xfe); // flags: elevation/align/oblique/rot/width/gen/halign/valign omitted
        d.rd(16.0);
        d.rd(9.0);
        d.b(true); // extrusion +Z
        d.b(true); // thickness 0
        d.rd(2.5); // height
        s.tu("30000");
        push_obj(101, pack_record(release, 2, &d, Some(&s), &h));
    }
    // Nearly-straight ARC with 100 km radius near [52_000_000, 15_600_000] (handle 200)
    {
        let r = 100_000_000.0;
        let cx = 52_000_000.0;
        let cy = 15_600_000.0 - r;
        let a0 = std::f64::consts::FRAC_PI_2 - 0.000005;
        let a1 = std::f64::consts::FRAC_PI_2 + 0.000005;
        let mut d = BitWriter::default();
        let mut h = BitWriter::default();
        write_common_entity(&mut d, &mut h, release, 200, 2, None, 10, 256);
        d.bd3([cx, cy, 0.0]);
        d.bd(r);
        d.b(true); // thickness 0
        d.b(true); // extrusion +Z
        d.bd(a0);
        d.bd(a1);
        push_obj(200, pack_record(release, 17, &d, None, &h));
    }

    let handles = build_handles_section(&map);
    let file = pack_dwg_file(release, b"AC1024", objects, handles, true);
    let doc = parse_dwg_bytes(&file).expect("arc & nested attrib test should parse");

    // ATTRIB must stay inside PANEL, NOT leak to top-level entities.
    assert_eq!(doc.entities.len(), 1, "only the top-level ARC should exist: {:?}", doc.entities);
    assert!(doc.blocks.contains_key("PANEL"));
    assert_eq!(doc.blocks["PANEL"].entities.len(), 2, "PANEL holds nested INSERT + ATTRIB");
    assert!(doc.blocks["PANEL"].entities.iter().any(|e| matches!(e, CadEntity::Text { text, .. } if text == "30000")));

    // Bounds must be tight around the arc endpoints (~1000 wide, NOT 200,000,000 wide).
    let span_x = doc.bounds.max[0] - doc.bounds.min[0];
    let span_y = doc.bounds.max[1] - doc.bounds.min[1];
    assert!(span_x < 2_000.0, "expected tight arc X span, got {span_x}");
    assert!(span_y < 100.0, "expected tight arc Y span, got {span_y}");
    assert!(doc.bounds.min[0] > 51_998_000.0 && doc.bounds.max[0] < 52_002_000.0);
}

#[test]
fn decodes_tianzheng_text_mtext_elevation_coord_and_ignores_non_entity_classes() {
    use std::collections::HashMap;

    use super::objects::decode_all_objects;
    use super::sections::DwgClassInfo;

    let release = DwgRelease::R2010;
    let mut objects = Vec::new();
    let mut map = Vec::new();
    let mut push_obj = |handle: u64, rec: Vec<u8>| {
        map.push((handle, objects.len()));
        objects.extend_from_slice(&rec);
    };

    let write_tdb_base = |d: &mut BitWriter,
                          s: &mut BitWriter,
                          scale: f64,
                          angle_rad: f64,
                          prop_count: u16,
                          sub_ver: u8| {
        d.rc(5); // td_ver
        d.bd(scale);
        d.bd(angle_rad);
        d.rc(0); // flags
        d.bs(prop_count);
        for i in 0..prop_count {
            s.tu(&format!("P{i}"));
            d.bs(0); // bool prop
            d.b(false);
        }
        d.rc(sub_ver);
    };

    let mut classes = HashMap::new();
    for (num, name, is_entity) in [
        (500u16, "TCH_TEXT", true),
        (501, "TCH_MTEXT", true),
        (502, "TCH_ELEVATION", true),
        (503, "TCH_COORD", true),
        (504, "SCALE", false),
        (505, "TCH_DIMENSION2", true),
    ] {
        classes.insert(
            num,
            DwgClassInfo {
                dxf_name: name.to_string(),
                is_entity,
            },
        );
    }

    // Layer "ANNO" (handle 10)
    {
        let mut d = BitWriter::default();
        let mut s = BitWriter::default();
        write_common_object(&mut d, release, 10);
        d.bs(0);
        s.tu("ANNO");
        d.bs(0x3f0);
        d.bs(0);
        d.bl(0xc300_0007);
        d.rc(0);
        push_obj(10, pack_record(release, 51, &d, Some(&s), &BitWriter::default()));
    }

    // TCH_TEXT (type 500, handle 100)
    {
        let mut d = BitWriter::default();
        let mut s = BitWriter::default();
        let mut h = BitWriter::default();
        write_common_entity(&mut d, &mut h, release, 100, 2, None, 10, 256);
        write_tdb_base(&mut d, &mut s, 500.0, 0.0, 0, 2);
        d.bd3([100.0, 200.0, 0.0]);
        d.bd(3.5);
        d.bd(0.0);
        s.tu("A0   1:500");
        push_obj(100, pack_record(release, 500, &d, Some(&s), &h));
    }

    // TCH_MTEXT (type 501, handle 101)
    {
        let mut d = BitWriter::default();
        let mut s = BitWriter::default();
        let mut h = BitWriter::default();
        write_common_entity(&mut d, &mut h, release, 101, 2, None, 10, 256);
        write_tdb_base(&mut d, &mut s, 500.0, 0.0, 0, 2);
        d.bd3([300.0, 400.0, 0.0]);
        d.bd(3.0);
        s.tu("(%%P0.000)");
        push_obj(101, pack_record(release, 501, &d, Some(&s), &h));
    }

    // TCH_ELEVATION (type 502, handle 102)
    {
        let mut d = BitWriter::default();
        let mut s = BitWriter::default();
        let mut h = BitWriter::default();
        write_common_entity(&mut d, &mut h, release, 102, 2, None, 10, 256);
        write_tdb_base(&mut d, &mut s, 500.0, 0.0, 1, 3);
        d.bd(3.5); // paper_h
        d.bs(0);
        d.bs(0);
        d.rc(0);
        d.bs(0);
        for _ in 0..6 {
            d.b(false);
        }
        d.rd(500.0);
        d.rd(600.0);
        s.tu("22.21");
        s.tu("m");
        push_obj(102, pack_record(release, 502, &d, Some(&s), &h));
    }

    // TCH_ELEVATION (type 502, handle 108)
    {
        let mut d = BitWriter::default();
        let mut s = BitWriter::default();
        let mut h = BitWriter::default();
        write_common_entity(&mut d, &mut h, release, 108, 2, None, 10, 256);
        write_tdb_base(&mut d, &mut s, 500.0, 0.0, 1, 3);
        d.bd(3.5); // paper_h
        d.bs(0);
        d.bs(0);
        d.rc(0);
        d.bs(0);
        for _ in 0..6 {
            d.b(false);
        }
        d.rd(1e100);
        d.rd(600.0);
        s.tu("99.99");
        s.tu("m");
        push_obj(108, pack_record(release, 502, &d, Some(&s), &h));
    }

    // TCH_COORD (type 503, handle 103)
    {
        let mut d = BitWriter::default();
        let mut s = BitWriter::default();
        let mut h = BitWriter::default();
        write_common_entity(&mut d, &mut h, release, 103, 2, None, 10, 256);
        write_tdb_base(&mut d, &mut s, 500.0, 0.0, 0, 3);
        d.bd(3.5); // paper_h
        d.bs(0);
        d.bs(0);
        d.rc(0);
        d.bits(0, 16);
        d.rd(1000.0);
        d.rd(2000.0);
        d.rd(52_201.78);
        d.rd(15_893.84);
        d.rd(1500.0);
        d.rd(2500.0);
        push_obj(103, pack_record(release, 503, &d, Some(&s), &h));
    }

    // SCALE (type 504, is_entity=false) — must be silently ignored.
    {
        let mut d = BitWriter::default();
        write_common_object(&mut d, release, 104);
        push_obj(104, pack_record(release, 504, &d, None, &BitWriter::default()));
    }

    // TCH_DIMENSION2 (type 505, is_entity=true) — must be counted in skipped warning.
    {
        let mut d = BitWriter::default();
        let mut h = BitWriter::default();
        write_common_entity(&mut d, &mut h, release, 105, 2, None, 10, 256);
        push_obj(105, pack_record(release, 505, &d, None, &h));
    }

    // Built-in non-graphical APPID (type 67) — must be silently ignored.
    {
        let mut d = BitWriter::default();
        write_common_object(&mut d, release, 106);
        push_obj(106, pack_record(release, 67, &d, None, &BitWriter::default()));
    }


    // A standard LINE supplies model-space geometric extent in the same
    // synthetic DWG; it is unrelated to the textual elevation measurement.
    {
        let mut d = BitWriter::default();
        let mut h = BitWriter::default();
        write_common_entity(&mut d, &mut h, release, 107, 2, None, 10, 256);
        d.b(true);
        d.rd(0.);
        d.dd(1000., 0.);
        d.rd(0.);
        d.dd(1000., 0.);
        push_obj(107, pack_record(release, 19, &d, None, &h));
    }
    let mut data = BitWriter::default();
    let mut strings = BitWriter::default();
    data.rl(0);
    data.bs(505);
    data.rc(0);
    data.rc(0);
    data.b(true);
    for code in 500u16..=505 {
        let class = &classes[&code];
        data.bs(code);
        data.bs(0);
        strings.tu("GenericSynthetic");
        strings.tu("GenericSyntheticEntity");
        strings.tu(&class.dxf_name);
        data.b(false);
        data.bs(if class.is_entity { 0x1f2 } else { 0x1f3 });
        data.bl(1);
        data.bs(23);
        data.bs(0);
        data.bl(0);
        data.bl(0);
    }
    let bit_size = data.bit_pos + strings.bit_pos + 17;
    let length = (strings.bit_pos as u16).to_le_bytes();
    data.append_bits(&strings);
    data.rc(length[0]); data.rc(length[1]); data.b(true);
    let mut body = data.finish_bytes();
    body[0..4].copy_from_slice(&(bit_size as u32).to_le_bytes());
    let mut section = vec![0x8d,0xa1,0xc4,0xb8,0xc4,0xa9,0xf8,0xc5,0xc0,0xdc,0xf4,0x5f,0xe7,0xcf,0xb6,0x8a];
    section.extend_from_slice(&(body.len() as u32).to_le_bytes());
    section.extend_from_slice(&body);
    let file = pack_dwg_file_with_classes(release,b"AC1024",objects.clone(),build_handles_section(&map),true,Some(section));
    let page = super::query_dwg_source_evidence(&file,None,None,None,super::DwgEvidenceKind::Elevations,0,16).unwrap();
    assert_eq!(page.eligible_region_rows,1);
    assert_eq!(page.unlocated_elevation_label_count, 1);
    assert!(page.unlocated_elevation_page.is_none());
    let view = super::DwgSourceView::parse(&file, None).unwrap();
    assert_eq!(view.inspection().rows, super::inspect_dwg_references(&file, None).unwrap().rows);
    assert_eq!(view.document().entities.len(), view.inspection().rows.len());
    // Query only the actual decoded annotation, case-insensitively and before pagination.
    let matched = view.query_source_evidence_with_text(
        Some([0., 0., 1000., 1000.]), Some("ANNO"), None,
        super::DwgEvidenceKind::Annotations, 0, 1, Some("a0"),
    ).unwrap();
    assert_eq!(matched.annotation_text_filter.as_deref(), Some("a0"));
    assert!(matched.eligible_annotation_rows_before_text_filter.unwrap() > 1);
    assert_eq!(matched.eligible_region_rows, 1);
    assert_eq!(matched.next_offset, None);
    assert_eq!(matched.rows[0].source_handle_path_hex, ["64"]);
    let text = matched.rows[0].decoded_annotation.as_ref().unwrap();
    assert_eq!(text.decoded_display_text, "A0   1:500");
    assert_eq!(text.source_world_anchor, [100., 200., 0.]);
    let legacy = view.query_source_evidence(
        None, None, None, super::DwgEvidenceKind::Annotations, 0, 16,
    ).unwrap();
    assert!(legacy.annotation_text_filter.is_none());
    assert!(legacy.eligible_annotation_rows_before_text_filter.is_none());

    let located_view = view.query_source_evidence(None,None,None,super::DwgEvidenceKind::Elevations,0,16).unwrap();
    let unlocated_view = view.query_source_evidence(None,None,None,super::DwgEvidenceKind::UnlocatedElevations,0,16).unwrap();
    assert_eq!(located_view.eligible_region_rows, page.eligible_region_rows);
    assert_eq!(located_view.rows[0].source_handle_path_hex, page.rows[0].source_handle_path_hex);
    assert_eq!(unlocated_view.unlocated_elevation_page.unwrap().rows[0].source_handle_hex, "6c");
    let unlocated_page = super::query_dwg_source_evidence(&file,None,None,None,super::DwgEvidenceKind::UnlocatedElevations,0,16).unwrap();
    assert_eq!(unlocated_page.eligible_region_rows,0);
    assert!(unlocated_page.rows.is_empty());
    let labels = unlocated_page.unlocated_elevation_page.unwrap();
    assert_eq!(labels.eligible_source_rows,1);
    assert_eq!(labels.returned,1);
    let label = &labels.rows[0];
    assert_eq!(label.source_handle_hex,"6c");
    assert_eq!(label.source_layer.as_deref(),Some("ANNO"));
    assert_eq!(label.elevation_source.label,"99.99");
    assert_eq!(label.elevation_source.suffix.as_deref(),Some("m"));
    assert!(label.source_world_anchor.is_none());
    assert!(super::query_dwg_source_evidence(&file,Some([0.,0.,1000.,1000.]),None,None,super::DwgEvidenceKind::UnlocatedElevations,0,16).is_err());
    assert_eq!(page.rows[0].source_handle_path_hex,["66"]);
    let source_annotation = page.rows[0].decoded_annotation.as_ref().unwrap();
    assert_eq!(source_annotation.source_world_anchor,[500.,600.,0.]);
    assert_eq!(source_annotation.elevation_source.as_ref().unwrap().label,"22.21");
    if let Some(path) = std::env::var_os("TOMO_DWG_ELEVATION_FIXTURE_OUT") {
        std::fs::OpenOptions::new().write(true).create_new(true).open(path).and_then(|mut f| std::io::Write::write_all(&mut f,&file)).unwrap();
    }
    let decoded = decode_all_objects(release, &classes, &map, &objects, true, None);
    let texts: Vec<&str> = decoded
        .entities
        .iter()
        .filter_map(|e| match e {
            CadEntity::Text { text, .. } => Some(text.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(texts.len(), 4, "expected 4 recovered TianZheng texts: {texts:?}");
    assert_eq!(decoded.evidence.object_types[&102], 502);
    let elevation = &decoded.evidence.elevations[&102];
    assert_eq!(elevation.label, "22.21");
    assert_eq!(elevation.suffix.as_deref(), Some("m"));
    let class = &decoded.evidence.dynamic_classes[&502];
    assert_eq!(class.dxf_class_name.as_deref(), Some("TCH_ELEVATION"));
    assert_eq!(class.indexed_source_records, 2);
    assert_eq!(class.decoded_graphical_source_handles, 1);
    assert!(class.decoder_dispatch_available);
    let unsupported = &decoded.evidence.dynamic_classes[&505];
    assert_eq!(unsupported.dxf_class_name.as_deref(), Some("TCH_DIMENSION2"));
    assert_eq!(unsupported.is_graphical_entity, Some(true));
    assert_eq!(unsupported.indexed_source_records, 1);
    assert_eq!(unsupported.decoded_graphical_source_handles, 0);
    assert!(!unsupported.decoder_dispatch_available);
    assert!(texts.contains(&"A0   1:500"), "texts={texts:?}");
    assert!(texts.contains(&"(±0.000)"), "texts={texts:?}");
    assert!(texts.contains(&"22.21"), "texts={texts:?}");
    assert!(texts.contains(&"X=52201.78 Y=15893.84"), "texts={texts:?}");
    assert!(decoded.entities.iter().any(|e| matches!(
        e,
        CadEntity::Line { start, end, .. }
            if (start[0] - 1000.0).abs() < 1e-6 && (end[0] - 1500.0).abs() < 1e-6
    )));
    assert_eq!(decoded.warnings.len(), 1, "warnings={:?}", decoded.warnings);
    assert!(
        decoded.warnings[0].contains("Skipped 2 unsupported/proxy DWG object(s)") && decoded.warnings[0].contains("TCH_DIMENSION2×1") && decoded.warnings[0].contains("TCH_ELEVATION×1"),
        "unexpected warning: {}",
        decoded.warnings[0]
    );
}

#[test]
fn actual_binary_dwg_reference_curves_and_native_circle_extrusion() {
    use super::{import_dwg_references, inspect_dwg_references, DwgSourceCurve};
    use crate::model::CadUnits;
    use tomo_geom::Vec3;
    use tomo_nurbs::brep::v2::{
        command::{EntityIdV2, KernelCommandV2, KernelEntityV2},
        session::{
            session_batch_types::{ExtrudeSourceOutputV2, ExtrudeSourceV2},
            KernelSessionV2,
        },
        Curve3D,
    };
    let bytes = build_rich_drawing(DwgRelease::R2018, b"AC1032", true);
    if let Some(path) = std::env::var_os("TOMO_DWG_SYNTHETIC_FIXTURE_OUT") { std::fs::OpenOptions::new().write(true).create_new(true).open(path).and_then(|mut f|std::io::Write::write_all(&mut f,&bytes)).unwrap(); }
    let report = inspect_dwg_references(&bytes, Some(CadUnits::Millimeters)).unwrap();
    assert_eq!(report.source_version, "AC1032");
    assert_eq!(report.resolved_units, Some(CadUnits::Millimeters));
    assert_eq!(report.rows.len(), 6);
    let line = report.rows.iter().find(|r| r.source_handle == 100).unwrap();
    let circle = report.rows.iter().find(|r| r.source_handle == 101).unwrap();
    assert_eq!(line.source_layer, "建筑-墙体");
    assert_eq!(
        line.curve,
        Some(DwgSourceCurve::Line {
            start: [0.0, 0.0, 0.0],
            end: [6000.0, 0.0, 0.0]
        })
    );
    assert_eq!(
        circle.curve,
        Some(DwgSourceCurve::Circle {
            center: [1000.0, 2000.0, 0.0],
            radius: 500.0
        })
    );
    assert!(report
        .rows
        .iter()
        .find(|r| r.source_handle == 102)
        .unwrap()
        .curve
        .is_none());
    assert!(report
        .parser_warnings
        .iter()
        .any(|w| w.contains("unsupported/proxy")));
    assert!(import_dwg_references(&bytes, Some(CadUnits::Millimeters), &[102]).is_err());
    let imported = import_dwg_references(&bytes, Some(CadUnits::Millimeters), &[100, 101]).unwrap();
    assert_eq!(imported.revision, 1);
    assert_eq!(imported.unselected_or_unsupported_source_count, 4);
    let mut native =
        KernelSessionV2::import_checkpoint_json("dwg-actual-cold", &imported.checkpoint).unwrap();
    let line_id = EntityIdV2("dwg-reference-64".into());
    let circle_id = EntityIdV2("dwg-reference-65".into());
    assert!(
        matches!(native.entity(&line_id),Some(KernelEntityV2::Curve{curve:Curve3D::Line{start,end},..}) if *start==Vec3::zero()&&*end==Vec3::new(6.0,0.0,0.0))
    );
    assert!(
        matches!(native.entity(&circle_id),Some(KernelEntityV2::Curve{curve:Curve3D::Circle{frame,radius},..}) if frame.origin==Vec3::new(1.0,2.0,0.0)&&*radius==0.5)
    );
    let new_id = EntityIdV2("dwg-extruded-circle".into());
    native
        .execute(KernelCommandV2::ExtrudeSourcesBatch {
            sources: vec![ExtrudeSourceOutputV2 {
                source: ExtrudeSourceV2::Curve {
                    id: circle_id.clone(),
                },
                entity_id: new_id.clone(),
                object_id: None,
            }],
            world_displacement: Vec3::new(0.0, 0.0, 1.0),
            layer: None,
        })
        .unwrap();
    let next = native.export_checkpoint_json().unwrap();
    let cold = KernelSessionV2::import_checkpoint_json("dwg-edit-cold", &next).unwrap();
    assert!(cold.entity(&new_id).and_then(|x| x.body()).is_some());
    assert_eq!(cold.entity(&line_id), native.entity(&line_id));
    assert_eq!(cold.entity(&circle_id), native.entity(&circle_id));
    assert_eq!(cold.revision(), 2);
    assert_eq!(cold.export_checkpoint_json().unwrap(), next);
}

#[test]
fn decodes_extended_r2010_class_string_stream() {
    const CLASSES_SENTINEL: [u8; 16] = [
        0x8d, 0xa1, 0xc4, 0xb8, 0xc4, 0xa9, 0xf8, 0xc5, 0xc0, 0xdc, 0xf4, 0x5f, 0xe7, 0xcf, 0xb6, 0x8a,
    ];
    let mut data = BitWriter::default();
    let mut strings = BitWriter::default();
    data.rl(0);
    data.bs(572);
    data.rc(0);
    data.rc(0);
    data.b(true);
    for n in 500u16..=572 {
        data.bs(n);
        data.bs(0);
        strings.tu("GenericApplication");
        strings.tu(&format!("GenericDrawingEntity{n}"));
        strings.tu(&format!("GENERICCLASS{n}"));
        data.b(false);
        data.bs(0x1f2);
        data.bl(1);
        data.bs(23);
        data.bs(6);
        data.bl(0);
        data.bl(0);
    }
    let length = strings.bit_pos;
    assert!(length >= 32768);
    let bitsize = data.bit_pos + length + 33;
    data.append_bits(&strings);
    let high = ((length >> 15) as u16).to_le_bytes();
    let low = (((length & 0x7fff) as u16) | 0x8000).to_le_bytes();
    for byte in high.into_iter().chain(low) {
        data.rc(byte);
    }
    data.b(true);
    let mut body = data.finish_bytes();
    body[0..4].copy_from_slice(&(bitsize as u32).to_le_bytes());
    let mut framed = CLASSES_SENTINEL.to_vec();
    framed.extend_from_slice(&(body.len() as u32).to_le_bytes());
    framed.extend_from_slice(&0u32.to_le_bytes());
    framed.extend_from_slice(&body);
    let classes = super::sections::parse_classes(DwgRelease::R2010, 6, &framed, None);
    assert_eq!(classes.len(), 73);
    for n in 500u16..=572 {
        assert_eq!(classes[&n].dxf_name, format!("GENERICCLASS{n}"));
        assert!(classes[&n].is_entity);
    }
}

#[test]
fn actual_dwg_layer_copy_above_old_limit() {
    use crate::model::CadUnits;
    use tomo_nurbs::brep::v2::{command::KernelCommandV2, session::KernelSessionV2};
    let bytes = build_rich_drawing_with_lines(DwgRelease::R2018, b"AC1032", true, 300);
    let view = super::DwgSourceView::parse(&bytes, Some(CadUnits::Millimeters)).unwrap();
    let layer = view.inspection().rows.iter().find(|r| r.source_handle == 100).unwrap().source_layer.clone();
    let selected = view.inspection().rows.iter().filter(|r| r.source_layer == layer && r.curve.is_some()).map(|r| r.source_handle).collect::<Vec<_>>();
    assert_eq!(selected.len(), 302);
    let copy = view.import_selected_references(&selected).unwrap();
    assert_eq!(copy.bindings.len(), 302);
    let mut cold = KernelSessionV2::import_checkpoint_json("layer-copy-cold", &copy.checkpoint).unwrap();
    assert_eq!(cold.entities().count(), 302);
    cold.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(cold.entities().count(), 0);
    cold.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(cold.entities().count(), 302);
    if let Some(path) = std::env::var_os("TOMO_DWG_LAYER_COPY_FIXTURE_OUT") {
        std::fs::OpenOptions::new().write(true).create_new(true).open(path)
            .and_then(|mut f|std::io::Write::write_all(&mut f, &bytes)).unwrap();
    }
}

#[test]
fn declared_legacy_chinese_codepage_preserves_text_and_unknown_bytes() {
    use super::bits::decode_dwg_ansi_bytes;
    // Generic label "floor plan", encoded CP936, followed by CAD degree notation.
    let raw = b"\xC6\xBD\xC3\xE6\xCD\xBC %%D";
    assert_eq!(decode_dwg_ansi_bytes(raw, Some(39)), "\u{5e73}\u{9762}\u{56fe} \u{b0}");
    assert_eq!(decode_dwg_ansi_bytes(raw, Some(31)), "\u{5e73}\u{9762}\u{56fe} \u{b0}");
    assert_eq!(decode_dwg_ansi_bytes(b"\x81", Some(39)), r"\X+81");
    assert_eq!(decode_dwg_ansi_bytes(b"\xB4\xF3", Some(255)), r"\X+B4\X+F3");
    assert_eq!(decode_dwg_ansi_bytes(b"ASCII", Some(255)), "ASCII");
    assert_eq!(super::objects::dwg_display_text(r"\X+B4\X+F3"), r"\X+B4\X+F3");
    assert_eq!(super::objects::dwg_display_text(r"A\PB"), "A B");
}


#[test]
fn dwg_large_raw_unprotected_drawing_retains_last_indexed_polyline() {
    let release = DwgRelease::R2000;
    let pressure = std::env::var_os("TOMO_DWG_LARGE_RAW_FIXTURE_OUT");
    let count = if pressure.is_some() { 12_500 } else { 1024 };
    let controls = 512usize;
    let mut objects = Vec::with_capacity(count * controls * 17);
    let mut map = Vec::with_capacity(count);
    for i in 0..count {
        let handle = (10 + i) as u64;
        map.push((handle, objects.len() + 0x100));
        let mut data = BitWriter::default();
        let mut handles = BitWriter::default();
        write_common_entity(&mut data, &mut handles, release, handle, 2, None, 1, 256);
        data.bs(0); // Open tangent polyline; no width, extrusion or bulge.
        data.bl(controls as u32);
        let mut prior = [0., 0.];
        for n in 0..controls {
            let point = [n as f64 * 125., i as f64 * 2500. + (n % 17) as f64 * 3.];
            if n == 0 {
                data.rd(point[0]);
                data.rd(point[1]);
            } else {
                data.dd(point[0], prior[0]);
                data.dd(point[1], prior[1]);
            }
            prior = point;
        }
        objects.extend_from_slice(&pack_record(release, 77, &data, None, &handles));
    }
    // DWG Handle pages reset both accumulators. One oversized page would
    // be a truncated test fixture, not a valid multi-page source.
    let handle_section = build_handles_section(&map);
    let raw = pack_dwg_file(release, b"AC1015", objects, handle_section, false);
    if let Some(path) = pressure {
        assert!(raw.len() >= 96 * 1024 * 1024);
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
            .and_then(|mut file| std::io::Write::write_all(&mut file, &raw))
            .unwrap();
    }
    let started = std::time::Instant::now();
    let doc = parse_dwg_bytes(&raw).unwrap();
    assert_eq!(doc.entities.len(), count);
    assert!(doc.warnings.iter().all(|w| !w.contains("safety cap") && !w.contains("Truncated")));
    let CadEntity::Polyline { points, closed, .. } = doc.entities.last().unwrap() else {
        panic!("last DWG handle did not retain its original polyline");
    };
    assert!(!closed);
    assert_eq!(points.len(), controls);
    assert_eq!(points[0], [0., (count - 1) as f64 * 2500., 0.]);
    assert_eq!(points[controls - 1], [(controls - 1) as f64 * 125., (count - 1) as f64 * 2500. + ((controls - 1) % 17) as f64 * 3., 0.]);
    eprintln!(
        "unprotected whole file: {} bytes, {count} polylines, {} authored vertices, {:.3}s read",
        raw.len(), count * controls, started.elapsed().as_secs_f64()
    );
}

#[test]
fn dwg_local_copy_five_thousand_source_curves_is_one_native_edit() {
    use crate::model::CadUnits;
    use tomo_nurbs::brep::v2::{command::{EntityIdV2, KernelCommandV2}, session::KernelSessionV2};

    let source = build_rich_drawing_with_lines(DwgRelease::R2018, b"AC1032", false, 5000);
    let selected = (1000..6000_u64).collect::<Vec<_>>();
    let copied = super::import_dwg_local_file_references(&source, Some(CadUnits::Millimeters), &selected).unwrap();
    assert_eq!(copied.bindings.len(), 5000);
    assert_eq!(copied.revision, 1);
    let hint = copied.bindings.last().unwrap();
    assert_eq!(hint.source_handle, 5999);
    let mut cold = KernelSessionV2::import_checkpoint_json("dwg-local-batch-cold", &copied.checkpoint).unwrap();
    assert_eq!(cold.entities().count(), 5000);
    assert_eq!(cold.history_depths(), (1, 0));
    cold.execute(KernelCommandV2::Undo {}).unwrap();
    assert_eq!(cold.entities().count(), 0);
    cold.execute(KernelCommandV2::Redo {}).unwrap();
    assert_eq!(cold.entities().count(), 5000);
    assert!(cold.entity(&EntityIdV2("dwg-reference-176f".into())).is_some());

    // A late unlisted handle is still all-or-nothing.
    let mut unknown = selected;
    unknown.push(10_000);
    assert!(super::import_dwg_local_file_references(&source, Some(CadUnits::Millimeters), &unknown)
        .unwrap_err().to_string().contains("absent"));
}
