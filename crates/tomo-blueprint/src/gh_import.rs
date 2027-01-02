//! Pure-Rust Grasshopper `.gh` / `.ghx` importer.
//!
//! `.ghx` files are Grasshopper's XML archive form; `.gh` files are the
//! same archive in a raw-DEFLATE binary chunk stream (or gzip from some exporters).  Both are
//! converted into the same [`BlueprintGraph`] intermediate form:
//! component chunks become nodes (mapped onto the 220-node TOMO3D
//! catalog where a matching kind exists, otherwise a labelled
//! [`FALLBACK_KIND`] node), `Source` GUIDs become [`Wire`]s, and a
//! terminal `event.on_build` + viewport/curve-preview pair is wired up
//! for every geometry/curve node that does not feed anything else.
//!
//! The importer uses only `std` plus the already-present catalog types:
//! the XML reader, the RFC 1952 gzip / RFC 1951 deflate decompressor
//! (stored, fixed-Huffman and dynamic-Huffman blocks) and the binary
//! `GH_Archive` chunk reader are all implemented here.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use crate::catalog::node_catalog;
use crate::graph::{BlueprintGraph, NodeInstance, Wire};
use crate::types::{NodeSpec, PinValue, TreeBranch};

/// Node kind used for Grasshopper components with no TOMO3D mapping.
/// The original Grasshopper name and nickname are preserved in the
/// node label and in the `gh_name` / `gh_nickname` params.
pub const FALLBACK_KIND: &str = "gh.fallback";
const STOCK_EXPRESSION_GUID: &str = "9df5e896-552d-4c8c-b9ca-4fc147ffa022";
const STOCK_EVALUATE_GUID: &str = "cc2b626f-6eff-4d08-9829-2877560693f4";
const SCALAR_EXPRESSION_KIND: &str = "math.expression_scalar";
const STOCK_NUMBER_GUID: &str = "3e8ca6be-fda8-4aaf-b5c0-3c54c8bb7312";
const STOCK_TEXT_GUID: &str = "3ede854e-c753-40eb-84cb-b48008f14fd4";
const STOCK_PANEL_GUID: &str = "59e0b89a-e487-49f8-bab8-b5bab16be14c";
const STOCK_SERIES_GUID: &str = "e64c5fb1-845c-4ab1-8911-5f338516ba67";
const STOCK_RANGE_GUID: &str = "9445ca40-cc73-4861-a455-146308676855";
const STOCK_MUL_GUID: &str = "ce46b74e-00c9-43c4-805a-193b69ea4a11";
const STOCK_CULL_GUID: &str = "008e9a6f-478a-4813-8c8a-546273bc3a6b";
const STOCK_LINE_PARAM_GUID: &str = "8529dbdf-9b6f-42e9-8e1f-c7a2bde56a70";
const STOCK_DIVIDE_GUID: &str = "2162e72e-72fc-4bf8-9459-d4d82fa8aa14";

fn same_guid(guid: &str, expected: &str) -> bool {
    guid.trim().trim_matches(['{', '}']).eq_ignore_ascii_case(expected)
}

fn stock_divide_guid(guid: &str) -> bool {
    same_guid(guid, STOCK_DIVIDE_GUID)
}

/// Summary of one Grasshopper import.
#[derive(Debug, Clone)]
pub struct GhImportReport {
    pub graph: BlueprintGraph,
    pub source_format: String,
    pub total_components: usize,
    pub mapped_components: usize,
    pub fallback_components: usize,
    pub groups_imported: usize,
    pub warnings: Vec<String>,
}

// ---------------------------------------------------------------------------
// Public entry points
// ---------------------------------------------------------------------------

/// Parse a Grasshopper `.ghx` XML document from a string.
pub fn parse_ghx_str(xml: &str) -> Result<GhImportReport, String> {
    if xml.trim().is_empty() {
        return Err("empty GHX document".to_string());
    }
    let roots = parse_xml(xml)?;
    let mut chunks: Vec<Chunk> = Vec::new();
    let mut wires = Vec::new();
    for root in &roots {
        collect_xml_chunks(root, &mut chunks);
        collect_expression_wires(root, &mut wires);
    }
    let archive = Chunk {
        name: "Archive".to_string(),
        index: None,
        attrs: Vec::new(),
        items: Vec::new(),
        children: chunks,
    };
    build_report(&archive, "ghx".to_string(), &wires)
}

/// Parse native raw-DEFLATE, gzip-wrapped or direct archives.
pub fn parse_gh_bytes(bytes: &[u8]) -> Result<GhImportReport, String> {
    if bytes.is_empty() {
        return Err("empty GH archive".to_string());
    }
    if bytes.starts_with(&[0x1f, 0x8b]) {
        return parse_gh_payload(&gzip_decompress(bytes)?);
    }
    match parse_gh_payload(bytes) {
        ok @ Ok(_) => ok,
        Err(direct_error) => match inflate(bytes) {
            Ok((payload, consumed)) if consumed == bytes.len() => parse_gh_payload(&payload),
            _ => Err(direct_error),
        },
    }
}

fn parse_gh_payload(payload: &[u8]) -> Result<GhImportReport, String> {
    let text_bytes = payload.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(payload);
    if text_bytes.iter().find(|b| !b.is_ascii_whitespace()) == Some(&b'<') {
        let mut report = parse_ghx_str(&String::from_utf8_lossy(text_bytes))?;
        report.source_format = "gh".to_string();
        return Ok(report);
    }
    let archive = parse_binary_archive(payload)?;
    build_report(&archive, "gh".to_string(), &[])
}

/// Import a `.gh` or `.ghx` file from disk, sniffing the content.
pub fn import_gh_file(path: &Path) -> Result<GhImportReport, String> {
    let bytes = std::fs::read(path)
        .map_err(|e| format!("failed to read GH file {}: {e}", path.display()))?;
    let is_ghx_name = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.eq_ignore_ascii_case("ghx"))
        .unwrap_or(false);
    if is_ghx_name && !bytes.starts_with(&[0x1f, 0x8b]) {
        let text = String::from_utf8_lossy(&bytes).into_owned();
        let trimmed = text.trim_start_matches('\u{feff}').trim_start();
        if trimmed.starts_with('<') {
            return parse_ghx_str(&text);
        }
    }
    parse_gh_bytes(&bytes)
}

// ---------------------------------------------------------------------------
// GZip + Deflate decompression (RFC 1952 / RFC 1951)
// ---------------------------------------------------------------------------

fn gzip_decompress(bytes: &[u8]) -> Result<Vec<u8>, String> {
    let mut out: Vec<u8> = Vec::new();
    let mut offset = 0usize;
    let mut members = 0usize;
    while offset < bytes.len() {
        if bytes.len() - offset < 10 || bytes[offset] != 0x1f || bytes[offset + 1] != 0x8b {
            return Err("invalid gzip header in GH archive".to_string());
        }
        if bytes[offset + 2] != 8 {
            return Err(format!(
                "unsupported gzip compression method {}",
                bytes[offset + 2]
            ));
        }
        let flg = bytes[offset + 3];
        let mut pos = offset + 10;
        if flg & 0x04 != 0 {
            // FEXTRA
            if pos + 2 > bytes.len() {
                return Err("truncated gzip FEXTRA field".to_string());
            }
            let xlen = u16::from_le_bytes([bytes[pos], bytes[pos + 1]]) as usize;
            pos += 2 + xlen;
            if pos > bytes.len() {
                return Err("truncated gzip FEXTRA field".to_string());
            }
        }
        if flg & 0x08 != 0 {
            // FNAME
            while pos < bytes.len() && bytes[pos] != 0 {
                pos += 1;
            }
            pos += 1;
        }
        if flg & 0x10 != 0 {
            // FCOMMENT
            while pos < bytes.len() && bytes[pos] != 0 {
                pos += 1;
            }
            pos += 1;
        }
        if flg & 0x02 != 0 {
            // FHCRC
            pos += 2;
        }
        if pos > bytes.len() {
            return Err("truncated gzip header in GH archive".to_string());
        }
        let (mut data, consumed) = inflate(&bytes[pos..])?;
        out.append(&mut data);
        members += 1;
        let mut next = pos + consumed;
        if next + 8 <= bytes.len() {
            next += 8; // CRC32 + ISIZE trailer (not validated)
        } else if next != bytes.len() {
            return Err("truncated gzip trailer in GH archive".to_string());
        }
        if next >= bytes.len() {
            break;
        }
        if bytes[next] == 0x1f && bytes.get(next + 1) == Some(&0x8b) {
            offset = next;
            continue;
        }
        if bytes[next..].iter().all(|b| *b == 0) {
            break;
        }
        return Err("trailing data after gzip member in GH archive".to_string());
    }
    if members == 0 {
        return Err("no gzip member found in GH archive".to_string());
    }
    Ok(out)
}

struct BitReader<'a> {
    data: &'a [u8],
    bitpos: usize,
}

impl<'a> BitReader<'a> {
    fn new(data: &'a [u8]) -> Self {
        BitReader { data, bitpos: 0 }
    }

    fn read_bit(&mut self) -> Result<u32, String> {
        let byte = self.bitpos / 8;
        if byte >= self.data.len() {
            return Err("unexpected end of deflate stream".to_string());
        }
        let bit = (self.data[byte] >> (self.bitpos % 8)) & 1;
        self.bitpos += 1;
        Ok(u32::from(bit))
    }

    /// Read `n` bits, least-significant bit first (RFC 1951 §3.1.1).
    fn read_bits(&mut self, n: u32) -> Result<u32, String> {
        let mut value = 0u32;
        for i in 0..n {
            value |= self.read_bit()? << i;
        }
        Ok(value)
    }

    fn align_byte(&mut self) {
        self.bitpos = (self.bitpos + 7) / 8 * 8;
    }

    fn byte_pos(&self) -> usize {
        (self.bitpos + 7) / 8
    }
}

struct Huffman {
    codes: HashMap<(u32, u8), u16>,
    max_len: u8,
}

impl Huffman {
    fn new(lengths: &[u8]) -> Result<Huffman, String> {
        let max_len = lengths.iter().copied().max().unwrap_or(0);
        if max_len == 0 {
            return Ok(Huffman {
                codes: HashMap::new(),
                max_len: 0,
            });
        }
        let mut bl_count = vec![0u32; max_len as usize + 1];
        for &len in lengths {
            if len > 0 {
                bl_count[len as usize] += 1;
            }
        }
        let mut code = 0u32;
        let mut next_code = vec![0u32; max_len as usize + 1];
        for bits in 1..=max_len as usize {
            code = (code + bl_count[bits - 1]) << 1;
            next_code[bits] = code;
        }
        let mut codes: HashMap<(u32, u8), u16> = HashMap::new();
        for (symbol, &len) in lengths.iter().enumerate() {
            if len > 0 {
                let c = next_code[len as usize];
                next_code[len as usize] += 1;
                codes.insert((c, len), symbol as u16);
            }
        }
        Ok(Huffman { codes, max_len })
    }

    fn decode(&self, reader: &mut BitReader) -> Result<u16, String> {
        if self.max_len == 0 {
            return Err("decode from empty huffman code".to_string());
        }
        let mut code: u32 = 0;
        for len in 1..=self.max_len {
            code = (code << 1) | reader.read_bit()?;
            if let Some(&symbol) = self.codes.get(&(code, len)) {
                return Ok(symbol);
            }
        }
        Err("invalid huffman code in deflate stream".to_string())
    }
}

const LENGTH_BASE: [usize; 29] = [
    3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131,
    163, 195, 227, 258,
];
const LENGTH_EXTRA: [u32; 29] = [
    0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
];
const DIST_BASE: [usize; 30] = [
    1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537,
    2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577,
];
const DIST_EXTRA: [u32; 30] = [
    0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13,
    13,
];
const CLEN_ORDER: [usize; 19] = [
    16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15,
];

fn inflate(data: &[u8]) -> Result<(Vec<u8>, usize), String> {
    let mut reader = BitReader::new(data);
    let mut out: Vec<u8> = Vec::new();
    loop {
        let bfinal = reader.read_bits(1)?;
        let btype = reader.read_bits(2)?;
        match btype {
            0 => {
                reader.align_byte();
                let pos = reader.byte_pos();
                if pos + 4 > data.len() {
                    return Err("truncated stored deflate block".to_string());
                }
                let len = u16::from_le_bytes([data[pos], data[pos + 1]]) as usize;
                let nlen = u16::from_le_bytes([data[pos + 2], data[pos + 3]]) as usize;
                if len != (!nlen & 0xffff) {
                    return Err("stored deflate block length check failed".to_string());
                }
                let start = pos + 4;
                if start + len > data.len() {
                    return Err("truncated stored deflate block".to_string());
                }
                out.extend_from_slice(&data[start..start + len]);
                reader.bitpos = (start + len) * 8;
            }
            1 => {
                let mut lit_lengths = vec![0u8; 288];
                for (i, l) in lit_lengths.iter_mut().enumerate() {
                    *l = match i {
                        0..=143 => 8,
                        144..=255 => 9,
                        256..=279 => 7,
                        _ => 8,
                    };
                }
                let dist_lengths = vec![5u8; 32];
                let lit = Huffman::new(&lit_lengths)?;
                let dist = Huffman::new(&dist_lengths)?;
                inflate_block(&mut reader, &mut out, &lit, &dist)?;
            }
            2 => {
                let hlit = reader.read_bits(5)? as usize + 257;
                let hdist = reader.read_bits(5)? as usize + 1;
                let hclen = reader.read_bits(4)? as usize + 4;
                let mut clen_lengths = vec![0u8; 19];
                for &idx in CLEN_ORDER.iter().take(hclen) {
                    clen_lengths[idx] = reader.read_bits(3)? as u8;
                }
                let clen = Huffman::new(&clen_lengths)?;
                let total = hlit + hdist;
                let mut lengths = vec![0u8; total];
                let mut i = 0usize;
                while i < total {
                    let sym = clen.decode(&mut reader)?;
                    match sym {
                        0..=15 => {
                            lengths[i] = sym as u8;
                            i += 1;
                        }
                        16 => {
                            if i == 0 {
                                return Err("deflate repeat with no previous length".to_string());
                            }
                            let repeat = 3 + reader.read_bits(2)? as usize;
                            let prev = lengths[i - 1];
                            if i + repeat > total {
                                return Err("deflate code length overflow".to_string());
                            }
                            for _ in 0..repeat {
                                lengths[i] = prev;
                                i += 1;
                            }
                        }
                        17 => {
                            let repeat = 3 + reader.read_bits(3)? as usize;
                            if i + repeat > total {
                                return Err("deflate code length overflow".to_string());
                            }
                            i += repeat;
                        }
                        _ => {
                            let repeat = 11 + reader.read_bits(7)? as usize;
                            if i + repeat > total {
                                return Err("deflate code length overflow".to_string());
                            }
                            i += repeat;
                        }
                    }
                }
                if total > 256 && lengths[256] == 0 {
                    return Err("deflate block has no end-of-block code".to_string());
                }
                let lit = Huffman::new(&lengths[..hlit])?;
                let dist = Huffman::new(&lengths[hlit..total])?;
                inflate_block(&mut reader, &mut out, &lit, &dist)?;
            }
            _ => return Err("reserved deflate block type".to_string()),
        }
        if bfinal == 1 {
            break;
        }
    }
    Ok((out, reader.byte_pos()))
}

fn inflate_block(
    reader: &mut BitReader,
    out: &mut Vec<u8>,
    lit: &Huffman,
    dist: &Huffman,
) -> Result<(), String> {
    loop {
        let sym = lit.decode(reader)?;
        match sym {
            0..=255 => out.push(sym as u8),
            256 => return Ok(()),
            257..=285 => {
                let idx = (sym - 257) as usize;
                let length = LENGTH_BASE[idx] + reader.read_bits(LENGTH_EXTRA[idx])? as usize;
                let dsym = dist.decode(reader)?;
                if dsym > 29 {
                    return Err("invalid deflate distance symbol".to_string());
                }
                let distance =
                    DIST_BASE[dsym as usize] + reader.read_bits(DIST_EXTRA[dsym as usize])? as usize;
                if distance > out.len() {
                    return Err("deflate distance too far back".to_string());
                }
                let start = out.len() - distance;
                for k in 0..length {
                    let b = out[start + k];
                    out.push(b);
                }
            }
            _ => return Err("invalid deflate literal/length symbol".to_string()),
        }
    }
}

// ---------------------------------------------------------------------------
// Chunk intermediate representation (shared by XML and binary forms)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Default)]
#[allow(dead_code)] // `type_code` retained as parsed GH metadata
struct Item {
    name: String,
    type_code: Option<i32>,
    text: String,
    /// `(index="..")` attribute, used to pair `Source` / `SourceIndex`.
    index: Option<usize>,
    attrs: Vec<(String, String)>,
    /// Nested simple elements of an item, e.g. Pivot `<X>..</X><Y>..</Y>`.
    children: Vec<(String, String)>,
}

#[derive(Debug, Clone, Default)]
#[allow(dead_code)] // `index`/`attrs` retained as parsed GH metadata
struct Chunk {
    name: String,
    index: Option<i32>,
    attrs: Vec<(String, String)>,
    items: Vec<Item>,
    children: Vec<Chunk>,
}

impl Chunk {
    #[allow(dead_code)]
    fn attr(&self, name: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }

    fn direct_item(&self, name: &str) -> Option<&Item> {
        self.items.iter().find(|i| i.name.eq_ignore_ascii_case(name))
    }
}

// ---------------------------------------------------------------------------
// Minimal XML reader for .ghx documents
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
struct XmlNode {
    tag: String,
    attrs: Vec<(String, String)>,
    children: Vec<XmlNode>,
    text: String,
}

fn parse_xml(xml: &str) -> Result<Vec<XmlNode>, String> {
    let bytes = xml.as_bytes();
    let mut roots: Vec<XmlNode> = Vec::new();
    let mut stack: Vec<XmlNode> = Vec::new();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'<' {
            if xml[i..].starts_with("<!--") {
                let end = xml[i + 4..]
                    .find("-->")
                    .map(|p| i + 4 + p + 3)
                    .ok_or_else(|| "unterminated XML comment".to_string())?;
                i = end;
                continue;
            }
            if xml[i..].starts_with("<![CDATA[") {
                let start = i + "<![CDATA[".len();
                let end = xml[start..].find("]]>").map(|n| start + n)
                    .ok_or_else(|| "unterminated XML CDATA".to_string())?;
                let node = stack.last_mut().ok_or_else(|| "XML CDATA outside an element".to_string())?;
                node.text.push_str(&xml[start..end]);
                i = end + 3;
                continue;
            }
            if xml[i..].starts_with("<?") {
                let end = xml[i + 2..]
                    .find("?>")
                    .map(|p| i + 2 + p + 2)
                    .ok_or_else(|| "unterminated XML processing instruction".to_string())?;
                i = end;
                continue;
            }
            if xml[i..].starts_with("<!") {
                let end = xml[i..]
                    .find('>')
                    .map(|p| i + p + 1)
                    .ok_or_else(|| "unterminated XML declaration".to_string())?;
                i = end;
                continue;
            }
            // Find '>' respecting quoted attribute values.
            let mut j = i + 1;
            let mut quote: Option<u8> = None;
            while j < bytes.len() {
                match quote {
                    Some(q) => {
                        if bytes[j] == q {
                            quote = None;
                        }
                    }
                    None => {
                        if bytes[j] == b'"' || bytes[j] == b'\'' {
                            quote = Some(bytes[j]);
                        } else if bytes[j] == b'>' {
                            break;
                        }
                    }
                }
                j += 1;
            }
            if j >= bytes.len() {
                return Err("unterminated XML tag".to_string());
            }
            let inside = &xml[i + 1..j];
            let inside_trim = inside.trim_end();
            if let Some(close_name) = inside_trim.strip_prefix('/') {
                let name = close_name.trim();
                let done = stack
                    .pop()
                    .ok_or_else(|| format!("unexpected closing tag </{name}>"))?;
                if !done.tag.eq_ignore_ascii_case(name) {
                    return Err(format!(
                        "mismatched XML tags: <{}> closed by </{}>",
                        done.tag, name
                    ));
                }
                push_xml_node(&mut stack, &mut roots, done);
            } else {
                let self_close = inside_trim.ends_with('/');
                let body = if self_close {
                    &inside_trim[..inside_trim.len() - 1]
                } else {
                    inside
                };
                let (tag, attrs) = parse_xml_tag(body);
                if tag.is_empty() {
                    return Err("empty XML tag".to_string());
                }
                let node = XmlNode {
                    tag,
                    attrs,
                    children: Vec::new(),
                    text: String::new(),
                };
                if self_close {
                    push_xml_node(&mut stack, &mut roots, node);
                } else {
                    stack.push(node);
                }
            }
            i = j + 1;
        } else {
            let start = i;
            while i < bytes.len() && bytes[i] != b'<' {
                i += 1;
            }
            let raw = &xml[start..i];
            if let Some(top) = stack.last_mut() {
                top.text.push_str(&decode_entities(raw));
            }
        }
    }
    if !stack.is_empty() {
        return Err(format!("unclosed XML tag <{}>", stack[stack.len() - 1].tag));
    }
    if roots.is_empty() {
        return Err("no XML element found in GHX document".to_string());
    }
    Ok(roots)
}

fn push_xml_node(stack: &mut Vec<XmlNode>, roots: &mut Vec<XmlNode>, node: XmlNode) {
    if let Some(parent) = stack.last_mut() {
        parent.children.push(node);
    } else {
        roots.push(node);
    }
}

fn parse_xml_tag(body: &str) -> (String, Vec<(String, String)>) {
    let mut chars = body.char_indices();
    let mut tag_end = body.len();
    for (idx, ch) in chars.by_ref() {
        if ch.is_whitespace() {
            tag_end = idx;
            break;
        }
    }
    let tag = body[..tag_end].to_string();
    let rest = &body[tag_end..];
    let mut attrs = Vec::new();
    let b = rest.as_bytes();
    let mut i = 0usize;
    while i < b.len() {
        while i < b.len() && (b[i] as char).is_whitespace() {
            i += 1;
        }
        if i >= b.len() {
            break;
        }
        let name_start = i;
        while i < b.len() && b[i] != b'=' && !(b[i] as char).is_whitespace() {
            i += 1;
        }
        let name = rest[name_start..i].to_string();
        while i < b.len() && (b[i] as char).is_whitespace() {
            i += 1;
        }
        let mut value = String::new();
        if i < b.len() && b[i] == b'=' {
            i += 1;
            while i < b.len() && (b[i] as char).is_whitespace() {
                i += 1;
            }
            if i < b.len() && (b[i] == b'"' || b[i] == b'\'') {
                let q = b[i];
                i += 1;
                let vstart = i;
                while i < b.len() && b[i] != q {
                    i += 1;
                }
                value = decode_entities(&rest[vstart..i]);
                if i < b.len() {
                    i += 1;
                }
            } else {
                let vstart = i;
                while i < b.len() && !(b[i] as char).is_whitespace() {
                    i += 1;
                }
                value = decode_entities(&rest[vstart..i]);
            }
        }
        if !name.is_empty() {
            attrs.push((name, value));
        }
    }
    (tag, attrs)
}

fn decode_entities(raw: &str) -> String {
    if !raw.contains('&') {
        return raw.to_string();
    }
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(pos) = rest.find('&') {
        out.push_str(&rest[..pos]);
        let tail = &rest[pos + 1..];
        let Some(semi) = tail.find(';') else {
            out.push('&');
            rest = tail;
            continue;
        };
        let entity = &tail[..semi];
        let decoded: Option<String> = match entity {
            "amp" => Some("&".to_string()),
            "lt" => Some("<".to_string()),
            "gt" => Some(">".to_string()),
            "quot" => Some("\"".to_string()),
            "apos" => Some("'".to_string()),
            _ => {
                if let Some(hex) = entity.strip_prefix("#x").or_else(|| entity.strip_prefix("#X")) {
                    u32::from_str_radix(hex, 16)
                        .ok()
                        .and_then(char::from_u32)
                        .map(|c| c.to_string())
                } else if let Some(dec) = entity.strip_prefix('#') {
                    dec.parse::<u32>()
                        .ok()
                        .and_then(char::from_u32)
                        .map(|c| c.to_string())
                } else {
                    None
                }
            }
        };
        match decoded {
            Some(text) => out.push_str(&text),
            None => {
                out.push('&');
                out.push_str(entity);
                out.push(';');
            }
        }
        rest = &tail[semi + 1..];
    }
    out.push_str(rest);
    out
}

fn collect_xml_chunks(node: &XmlNode, out: &mut Vec<Chunk>) {
    if node.tag.eq_ignore_ascii_case("chunk") {
        out.push(xml_to_chunk(node));
        return;
    }
    for child in &node.children {
        collect_xml_chunks(child, out);
    }
}

fn xml_to_chunk(node: &XmlNode) -> Chunk {
    let name = node
        .attrs
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("name"))
        .map(|(_, v)| v.clone())
        .unwrap_or_else(|| node.tag.clone());
    let index = node
        .attrs
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("index"))
        .and_then(|(_, v)| v.trim().parse::<i32>().ok());
    let mut items = Vec::new();
    let mut children = Vec::new();
    // Grasshopper GHX uses counted wrappers; flat exporters omit them.
    for child in node.children.iter().flat_map(|child| {
        if child.tag.eq_ignore_ascii_case("items") || child.tag.eq_ignore_ascii_case("chunks") {
            child.children.as_slice()
        } else {
            std::slice::from_ref(child)
        }
    }) {
        if child.tag.eq_ignore_ascii_case("item") {
            let item_name = attr_value(child, "name").unwrap_or_default().to_string();
            let type_code = attr_value(child, "type_code")
                .and_then(|v| v.trim().parse::<i32>().ok());
            let item_index = attr_value(child, "index")
                .and_then(|v| v.trim().parse::<usize>().ok());
            let nested: Vec<(String, String)> = child
                .children
                .iter()
                .map(|c| (c.tag.clone(), c.text.trim().to_string()))
                .collect();
            items.push(Item {
                name: item_name,
                type_code,
                text: child.text.clone(),
                index: item_index,
                attrs: child.attrs.clone(),
                children: nested,
            });
        } else if child.tag.eq_ignore_ascii_case("chunk") {
            children.push(xml_to_chunk(child));
        }
    }
    Chunk {
        name,
        index,
        attrs: node.attrs.clone(),
        items,
        children,
    }
}

fn attr_value<'a>(node: &'a XmlNode, name: &str) -> Option<&'a str> {
    node.attrs
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(name))
        .map(|(_, v)| v.as_str())
}

// Explicit XML compatibility wires in addition to native Source items.
// Keep the same authored addresses as the desktop importer.
#[derive(Debug, Clone)]
struct RawExpressionWire {
    source_guid: String,
    target_guid: String,
    source_index: Option<String>,
    target_index: Option<String>,
}

fn collect_expression_wires(node: &XmlNode, out: &mut Vec<RawExpressionWire>) {
    if matches!(node.tag.to_ascii_lowercase().as_str(), "wire" | "connection" | "link") {
        let chunk = xml_to_chunk(node);
        let field = |attrs: &[&str], items: &[&str]| attrs.iter().find_map(|name| attr_value(node, name))
            .or_else(|| items.iter().find_map(|name| chunk.direct_item(name).map(|i| i.text.as_str()))).map(str::to_owned);
        if let Some(target_guid) = field(&["To", "Target", "TargetGuid", "ToGuid", "Destination"], &["To", "Target", "TargetGuid", "ToGuid"]) {
            out.push(RawExpressionWire {
                target_guid,
                source_guid: field(&["From", "Source", "SourceGuid", "FromGuid", "Origin"], &["From", "Source", "SourceGuid", "FromGuid"]).unwrap_or_default(),
                source_index: field(&["SourceIndex", "FromIndex", "OutputIndex"], &["SourceIndex", "FromIndex"]),
                target_index: field(&["TargetIndex", "ToIndex", "InputIndex"], &["TargetIndex", "ToIndex"]),
            });
        }
        return;
    }
    for child in &node.children {
        collect_expression_wires(child, out);
    }
}

// ---------------------------------------------------------------------------
// Binary GH_Archive reader
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq)]
enum GhStringMode {
    Int32Length,
    VarintLength,
}

struct BinaryReader<'a> {
    data: &'a [u8],
    pos: usize,
    string_mode: GhStringMode,
    native_items: bool,
}

impl<'a> BinaryReader<'a> {
    fn remaining(&self) -> usize {
        self.data.len().saturating_sub(self.pos)
    }

    fn read_bytes(&mut self, n: usize) -> Result<&'a [u8], String> {
        if self.remaining() < n {
            return Err("unexpected end of GH binary archive".to_string());
        }
        let start = self.pos;
        self.pos += n;
        Ok(&self.data[start..start + n])
    }

    fn read_u8(&mut self) -> Result<u8, String> {
        Ok(self.read_bytes(1)?[0])
    }

    fn read_i32(&mut self) -> Result<i32, String> {
        let b = self.read_bytes(4)?;
        Ok(i32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn read_i64(&mut self) -> Result<i64, String> {
        let b = self.read_bytes(8)?;
        Ok(i64::from_le_bytes([
            b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7],
        ]))
    }

    fn read_f32(&mut self) -> Result<f32, String> {
        let b = self.read_bytes(4)?;
        Ok(f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn read_f64(&mut self) -> Result<f64, String> {
        let b = self.read_bytes(8)?;
        Ok(f64::from_le_bytes([
            b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7],
        ]))
    }

    fn read_string(&mut self) -> Result<String, String> {
        let len: usize = match self.string_mode {
            GhStringMode::Int32Length => {
                let n = self.read_i32()?;
                if n < 0 {
                    return Err(format!("negative GH string length {n}"));
                }
                n as usize
            }
            GhStringMode::VarintLength => {
                let mut value: usize = 0;
                let mut shift = 0u32;
                loop {
                    let byte = self.read_u8()?;
                    value |= ((byte & 0x7f) as usize) << shift;
                    if byte & 0x80 == 0 {
                        break;
                    }
                    shift += 7;
                    if shift >= 35 {
                        return Err("GH string length varint too long".to_string());
                    }
                }
                value
            }
        };
        if len > 64 * 1024 * 1024 {
            return Err(format!("GH string length {len} is implausible"));
        }
        let bytes = self.read_bytes(len)?;
        Ok(String::from_utf8_lossy(bytes).into_owned())
    }
}

fn sniff_string_mode(data: &[u8]) -> GhStringMode {
    // Standard GH_Archive strings are int32-length-prefixed.  Some .NET
    // BinaryWriter based streams use a 7-bit varint instead; accept a
    // stream when only the varint reading yields a printable name.
    if data.len() >= 4 {
        let n = i32::from_le_bytes([data[0], data[1], data[2], data[3]]);
        if n > 0 && (n as usize) <= 4096 && (n as usize) < data.len() {
            let name = &data[4..4 + n as usize];
            if name.iter().all(|b| (0x20..0x7f).contains(b)) {
                return GhStringMode::Int32Length;
            }
        }
    }
    if !data.is_empty() && data[0] != 0 && data[0] < 0x80 {
        let n = data[0] as usize;
        if n <= data.len().saturating_sub(1) {
            let name = &data[1..1 + n];
            if name.iter().all(|b| (0x20..0x7f).contains(b)) {
                return GhStringMode::VarintLength;
            }
        }
    }
    GhStringMode::Int32Length
}

fn format_guid(bytes: &[u8]) -> String {
    if bytes.len() < 16 {
        return String::new();
    }
    let a = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
    let b = u16::from_le_bytes([bytes[4], bytes[5]]);
    let c = u16::from_le_bytes([bytes[6], bytes[7]]);
    format!(
        "{a:08x}-{b:04x}-{c:04x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        bytes[8], bytes[9], bytes[10], bytes[11], bytes[12], bytes[13], bytes[14], bytes[15]
    )
}

// Native GH_IO writes item index before type. The Root ArchiveVersion
// header distinguishes it from the legacy unindexed item layout.
fn has_native_item_header(data: &[u8], string_mode: GhStringMode) -> bool {
    let mut r = BinaryReader { data, pos: 0, string_mode, native_items: false };
    (|| -> Result<bool, String> {
        if !r.read_string()?.eq_ignore_ascii_case("Root") { return Ok(false); }
        r.read_i32()?;
        let item_count = r.read_i32()?;
        r.read_i32()?;
        if item_count <= 0 || !r.read_string()?.eq_ignore_ascii_case("ArchiveVersion") {
            return Ok(false);
        }
        r.read_i32()?;
        Ok(r.read_i32()? == 80)
    })().unwrap_or(false)
}

fn read_native_item_value(r: &mut BinaryReader, ty: i32) -> Result<String, String> {
    let widened_f32_fields = |r: &mut BinaryReader, count| {
        (0..count).map(|_| r.read_f32().map(|x| f64::from(x).to_string()))
            .collect::<Result<Vec<_>, _>>().map(|v| v.join(","))
    };
    macro_rules! fields {
        ($read:ident, $n:expr) => {
            (0..$n).map(|_| r.$read().map(|x| x.to_string()))
                .collect::<Result<Vec<_>, _>>()?.join(",")
        };
    }
    Ok(match ty {
        1 => if r.read_u8()? == 0 { "False" } else { "True" }.to_string(),
        2 => r.read_u8()?.to_string(),
        3 | 36 => r.read_i32()?.to_string(),
        4 | 8 => r.read_i64()?.to_string(),
        5 => f64::from(r.read_f32()?).to_string(),
        6 => r.read_f64()?.to_string(),
        7 => {
            // System.Decimal: unsigned 96-bit mantissa and sign/scale flags.
            let lo = r.read_i32()? as u32;
            let mid = r.read_i32()? as u32;
            let hi = r.read_i32()? as u32;
            let flags = r.read_i32()? as u32;
            let scale = ((flags >> 16) & 0xff) as usize;
            let digits = (u128::from(lo) | (u128::from(mid) << 32) | (u128::from(hi) << 64)).to_string();
            let sign = if flags >> 31 != 0 { "-" } else { "" };
            if scale == 0 {
                format!("{sign}{digits}")
            } else if scale >= digits.len() {
                format!("{sign}0.{}{digits}", "0".repeat(scale - digits.len()))
            } else {
                let (whole, fraction) = digits.split_at(digits.len() - scale);
                format!("{sign}{whole}.{fraction}")
            }
        }
        9 => format_guid(r.read_bytes(16)?),
        10 => r.read_string()?,
        20 | 37 => {
            let len = usize::try_from(r.read_i32()?).map_err(|_| "negative GH buffer length".to_string())?;
            r.read_bytes(len)?;
            String::new()
        }
        30 | 32 => fields!(read_i32, 2),
        31 | 33 => widened_f32_fields(r, 2)?,
        34 => fields!(read_i32, 4),
        35 => widened_f32_fields(r, 4)?,
        50 | 60 => fields!(read_f64, 2),
        51 => fields!(read_f64, 3),
        52 | 61 => fields!(read_f64, 4),
        70 | 71 => fields!(read_f64, 6),
        72 => fields!(read_f64, 9),
        80 => fields!(read_i32, 3),
        _ => return Err(format!("unsupported native GH binary item type {ty}")),
    })
}

fn read_binary_item(reader: &mut BinaryReader) -> Result<Item, String> {
    let name = reader.read_string()?;
    let index = if reader.native_items { usize::try_from(reader.read_i32()?).ok() } else { None };
    let type_code = reader.read_i32()?;
    if reader.native_items {
        let text = read_native_item_value(reader, type_code)
            .map_err(|e| format!("{e} for item '{name}'"))?;
        return Ok(Item { name, type_code: Some(type_code), index, text, ..Item::default() });
    }
    let text = match type_code {
        0 => String::new(),
        1 => {
            if reader.read_u8()? != 0 {
                "True".to_string()
            } else {
                "False".to_string()
            }
        }
        2 => reader.read_u8()?.to_string(),
        3 => reader.read_i32()?.to_string(),
        4 => reader.read_i64()?.to_string(),
        5 => reader.read_f64()?.to_string(),
        6 => {
            // gh_decimal: lo/hi u64 pair scaled by 10^28.
            let lo = reader.read_i64()? as u64;
            let hi = reader.read_i64()?;
            let value = (hi as f64 * 18446744073709551616.0 + lo as f64) / 1.0e28;
            value.to_string()
        }
        7 => f64::from(reader.read_f32()?).to_string(),
        8 => reader.read_i64()?.to_string(),
        9 => {
            let b = reader.read_bytes(16)?.to_vec();
            format_guid(&b)
        }
        10 => reader.read_string()?,
        30 => {
            let x = reader.read_f32()?;
            let y = reader.read_f32()?;
            format!("{x},{y}")
        }
        31 => {
            let x = reader.read_i32()?;
            let y = reader.read_i32()?;
            format!("{x},{y}")
        }
        32 => {
            let x = reader.read_f32()?;
            let y = reader.read_f32()?;
            format!("{x},{y}")
        }
        33 => {
            let x = reader.read_i32()?;
            let y = reader.read_i32()?;
            format!("{x},{y}")
        }
        34 => {
            let a = reader.read_f32()?;
            let b = reader.read_f32()?;
            let c = reader.read_f32()?;
            let d = reader.read_f32()?;
            format!("{a},{b},{c},{d}")
        }
        35 => {
            let a = reader.read_i32()?;
            let b = reader.read_i32()?;
            let c = reader.read_i32()?;
            let d = reader.read_i32()?;
            format!("{a},{b},{c},{d}")
        }
        36 => reader.read_i32()?.to_string(),
        37 | 38 => {
            // Bitmap/icon payloads are length-prefixed byte blobs.
            let n = reader.read_i32()?;
            if n < 0 || n as usize > 64 * 1024 * 1024 {
                return Err(format!("implausible GH bitmap length {n}"));
            }
            let _ = reader.read_bytes(n as usize)?;
            String::new()
        }
        80 | 81 => {
            let x = reader.read_f64()?;
            let y = reader.read_f64()?;
            let z = reader.read_f64()?;
            format!("{x},{y},{z}")
        }
        82 => {
            let mut parts = Vec::with_capacity(12);
            for _ in 0..12 {
                parts.push(reader.read_f64()?.to_string());
            }
            parts.join(",")
        }
        83 => {
            let a = reader.read_f64()?;
            let b = reader.read_f64()?;
            let c = reader.read_f64()?;
            let d = reader.read_f64()?;
            format!("{a},{b},{c},{d}")
        }
        84 => {
            let a = reader.read_f64()?;
            let b = reader.read_f64()?;
            format!("{a},{b}")
        }
        85 => {
            let a = reader.read_f64()?;
            let b = reader.read_f64()?;
            let c = reader.read_f64()?;
            let d = reader.read_f64()?;
            format!("{a},{b},{c},{d}")
        }
        other => {
            return Err(format!(
                "unsupported GH binary item type {other} for item '{name}'"
            ));
        }
    };
    Ok(Item {
        name,
        type_code: Some(type_code),
        text,
        index: None,
        attrs: Vec::new(),
        children: Vec::new(),
    })
}

fn read_binary_chunk(reader: &mut BinaryReader, depth: usize) -> Result<Chunk, String> {
    if depth > 64 {
        return Err("GH binary chunk nesting too deep".to_string());
    }
    let name = reader.read_string()?;
    let index_raw = reader.read_i32()?;
    let item_count = reader.read_i32()?;
    let chunk_count = reader.read_i32()?;
    if item_count < 0 || chunk_count < 0 {
        return Err(format!(
            "negative GH chunk counts in chunk '{name}' ({item_count} items, {chunk_count} chunks)"
        ));
    }
    let mut items = Vec::with_capacity(item_count.min(65536) as usize);
    for _ in 0..item_count {
        items.push(read_binary_item(reader)?);
    }
    let mut children = Vec::with_capacity(chunk_count.min(65536) as usize);
    for _ in 0..chunk_count {
        children.push(read_binary_chunk(reader, depth + 1)?);
    }
    Ok(Chunk {
        name,
        index: if index_raw < 0 { None } else { Some(index_raw) },
        attrs: Vec::new(),
        items,
        children,
    })
}

fn parse_binary_archive(bytes: &[u8]) -> Result<Chunk, String> {
    if bytes.is_empty() {
        return Err("empty GH binary archive".to_string());
    }
    let string_mode = sniff_string_mode(bytes);
    let mut reader = BinaryReader {
        data: bytes, pos: 0, string_mode,
        native_items: has_native_item_header(bytes, string_mode),
    };
    let mut children = Vec::new();
    while reader.remaining() > 0 {
        children.push(read_binary_chunk(&mut reader, 0)?);
    }
    Ok(Chunk {
        name: "Archive".to_string(),
        index: None,
        attrs: Vec::new(),
        items: Vec::new(),
        children,
    })
}

// ---------------------------------------------------------------------------
// Grasshopper object extraction
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Default)]
struct RawSource {
    guid: String,
    source_index: Option<usize>,
    invalid_endpoint: bool,
    external: bool,
}

#[derive(Debug, Clone, Default)]
struct RawParam {
    /// The actual archive slot, not its position in the compact Rust vector.
    archive_index: Option<usize>,
    name: String,
    nickname: String,
    instance_guid: String,
    sources: Vec<RawSource>,
    declared_sources: Option<usize>,
    embedded_source_count: usize,
    source_records: Vec<(String, Option<usize>, String)>,
    stock_divide_scalar: Option<Result<String, &'static str>>,
    persistent: Option<Chunk>,
    has_scalar_transform: bool,
    invert_booleans: bool,
}

impl RawParam {
    fn slot(&self, position: usize) -> usize { self.archive_index.unwrap_or(position) }
}

#[derive(Debug, Clone, Default)]
#[allow(dead_code)] // `type_text` retained as parsed GH metadata
struct SliderData {
    value: Option<f64>,
    min: Option<f64>,
    max: Option<f64>,
    decimals: Option<f64>,
    type_text: String,
    is_integer: bool,
}

#[derive(Debug, Clone)]
#[allow(dead_code)] // `index`/`group_members` retained as parsed GH metadata
struct RawObject {
    index: usize,
    name: String,
    nickname: String,
    guid: String,
    instance_guid: String,
    pivot: [f64; 2],
    inputs: Vec<RawParam>,
    outputs: Vec<RawParam>,
    slider: Option<SliderData>,
    panel_text: Option<String>,
    panel_multiline: Option<bool>,
    cull_original: Option<serde_json::Value>,
    expression_original: Option<serde_json::Value>,
    expression_external_wires: Vec<RawExpressionWire>,
    persistent: Option<Chunk>,
    has_live_source: bool,
    bool_value: Option<bool>,
    group_members: Vec<String>,
    container_items: Vec<(String, String)>,
}

/// A literal list lane must not compress nulls, concatenate branches, or
/// change the authoring order when serialization reorders indexed items.
fn one_branch_leaves(tree: &Chunk) -> Option<Vec<&Item>> {
    let count = |chunk: &Chunk| -> Option<Option<usize>> {
        match chunk.direct_item("Count") {
            Some(item) => Some(Some(item.text.trim().parse().ok()?)),
            None => Some(None),
        }
    };
    let declared = count(tree)?;
    if tree.children.is_empty() && declared == Some(0) { return Some(Vec::new()); }
    let [branch] = tree.children.as_slice() else { return None; };
    if !branch.name.eq_ignore_ascii_case("Branch")
        || declared.is_some_and(|n| n != 1)
        || count(branch)?.is_some_and(|n| n != branch.children.len()) {
        return None;
    }
    let mut rows = branch.children.iter().collect::<Vec<_>>();
    if rows.iter().any(|chunk| chunk.index.is_some()) {
        rows.sort_by_key(|chunk| chunk.index);
        if rows.iter().enumerate().any(|(i, chunk)| chunk.index.and_then(|index| usize::try_from(index).ok()) != Some(i)) {
            return None;
        }
    }
    rows.into_iter().map(|row| {
        let [item] = row.items.as_slice() else { return None; };
        (row.name.eq_ignore_ascii_case("Item") && row.children.is_empty() && item.children.is_empty()).then_some(item)
    }).collect()
}

fn cull_bool_token(text: &str) -> Option<bool> {
    match text.trim().to_ascii_lowercase().as_str() {
        "true" | "1" => Some(true), "false" | "0" => Some(false), _ => None,
    }
}

fn cull_mask(tree: &Chunk) -> Option<Vec<bool>> {
    one_branch_leaves(tree)?.into_iter().map(|item| {
        if !item.name.eq_ignore_ascii_case("boolean") || item.type_code.is_some_and(|code| code != 1) {
            return None;
        }
        cull_bool_token(&item.text)
    }).collect()
}

fn cull_pattern_input(raw: &RawObject) -> Option<&RawParam> {
    raw.inputs.iter().enumerate().find(|(i, p)| p.slot(*i) == 1).map(|(_, p)| p)
}

fn cull_panel(raw: &RawObject) -> Option<Vec<bool>> {
    if !same_guid(&raw.guid, STOCK_PANEL_GUID) || raw.has_live_source || raw.persistent.is_some() {
        return None;
    }
    let text = raw.panel_text.as_deref()?;
    if !text.contains(['\r', '\n']) { return Some(vec![cull_bool_token(text)?]); }
    if raw.panel_multiline != Some(false) { return None; }
    text.replace("\r\n", "\n").split(['\r', '\n']).map(cull_bool_token).collect()
}

fn internalized_stock_line(raw: &RawObject) -> Option<[tomo_geom::Vec3; 2]> {
    if raw.has_live_source { return None; }
    let leaves = one_branch_leaves(raw.persistent.as_ref()?)?;
    let [line] = leaves.as_slice() else { return None; };
    if !line.name.eq_ignore_ascii_case("Line") || line.type_code != Some(70) { return None; }
    let coordinates = line.text.split(',').map(|part| parse_float_text(part).filter(|v| v.is_finite()))
        .collect::<Option<Vec<_>>>()?;
    let [x0, y0, z0, x1, y1, z1] = coordinates.as_slice() else { return None; };
    Some([tomo_geom::Vec3::new(*x0, *y0, *z0), tomo_geom::Vec3::new(*x1, *y1, *z1)])
}

fn number_values(tree: &Chunk) -> Option<Vec<f64>> {
    let [branch] = tree.children.as_slice() else { return None; };
    if !branch.name.eq_ignore_ascii_case("Branch") { return None; }
    let own_count = |c: &Chunk| c.direct_item("Count").and_then(|i| i.text.trim().parse::<usize>().ok());
    if own_count(tree).is_some_and(|n| n != 1)
        || own_count(branch).is_some_and(|n| n != branch.children.len()) { return None; }
    let mut items: Vec<_> = branch.children.iter().collect();
    items.sort_by_key(|c| c.index.unwrap_or(i32::MAX));
    for (i, item) in items.iter().enumerate() {
        if item.index.is_some_and(|j| usize::try_from(j).ok() != Some(i)) { return None; }
    }
    items.into_iter().map(|c| {
        if !c.name.eq_ignore_ascii_case("Item") || !c.children.is_empty() { return None; }
        let [datum] = c.items.as_slice() else { return None; };
        if !datum.name.eq_ignore_ascii_case("number") { return None; }
        parse_float_text(&datum.text).filter(|v| v.is_finite())
    }).collect()
}

fn number_archive_leaf(item: &Chunk) -> Option<f64> {
    if !item.name.eq_ignore_ascii_case("Item") || !item.children.is_empty() { return None; }
    let [leaf] = item.items.as_slice() else { return None; };
    if !leaf.name.eq_ignore_ascii_case("number") || !leaf.children.is_empty()
        || leaf.type_code.is_some_and(|t| t != 6) { return None; }
    parse_float_text(&leaf.text).filter(|value| value.is_finite())
}

fn indexed_number_chunks(children: &[Chunk]) -> Option<Vec<&Chunk>> {
    let mut rows: Vec<_> = children.iter().collect();
    if rows.iter().any(|row| row.index.is_some()) {
        rows.sort_by_key(|row| row.index);
        if rows.iter().enumerate().any(|(i, row)| row.index != i32::try_from(i).ok()) { return None; }
    }
    Some(rows)
}

fn number_branch_fields(chunk: &Chunk, allowed: &[&str]) -> bool {
    let mut names = HashSet::new();
    chunk.items.iter().all(|item| {
        allowed.iter().any(|k| item.name.eq_ignore_ascii_case(k))
            && names.insert(item.name.to_ascii_lowercase())
    }) && chunk.direct_item("Count").is_none_or(|item| {
        item.children.is_empty() && item.text.trim().parse::<usize>().ok() == Some(chunk.children.len())
    })
}

fn number_tree_projection(source: &str) -> Option<HashMap<Vec<i32>, (usize, Vec<i32>)>> {
    let rows: Vec<Vec<Vec<i32>>> = serde_json::from_str(source).ok()?;
    let mut projected = HashMap::new();
    let mut authored = HashSet::new();
    for (order, row) in rows.into_iter().enumerate() {
        let mut row = row.into_iter();
        let stock = row.next()?;
        let path = row.next().unwrap_or_else(|| stock.clone());
        if row.next().is_some() || stock.is_empty() || stock.iter().any(|&index| index < 0)
            || !authored.insert(path.clone()) || projected.insert(stock, (order, path)).is_some() {
            return None;
        }
    }
    Some(projected)
}

// Keep the native GH Number parser's tree shape separate from scalar inputs.
// Marker 1 names an optional zero-segment branch by index; marker 2 maps
// valid outward stock addresses back to their authored address and order.
fn number_tree(tree: &Chunk, marker: Option<&str>) -> Option<Vec<TreeBranch<f64>>> {
    let count = tree.children.len();
    let (empty_index, projection) = match marker {
        None if count < 2 => return None,
        None | Some("1") => (None, None),
        Some(marker) => {
            if let Some(encoded) = marker.strip_prefix("2:") {
                let projection = number_tree_projection(encoded)?;
                if projection.len() != count { return None; }
                (None, Some(projection))
            } else {
                let text = marker.strip_prefix("1:")?;
                let index = text.parse::<usize>().ok()?;
                if text != index.to_string() || index >= count { return None; }
                (Some(index), None)
            }
        }
    };
    if !number_branch_fields(tree, &["Count"]) { return None; }
    let mut stock_paths = HashSet::new();
    let mut ordered = vec![None; count];
    for (i, branch) in indexed_number_chunks(&tree.children)?.into_iter().enumerate() {
        if !branch.name.eq_ignore_ascii_case("Branch") || !number_branch_fields(branch, &["Path", "Count"]) {
            return None;
        }
        let field = branch.direct_item("Path")?;
        if !field.children.is_empty() { return None; }
        let stock: Vec<i32> = field.text.trim().strip_prefix('{')?.strip_suffix('}')?.split(';')
            .map(|index| {
                let digits = index.strip_prefix('-').unwrap_or(index);
                if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) { return None; }
                index.parse().ok()
            }).collect::<Option<_>>()?;
        if !stock_paths.insert(stock.clone()) { return None; }
        let (order, path) = if let Some(projection) = &projection {
            projection.get(&stock)?.clone()
        } else if empty_index == Some(i) {
            if stock.len() != 1 { return None; }
            (i, Vec::new())
        } else { (i, stock) };
        let items = indexed_number_chunks(&branch.children)?.into_iter()
            .map(number_archive_leaf).collect::<Option<_>>()?;
        ordered[order] = Some(TreeBranch { path, items });
    }
    ordered.into_iter().collect()
}

fn number_tree_markers(raw: &RawObject) -> impl Iterator<Item = &str> {
    raw.container_items.iter().filter(|(name, _)| normalize_key(name) == "tomo3dnumbertree")
        .map(|(_, value)| value.as_str())
}

fn number_literal_is_unmodified(raw: &RawObject) -> bool {
    !raw.has_live_source
        && !raw.inputs.iter().any(|input| !input.source_records.is_empty()
            || input.declared_sources.is_some_and(|n| n > 0))
        && !raw.container_items.iter().any(|(key, value)| {
            match normalize_key(key).as_str() {
                "datamapping" | "mapping" => !matches!(normalize_key(value).as_str(), "" | "0" | "none"),
                "expression" => !value.trim().is_empty(),
                "reverse" | "simplify" | "flatten" | "graft" => parse_bool_text(value) == Some(true),
                _ => false,
            }
        })
}

fn standalone_number_values(tree: &Chunk) -> Option<Vec<f64>> {
    let [branch] = tree.children.as_slice() else { return None; };
    if !branch.children.iter().all(|item| number_archive_leaf(item).is_some()) { return None; }
    number_values(tree)
}

// Retain shape and values for unsupported/multi-branch archives, not just
// the first scalar. The structure mirrors the desktop importer's archive.
fn chunk_archive(c: &Chunk) -> serde_json::Value {
    let mut children: Vec<_> = c.items.iter().map(|i| serde_json::json!({
        "tag": "Item", "attrs": {"name": i.name, "index": i.index.map(|n| n.to_string()).unwrap_or_else(|| "-1".into()),
            "type": i.type_code.map(|t| t.to_string()).unwrap_or_default()},
        "text": i.text,
        "children": i.children.iter().map(|(tag, text)| serde_json::json!({"tag":tag,"attrs":{},"text":text,"children":[]})).collect::<Vec<_>>(),
    })).collect();
    children.extend(c.children.iter().map(chunk_archive));
    serde_json::json!({"tag":c.name,"attrs":{"index":c.index.unwrap_or(-1).to_string()},"text":"","children":children})
}

fn as_domain(text: &str) -> Option<crate::Interval> {
    let lower = text.trim().to_ascii_lowercase();
    let (a,b) = lower.split_once(" to ").or_else(|| lower.split_once(','))?;
    let d = crate::Interval { start: parse_float_text(a.trim())?, end: parse_float_text(b.trim())? };
    d.is_finite().then_some(d)
}

fn explicit_panel_domain(text: &str) -> Option<crate::Interval> {
    text.to_ascii_lowercase().contains(" to ").then(|| as_domain(text)).flatten()
}

fn stored_interval(tree: &Chunk) -> Option<crate::Interval> {
    let [b] = tree.children.as_slice() else { return None; };
    let [i] = b.children.as_slice() else { return None; };
    let datum = i.direct_item("Interval")?;
    if let Some(value) = as_domain(&datum.text) { return Some(value); }
    let find = |k: &str| datum.children.iter().find(|(n, _)| n.eq_ignore_ascii_case(k))
        .and_then(|(_, v)| parse_float_text(v));
    let d = crate::Interval { start: find("A")?, end: find("B")? };
    d.is_finite().then_some(d)
}

fn stock_pin(guid: &str, index: usize) -> Option<&'static str> {
    if same_guid(guid, STOCK_SERIES_GUID) { ["start", "step", "count"].get(index).copied() }
    else if same_guid(guid, STOCK_RANGE_GUID) { ["domain", "steps"].get(index).copied() }
    else if same_guid(guid, STOCK_MUL_GUID) { ["a", "b"].get(index).copied() }
    else { None }
}

fn is_gh_expression(guid: &str) -> bool {
    same_guid(guid, STOCK_EXPRESSION_GUID) || same_guid(guid, STOCK_EVALUATE_GUID)
}

fn expression_literal(raw: &RawObject) -> Option<&str> {
    raw.container_items.iter().find(|(k, _)| k.eq_ignore_ascii_case("Expression"))
        .map(|(_, v)| v.as_str())
}

fn expression_param_name(p: &RawParam) -> &str {
    if !p.nickname.trim().is_empty() { return p.nickname.trim(); }
    let name = p.name.trim();
    name.get(..9).filter(|head| head.eq_ignore_ascii_case("variable "))
        .map_or(name, |_| name[9..].trim())
}

fn scalar_slot_literal(p: &RawParam) -> Option<f64> {
    if !p.sources.is_empty() || p.declared_sources.unwrap_or(0) > 0 { return None; }
    let tree = p.persistent.as_ref()?;
    let values = number_values(tree)?;
    let [value] = values.as_slice() else { return None; };
    let datum = tree.children.first()?.children.first()?.items.first()?;
    match datum.type_code {
        Some(3 | 5 | 6) => Some(*value),
        Some(4) => {
            let original = datum.text.trim().parse::<i64>().ok()?;
            ((*value as i128) == i128::from(original)).then_some(*value)
        }
        _ => None,
    }
}

struct ScalarExpression<'a> {
    slots: Vec<&'a str>,
    stored: Vec<Option<f64>>,
    used: [bool; 2],
}

fn scalar_expression(raw: &RawObject) -> Option<ScalarExpression<'_>> {
    let literal = expression_literal(raw)?;
    let [output] = raw.outputs.as_slice() else { return None; };
    if output.archive_index != Some(0) || output.has_scalar_transform || raw.inputs.len() > 2 { return None; }
    let mut guids = HashSet::new();
    if !is_guid_like(&output.instance_guid) { return None; }
    guids.insert(output.instance_guid.to_ascii_lowercase());
    let slots: Vec<_> = raw.inputs.iter().map(expression_param_name).collect();
    let valid_start = |c: u8| c.is_ascii_alphabetic() || c == b'_';
    let valid_continue = |c: u8| valid_start(c) || c.is_ascii_digit();
    if raw.inputs.iter().enumerate().any(|(i, p)| {
        let mut bytes = slots[i].bytes();
        p.archive_index != Some(i) || !is_guid_like(&p.instance_guid) ||
            !guids.insert(p.instance_guid.to_ascii_lowercase()) ||
            !bytes.next().is_some_and(valid_start) || !bytes.all(valid_continue) ||
            slots[..i].iter().any(|name| name.eq_ignore_ascii_case(slots[i]))
    }) { return None; }
    // Classify tokens; only the real shared evaluator owns precedence,
    // syntax and numeric execution. Do not run formulae with guessed values.
    let mut used = [false; 2];
    let bytes = literal.as_bytes();
    let mut pos = 0;
    while let Some(&c) = bytes.get(pos) {
        match c {
            b'0'..=b'9' | b'.' => {
                let from = pos;
                while bytes.get(pos).is_some_and(u8::is_ascii_digit) { pos += 1; }
                if bytes.get(pos) == Some(&b'.') {
                    pos += 1;
                    while bytes.get(pos).is_some_and(u8::is_ascii_digit) { pos += 1; }
                }
                if matches!(bytes.get(pos), Some(b'e' | b'E')) {
                    pos += 1;
                    if matches!(bytes.get(pos), Some(b'+' | b'-')) { pos += 1; }
                    while bytes.get(pos).is_some_and(u8::is_ascii_digit) { pos += 1; }
                }
                literal[from..pos].parse::<f64>().ok()?;
            }
            c if valid_start(c) => {
                let from = pos;
                pos += 1;
                while bytes.get(pos).is_some_and(|&c| valid_continue(c)) { pos += 1; }
                let slot = slots.iter().position(|s| s.eq_ignore_ascii_case(&literal[from..pos]))?;
                if literal[pos..].trim_start().starts_with('(') { return None; }
                used[slot] = true;
            }
            b'+' | b'-' | b'*' | b'/' | b'^' | b'(' | b')' | b' ' | b'\t' | b'\r' | b'\n' => pos += 1,
            _ => return None,
        }
    }
    if literal.trim().is_empty() { return None; }
    let stored: Vec<_> = raw.inputs.iter().map(scalar_slot_literal).collect();
    for (i, p) in raw.inputs.iter().enumerate() {
        if used[i] && (p.has_scalar_transform
            || (p.sources.is_empty() && p.declared_sources.unwrap_or(0) == 0 && stored[i].is_none())) {
            return None;
        }
    }
    Some(ScalarExpression { slots, stored, used })
}

fn archive_guid(text: &str) -> String {
    text.trim().trim_matches(['{', '}']).to_ascii_lowercase()
}

fn add_explicit_numeric_wires(raw: &mut RawObject, external: &HashMap<String, Vec<&RawExpressionWire>>) {
    let is_panel = same_guid(&raw.guid, STOCK_PANEL_GUID);
    let is_number = same_guid(&raw.guid, STOCK_NUMBER_GUID);
    let parameter = is_panel || is_number || same_guid(&raw.guid, STOCK_LINE_PARAM_GUID);
    if !parameter && raw.expression_original.is_none() && !same_guid(&raw.guid, STOCK_CULL_GUID) { return; }
    let object = archive_guid(&raw.instance_guid);
    let mut keep = Vec::new();
    let empty = Vec::new();
    let object_rows = external.get(&object).unwrap_or(&empty);
    if parameter && raw.inputs.is_empty() && !object_rows.is_empty() {
        // Standalone Number and Panel store their only input on Container.
        let name = if is_panel { "Panel" } else if is_number { "Number" } else { "Line" };
        raw.inputs.push(RawParam { archive_index: Some(0), name: name.into(),
            instance_guid: raw.instance_guid.clone(), ..RawParam::default() });
    }
    let count = raw.inputs.len();
    for (i, input) in raw.inputs.iter_mut().enumerate() {
        let port = archive_guid(&input.instance_guid);
        let slot = input.slot(i);
        let port_rows = if port == object { &empty } else { external.get(&port).unwrap_or(&empty) };
        for (row, via_port) in port_rows.iter().map(|row| (*row, true)).chain(object_rows.iter().filter_map(|row| {
            let index = row.target_index.as_deref().map(str::trim).and_then(|n| n.parse::<usize>().ok());
            let unindexed = row.target_index.is_none() && count == 1;
            (index == Some(slot) || unindexed).then_some((*row, false))
        })) {
            let index = row.target_index.as_deref().map(str::trim).and_then(|n| n.parse::<usize>().ok());
            let source_index = row.source_index.as_deref().map(str::trim).and_then(|n| n.parse::<usize>().ok());
            input.sources.push(RawSource {
                guid: row.source_guid.clone(), source_index, external: true,
                invalid_endpoint: (via_port && row.target_index.is_some() && index != Some(slot))
                    || (row.source_index.is_some() && source_index.is_none()),
            });
        }
        if port != object { keep.extend(port_rows.iter().map(|row| (**row).clone())); }
    }
    keep.extend(object_rows.iter().map(|row| (**row).clone()));
    if parameter && !keep.is_empty() { raw.has_live_source = true; }
    raw.expression_external_wires = keep;
}

fn normalize_key(text: &str) -> String {
    text.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

fn is_guid_like(text: &str) -> bool {
    let t = text.trim();
    t.len() >= 8
        && t.chars().all(|c| c.is_ascii_hexdigit() || c == '-')
        && t.contains('-')
}

fn find_chunk<'a>(chunk: &'a Chunk, name: &str) -> Option<&'a Chunk> {
    if chunk.name.eq_ignore_ascii_case(name) {
        return Some(chunk);
    }
    for child in &chunk.children {
        if let Some(found) = find_chunk(child, name) {
            return Some(found);
        }
    }
    None
}

fn collect_chunks<'a>(chunk: &'a Chunk, name: &str, out: &mut Vec<&'a Chunk>) {
    if chunk.name.eq_ignore_ascii_case(name) {
        out.push(chunk);
    }
    for child in &chunk.children {
        collect_chunks(child, name, out);
    }
}

fn search_item<'a>(chunk: &'a Chunk, name: &str, skip: &[&str]) -> Option<&'a Item> {
    if let Some(item) = chunk.direct_item(name) {
        return Some(item);
    }
    for child in &chunk.children {
        if skip.iter().any(|s| child.name.eq_ignore_ascii_case(s)) {
            continue;
        }
        if let Some(found) = search_item(child, name, skip) {
            return Some(found);
        }
    }
    None
}

fn collect_items<'a>(chunk: &'a Chunk, name: &str, out: &mut Vec<&'a Item>) {
    for item in &chunk.items {
        if item.name.eq_ignore_ascii_case(name) {
            out.push(item);
        }
    }
    for child in &chunk.children {
        collect_items(child, name, out);
    }
}

fn item_text(chunk: &Chunk, name: &str, skip: &[&str]) -> String {
    search_item(chunk, name, skip)
        .map(|i| i.text.trim().to_string())
        .unwrap_or_default()
}

fn parse_bool_text(text: &str) -> Option<bool> {
    match text.trim().to_ascii_lowercase().as_str() {
        "true" | "1" | "yes" => Some(true),
        "false" | "0" | "no" => Some(false),
        _ => None,
    }
}

fn parse_float_text(text: &str) -> Option<f64> {
    text.trim().parse::<f64>().ok()
}

fn panel_float(text: &str) -> Option<f64> {
    if text.contains(['\r', '\n']) { return None; }
    parse_float_text(text).filter(|value| value.is_finite())
}

fn extract_pivot(obj: &Chunk, index: usize) -> [f64; 2] {
    if let Some(attrs) = find_chunk(obj, "Attributes") {
        if let Some(pivot) = attrs.direct_item("Pivot") {
            let mut x: Option<f64> = None;
            let mut y: Option<f64> = None;
            for (tag, val) in &pivot.children {
                if tag.eq_ignore_ascii_case("X") {
                    x = parse_float_text(val);
                } else if tag.eq_ignore_ascii_case("Y") {
                    y = parse_float_text(val);
                }
            }
            if x.is_none() {
                x = pivot
                    .attrs
                    .iter()
                    .find(|(k, _)| k.eq_ignore_ascii_case("X"))
                    .and_then(|(_, v)| parse_float_text(v));
            }
            if y.is_none() {
                y = pivot
                    .attrs
                    .iter()
                    .find(|(k, _)| k.eq_ignore_ascii_case("Y"))
                    .and_then(|(_, v)| parse_float_text(v));
            }
            if x.is_none() || y.is_none() {
                let nums: Vec<f64> = pivot
                    .text
                    .split(|c: char| c == ',' || c == ';' || c.is_whitespace())
                    .filter_map(parse_float_text)
                    .collect();
                if nums.len() >= 2 {
                    return [nums[0], nums[1]];
                }
            }
            if let (Some(x), Some(y)) = (x, y) {
                return [x, y];
            }
        }
    }
    [index as f64 * 220.0, index as f64 * 40.0]
}

fn stock_divide_input(name: &str, nick: &str, index: usize) -> Option<&'static str> {
    [name, nick].into_iter().find_map(|label| match normalize_key(label).as_str() {
        "curve" | "c" => Some("curve"),
        "count" | "n" => Some("count"),
        "kinks" | "k" => Some("gh_divide_kinks"),
        _ => None,
    }).or_else(|| if name.trim().is_empty() && nick.trim().is_empty() {
        ["curve", "count", "gh_divide_kinks"].get(index).copied()
    } else { None })
}

fn stock_divide_output(name: &str, nick: &str, index: usize) -> Option<&'static str> {
    let by_label = |label: &str| match label.trim() {
        "t" => Some("gh_divide_parameters"),
        "T" => Some("gh_divide_tangents"),
        label => match normalize_key(label).as_str() {
            "points" | "p" => Some("points"),
            "tangents" => Some("gh_divide_tangents"),
            "parameters" => Some("gh_divide_parameters"),
            _ => None,
        },
    };
    by_label(name).or_else(|| by_label(nick)).or_else(|| if name.trim().is_empty() && nick.trim().is_empty() {
        ["points", "gh_divide_tangents", "gh_divide_parameters"].get(index).copied()
    } else { None })
}

fn stock_divide_scalar(param: &Chunk) -> Option<Result<String, &'static str>> {
    const INVALID: &str = "Stock Divide expects one stored scalar, not a Grasshopper data tree.";
    let scalar = |i: &Item| if i.children.is_empty() && !i.text.trim().is_empty() {
        Ok(i.text.trim().to_owned())
    } else { Err(INVALID) };
    for label in ["Value", "StaticValue", "Default", "Amount", "Current", "State"] {
        if let Some(value) = param.direct_item(label) { return Some(scalar(value)); }
    }
    let tree = find_chunk(param, "PersistentData")?;
    let mut branches = Vec::new();
    collect_chunks(tree, "Branch", &mut branches);
    if branches.len() > 1 { return Some(Err(INVALID)); }
    let leaf = branches.first().copied().unwrap_or(tree);
    let mut records = Vec::new();
    collect_chunks(leaf, "Item", &mut records);
    if records.len() > 1 { return Some(Err(INVALID)); }
    let declared = leaf.direct_item("Count").and_then(|i| i.text.trim().parse::<usize>().ok());
    if declared.is_some_and(|n| n > 1) { return Some(Err(INVALID)); }
    let mut values = Vec::new();
    for label in ["Value", "Number", "Boolean"] { collect_items(leaf, label, &mut values); }
    match values.as_slice() {
        [v] => Some(scalar(v)),
        [] if declared == Some(0) || (tree.children.is_empty() && tree.items.is_empty()) => None,
        _ => Some(Err(INVALID)),
    }
}

fn extract_params(obj: &Chunk, side: &str, stock_divide: bool, standalone_input: bool) -> Vec<RawParam> {
    let mut parts: Vec<&Chunk> = Vec::new();
    if let Some(container) = find_chunk(obj, side) {
        parts.extend(container.children.iter().filter(|child| matches!(
            child.name.to_ascii_lowercase().as_str(), "param" | "parameter" | "input" | "output"
        )));
    }
    if parts.is_empty() {
        let names = if side == "Inputs" { ["param_input", "InputParam"] } else { ["param_output", "OutputParam"] };
        let container = obj.children.iter().find(|c| c.name.eq_ignore_ascii_case("Container")).unwrap_or(obj);
        let params = container.children.iter()
            .find(|c| c.name.eq_ignore_ascii_case("ParameterData"))
            .unwrap_or(container);
        parts.extend(params.children.iter().filter(|c| names.iter().any(|n| c.name.eq_ignore_ascii_case(n))));
        if standalone_input && parts.is_empty() && container.direct_item("Source").is_some() {
            // Stock Number and Panel's implicit source lives on Container.
            parts.push(container);
        }
    }
    parts.sort_by_key(|c| c.index.unwrap_or(i32::MAX));
    let mut params = Vec::new();
    for child in parts {
        let name = item_text(child, "Name", &[]);
        let nickname = item_text(child, "NickName", &[]);
        let instance_guid = item_text(child, "InstanceGuid", &[]);
        // Sources: every `Source` item in the param, paired with the
        // `SourceIndex` item carrying the same index attribute (or the
        // same position in the list of index items).
        let mut source_items: Vec<&Item> = Vec::new();
        collect_items(child, "Source", &mut source_items);
        let mut index_items: Vec<&Item> = Vec::new();
        collect_items(child, "SourceIndex", &mut index_items);
        let mut sources = Vec::new();
        for (i, sitem) in source_items.iter().enumerate() {
            let index_item = sitem.index.and_then(|sidx| index_items.iter().find(|it| it.index == Some(sidx)).copied())
                .or_else(|| index_items.get(i).copied().filter(|item| sitem.index.is_none() || item.index.is_none()));
            let source_index = index_item.and_then(|item| item.text.trim().parse::<usize>().ok());
            for token in sitem
                .text
                .split(|c: char| c.is_whitespace() || c == ',' || c == ';')
                .filter(|t| !t.is_empty())
            {
                sources.push(RawSource {
                    guid: token.trim().to_string(),
                    source_index,
                    invalid_endpoint: index_item.is_some() && source_index.is_none(),
                    external: false,
                });
            }
        }
        let archive_index = child.index.and_then(|i| usize::try_from(i).ok());
        let declared_sources = child.direct_item("SourceCount").and_then(|i| i.text.trim().parse().ok());
        // Keep authored record ordering *and* explicit indices; resolved
        // executable wires may normalize identities or collapse duplicates.
        let source_records = child.items.iter().filter(|i| matches!(i.name.to_ascii_lowercase().as_str(), "source" | "sourceindex"))
            .map(|i| (i.name.clone(), i.index, i.text.clone())).collect();
        let stock_divide_scalar = if stock_divide && matches!(
            stock_divide_input(&name, &nickname, archive_index.unwrap_or(params.len())), Some("count" | "gh_divide_kinks")
        ) { stock_divide_scalar(child) } else { None };
        let has_scalar_transform = child.items.iter().any(|item| {
            match normalize_key(&item.name).as_str() {
                "datamapping" | "mapping" => !matches!(normalize_key(&item.text).as_str(), "" | "0" | "none"),
                "expression" => !item.text.trim().is_empty(),
                "reverse" | "simplify" | "flatten" | "graft" => parse_bool_text(&item.text) == Some(true),
                _ => false,
            }
        });
        params.push(RawParam {
            archive_index,
            name,
            nickname,
            instance_guid,
            embedded_source_count: sources.len(),
            sources,
            declared_sources,
            source_records,
            stock_divide_scalar,
            persistent: find_chunk(child, "PersistentData").cloned(),
            has_scalar_transform,
            invert_booleans: child.direct_item("InvertBooleans")
                .and_then(|item| parse_bool_text(&item.text)) == Some(true),
        });
    }
    params
}

fn extract_slider(obj: &Chunk, container: &Chunk) -> Option<SliderData> {
    let slider_chunk = find_chunk(obj, "Slider");
    let scope: &Chunk = slider_chunk.unwrap_or(container);
    let get = |names: &[&str]| -> Option<f64> {
        for n in names {
            let text = item_text(scope, n, &["Inputs", "Outputs"]);
            if let Some(v) = parse_float_text(&text) {
                return Some(v);
            }
        }
        None
    };
    let value = get(&["Value"]);
    let min = get(&["MinValue", "Min", "Minimum", "ValMin"]);
    let max = get(&["MaxValue", "Max", "Maximum", "ValMax"]);
    let decimals = get(&["Decimals", "DecimalPlaces"]);
    let type_text = item_text(scope, "Type", &["Inputs", "Outputs"]);
    let native_interval = scope.direct_item("Interval").and_then(|i| i.text.trim().parse::<i32>().ok());
    if value.is_none() && slider_chunk.is_none() {
        return None;
    }
    let low = type_text.trim().to_ascii_lowercase();
    let is_integer = if let Some(interval) = native_interval {
        interval == 1
    } else { match decimals {
        Some(d) => d == 0.0,
        None => {
            low == "0"
                || (low.contains("int") && !low.contains("float") && !low.contains("point"))
        }
    }};
    Some(SliderData {
        value,
        min,
        max,
        decimals,
        type_text,
        is_integer,
    })
}

fn extract_group_members(obj: &Chunk) -> Vec<String> {
    let mut members = Vec::new();
    if let Some(chunk) = find_chunk(obj, "Members") {
        fn collect_items_text(chunk: &Chunk, out: &mut Vec<String>) {
            for item in &chunk.items {
                for token in item
                    .text
                    .split(|c: char| c.is_whitespace() || c == ',' || c == ';')
                    .filter(|t| !t.is_empty())
                {
                    if is_guid_like(token) {
                        out.push(token.trim().to_string());
                    }
                }
            }
            for child in &chunk.children {
                collect_items_text(child, out);
            }
        }
        collect_items_text(chunk, &mut members);
    }
    members
}

fn extract_raw_object(obj: &Chunk, index: usize) -> RawObject {
    let container_owned: Chunk = obj
        .children
        .iter()
        .find(|c| c.name.eq_ignore_ascii_case("Container"))
        .cloned()
        .unwrap_or_else(|| obj.clone());
    let container: &Chunk = &container_owned;
    let skip = ["Inputs", "Outputs"];
    let name = {
        let n = item_text(container, "Name", &skip);
        if n.is_empty() {
            item_text(obj, "Name", &skip)
        } else {
            n
        }
    };
    let nickname = {
        let n = item_text(container, "NickName", &skip);
        if n.is_empty() {
            item_text(obj, "NickName", &skip)
        } else {
            n
        }
    };
    let guid = {
        let g = item_text(container, "GUID", &skip);
        if g.is_empty() {
            item_text(obj, "GUID", &skip)
        } else {
            g
        }
    };
    let instance_guid = {
        let g = item_text(container, "InstanceGuid", &skip);
        if g.is_empty() {
            item_text(obj, "InstanceGuid", &[])
        } else {
            g
        }
    };
    let slider = extract_slider(obj, container);
    let panel_text = search_item(container, "UserText", &skip).map(|item| item.text.clone());
    let bool_value = {
        let toggle_scope = find_chunk(obj, "Toggle").unwrap_or(container);
        let text = item_text(toggle_scope, "Value", &skip);
        parse_bool_text(&text)
    };
    let container_items: Vec<(String, String)> = container
        .items
        .iter()
        .map(|i| (i.name.clone(), i.text.clone()))
        .collect();
    let stock_divide = stock_divide_guid(&guid);
    let standalone_input = same_guid(&guid, STOCK_PANEL_GUID) || same_guid(&guid, STOCK_NUMBER_GUID);
    let expression_original = is_gh_expression(&guid).then(|| chunk_archive(obj));

    let panel_multiline = container.direct_item("Multiline").or_else(|| {
        container.children.iter().find(|c| c.name.eq_ignore_ascii_case("PanelProperties"))
            .and_then(|properties| properties.direct_item("Multiline"))
    }).and_then(|item| parse_bool_text(&item.text));
    let cull_original = same_guid(&guid, STOCK_CULL_GUID).then(|| chunk_archive(obj));
    RawObject {
        index,
        name: if name.is_empty() {
            format!("Component{index}")
        } else {
            name
        },
        nickname,
        guid,
        instance_guid,
        pivot: extract_pivot(obj, index),
        inputs: extract_params(obj, "Inputs", stock_divide, standalone_input),
        outputs: extract_params(obj, "Outputs", false, false),
        slider,
        panel_text,
        panel_multiline,
        cull_original,
        expression_original,
        expression_external_wires: Vec::new(),
        persistent: container.children.iter().find(|c| c.name.eq_ignore_ascii_case("PersistentData")).cloned(),
        has_live_source: container.direct_item("Source").is_some()
            || container.direct_item("SourceCount").and_then(|i| i.text.trim().parse::<usize>().ok()).is_some_and(|n| n > 0),
        bool_value,
        group_members: extract_group_members(obj),
        container_items,
    }
}

// ---------------------------------------------------------------------------
// Component mapping
// ---------------------------------------------------------------------------

fn map_component_kind(norm: &str) -> Option<&'static str> {
    // Exact (normalized) Grasshopper names first.
    let exact: Option<&'static str> = match norm {
        "numberslider" | "ghnumberslider" | "slider" => return None, // handled specially
        "booleantoggle" => return None,                               // handled specially
        "constructpoint" => Some("math.make_vec3"),
        "deconstructpoint" | "deconstructvector" | "deconstruct" => Some("math.break_vec3"),
        "line" | "line2points" | "linesdl" => Some("curve.line"),
        "circle" => Some("curve.circle"),
        "rectangle" => Some("curve.rectangle"),
        "polygon" => Some("curve.polygon"),
        "arc" => Some("curve.arc"),
        "helix" => Some("curve.helix"),
        "centerbox" | "box" => Some("solid.box"),
        "sphere" => Some("solid.sphere"),
        "cylinder" => Some("solid.cylinder"),
        "cone" => Some("solid.cone"),
        "torus" => Some("solid.torus"),
        "extrude" => Some("solid.extrude"),
        "loft" => Some("nurbs.loft"),
        "pipe" => Some("solid.pipe"),
        "sweep1" => Some("nurbs.sweep1"),
        "sweep2" => Some("nurbs.sweep2"),
        "move" => Some("transform.move"),
        "rotate" => Some("transform.rotate_axis"),
        "scale" => Some("transform.scale"),
        "mirror" => Some("transform.mirror"),
        "series" => Some("list.series"),
        "range" => Some("list.range"),
        "cullpattern" => Some("list.cull_pattern"),
        "dispatch" => Some("list.dispatch"),
        "shiftlist" => Some("list.shift"),
        "weave" => Some("list.weave"),
        "jitter" => Some("list.jitter"),
        "sublist" => Some("list.sub_list"),
        "addition" | "add" => Some("math.add"),
        "subtraction" | "subtract" => Some("math.sub"),
        "multiplication" | "multiply" => Some("math.mul"),
        "division" | "divide" => Some("math.div"),
        "power" | "exponent" => Some("math.pow"),
        "remapnumbers" => Some("math.remap"),
        "voronoi" | "voronoi2d" => Some("curve.voronoi_2d"),
        "delaunaymesh" | "delaunay" => Some("solid.delaunay_mesh"),
        "boundarysurfaces" | "boundaries" => Some("nurbs.planar_trimmed"),
        "solidunion" => Some("solid.boolean_union"),
        "soliddifference" => Some("solid.boolean_difference"),
        "solidintersection" => Some("solid.boolean_intersection"),
        "surfaceclosestpoint" => Some("curve.pull_to_srf"),
        "contour" => Some("curve.contour"),
        "section" => Some("curve.section"),
        "dividecurve" | "dividecurvebycount" => Some("list.curve_divide"),
        "interpolate" => Some("list.nurbs_from_points"),
        "polyline" => Some("list.polyline_from_points"),
        "plane" => Some("input.plane"),
        "revolve" | "spin" => Some("nurbs.revolve"),
        "planarsurface" => Some("nurbs.planar_trimmed"),
        "networksurface" => Some("nurbs.network_srf"),
        "blendsurface" => Some("nurbs.blend_srf"),
        "trimsurface" | "trimmedsurface" => Some("nurbs.trim_srf"),
        "offsetsurface" => Some("nurbs.offset_shell"),
        "offsetcurve" => Some("nurbs.offset_curve"),
        "filletedge" => Some("solid.fillet_edge"),
        "chamferedge" => Some("solid.chamfer_edge"),
        "shell" => Some("solid.shell"),
        "merge" => Some("transform.merge"),
        "pointattractor" => Some("math.attractor_field"),
        "perpendicularframes" | "perpendicularframe" | "perpframes" => Some("nurbs.perp_frames"),
        "extractisocurve" => Some("curve.extract_isocurve"),
        "linearsarray" | "lineararray" => Some("transform.linear_array"),
        "polararray" => Some("transform.polar_array"),
        "twist" => Some("transform.twist"),
        "bend" => Some("transform.bend"),
        "taper" => Some("transform.taper"),
        "stretch" => Some("transform.stretch"),
        "orient" => Some("transform.orient"),
        "reverse" | "reverselist" => Some("list.sub_list"),
        _ => None,
    };
    if exact.is_some() {
        return exact;
    }
    // Explicitly unmapped Grasshopper helpers.
    if norm.contains("deconstructplane") || norm == "panel" || norm.contains("ghpanel") {
        return None;
    }
    // Keyword variants (e.g. "Voronoi (2D)", "Line 2Points").
    if norm.contains("deconstruct") {
        return Some("math.break_vec3");
    }
    if norm.contains("boundarysurface") || norm.contains("boundaries") {
        return Some("nurbs.planar_trimmed");
    }
    if norm.contains("closestpoint") && norm.contains("surface") {
        return Some("curve.pull_to_srf");
    }
    if norm.contains("solidunion") || norm == "union" {
        return Some("solid.boolean_union");
    }
    if norm.contains("soliddifference") || norm == "difference" {
        return Some("solid.boolean_difference");
    }
    if norm.contains("solidintersection") || norm == "intersection" {
        return Some("solid.boolean_intersection");
    }
    if norm.contains("dividecurve") {
        return Some("list.curve_divide");
    }
    if norm.contains("remapnumber") || norm == "remap" {
        return Some("math.remap");
    }
    if norm.contains("cullpattern") {
        return Some("list.cull_pattern");
    }
    if norm.contains("shiftlist") {
        return Some("list.shift");
    }
    if norm.contains("sublist") {
        return Some("list.sub_list");
    }
    if norm.contains("sweep1") {
        return Some("nurbs.sweep1");
    }
    if norm.contains("sweep2") {
        return Some("nurbs.sweep2");
    }
    if norm.contains("voronoi") {
        return Some("curve.voronoi_2d");
    }
    if norm.contains("delaunay") {
        return Some("solid.delaunay_mesh");
    }
    if norm.contains("interpolate") {
        return Some("list.nurbs_from_points");
    }
    if norm.contains("polyline") {
        return Some("list.polyline_from_points");
    }
    if norm.contains("offsetcurve") {
        return Some("nurbs.offset_curve");
    }
    if norm.contains("fillet") {
        return Some("solid.fillet_edge");
    }
    if norm.contains("chamfer") {
        return Some("solid.chamfer_edge");
    }
    if norm.contains("networksurface") {
        return Some("nurbs.network_srf");
    }
    if norm.contains("blendsurface") {
        return Some("nurbs.blend_srf");
    }
    if norm.contains("trimsurface") || norm.contains("trimmedsurface") {
        return Some("nurbs.trim_srf");
    }
    if norm.contains("centerbox") || norm == "box" {
        return Some("solid.box");
    }
    if norm.contains("perpendicularframe") || norm.contains("perpframe") {
        return Some("nurbs.perp_frames");
    }
    if norm.contains("pointattractor") {
        return Some("math.attractor_field");
    }
    if norm.contains("extractisocurve") || norm.contains("extractisoline") {
        return Some("curve.extract_isocurve");
    }
    None
}

// ---------------------------------------------------------------------------
// Pin matching
// ---------------------------------------------------------------------------

fn pin_candidates(key: &str) -> Vec<&'static str> {
    match key {
        "a" => vec!["a", "list_a", "start"],
        "b" => vec!["b", "list_b", "end"],
        "x" => vec!["x", "width", "start"],
        "y" => vec!["y", "depth"],
        "z" => vec!["z", "height"],
        "geometry" | "g" | "geo" | "shape" | "shapes" | "brep" | "mesh" | "solid" => {
            vec!["geometry", "a", "brep", "surface", "points", "values"]
        }
        "surface" | "srf" => vec!["geometry", "surface", "brep", "srf_a", "curve", "a"],
        "curve" => vec!["curve", "curves", "outer_curve", "profile", "rail", "points"],
        "curves" | "profiles" => vec!["curves", "profiles", "curve", "u_curves", "outer_curve"],
        "profile" => vec!["profile", "curve", "curves"],
        "rail" => vec!["rail", "rail1", "curve"],
        "rails" => vec!["rail1", "rail2", "rail", "curves"],
        "points" | "point" | "pts" | "pt" | "vertex" | "vertices" => {
            vec!["points", "point", "attractors", "curve", "center", "start", "origin", "geometry"]
        }
        "center" | "centre" | "c" => vec!["center", "base", "origin", "centre"],
        "base" => vec!["base", "center", "origin"],
        "origin" => vec!["origin", "center", "base", "axis_origin"],
        "plane" => vec!["plane", "origin", "center", "base", "axis_origin", "normal"],
        "axis" => vec!["axis", "axis_dir", "axis_origin"],
        "xaxis" => vec!["normal", "axis_dir", "axis", "x_axis"],
        "yaxis" => vec!["normal", "axis_dir", "axis", "y_axis"],
        "radius" | "r" => vec!["radius", "major_radius"],
        "majorradius" => vec!["major_radius", "radius"],
        "minorradius" => vec!["minor_radius", "radius"],
        "height" | "h" => vec!["height"],
        "width" | "w" => vec!["width"],
        "depth" | "d" => vec!["depth"],
        "xsize" | "xlength" => vec!["width"],
        "ysize" | "ylength" => vec!["depth"],
        "zsize" | "zlength" => vec!["height"],
        "length" | "l" => vec!["height", "width", "length"],
        "vector" | "translation" | "v" | "direction" | "dir" => {
            vec!["offset", "direction", "factor", "axis_dir"]
        }
        "start" => vec!["start", "a"],
        "end" => vec!["end", "b"],
        "pointa" | "startpoint" => vec!["start", "center", "origin", "a"],
        "pointb" | "endpoint" => vec!["end", "center", "origin", "b"],
        "factor" | "scalefactor" => vec!["factor", "strength"],
        "amount" => vec!["strength", "factor", "radius"],
        "angle" | "degrees" | "deg" | "rotation" | "angledegrees" | "angleradians" => {
            vec!["angle_deg", "angle", "degrees"]
        }
        "anglestart" | "startangle" => vec!["start_deg", "start"],
        "angleend" | "endangle" => vec!["end_deg", "end"],
        "count" | "n" | "numberofpoints" => vec!["count", "segments", "sides"],
        "segments" | "segmentcount" => vec!["segments", "count"],
        "sides" => vec!["sides", "count", "segments"],
        "steps" => vec!["count", "segments", "step"],
        "step" => vec!["step", "offset"],
        "pattern" => vec!["pattern"],
        "list" => vec!["points", "values", "curves", "curve", "geometry"],
        "numbers" | "number" => vec!["value", "values", "points"],
        "value" => vec!["value", "values"],
        "values" => vec!["values", "value", "points"],
        "result" => vec!["result", "value"],
        "offset" => vec!["offset", "step", "amount"],
        "shift" => vec!["offset", "step"],
        "wrap" => vec!["wrap"],
        "seed" => vec!["seed"],
        "interval" | "distance" | "spacing" => vec!["distance", "step", "interval"],
        "domain" => vec!["start", "value", "in_min"],
        "sourcedomain" => vec!["in_min", "start"],
        "targetdomain" | "destinationdomain" | "outdomain" => vec!["out_min", "end"],
        "min" | "minimum" => vec!["min", "in_min", "start"],
        "max" | "maximum" => vec!["max", "in_max", "end"],
        "closed" | "close" => vec!["closed"],
        "cap" => vec!["cap"],
        "thickness" => vec!["thickness", "minor_radius"],
        "attractors" | "attractor" => vec!["attractors", "points"],
        "bounds" => vec!["bounds_min", "points", "a"],
        "outerboundary" | "boundarycurve" => vec!["outer_curve", "curve"],
        _ => Vec::new(),
    }
}

fn substring_candidates(key: &str, out: &mut Vec<&'static str>) {
    let push = |out: &mut Vec<&'static str>, cands: &[&'static str]| {
        for c in cands {
            if !out.contains(c) {
                out.push(c);
            }
        }
    };
    if key.contains("radius") {
        push(out, &["radius", "major_radius"]);
    }
    if key.contains("start") && key.contains("angle") {
        push(out, &["start_deg"]);
    } else if key.contains("end") && key.contains("angle") {
        push(out, &["end_deg"]);
    } else if key.contains("angle") {
        push(out, &["angle_deg"]);
    }
    if key.contains("height") {
        push(out, &["height"]);
    }
    if key.contains("width") {
        push(out, &["width"]);
    }
    if key.contains("depth") {
        push(out, &["depth"]);
    }
    if key.contains("count") {
        push(out, &["count", "segments", "sides"]);
    }
    if key.contains("segment") {
        push(out, &["segments"]);
    }
    if key.contains("center") || key.contains("centre") {
        push(out, &["center", "base"]);
    }
    if key.contains("origin") {
        push(out, &["origin", "center"]);
    }
    if key.contains("start") {
        push(out, &["start"]);
    }
    if key.contains("end") {
        push(out, &["end"]);
    }
    if key.contains("factor") {
        push(out, &["factor"]);
    }
    if key.contains("plane") {
        push(out, &["plane", "origin", "center"]);
    }
    if key.contains("point") {
        push(out, &["points", "point"]);
    }
    if key.contains("curve") {
        push(out, &["curve", "curves"]);
    }
    if key.contains("surface") {
        push(out, &["geometry", "surface"]);
    }
    if key.contains("geometry") || key.contains("brep") || key.contains("mesh") {
        push(out, &["geometry", "brep"]);
    }
    if key.contains("distance") {
        push(out, &["distance"]);
    }
    if key.contains("pattern") {
        push(out, &["pattern"]);
    }
    if key.contains("vector") {
        push(out, &["offset", "direction"]);
    }
    if key.contains("direction") {
        push(out, &["direction", "offset"]);
    }
    if key.contains("list") {
        push(out, &["points", "values"]);
    }
    if key.contains("value") {
        push(out, &["value", "values"]);
    }
    if key.contains("source") && key.contains("domain") {
        push(out, &["in_min", "start"]);
    }
    if (key.contains("target") || key.contains("destination")) && key.contains("domain") {
        push(out, &["out_min", "end"]);
    }
}

fn find_pin(available: &[String], name: &str, nickname: &str, index: usize) -> Option<String> {
    let norm_name = normalize_key(name);
    let norm_nick = normalize_key(nickname);
    // Exact (normalized) match on name, then nickname.
    for target in [&norm_name, &norm_nick] {
        if target.is_empty() {
            continue;
        }
        if let Some(pin) = available
            .iter()
            .find(|p| normalize_key(p) == *target)
        {
            return Some(pin.clone());
        }
    }
    // Synonym tables on name, then nickname.
    for key in [&norm_name, &norm_nick] {
        for cand in pin_candidates(key) {
            if let Some(pin) = available.iter().find(|p| p.as_str() == cand) {
                return Some(pin.clone());
            }
        }
    }
    // Substring heuristics on name, then nickname.
    for key in [&norm_name, &norm_nick] {
        let mut cands: Vec<&'static str> = Vec::new();
        substring_candidates(key, &mut cands);
        for cand in cands {
            if let Some(pin) = available.iter().find(|p| p.as_str() == cand) {
                return Some(pin.clone());
            }
        }
    }
    // Positional fallback: Grasshopper parameter order usually matches
    // the catalog pin order of the mapped kind.
    available.get(index).cloned()
}

fn output_pin_ids(spec: &NodeSpec) -> Vec<String> {
    spec.outputs.iter().map(|p| p.id.clone()).collect()
}

fn input_pin_ids(spec: &NodeSpec) -> Vec<String> {
    spec.inputs.iter().map(|p| p.id.clone()).collect()
}

// ---------------------------------------------------------------------------
// Graph building
// ---------------------------------------------------------------------------

struct BuiltNode {
    raw: RawObject,
    node_id: String,
    kind: String,
    mapped: bool,
    number_tree: Option<Vec<TreeBranch<f64>>>,
}

fn snake_key(name: &str) -> String {
    let mut out = String::new();
    for ch in name.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
        } else if !out.is_empty() && !out.ends_with('_') {
            out.push('_');
        }
    }
    out.trim_matches('_').to_string()
}

fn build_report(archive: &Chunk, source_format: String, external_wires: &[RawExpressionWire]) -> Result<GhImportReport, String> {
    let mut warnings: Vec<String> = Vec::new();

    // Locate the DefinitionObjects chunk; fall back to any Object chunks.
    let objects: Vec<&Chunk> = match find_chunk(archive, "DefinitionObjects") {
        Some(defs) => defs
            .children
            .iter()
            .filter(|c| c.name.eq_ignore_ascii_case("Object"))
            .collect(),
        None => {
            let mut found = Vec::new();
            collect_chunks(archive, "Object", &mut found);
            found
        }
    };

    let catalog: HashMap<String, NodeSpec> = node_catalog()
        .into_iter()
        .map(|s| (s.kind.clone(), s))
        .collect();

    let total_components = objects.len();
    let mut groups_imported = 0usize;
    let mut built: Vec<BuiltNode> = Vec::new();
    let mut used_ids: HashSet<String> = HashSet::new();

    let mut panel_fallback_warnings: Vec<(String, usize)> = Vec::new();
    let mut expression_wires = HashMap::<String, Vec<&RawExpressionWire>>::new();
    for wire in external_wires {
        expression_wires.entry(archive_guid(&wire.target_guid)).or_default().push(wire);
    }
    for (i, obj_chunk) in objects.iter().enumerate() {
        let mut raw = extract_raw_object(obj_chunk, i);
        add_explicit_numeric_wires(&mut raw, &expression_wires);
        let norm = normalize_key(&raw.name);
        if norm == "group" {
            groups_imported += 1;
            continue;
        }

        let is_slider_name = norm.contains("slider");
        let is_toggle_name = norm.contains("booleantoggle") || norm == "toggle";
        let is_panel = norm == "panel" || norm.contains("ghpanel");

        let number = same_guid(&raw.guid, STOCK_NUMBER_GUID);
        let (tree, literal) = if number && number_literal_is_unmodified(&raw) {
            let mut markers = number_tree_markers(&raw);
            let marker = markers.next().map(str::trim);
            // Identical records have one interpretation. Keep all records
            // as provenance, and don't choose between conflicting versions.
            let tree = if markers.all(|other| Some(other.trim()) == marker) && catalog.contains_key("input.float_tree") {
                raw.persistent.as_ref().and_then(|data| number_tree(data, marker))
            } else { None };
            let literal = if marker.is_none() { raw.persistent.as_ref().and_then(standalone_number_values) }
                else { None };
            (tree, literal)
        } else { (None, None) };
        let panel = if same_guid(&raw.guid, STOCK_PANEL_GUID) && !raw.has_live_source && raw.persistent.is_none() {
            raw.panel_text.as_deref()
        } else { None };
        let (kind, mapped): (String, bool) = if is_gh_expression(&raw.guid) {
            if same_guid(&raw.guid, STOCK_EXPRESSION_GUID) && catalog.contains_key(SCALAR_EXPRESSION_KIND)
                && scalar_expression(&raw).is_some() {
                (SCALAR_EXPRESSION_KIND.to_string(), true)
            } else {
                (FALLBACK_KIND.to_string(), false)
            }
        } else if tree.is_some() {
            ("input.float_tree".to_string(), true)
        } else if let Some(values) = &literal {
            let kind = if values.len() == 1 { "input.float_literal" } else { "input.float_list" };
            (kind.to_string(), true)
        } else if panel.and_then(explicit_panel_domain).is_some() {
            ("math.construct_domain".to_string(), true)
        } else if panel.and_then(panel_float).is_some() {
            ("input.float_literal".to_string(), true)
        } else if same_guid(&raw.guid, STOCK_RANGE_GUID) {
            ("list.domain_range".to_string(), true)
        } else if same_guid(&raw.guid, STOCK_SERIES_GUID) {
            ("list.series".to_string(), true)
        } else if same_guid(&raw.guid, STOCK_MUL_GUID) {
            ("math.mul".to_string(), true)
        } else if same_guid(&raw.guid, STOCK_CULL_GUID) {
            let supported = !raw.inputs.iter().chain(&raw.outputs).any(|p| p.has_scalar_transform)
                && raw.inputs.iter().flat_map(|p| &p.sources).filter(|s| s.external).count() == raw.expression_external_wires.len()
                && cull_pattern_input(&raw).is_none_or(|p| !p.sources.is_empty()
                    || p.persistent.as_ref().is_none_or(|tree| cull_mask(tree).is_some()));
            if supported { ("list.cull_bool_points".to_string(), true) }
            else { (FALLBACK_KIND.to_string(), false) }
        } else if same_guid(&raw.guid, STOCK_LINE_PARAM_GUID) {
            if internalized_stock_line(&raw).is_some() { ("curve.line".to_string(), true) }
            else { (FALLBACK_KIND.to_string(), false) }
        } else if stock_divide_guid(&raw.guid) {
            ("list.curve_divide".to_string(), true)
        } else if is_slider_name && raw.slider.is_some() {
            let slider = raw.slider.as_ref().unwrap();
            if slider.is_integer {
                ("input.int_slider".to_string(), true)
            } else {
                ("input.float_slider".to_string(), true)
            }
        } else if is_toggle_name {
            ("input.bool_toggle".to_string(), true)
        } else if !is_panel {
            match map_component_kind(&norm) {
                Some(k) if catalog.contains_key(k) => (k.to_string(), true),
                _ => (FALLBACK_KIND.to_string(), false),
            }
        } else {
            (FALLBACK_KIND.to_string(), false)
        };

        // Node id: the component InstanceGuid when usable, else gh_obj_<i>.
        let mut node_id = {
            let g = raw.instance_guid.trim();
            if !g.is_empty() {
                g.trim_matches(|c| c == '{' || c == '}').to_string()
            } else {
                format!("gh_obj_{i}")
            }
        };
        if used_ids.contains(&node_id) {
            let mut suffix = 2usize;
            let base = node_id.clone();
            while used_ids.contains(&node_id) {
                node_id = format!("{base}_{suffix}");
                suffix += 1;
            }
        }
        used_ids.insert(node_id.clone());

        if !mapped {
            if is_panel {
                panel_fallback_warnings.push((node_id.clone(), warnings.len()));
                let text_note = raw
                    .panel_text
                    .as_ref()
                    .map(|t| format!(" GH_Panel text '{t}' preserved in node params."))
                    .unwrap_or_default();
                warnings.push(format!(
                    "Grasshopper Panel '{}' has no TOMO3D text node; fell back to a labelled gh.fallback node.{text_note}",
                    raw.nickname_or_name()
                ));
            } else {
                let nick_note = if raw.nickname.is_empty() {
                    String::new()
                } else {
                    format!(" ({})", raw.nickname)
                };
                warnings.push(format!(
                    "Unmapped Grasshopper component '{}'{} fell back to gh.fallback node '{}'",
                    raw.name, nick_note, node_id
                ));
            }
        }

        built.push(BuiltNode {
            raw,
            node_id,
            kind,
            mapped,
            number_tree: tree,
        });
    }

    // Resolution maps for Source GUIDs.
    let mut comp_by_instance: HashMap<String, usize> = HashMap::new();
    let mut param_by_instance: HashMap<String, (usize, usize)> = HashMap::new();
    for (bi, node) in built.iter().enumerate() {
        let g = node
            .raw
            .instance_guid
            .trim()
            .trim_matches(|c| c == '{' || c == '}')
            .to_ascii_lowercase();
        if !g.is_empty() {
            comp_by_instance.insert(g, bi);
        }
        for (oi, out_param) in node.raw.outputs.iter().enumerate() {
            let pg = out_param
                .instance_guid
                .trim()
                .trim_matches(|c| c == '{' || c == '}')
                .to_ascii_lowercase();
            if !pg.is_empty() {
                param_by_instance.insert(pg, (bi, oi));
            }
        }
    }

    let mut wires: Vec<Wire> = Vec::new();
    let mut seen_wires: HashSet<(String, String, String, String)> = HashSet::new();
    let mut next_wire = 1usize;
    let mut unresolved_stock_inputs = HashSet::new();

    let resolve_output_pin = |from_bi: usize,
                              param_name: &str,
                              param_nick: &str,
                              param_index: usize|
     -> Option<String> {
        let from_node = &built[from_bi];
        if same_guid(&from_node.raw.guid, STOCK_CULL_GUID) && from_node.kind == "list.cull_bool_points" {
            return (param_index == 0).then(|| "points".to_string());
        }
        if same_guid(&from_node.raw.guid, STOCK_LINE_PARAM_GUID) && from_node.kind == "curve.line" {
            return (param_index == 0).then(|| "curve".to_string());
        }
        if stock_divide_guid(&from_node.raw.guid) {
            return stock_divide_output(param_name, param_nick, param_index).map(str::to_owned);
        }
        if same_guid(&from_node.raw.guid, STOCK_SERIES_GUID) || same_guid(&from_node.raw.guid, STOCK_RANGE_GUID) {
            return (param_index == 0).then(|| "values".to_string());
        }
        if from_node.kind == SCALAR_EXPRESSION_KIND {
            return (param_index == 0).then(|| "result".to_string());
        }
        if same_guid(&from_node.raw.guid, STOCK_MUL_GUID) {
            return (param_index == 0).then(|| "result".to_string());
        }
        Some(if from_node.kind == FALLBACK_KIND {
            let key = if !from_node.raw.expression_external_wires.is_empty() && same_guid(&from_node.raw.guid, STOCK_PANEL_GUID) {
                "panel".into()
            } else if !from_node.raw.expression_external_wires.is_empty() && same_guid(&from_node.raw.guid, STOCK_NUMBER_GUID) {
                "number".into()
            } else {
                snake_key(param_name)
            };
            if key.is_empty() { "output".to_string() } else { key }
        } else if let Some(spec) = catalog.get(&from_node.kind) {
            let pins = output_pin_ids(spec);
            find_pin(&pins, param_name, param_nick, param_index)
                .or_else(|| pins.first().cloned())
                .unwrap_or_else(|| "output".to_string())
        } else { "output".to_string() })
    };

    for (ti, target) in built.iter().enumerate() {
        let expression = if target.kind == SCALAR_EXPRESSION_KIND {
            scalar_expression(&target.raw)
        } else { None };
        for (position, param) in target.raw.inputs.iter().enumerate() {
            let pi = param.slot(position);
            // Stock numeric nodes have scalar inputs. If an authored live
            // source is missing, the node must not evaluate using defaults.
            let expression_pin = if target.kind == SCALAR_EXPRESSION_KIND {
                ["v0", "v1"].get(pi).copied()
            } else { None };
            let expression_needs_source = expression.as_ref()
                .and_then(|expr| expr.used.get(pi)).copied().unwrap_or(false);
            let stock_cull = target.kind == "list.cull_bool_points" && same_guid(&target.raw.guid, STOCK_CULL_GUID);
            let stock_scalar = stock_pin(&target.raw.guid, pi).is_some() || expression_needs_source || stock_cull;
            if stock_scalar && param.declared_sources.is_some_and(|n| n > param.embedded_source_count) {
                unresolved_stock_inputs.insert(ti);
                warnings.push(format!("Grasshopper {} input {pi} declares missing sources", target.raw.name));
            }
            if param.sources.is_empty() { continue; }
            // Downstream pin resolution (once per input parameter).
            let to_pin: Option<String> = if stock_cull {
                ["points", "pattern"].get(pi).map(|pin| (*pin).to_string())
            } else if stock_divide_guid(&target.raw.guid) {
                stock_divide_input(&param.name, &param.nickname, pi).map(str::to_owned)
            } else if let Some(pin) = expression_pin.or_else(|| stock_pin(&target.raw.guid, pi)) {
                Some(pin.to_string())
            } else if target.kind == FALLBACK_KIND {
                let key = snake_key(&param.name);
                Some(if key.is_empty() {
                    format!("input_{pi}")
                } else {
                    key
                })
            } else {
                match catalog.get(&target.kind) {
                    Some(spec) => {
                        let pins = input_pin_ids(spec);
                        if pins.is_empty() {
                            None
                        } else {
                            find_pin(&pins, &param.name, &param.nickname, pi)
                        }
                    }
                    None => None,
                }
            };

            let mut expression_sources = HashSet::new();
            for source in &param.sources {
                let guid_key = archive_guid(&source.guid);
                let resolved: Option<(usize, usize, String, String)> =
                    if let Some(&(bi, oi)) = param_by_instance.get(&guid_key) {
                        let p = &built[bi].raw.outputs[oi];
                        Some((
                            bi,
                            p.slot(oi),
                            p.name.clone(),
                            p.nickname.clone(),
                        ))
                    } else if let Some(&bi) = comp_by_instance.get(&guid_key) {
                        let outs = &built[bi].raw.outputs;
                        let oi = source.source_index.unwrap_or_else(|| match (expression_pin, outs.as_slice()) {
                            (Some(_), [only]) => only.slot(0),
                            _ => 0,
                        });
                        let (pname, pnick) = outs
                            .iter().enumerate().find(|(position, p)| p.slot(*position) == oi)
                            .map(|(_, p)| (p.name.clone(), p.nickname.clone()))
                            .unwrap_or_default();
                        Some((bi, oi, pname, pnick))
                    } else if let Some(bi) = built.iter().position(|n| {
                        n.node_id.eq_ignore_ascii_case(&guid_key)
                            || n.node_id
                                .to_ascii_lowercase()
                                .eq(&guid_key)
                    }) {
                        let outs = &built[bi].raw.outputs;
                        let oi = source.source_index.unwrap_or_else(|| match (expression_pin, outs.as_slice()) {
                            (Some(_), [only]) => only.slot(0),
                            _ => 0,
                        });
                        let (pname, pnick) = outs
                            .iter().enumerate().find(|(position, p)| p.slot(*position) == oi)
                            .map(|(_, p)| (p.name.clone(), p.nickname.clone()))
                            .unwrap_or_default();
                        Some((bi, oi, pname, pnick))
                    } else {
                        None
                    };

                let resolved = if expression_pin.is_some() || source.external || stock_cull {
                    resolved.filter(|(fi, oi, _, _)| {
                        if source.invalid_endpoint { return false; }
                        let outputs = &built[*fi].raw.outputs;
                        if let Some(&(_, index)) = param_by_instance.get(&guid_key) {
                            return source.source_index.is_none_or(|s| s == outputs[index].slot(index));
                        }
                        if outputs.is_empty() { return *oi == 0; }
                        if source.source_index.is_none() && outputs.len() != 1 { return false; }
                        outputs.iter().enumerate().any(|(i, p)| p.slot(i) == *oi)
                    })
                } else { resolved };
                let Some((fi, foi, fname, fnick)) = resolved else {
                    if stock_scalar { unresolved_stock_inputs.insert(ti); }
                    warnings.push(format!(
                        "Unresolved Grasshopper source GUID '{}' for input '{}' of '{}'",
                        source.guid, param.name, target.raw.name
                    ));
                    continue;
                };
                if fi == ti {
                    if stock_scalar {
                        unresolved_stock_inputs.insert(ti);
                        warnings.push(format!("Grasshopper {} input {pi} refers to its own output", target.raw.name));
                    }
                    continue;
                }
                let Some(to_pin_ref) = to_pin.as_ref() else {
                    warnings.push(format!(
                        "No matching input pin for Grasshopper parameter '{}' on '{}' ({}); wire skipped",
                        param.name, target.raw.name, target.kind
                    ));
                    continue;
                };
                let Some(from_pin) = resolve_output_pin(fi, &fname, &fnick, foi) else {
                    if stock_scalar { unresolved_stock_inputs.insert(ti); }
                    warnings.push(format!("Unrecognized Grasshopper source port {foi} '{fname}' ({fnick}); wire skipped"));
                    continue;
                };
                if expression_needs_source {
                    expression_sources.insert((fi, foi));
                    if expression_sources.len() > 1 {
                        unresolved_stock_inputs.insert(ti);
                    }
                }
                let key = (
                    built[fi].node_id.clone(),
                    from_pin.clone(),
                    target.node_id.clone(),
                    to_pin_ref.clone(),
                );
                if !seen_wires.insert(key) {
                    continue;
                }
                wires.push(Wire {
                    id: format!("gh_wire_{next_wire}"),
                    from_node: built[fi].node_id.clone(),
                    from_pin,
                    to_node: target.node_id.clone(),
                    to_pin: to_pin_ref.clone(),
                });
                next_wire += 1;
            }
        }
    }

    // Upgrade a literal Text Panel only when every original use resolved to
    // stock Cull's Boolean Pattern socket. Text and mixed consumers retain the
    // original Panel, and an unavailable authored source never activates a mask.
    let mut authored_panel_uses = HashMap::<String, usize>::new();
    for source in built.iter().flat_map(|node| &node.raw.inputs).flat_map(|param| &param.sources) {
        *authored_panel_uses.entry(archive_guid(&source.guid)).or_default() += 1;
    }
    let target_kinds: HashMap<_, _> = built.iter().enumerate()
        .map(|(i, node)| (node.node_id.clone(), (node.kind.as_str(), i))).collect();
    let promoted: HashSet<_> = built.iter().filter_map(|node| {
        cull_panel(&node.raw)?;
        let guid = archive_guid(&node.raw.instance_guid);
        let references = authored_panel_uses.get(&guid).copied().unwrap_or(0)
            + node.raw.outputs.iter().map(|p| authored_panel_uses.get(&archive_guid(&p.instance_guid)).copied().unwrap_or(0)).sum::<usize>();
        let outgoing = wires.iter().filter(|w| w.from_node == node.node_id).collect::<Vec<_>>();
        if outgoing.is_empty() || references != outgoing.len() || outgoing.iter().any(|wire| {
            wire.to_pin != "pattern" || !target_kinds.get(&wire.to_node).is_some_and(|(kind, i)|
                *kind == "list.cull_bool_points" && !unresolved_stock_inputs.contains(i))
        }) { return None; }
        Some(node.node_id.clone())
    }).collect();
    drop(target_kinds);
    for node in &mut built {
        if promoted.contains(&node.node_id) {
            node.kind = "input.bool_list".to_owned();
            node.mapped = true;
        }
    }
    for wire in &mut wires {
        if promoted.contains(&wire.from_node) { wire.from_pin = "values".to_owned(); }
    }

    // A stock display-only Panel with one supported, resolved native
    // data wire is a live inspector. Keep relay or opaque source cases.
    let sources:HashMap<_,_>=built.iter().enumerate().map(|(i,node)|(node.node_id.as_str(),(i,node))).collect();
    let incoming:HashMap<_,Vec<_>>={
        let mut map:HashMap<&str,Vec<&Wire>>=HashMap::new();
        for wire in &wires {map.entry(&wire.to_node).or_default().push(wire);}
        map
    };
    let outgoing:HashSet<_>=wires.iter().map(|wire|wire.from_node.as_str()).collect();
    let data_panels:HashSet<String>=built.iter().enumerate().filter_map(|(i,node)|{
        if node.mapped||unresolved_stock_inputs.contains(&i)||!same_guid(&node.raw.guid,STOCK_PANEL_GUID)
            ||!node.raw.has_live_source||outgoing.contains(node.node_id.as_str()){return None;}
        let uses=authored_panel_uses.get(&archive_guid(&node.raw.instance_guid)).copied().unwrap_or(0)
            + node.raw.outputs.iter().map(|p|authored_panel_uses.get(&archive_guid(&p.instance_guid)).copied().unwrap_or(0)).sum::<usize>();
        if uses!=0||node.raw.inputs.iter().map(|p|p.sources.len()).sum::<usize>()!=1
            ||node.raw.inputs.iter().any(|p|p.declared_sources.is_some_and(|n|n>1)){return None;}
        let [wire]=incoming.get(node.node_id.as_str())?.as_slice() else{return None;};
        let (source_i,source)=sources.get(wire.from_node.as_str())?;
        if !source.mapped||unresolved_stock_inputs.contains(source_i){return None;}
        let output=catalog.get(&source.kind)?.outputs.iter().find(|p|p.id==wire.from_pin)?;
        crate::evaluator::brep_v2_bridge::supports_data_panel_type(output.pin_type).then(||node.node_id.clone())
    }).collect();
    drop(sources);drop(incoming);drop(outgoing);
    for node in &mut built{
        if data_panels.contains(&node.node_id){node.kind="output.data_panel".into();node.mapped=true;}
    }
    for wire in &mut wires{
        if data_panels.contains(&wire.to_node){wire.to_pin="panel".into();}
    }
    for (id,ordinal) in panel_fallback_warnings.into_iter().rev() {
        if promoted.contains(&id)||data_panels.contains(&id){warnings.remove(ordinal);}
    }

    // Terminal geometry/curve nodes get event + output wiring.
    let used_from: HashSet<String> = wires.iter().map(|w| w.from_node.clone()).collect();
    struct Terminal {
        node_id: String,
        from_pin: String,
        to_kind: &'static str, // "output.viewport" | "output.curve_preview"
        to_pin: &'static str,  // "geometry" | "curve"
        position: [f64; 2],
        label: String,
    }
    let mut terminals: Vec<Terminal> = Vec::new();
    for node in &built {
        if used_from.contains(&node.node_id) {
            continue;
        }
        let Some(spec) = catalog.get(&node.kind) else {
            continue;
        };
        let outs = output_pin_ids(spec);
        let pick = |candidates: &[&'static str]| -> Option<&'static str> {
            candidates
                .iter()
                .find(|c| outs.iter().any(|o| o == *c))
                .copied()
        };
        let (from_pin, to_kind, to_pin): (String, &'static str, &'static str) =
            if let Some(p) = pick(&["geometry"]) {
                (p.to_string(), "output.viewport", "geometry")
            } else if let Some(p) = pick(&["brep"]) {
                (p.to_string(), "output.viewport", "geometry")
            } else if let Some(p) = pick(&["surface"]) {
                (p.to_string(), "output.viewport", "geometry")
            } else if let Some(p) = pick(&["curve"]) {
                (p.to_string(), "output.curve_preview", "curve")
            } else if let Some(p) = pick(&["curves"]) {
                (p.to_string(), "output.curve_preview", "curve")
            } else {
                continue;
            };
        terminals.push(Terminal {
            node_id: node.node_id.clone(),
            from_pin,
            to_kind,
            to_pin,
            position: node.raw.pivot,
            label: node.raw.nickname_or_name(),
        });
    }

    let mut nodes: Vec<NodeInstance> = Vec::new();
    if !terminals.is_empty() {
        let first_y = terminals.first().map(|t| t.position[1]).unwrap_or(0.0);
        let min_x = built
            .iter()
            .map(|n| n.raw.pivot[0])
            .fold(f64::INFINITY, f64::min);
        let event_x = if min_x.is_finite() { min_x - 260.0 } else { -260.0 };
        nodes.push(NodeInstance {
            id: "gh_event".to_string(),
            kind: "event.on_build".to_string(),
            position: [event_x, first_y],
            params: HashMap::new(),
            label: None,
        });
    }
    for (i, node) in built.iter().enumerate() {
        let blocked = unresolved_stock_inputs.contains(&i);
        let label = node.raw.label_for(node.mapped && !blocked);
        let mut params = built_params(&node.kind, &node.raw);
        if let Some(branches) = &node.number_tree {
            params.insert("values".into(), PinValue::FloatTree(branches.clone()));
        }
        let kind = if blocked {
            params.insert("gh_unresolved_live_input".into(), PinValue::String(node.kind.clone()));
            if node.raw.expression_original.is_some() { "gh.unmapped".to_string() }
            else { FALLBACK_KIND.to_string() }
        } else if !node.mapped && node.raw.expression_original.is_some() {
            // Same marker as the shared runtime's imported-expression guard.
            "gh.unmapped".to_string()
        } else {
            node.kind.clone()
        };
        nodes.push(NodeInstance { id: node.node_id.clone(), kind, position: node.raw.pivot, params, label });
    }
    for (idx, term) in terminals.iter().enumerate() {
        let out_id = format!("gh_output_{}", idx + 1);
        let name = if term.label.is_empty() {
            term.node_id.clone()
        } else {
            term.label.clone()
        };
        let mut params: HashMap<String, PinValue> = HashMap::new();
        if term.to_kind == "output.viewport" {
            params.insert("name".to_string(), PinValue::String(name.clone()));
            params.insert("layer".to_string(), PinValue::String("GH Import".to_string()));
            params.insert("r".to_string(), PinValue::Int(180));
            params.insert("g".to_string(), PinValue::Int(180));
            params.insert("b".to_string(), PinValue::Int(180));
        }
        nodes.push(NodeInstance {
            id: out_id.clone(),
            kind: term.to_kind.to_string(),
            position: [term.position[0] + 300.0, term.position[1]],
            params,
            label: Some(name),
        });
        wires.push(Wire {
            id: format!("gh_wire_{next_wire}"),
            from_node: "gh_event".to_string(),
            from_pin: "exec".to_string(),
            to_node: out_id.clone(),
            to_pin: "exec".to_string(),
        });
        next_wire += 1;
        wires.push(Wire {
            id: format!("gh_wire_{next_wire}"),
            from_node: term.node_id.clone(),
            from_pin: term.from_pin.clone(),
            to_node: out_id,
            to_pin: term.to_pin.to_string(),
        });
        next_wire += 1;
    }

    let mapped_components = built.iter().enumerate()
        .filter(|(i, n)| n.mapped && !unresolved_stock_inputs.contains(i)).count();
    let fallback_components = built.len() - mapped_components;

    if objects.is_empty() {
        warnings.push("No Grasshopper DefinitionObjects/Object chunks found".to_string());
    }

    let description = format!(
        "Imported from Grasshopper {source_format}: {total_components} component(s), \
         {mapped_components} mapped, {fallback_components} fallback, \
         {groups_imported} group(s), {} wire(s)",
        wires.len()
    );

    Ok(GhImportReport {
        graph: BlueprintGraph {
            version: "1.0".to_string(),
            name: "Imported Grasshopper Definition".to_string(),
            description,
            nodes,
            wires,
        },
        source_format,
        total_components,
        mapped_components,
        fallback_components,
        groups_imported,
        warnings,
    })
}

impl RawObject {
    fn nickname_or_name(&self) -> String {
        if !self.nickname.trim().is_empty() {
            self.nickname.clone()
        } else {
            self.name.clone()
        }
    }

    fn label_for(&self, mapped: bool) -> Option<String> {
        if mapped {
            let label = self.nickname_or_name();
            if label.is_empty() {
                None
            } else {
                Some(label)
            }
        } else if self.nickname.trim().is_empty() || self.nickname == self.name {
            Some(self.name.clone())
        } else {
            Some(format!("{} ({})", self.name, self.nickname))
        }
    }
}

fn built_params(kind: &str, raw: &RawObject) -> HashMap<String, PinValue> {
    let mut params: HashMap<String, PinValue> = HashMap::new();
    if kind == "input.float_slider" || kind == "input.int_slider" {
        let slider = raw.slider.clone().unwrap_or_default();
        let is_int = kind == "input.int_slider";
        let value = slider.value.unwrap_or(0.0);
        let min = slider.min.unwrap_or(if is_int { 0.0 } else { value.floor() });
        let max = slider
            .max
            .unwrap_or(if is_int { 100.0 } else { (value + 1.0).max(min + 1.0) });
        if is_int {
            params.insert("value".to_string(), PinValue::Int(value.round() as i64));
            params.insert("min".to_string(), PinValue::Int(min.round() as i64));
            params.insert("max".to_string(), PinValue::Int(max.round() as i64));
        } else {
            params.insert("value".to_string(), PinValue::Float(value));
            params.insert("min".to_string(), PinValue::Float(min));
            params.insert("max".to_string(), PinValue::Float(max));
        }
        if let Some(dec) = slider.decimals {
            params.insert("decimals".to_string(), PinValue::Int(dec.round() as i64));
        }
    } else if kind == "input.bool_toggle" {
        params.insert(
            "value".to_string(),
            PinValue::Bool(raw.bool_value.unwrap_or(false)),
        );
    } else if kind == FALLBACK_KIND {
        params.insert("gh_name".to_string(), PinValue::String(raw.name.clone()));
        params.insert(
            "gh_nickname".to_string(),
            PinValue::String(raw.nickname.clone()),
        );
        params.insert("gh_guid".to_string(), PinValue::String(raw.guid.clone()));
        if let Some(text) = &raw.panel_text {
            params.insert("text".to_string(), PinValue::String(text.clone()));
            params.insert("value".to_string(), PinValue::String(text.clone()));
            params.insert("user_text".to_string(), PinValue::String(text.clone()));
        }
        for (item_name, item_val) in &raw.container_items {
            let key_norm = normalize_key(item_name);
            if matches!(
                key_norm.as_str(),
                "name" | "nickname" | "guid" | "instanceguid" | "pivot"
            ) {
                continue;
            }
            let key = snake_key(item_name);
            if key.is_empty() || params.contains_key(&key) {
                continue;
            }
            params.insert(key, PinValue::String(item_val.clone()));
        }
    }
    if !raw.expression_external_wires.is_empty() {
        let key = if raw.expression_original.is_some() { "gh_expression_external_wires" } else { "gh_external_source_ports" };
        params.insert(key.into(), PinValue::String(serde_json::Value::Array(raw.expression_external_wires.iter().map(|wire| serde_json::json!({
            "sourceGuid": wire.source_guid, "sourceIndex": wire.source_index,
            "targetGuid": wire.target_guid, "targetIndex": wire.target_index,
        })).collect()).to_string()));
    }
    if let Some(original) = &raw.expression_original {
        params.insert("gh_expression_original".into(), PinValue::String(original.to_string()));
        if let Some(literal) = expression_literal(raw) {
            params.insert("expression".into(), PinValue::String(literal.to_string()));
        }
        if kind == SCALAR_EXPRESSION_KIND {
            if let Some(ScalarExpression { slots, stored, .. }) = scalar_expression(raw) {
                params.insert("variable_slots".into(), PinValue::String(serde_json::json!(slots).to_string()));
                for (i, value) in stored.into_iter().enumerate() {
                    if let Some(value) = value { params.insert(format!("v{i}"), PinValue::Float(value)); }
                }
            }
        }
    }
    if same_guid(&raw.guid, STOCK_LINE_PARAM_GUID) {
        if let Some(tree) = &raw.persistent {
            params.insert("gh_line_persistent".into(), PinValue::String(chunk_archive(tree).to_string()));
        }
        if kind == "curve.line" {
            if let Some([start, end]) = internalized_stock_line(raw) {
                params.insert("start".into(), PinValue::Vec3(start));
                params.insert("end".into(), PinValue::Vec3(end));
            }
        }
    }
    if let Some(original) = &raw.cull_original {
        params.insert("gh_cull_original".into(), PinValue::String(original.to_string()));
        if let Some(input) = cull_pattern_input(raw) {
            if let Some(tree) = &input.persistent {
                params.insert("gh_cull_pattern_persistent".into(), PinValue::String(chunk_archive(tree).to_string()));
                if kind == "list.cull_bool_points" && input.sources.is_empty() {
                    if let Some(mask) = cull_mask(tree) {
                        params.insert("pattern".into(), PinValue::BoolList(mask));
                    }
                }
            }
            params.insert("invert".into(), PinValue::Bool(input.invert_booleans));
        }
    }
    if kind == "input.bool_list" {
        if let Some(mask) = cull_panel(raw) {
            params.insert("values".into(), PinValue::BoolList(mask));
        }
    }
    if same_guid(&raw.guid, STOCK_NUMBER_GUID) {
        let markers: Vec<_> = number_tree_markers(raw).collect();
        if !markers.is_empty() {
            params.insert("gh_number_tree_markers".into(), PinValue::String(serde_json::json!(markers).to_string()));
        }
        if let Some(tree) = &raw.persistent {
            params.insert("gh_number_persistent".into(), PinValue::String(chunk_archive(tree).to_string()));
            if let Some(values) = standalone_number_values(tree) {
                match kind {
                    "input.float_literal" if values.len() == 1 => {
                        params.insert("value".into(), PinValue::Float(values[0]));
                    }
                    "input.float_list" => { params.insert("values".into(), PinValue::FloatList(values)); }
                    _ => {}
                }
            }
        }
    }
    if kind == FALLBACK_KIND && same_guid(&raw.guid, STOCK_TEXT_GUID) {
        if let Some(tree) = &raw.persistent {
            params.insert("gh_persistent_original".into(), PinValue::String(chunk_archive(tree).to_string()));
        }
    }
    if same_guid(&raw.guid, STOCK_PANEL_GUID) {
        if let Some(text) = &raw.panel_text {
            params.insert("user_text".into(), PinValue::String(text.clone()));
            if kind == "input.float_literal" {
                if let Some(v) = panel_float(text) {
                    params.insert("value".into(), PinValue::Float(v));
                }
            } else if kind == "math.construct_domain" {
                if let Some(d) = explicit_panel_domain(text) {
                    params.insert("start".into(), PinValue::Float(d.start));
                    params.insert("end".into(), PinValue::Float(d.end));
                }
            }
        }
        if let Some(tree) = &raw.persistent {
            params.insert("gh_panel_persistent".into(), PinValue::String(chunk_archive(tree).to_string()));
        }
    }
    let source_ports: Vec<_> = raw.inputs.iter().enumerate()
        .filter(|(_, input)| !input.source_records.is_empty() || input.declared_sources.is_some_and(|n| n > 0))
        .map(|(position, input)| serde_json::json!({
            "port_index": input.slot(position), "port_guid": input.instance_guid,
            "declared_count": input.declared_sources, "records": input.source_records,
        })).collect();
    if !source_ports.is_empty() {
        params.insert("gh_source_ports".into(), PinValue::String(serde_json::Value::Array(source_ports).to_string()));
    }
    for (position, input) in raw.inputs.iter().enumerate() {
        let (Some(pin), Some(tree)) = (stock_pin(&raw.guid, input.slot(position)), &input.persistent) else { continue; };
        let authored = if pin == "domain" {
            stored_interval(tree).map(PinValue::Interval)
        } else {
            number_values(tree).and_then(|items| match items.as_slice() {
                [v] => Some(PinValue::Float(*v)),
                _ => None,
            })
        };
        let archive = PinValue::String(chunk_archive(tree).to_string());
        params.insert(format!("gh_{pin}_persistent"), archive.clone());
        if let Some(value) = authored {
            params.insert(pin.into(), value);
        } else if input.sources.is_empty() {
            // Preserve the incompatible literal and let exact evaluation report
            // the type mismatch rather than silently using the catalog default.
            params.insert(pin.into(), archive);
        }
    }
    if stock_divide_guid(&raw.guid) {
        params.insert("count_is_segments".into(), PinValue::Bool(true));
        for (i, port) in raw.inputs.iter().enumerate() {
            let (Some(key), Some(stored)) = (stock_divide_input(&port.name, &port.nickname, port.slot(i)), &port.stock_divide_scalar) else { continue; };
            let parsed = stored.as_ref().ok().and_then(|literal| match key {
                "count" => literal.parse::<i64>().ok().map(PinValue::Int).or_else(|| {
                    let v = literal.parse::<f64>().ok()?;
                    (v.is_finite() && v.fract() == 0.).then_some(PinValue::Float(v))
                }),
                "gh_divide_kinks" => parse_bool_text(literal).map(PinValue::Bool),
                _ => None,
            });
            // A live source retains precedence over an unwired stored value.
            // Do not replace malformed/multiple authored data with a default.
            params.insert(key.into(), parsed.unwrap_or_else(|| PinValue::String(
                stored.as_ref().err().map(|s| (*s).to_owned())
                    .unwrap_or_else(|| format!("Unsupported stock Divide stored value for {key}.")),
            )));
        }
    }
    if kind == "list.sub_list" && normalize_key(&raw.name).contains("reverse") {
        params.insert("reverse".to_string(), PinValue::Bool(true));
    }
    params
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    const SLIDER_GUID: &str = "11111111-1111-1111-1111-111111111111";
    const BOX_GUID: &str = "22222222-2222-2222-2222-222222222222";
    const ADD_GUID: &str = "33333333-3333-3333-3333-333333333333";

    fn ghx_with(objects: &str) -> String {
        format!(
            "<?xml version=\"1.0\" encoding=\"utf-8\"?> \
             <Archive><chunk name=\"Definition\"><chunk name=\"DefinitionObjects\">{objects}</chunk></chunk></Archive>"
        )
    }

    fn slider_object() -> String {
        format!(
            "<chunk name=\"Object\" index=\"0\">\
             <item name=\"InstanceGuid\" type_name=\"gh_guid\" type_code=\"9\">{SLIDER_GUID}</item>\
             <chunk name=\"Container\">\
             <item name=\"Name\" type_name=\"gh_string\" type_code=\"10\">Number Slider</item>\
             <item name=\"NickName\" type_name=\"gh_string\" type_code=\"10\">Height</item>\
             <item name=\"GUID\" type_name=\"gh_guid\" type_code=\"9\">99999999-9999-9999-9999-999999999999</item>\
             <chunk name=\"Attributes\"><item name=\"Pivot\" type_name=\"gh_drawing_pointf\" type_code=\"30\"><X>120</X><Y>240</Y></item></chunk>\
             <chunk name=\"Slider\">\
             <item name=\"Value\" type_name=\"gh_double\" type_code=\"5\">7.5</item>\
             <item name=\"MinValue\" type_name=\"gh_double\" type_code=\"5\">0</item>\
             <item name=\"MaxValue\" type_name=\"gh_double\" type_code=\"5\">20</item>\
             <item name=\"Decimals\" type_name=\"gh_int32\" type_code=\"3\">2</item>\
             </chunk></chunk></chunk>"
        )
    }

    fn int_slider_object() -> String {
        format!(
            "<chunk name=\"Object\" index=\"1\">\
             <item name=\"InstanceGuid\" type_name=\"gh_guid\" type_code=\"9\">{BOX_GUID}</item>\
             <chunk name=\"Container\">\
             <item name=\"Name\" type_name=\"gh_string\" type_code=\"10\">Number Slider</item>\
             <item name=\"NickName\" type_name=\"gh_string\" type_code=\"10\">Count</item>\
             <chunk name=\"Slider\">\
             <item name=\"Value\" type_name=\"gh_double\" type_code=\"5\">4</item>\
             <item name=\"MinValue\" type_name=\"gh_double\" type_code=\"5\">1</item>\
             <item name=\"MaxValue\" type_name=\"gh_double\" type_code=\"5\">9</item>\
             <item name=\"Decimals\" type_name=\"gh_int32\" type_code=\"3\">0</item>\
             </chunk></chunk></chunk>"
        )
    }

    fn box_object_with_height_source() -> String {
        format!(
            "<chunk name=\"Object\" index=\"2\">\
             <item name=\"InstanceGuid\" type_name=\"gh_guid\" type_code=\"9\">{ADD_GUID}</item>\
             <chunk name=\"Container\">\
             <item name=\"Name\" type_name=\"gh_string\" type_code=\"10\">Box</item>\
             <item name=\"NickName\" type_name=\"gh_string\" type_code=\"10\">B</item>\
             <chunk name=\"Attributes\"><item name=\"Pivot\" type_name=\"gh_drawing_pointf\" type_code=\"30\"><X>400</X><Y>200</Y></item></chunk>\
             <chunk name=\"Inputs\">\
             <chunk name=\"Param\" index=\"0\"><item name=\"Name\">Width</item><item name=\"NickName\">W</item></chunk>\
             <chunk name=\"Param\" index=\"1\"><item name=\"Name\">Depth</item><item name=\"NickName\">D</item></chunk>\
             <chunk name=\"Param\" index=\"2\"><item name=\"Name\">Height</item><item name=\"NickName\">H</item>\
             <item name=\"Source\" type_name=\"gh_guid\" type_code=\"9\" index=\"0\">{SLIDER_GUID}</item>\
             <item name=\"SourceIndex\" type_name=\"gh_int32\" type_code=\"3\" index=\"0\">0</item></chunk>\
             </chunk>\
             <chunk name=\"Outputs\">\
             <chunk name=\"Param\" index=\"0\"><item name=\"Name\">Geometry</item><item name=\"NickName\">G</item></chunk>\
             </chunk>\
             </chunk></chunk>"
        )
    }

    fn node_by_kind<'a>(report: &'a GhImportReport, kind: &str) -> &'a NodeInstance {
        report
            .graph
            .nodes
            .iter()
            .find(|n| n.kind == kind)
            .unwrap_or_else(|| panic!("no node of kind {kind}"))
    }

    fn hex_bytes(hex: &str) -> Vec<u8> {
        (0..hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
            .collect()
    }

    fn crc32(data: &[u8]) -> u32 {
        let mut crc: u32 = 0xffff_ffff;
        for &b in data {
            crc ^= u32::from(b);
            for _ in 0..8 {
                let mask = (crc & 1).wrapping_neg();
                crc = (crc >> 1) ^ (0xedb8_8320 & mask);
            }
        }
        !crc
    }

    fn gzip_store(data: &[u8]) -> Vec<u8> {
        let mut out = vec![0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 0, 255];
        let mut chunks: Vec<&[u8]> = data.chunks(65535).collect();
        if chunks.is_empty() {
            chunks.push(&[]);
        }
        let last = chunks.len() - 1;
        for (i, chunk) in chunks.iter().enumerate() {
            out.push(if i == last { 1 } else { 0 });
            let len = chunk.len() as u16;
            out.extend_from_slice(&len.to_le_bytes());
            out.extend_from_slice(&(!len).to_le_bytes());
            out.extend_from_slice(chunk);
        }
        out.extend_from_slice(&crc32(data).to_le_bytes());
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out
    }

    // -- Binary GH_Archive writing helpers for round-trip tests -----------

    fn bin_string(out: &mut Vec<u8>, s: &str) {
        out.extend_from_slice(&(s.len() as i32).to_le_bytes());
        out.extend_from_slice(s.as_bytes());
    }

    fn bin_item_string(out: &mut Vec<u8>, name: &str, value: &str) {
        bin_string(out, name);
        out.extend_from_slice(&10i32.to_le_bytes());
        bin_string(out, value);
    }

    fn bin_item_double(out: &mut Vec<u8>, name: &str, value: f64) {
        bin_string(out, name);
        out.extend_from_slice(&5i32.to_le_bytes());
        out.extend_from_slice(&value.to_le_bytes());
    }

    fn bin_item_int(out: &mut Vec<u8>, name: &str, value: i32) {
        bin_string(out, name);
        out.extend_from_slice(&3i32.to_le_bytes());
        out.extend_from_slice(&value.to_le_bytes());
    }

    fn bin_item_guid(out: &mut Vec<u8>, name: &str, byte: u8) {
        bin_string(out, name);
        out.extend_from_slice(&9i32.to_le_bytes());
        out.extend(std::iter::repeat(byte).take(16));
    }

    fn bin_object_slider(out: &mut Vec<u8>) {
        // Container chunk (2 items: Name, NickName; 1 child: Slider with 4 items)
        let mut container = Vec::new();
        bin_string(&mut container, "Container");
        container.extend_from_slice(&(-1i32).to_le_bytes());
        container.extend_from_slice(&2i32.to_le_bytes());
        container.extend_from_slice(&1i32.to_le_bytes());
        bin_item_string(&mut container, "Name", "Number Slider");
        bin_item_string(&mut container, "NickName", "Width");
        // Slider chunk
        bin_string(&mut container, "Slider");
        container.extend_from_slice(&(-1i32).to_le_bytes());
        container.extend_from_slice(&4i32.to_le_bytes());
        container.extend_from_slice(&0i32.to_le_bytes());
        bin_item_double(&mut container, "Value", 3.25);
        bin_item_double(&mut container, "MinValue", 0.0);
        bin_item_double(&mut container, "MaxValue", 10.0);
        bin_item_int(&mut container, "Decimals", 2);
        out.extend_from_slice(&container);
    }

    fn binary_slider_archive() -> Vec<u8> {
        let mut out = Vec::new();
        // Archive { Definition { DefinitionObjects { Object } } }
        bin_string(&mut out, "Archive");
        out.extend_from_slice(&(-1i32).to_le_bytes());
        out.extend_from_slice(&0i32.to_le_bytes());
        out.extend_from_slice(&1i32.to_le_bytes());
        bin_string(&mut out, "Definition");
        out.extend_from_slice(&(-1i32).to_le_bytes());
        out.extend_from_slice(&0i32.to_le_bytes());
        out.extend_from_slice(&1i32.to_le_bytes());
        bin_string(&mut out, "DefinitionObjects");
        out.extend_from_slice(&(-1i32).to_le_bytes());
        out.extend_from_slice(&0i32.to_le_bytes());
        out.extend_from_slice(&1i32.to_le_bytes());
        // Object chunk index 0: 1 item (InstanceGuid), 1 child (Container)
        bin_string(&mut out, "Object");
        out.extend_from_slice(&0i32.to_le_bytes());
        out.extend_from_slice(&1i32.to_le_bytes());
        out.extend_from_slice(&1i32.to_le_bytes());
        bin_item_guid(&mut out, "InstanceGuid", 0xaa);
        bin_object_slider(&mut out);
        out
    }

    // Author a tiny GH_IO wire-format fixture. No bytes from external GH files.
    fn native_slider_archive() -> Vec<u8> {
        fn string(out: &mut Vec<u8>, value: &str) {
            assert!(value.len() < 128);
            out.push(value.len() as u8);
            out.extend_from_slice(value.as_bytes());
        }
        fn chunk(out: &mut Vec<u8>, name: &str, index: i32, items: i32, children: i32) {
            string(out, name);
            for x in [index, items, children] { out.extend_from_slice(&x.to_le_bytes()); }
        }
        fn item(out: &mut Vec<u8>, name: &str, index: i32, ty: i32, bytes: &[u8]) {
            string(out, name);
            out.extend_from_slice(&index.to_le_bytes());
            out.extend_from_slice(&ty.to_le_bytes());
            out.extend_from_slice(bytes);
        }
        let mut out = Vec::new();
        chunk(&mut out, "Root", -1, 1, 1);
        let version = [0i32, 2, 2].map(i32::to_le_bytes).concat();
        item(&mut out, "ArchiveVersion", -1, 80, &version);
        chunk(&mut out, "Definition", -1, 0, 1);
        chunk(&mut out, "DefinitionObjects", -1, 0, 1);
        chunk(&mut out, "Object", 0, 1, 1);
        item(&mut out, "InstanceGuid", -1, 9, &[0x44; 16]);
        chunk(&mut out, "Container", -1, 3, 1);
        let mut name = Vec::new();
        string(&mut name, "Number Slider");
        item(&mut out, "Name", -1, 10, &name);
        item(&mut out, "Image", -1, 37, &[2, 0, 0, 0, 9, 8]);
        item(&mut out, "Field", 3, 5, &0.1f32.to_le_bytes());
        chunk(&mut out, "Slider", -1, 2, 0);
        item(&mut out, "Value", -1, 6, &(-2.75f64).to_le_bytes());
        item(&mut out, "Decimals", -1, 3, &2i32.to_le_bytes());
        out
    }

    #[test]
    fn native_indexed_archive_imports_direct_and_compressed() {
        let archive = native_slider_archive();
        let chunk = parse_binary_archive(&archive).unwrap();
        let container = find_chunk(&chunk, "Container").unwrap();
        let field = container.direct_item("Field").unwrap();
        assert_eq!(field.index, Some(3));
        assert_eq!(field.text.parse::<f64>().unwrap().to_bits(), f64::from(0.1f32).to_bits());
        let gz = gzip_store(&archive);
        for bytes in [archive.as_slice(), gz.as_slice(), &gz[10..gz.len() - 8]] {
            let report = parse_gh_bytes(bytes).unwrap();
            assert_eq!(report.total_components, 1);
            let node = node_by_kind(&report, "input.float_slider");
            assert_eq!(node.params["value"], PinValue::Float(-2.75));
            assert_eq!(node.id, "44444444-4444-4444-4444-444444444444");
        }
    }

    #[test]
    fn counted_ghx_containers_preserve_panel_text_and_identity() {
        let xml = r#"<Archive name="Root"><chunks count="1">
          <chunk name="Definition"><chunks count="1">
            <chunk name="DefinitionObjects"><chunks count="1">
              <chunk name="Object" index="0"><chunks count="1"><chunk name="Container">
                <items count="3"><item name="Name" type_code="10">Panel</item>
                  <item name="InstanceGuid" type_code="9">55555555-5555-5555-5555-555555555555</item>
                  <item name="UserText" type_code="10">  0&#10;2.75&#10; </item>
                </items>
              </chunk></chunks></chunk>
            </chunks></chunk>
          </chunks></chunk>
        </chunks></Archive>"#;
        let report = parse_ghx_str(xml).unwrap();
        assert_eq!(report.total_components, 1);
        let node = node_by_kind(&report, FALLBACK_KIND);
        assert_eq!(node.id, "55555555-5555-5555-5555-555555555555");
        assert_eq!(node.params["text"], PinValue::String("  0\n2.75\n ".to_string()));
    }

    #[test]
    fn ghx_cdata_is_literal_panel_text() {
        let report = parse_ghx_str(&ghx_with(r#"<chunk name="Object"><chunk name="Container">
          <item name="Name">Panel</item><item name="UserText">abc&amp;<![CDATA[  <x>&amp;
42  ]]>end</item></chunk></chunk>"#)).unwrap();
        let node = node_by_kind(&report, FALLBACK_KIND);
        assert_eq!(node.params["text"], PinValue::String("abc&  <x>&amp;\n42  end".into()));
    }

    #[test]
    fn sparse_native_range_slot_is_steps_not_domain_and_sources_keep_multiplicity() {
        let panel = format!(r#"<chunk name="Object"><item name="GUID">{STOCK_PANEL_GUID}</item><chunk name="Container">
          <item name="Name">Panel</item><item name="UserText">7</item>
          <item name="InstanceGuid">{SLIDER_GUID}</item></chunk></chunk>"#);
        let range = format!(r#"<chunk name="Object"><item name="GUID">{STOCK_RANGE_GUID}</item><chunk name="Container">
          <item name="Name">Range</item><item name="InstanceGuid">{ADD_GUID}</item>
          <chunk name="ParameterData"><chunk name="InputParam" index="1"><item name="Name">Input</item>
          <item name="SourceCount">2</item><item name="Source" index="1">{SLIDER_GUID}</item>
          <item name="Source" index="0"> {SLIDER_GUID} </item></chunk></chunk>
          </chunk></chunk>"#);
        let report = parse_ghx_str(&ghx_with(&(panel + &range))).unwrap();
        let node = node_by_kind(&report, "list.domain_range");
        let edges: Vec<_> = report.graph.wires.iter().filter(|w| w.to_node == ADD_GUID).collect();
        assert_eq!(edges.len(), 1); // execution dedup is distinct from archive fidelity
        assert_eq!(edges[0].to_pin, "steps");
        let PinValue::String(meta) = &node.params["gh_source_ports"] else { panic!("expected archive text"); };
        let meta: serde_json::Value = serde_json::from_str(meta).unwrap();
        assert_eq!(meta[0]["port_index"], 1);
        assert_eq!(meta[0]["declared_count"], 2);
        assert_eq!(meta[0]["records"], serde_json::json!([
            ["Source", 1, SLIDER_GUID],
            ["Source", 0, format!(" {SLIDER_GUID} ")],
        ]));
    }

    #[test]
    fn missing_live_stock_source_keeps_stored_value_but_cannot_execute_it() {
        let fixture = |source: &str| ghx_with(&format!(r#"<chunk name="Object"><item name="GUID">{STOCK_SERIES_GUID}</item>
          <chunk name="Container"><item name="Name">Series</item><item name="InstanceGuid">{ADD_GUID}</item>
            <chunk name="param_input" index="2">
              <item name="SourceCount">1</item>{source}
              <chunk name="PersistentData"><chunk name="Branch"><chunk name="Item">
                <item name="number">19</item>
              </chunk></chunk></chunk>
            </chunk>
          </chunk></chunk>"#));
        let unknown = format!("<item name=\"Source\" index=\"0\">{BOX_GUID}</item>");
        for source in ["", &unknown] {
            let report = parse_ghx_str(&fixture(source)).unwrap();
            assert_eq!((report.mapped_components, report.fallback_components), (0, 1));
            let node = node_by_kind(&report, FALLBACK_KIND);
            assert_eq!(node.params["gh_unresolved_live_input"], PinValue::String("list.series".into()));
            assert_eq!(node.params["count"], PinValue::Float(19.0));
            assert!(report.graph.wires.is_empty());
        }
    }

    #[test]
    fn native_number_branch_uses_authored_indices_and_does_not_flatten_trees() {
        let branch = r#"<chunk name="Branch" index="0"><items><item name="Path">{7;2}</item>
          <item name="Count">3</item></items><chunks>
          <chunk name="Item" index="2"><items><item name="number">-2.5</item></items></chunk>
          <chunk name="Item" index="0"><items><item name="number">8</item></items></chunk>
          <chunk name="Item" index="1"><items><item name="number">0</item></items></chunk>
          </chunks></chunk>"#;
        let one = |branches: &str| ghx_with(&format!(r#"<chunk name="Object" index="0">
          <item name="GUID">{STOCK_NUMBER_GUID}</item><chunk name="Container">
          <item name="Name">Number</item><item name="InstanceGuid">{ADD_GUID}</item>
          <chunk name="PersistentData"><chunks>{branches}</chunks></chunk>
          </chunk></chunk>"#));
        let single = parse_ghx_str(&one(branch)).unwrap();
        let node = node_by_kind(&single, "input.float_list");
        assert_eq!(node.params["values"], PinValue::FloatList(vec![8.0, 0.0, -2.5]));
        let multi = parse_ghx_str(&one(&format!("{branch}<chunk name=\"Branch\" index=\"1\"><item name=\"Path\">{{9}}</item></chunk>"))).unwrap();
        let node = node_by_kind(&multi, "input.float_tree");
        assert_eq!(node.params["values"], PinValue::FloatTree(vec![
            TreeBranch { path: vec![7, 2], items: vec![8.0, 0.0, -2.5] },
            TreeBranch { path: vec![9], items: vec![] },
        ]));
        let PinValue::String(json) = &node.params["gh_number_persistent"] else { panic!("expected archive text"); };
        assert!(json.contains("{7;2}") && json.contains("{9}"));
    }

    fn number_tree_ghx(marker: &str, branches: &str) -> String {
        ghx_with(&format!(r#"<chunk name="Object">
          <item name="GUID">{STOCK_NUMBER_GUID}</item><chunk name="Container">
          <item name="Name">Number</item><item name="InstanceGuid">{ADD_GUID}</item>
          {marker}<chunk name="PersistentData">{branches}</chunk></chunk></chunk>"#))
    }

    #[test]
    fn native_number_tree_marker_restores_v2_order_and_reads_v1() {
        let marker = |value: &str| format!(r#"<item name="TOMO3D_NumberTree">{value}</item>"#);
        let branches = r#"<chunk name="Branch" index="2"><item name="Path">{7}</item>
            <chunk name="Item" index="0"><item name="number" type_code="6">-2</item></chunk>
            <chunk name="Item" index="1"><item name="number" type_code="6">0</item></chunk>
            <chunk name="Item" index="2"><item name="number" type_code="6">0</item></chunk></chunk>
          <chunk name="Branch" index="0"><item name="Path">{1}</item></chunk>
          <chunk name="Branch" index="1"><item name="Path">{2}</item></chunk>"#;
        let fixtures = [
            ("2:[[[7],[-2147483648,-7,0]],[[2],[]],[[1]]]", branches, vec![
                TreeBranch { path: vec![i32::MIN,-7,0], items: vec![-2.,0.,0.] },
                TreeBranch { path: vec![], items: vec![] },
                TreeBranch { path: vec![1], items: vec![] },
            ]),
            ("2:[[[7]],[[2]],[[1]]]", branches, vec![
                TreeBranch { path: vec![7], items: vec![-2.,0.,0.] },
                TreeBranch { path: vec![2], items: vec![] },
                TreeBranch { path: vec![1], items: vec![] },
            ]),
            ("2:[]", r#"<item name="Count">0</item>"#, vec![]),
            ("1", r#"<item name="Count">0</item>"#, vec![]),
            ("1:0", r#"<chunk name="Branch" index="0"><item name="Path">{9}</item></chunk>"#,
                vec![TreeBranch { path: vec![], items: vec![] }]),
        ];
        for (text, archive, expected) in fixtures {
            let report = parse_ghx_str(&number_tree_ghx(&marker(text), archive)).unwrap();
            let node = node_by_kind(&report, "input.float_tree");
            assert_eq!(node.params["values"], PinValue::FloatTree(expected));
            assert!(node.params.contains_key("gh_number_persistent"));
        }
        let text = "2:[[[9],[]]]";
        let archive = r#"<chunk name="Branch" index="0"><item name="Path">{9}</item></chunk>"#;
        let report = parse_ghx_str(&number_tree_ghx(&(marker(text) + &marker(text)), archive)).unwrap();
        let node = node_by_kind(&report, "input.float_tree");
        assert_eq!(node.params["values"], PinValue::FloatTree(vec![TreeBranch { path: vec![], items: vec![] }]));
        let stored: Vec<String> = serde_json::from_str(node.params["gh_number_tree_markers"].as_str().unwrap()).unwrap();
        assert_eq!(stored, [text, text]);
    }

    #[test]
    fn native_number_tree_does_not_coerce_invalid_markers_unknown_leaves_or_live_data() {
        let marker = |value: &str| format!(r#"<item name="TOMO3D_NumberTree">{value}</item>"#);
        let float = r#"<chunk name="Branch" index="0"><item name="Path">{2}</item>
            <chunk name="Item" index="0"><item name="number" type_code="6">-3</item></chunk></chunk>"#;
        let float2 = format!(r#"{float}<chunk name="Branch" index="1"><item name="Path">{{5}}</item></chunk>"#);
        let text_leaf = float.replace(r#"type_code="6""#, r#"type_code="10""#);
        for (data, branches) in [
            (marker("3:[[2]]"), float),
            (marker("2:[[[2],[-1]],[[2],[-9]]]"), &float2),
            (marker("2:[[[2],[]],[[5],[]]]"), &float2),
            (marker("2:[[[2],[]],[[6],[-9]]]"), &float2),
            (marker("1:9"), float),
            (marker("2:[[[2]]]") + &marker("1"), float),
            (marker("2:[[[2]]]"), &text_leaf),
            ("".to_string(), &text_leaf),
            (marker("2:[[[2]]]") + r#"<item name="Flatten">true</item>"#, float),
            (marker("2:[[[2]]]") + r#"<item name="SourceCount">1</item>"#, float),
        ] {
            let report = parse_ghx_str(&number_tree_ghx(&data, branches)).unwrap();
            let fallback = node_by_kind(&report, FALLBACK_KIND);
            assert!(fallback.params.contains_key("gh_number_persistent"));
            assert!(!fallback.params.contains_key("values"));
            assert!(!fallback.params.contains_key("value"));
        }
        let competing = ["2:[[[2]]]", "1"];
        let report = parse_ghx_str(&number_tree_ghx(&(marker(competing[0]) + &marker(competing[1])), float)).unwrap();
        let fallback = node_by_kind(&report, FALLBACK_KIND);
        let saved: Vec<String> = serde_json::from_str(fallback.params["gh_number_tree_markers"].as_str().unwrap()).unwrap();
        assert_eq!(saved, competing);
        let with_live = number_tree_ghx(&marker("2:[[[2]]]"), float).replace("</Archive>",
            &format!(r#"<Wire From="{SLIDER_GUID}" To="{ADD_GUID}" SourceIndex="0" TargetIndex="0"/></Archive>"#));
        let report = parse_ghx_str(&with_live).unwrap();
        let fallback = node_by_kind(&report, FALLBACK_KIND);
        assert!(fallback.params["gh_external_source_ports"].as_str().unwrap().contains(SLIDER_GUID));
        assert!(!fallback.params.contains_key("values"));
    }

    #[test]
    fn native_text_stays_opaque_and_keeps_type10_and_null_leaves() {
        let archive = ghx_with(&format!(r#"<chunk name="Object"><item name="GUID">{STOCK_TEXT_GUID}</item>
          <chunk name="Container"><item name="Name">Text</item><item name="InstanceGuid">{ADD_GUID}</item>
          <chunk name="PersistentData"><chunk name="Branch" index="0"><item name="Path">{{0}}</item>
          <chunk name="Item" index="0"><item name="null_string" type_code="1">true</item>
            <item name="string" type_code="10"></item></chunk>
          <chunk name="Item" index="1"><item name="null_string" type_code="1">false</item>
            <item name="string" type_code="10">0</item></chunk></chunk></chunk></chunk></chunk>"#));
        let report = parse_ghx_str(&archive).unwrap();
        let fallback = node_by_kind(&report, FALLBACK_KIND);
        let archive: serde_json::Value = serde_json::from_str(fallback.params["gh_persistent_original"].as_str().unwrap()).unwrap();
        assert_eq!(archive["children"][0]["children"][1]["children"][0]["text"], "true");
        assert_eq!(archive["children"][0]["children"][1]["children"][1]["attrs"]["type"], "10");
        assert_eq!(archive["children"][0]["children"][2]["children"][1]["text"], "0");
        assert!(!fallback.params.contains_key("values"));
    }

    #[test]
    fn native_parameter_data_keeps_live_panel_sources_and_distinct_math_ports() {
        let panel = |id: &str, text: &str| format!(r#"<chunk name="Object"><item name="GUID">{STOCK_PANEL_GUID}</item>
          <chunk name="Container"><item name="Name">Panel</item><item name="InstanceGuid">{id}</item>
          <item name="SourceCount">0</item><item name="UserText">{text}</item></chunk></chunk>"#);
        let mul = format!(r#"<chunk name="Object"><item name="GUID">{STOCK_MUL_GUID}</item>
          <chunk name="Container"><item name="Name">Multiplication</item><item name="InstanceGuid">{ADD_GUID}</item>
          <chunk name="ParameterData"><chunk name="InputParam" index="1"><item name="Name">Input</item>
            <item name="Source" index="0">{BOX_GUID}</item></chunk>
          <chunk name="InputParam" index="0"><item name="Name">Input</item>
            <item name="Source" index="0">{SLIDER_GUID}</item></chunk>
          </chunk></chunk></chunk>"#);
        let report = parse_ghx_str(&ghx_with(&(panel(SLIDER_GUID, " -2.5 ") + &panel(BOX_GUID, "4") + &mul))).unwrap();
        let a = report.graph.node(SLIDER_GUID).unwrap();
        assert_eq!(a.params["user_text"], PinValue::String(" -2.5 ".to_string()));
        assert_eq!(a.params["value"], PinValue::Float(-2.5));
        assert!(report.graph.wires.iter().any(|w| w.from_node == SLIDER_GUID && w.to_node == ADD_GUID && w.to_pin == "a"));
        assert!(report.graph.wires.iter().any(|w| w.from_node == BOX_GUID && w.to_node == ADD_GUID && w.to_pin == "b"));
    }

    #[test]
    fn stock_live_display_panel_reads_actual_native_slider_not_dormant_text() {
        let panel=|source:&str|format!(r#"<chunk name="Object"><item name="GUID">{STOCK_PANEL_GUID}</item>
          <chunk name="Container"><item name="Name">Panel</item><item name="InstanceGuid">{BOX_GUID}</item>
          <item name="SourceCount">1</item><item name="Source">{source}</item><item name="UserText">stale</item></chunk></chunk>"#);
        let imported=parse_ghx_str(&ghx_with(&(slider_object()+&panel(SLIDER_GUID)))).unwrap();
        assert_eq!(imported.graph.node(BOX_GUID).unwrap().kind,"output.data_panel");
        assert_eq!(imported.graph.node(BOX_GUID).unwrap().params["user_text"],PinValue::String("stale".into()));
        let pin=crate::evaluator::brep_v2_bridge::ExactOutputPin{node:BOX_GUID.into(),port:"report".into(),body:tomo_nurbs::brep::v2::BodyId("panel".into())};
        let batch=crate::evaluator::brep_v2_bridge::evaluate_exact_preview_batch(&imported.graph,&[pin]).unwrap();
        assert!(batch.diagnostics.is_empty(),"{:?}",batch.diagnostics);
        let crate::evaluator::brep_v2_bridge::ExactPreviewVisualValue::DataPanel(report)=&batch.visuals[0].value else{panic!("expected data receipt")};
        let v=serde_json::to_value(report).unwrap();
        assert_eq!(v["rows"][0]["items"][0],serde_json::json!({"kind":"Float","value":7.5}));
        let missing=parse_ghx_str(&ghx_with(&(slider_object()+&panel("ffffffff-ffff-ffff-ffff-ffffffffffff")))).unwrap();
        assert_eq!(missing.graph.node(BOX_GUID).unwrap().kind,FALLBACK_KIND);
    }

    #[test]
    fn stock_expression_maps_ordered_scalar_slots_and_keeps_opaque_dialects_nonexecuting() {
        let object = |guid: &str, formula: &str| format!(r#"<chunk name="Object">
          <item name="GUID">{guid}</item><chunk name="Container"><item name="Name">Expression</item>
          <item name="InstanceGuid">{ADD_GUID}</item><item name="Expression">{formula}</item>
          <chunk name="ParameterData"><chunk name="InputParam" index="1"><item name="Name">Variable h</item>
            <item name="InstanceGuid">aaaaaaaa-1111-1111-1111-111111111111</item>
            <chunk name="PersistentData"><chunk name="Branch"><chunk name="Item" index="0">
              <item name="number" type_code="6">4.25</item>
            </chunk></chunk></chunk></chunk>
          <chunk name="InputParam" index="0"><item name="NickName">x</item>
            <item name="InstanceGuid">aaaaaaaa-2222-2222-2222-222222222222</item>
            <item name="SourceCount">1</item><item name="Source" index="0">{SLIDER_GUID}</item></chunk>
          <chunk name="OutputParam" index="0"><item name="Name">Result</item>
            <item name="InstanceGuid">aaaaaaaa-3333-3333-3333-333333333333</item></chunk></chunk>
          </chunk></chunk>"#);
        let contents = |guid, formula| ghx_with(&(slider_object() + &object(guid, formula)));
        let positive = parse_ghx_str(&contents(STOCK_EXPRESSION_GUID, "  h - 2e-1*x  ")).unwrap();
        let node = node_by_kind(&positive, SCALAR_EXPRESSION_KIND);
        assert_eq!(node.params["expression"], PinValue::String("  h - 2e-1*x  ".into()));
        assert_eq!(node.params["variable_slots"], PinValue::String("[\"x\",\"h\"]".into()));
        assert_eq!(node.params["v1"], PinValue::Float(4.25));
        assert!(!node.params.contains_key("v0"));
        assert!(positive.graph.wires.iter().any(|w| w.from_node == SLIDER_GUID && w.to_node == ADD_GUID && w.to_pin == "v0"));
        for (guid, text) in [(STOCK_EXPRESSION_GUID, "Format(&quot;{0}&quot;,x)"), (STOCK_EVALUATE_GUID, "x + h")] {
            let sink = box_object_with_height_source()
                .replace(ADD_GUID, BOX_GUID)
                .replace(SLIDER_GUID, "aaaaaaaa-3333-3333-3333-333333333333");
            let mut authored = slider_object() + &object(guid, text);
            authored.push_str(&sink);
            let report = parse_ghx_str(&ghx_with(&authored)).unwrap();
            let node = node_by_kind(&report, "gh.unmapped");
            assert!(node.params.contains_key("gh_expression_original"));
            assert!(!node.params.contains_key("variable_slots"));
            assert!(report.graph.wires.iter().any(|w| w.from_node == ADD_GUID && w.to_node == BOX_GUID && w.to_pin == "height"));
            let result = crate::evaluate_graph(&report.graph);
            assert!(result.meshes.is_empty() && result.nurbs_solids.is_empty());
            assert!(result.diagnostics.iter().any(|d| d.node_id.as_deref() == Some(ADD_GUID)
                && d.message.contains("preserved but cannot be evaluated")));
        }
    }

    #[test]
    fn explicit_live_numeric_parameters_do_not_feed_their_dormant_value_to_expression() {
        use crate::evaluator::brep_v2_bridge::evaluate_exact_node;
        use tomo_nurbs::brep::v2::BodyId;
        const PARAM: &str = "aaaaaaaa-1111-1111-1111-111111111111";
        const X: &str = "aaaaaaaa-2222-2222-2222-222222222222";
        const OUT: &str = "aaaaaaaa-3333-3333-3333-333333333333";
        const MISSING: &str = "aaaaaaaa-4444-4444-4444-444444444444";
        let expression = format!(r#"<chunk name="Object"><item name="GUID">{STOCK_EXPRESSION_GUID}</item>
          <chunk name="Container"><item name="Name">Expression</item><item name="InstanceGuid">{ADD_GUID}</item>
          <item name="Expression">x+x</item><chunk name="ParameterData">
          <chunk name="InputParam" index="0"><item name="Name">x</item><item name="InstanceGuid">{X}</item>
          <item name="Source">{PARAM}</item></chunk>
          <chunk name="OutputParam" index="0"><item name="Name">Result</item><item name="InstanceGuid">{OUT}</item></chunk>
          </chunk></chunk></chunk>"#);
        let box_node = box_object_with_height_source().replace(ADD_GUID, BOX_GUID).replace(SLIDER_GUID, OUT);
        for (guid, name, dormant) in [
            (STOCK_PANEL_GUID, "Panel", r#"<item name="UserText">22</item>"#),
            (STOCK_NUMBER_GUID, "Number", r#"<chunk name="PersistentData"><chunk name="Branch">
              <chunk name="Item" index="0"><item name="number" type_code="6">3.5</item></chunk></chunk></chunk>"#),
        ] {
            let object = format!(r#"<chunk name="Object"><item name="GUID">{guid}</item><chunk name="Container">
                <item name="Name">{name}</item><item name="InstanceGuid">{PARAM}</item>{dormant}</chunk></chunk>"#);
            let body = slider_object() + &object + &expression + &box_node;
            let control = parse_ghx_str(&ghx_with(&body)).unwrap();
            assert_eq!(control.graph.node(PARAM).unwrap().kind, "input.float_literal");
            assert!(evaluate_exact_node(&control.graph, BOX_GUID, BodyId("check".into())).is_ok());
            for (source, index, expected_wire) in [(SLIDER_GUID, 0, true), (MISSING, 0, false), (SLIDER_GUID, 4, false)] {
                let run = parse_ghx_str(&format!(r#"<Archive><chunk name="DefinitionObjects">{body}</chunk>
                    <Wire From="{source}" To="{PARAM}" FromIndex="{index}"/></Archive>"#)).unwrap();
                let node = run.graph.node(PARAM).unwrap();
                assert_eq!(node.kind, FALLBACK_KIND);
                assert!(!matches!(node.params.get("value"), Some(PinValue::Float(_))));
                assert!(node.params["gh_external_source_ports"].as_str().unwrap().contains(source));
                let incoming = run.graph.wires.iter().find(|wire| wire.to_node == PARAM);
                let port = if name == "Panel" { "panel" } else { "number" };
                assert_eq!(incoming.map(|wire| (wire.from_node.as_str(), wire.to_pin.as_str())),
                    expected_wire.then_some((SLIDER_GUID, port)));
                assert!(run.graph.wires.iter().any(|wire| wire.from_node == PARAM && wire.from_pin == port &&
                    wire.to_node == ADD_GUID && wire.to_pin == "v0"));
                assert!(evaluate_exact_node(&run.graph, BOX_GUID, BodyId("check".into())).is_err());
            }
        }
    }

    #[test]
    fn native_numeric_panel_preserves_real_multiline_text_without_coercion() {
        for (text, expected) in [("  +2.50e-1  ", Some(0.25)), ("3\n", None), ("1\r\n2", None), ("1\n2", None)] {
            let panel = format!(r#"<chunk name="Object"><item name="GUID">{STOCK_PANEL_GUID}</item>
                <chunk name="Container"><item name="Name">Panel</item><item name="InstanceGuid">{SLIDER_GUID}</item>
                <item name="UserText"><![CDATA[{text}]]></item></chunk></chunk>"#);
            let imported = parse_ghx_str(&ghx_with(&panel)).unwrap();
            let node = imported.graph.node(SLIDER_GUID).unwrap();
            assert_eq!(node.params["user_text"], PinValue::String(text.into()));
            if let Some(value) = expected {
                assert_eq!(node.kind, "input.float_literal");
                assert_eq!(node.params["value"], PinValue::Float(value));
            } else {
                assert_eq!(node.kind, FALLBACK_KIND);
                assert_eq!(node.params["value"], PinValue::String(text.into()));
            }
        }
    }

    #[test]
    fn stock_expression_uses_authored_live_source_addresses_not_dormant_values() {
        use crate::evaluator::brep_v2_bridge::evaluate_exact_node;
        use tomo_nurbs::brep::v2::BodyId;
        const X: &str = "aaaaaaaa-1111-1111-1111-111111111111";
        const Y: &str = "aaaaaaaa-2222-2222-2222-222222222222";
        const OUT: &str = "aaaaaaaa-3333-3333-3333-333333333333";
        const MISSING: &str = "aaaaaaaa-4444-4444-4444-444444444444";
        let dormant = r#"<chunk name="PersistentData"><chunk name="Branch"><chunk name="Item" index="0">
            <item name="number" type_code="6">3.5</item></chunk></chunk></chunk>"#;
        let build = |input: &str, wires: &str| {
            let expression = format!(r#"<chunk name="Object"><item name="GUID">{STOCK_EXPRESSION_GUID}</item>
              <chunk name="Container"><item name="Name">Expression</item><item name="InstanceGuid">{ADD_GUID}</item>
              <item name="Expression">x+x</item><chunk name="ParameterData">
              <chunk name="InputParam" index="0"><item name="Name">x</item><item name="InstanceGuid">{X}</item>
              {dormant}{input}</chunk>
              <chunk name="InputParam" index="1"><item name="Name">y</item><item name="InstanceGuid">{Y}</item></chunk>
              <chunk name="OutputParam" index="0"><item name="Name">Result</item><item name="InstanceGuid">{OUT}</item></chunk>
              </chunk></chunk></chunk>"#);
            let objects = slider_object() + &expression;
            parse_ghx_str(&format!(r#"<Archive><chunk name="DefinitionObjects">{objects}</chunk>{wires}</Archive>"#)).unwrap()
        };
        let live = format!(r#"<Wire From="{SLIDER_GUID}" To="{X}" FromIndex="0"/>"#);
        let good = format!(r#"<item name="Source" index="0">{SLIDER_GUID}</item><item name="SourceIndex" index="0">0</item>"#);
        let missing = format!(r#"<Wire From="{MISSING}" To="{X}" FromIndex="0"/>"#);
        let unused = format!(r#"<Wire From="{MISSING}" To="{Y}" FromIndex="4"/>"#);
        let target_conflict = format!(r#"<Wire From="{SLIDER_GUID}" To="{X}" ToIndex="1"/>"#);
        let wrong_global = format!(r#"<Wire From="{SLIDER_GUID}" To="{X}" FromIndex="4"/>"#);
        let wrong_embedded = good.replace("index=\"0\">0</item>", "index=\"0\">4</item>");
        let unresolved_embedded = good.replace(SLIDER_GUID, MISSING);
        let center = |mut graph: BlueprintGraph| {
            for (node, kind, params) in [
                ("check:point", "math.make_vec3", HashMap::new()),
                ("check:sphere", "solid.sphere", HashMap::from([("radius".to_string(), PinValue::Float(1.0))])),
            ] {
                graph.nodes.push(NodeInstance { id: node.into(), kind: kind.into(), params, position: [0.0; 2], label: None });
            }
            for (source, port, target, input) in [
                (ADD_GUID, "result", "check:point", "x"), ("check:point", "vec", "check:sphere", "center"),
            ] {
                graph.wires.push(Wire { id: target.into(), from_node: source.into(), from_pin: port.into(),
                    to_node: target.into(), to_pin: input.into() });
            }
            evaluate_exact_node(&graph, "check:sphere", BodyId("check:body".into())).map(|body| body.placement.frame().origin.x)
        };
        for (input, wires) in [("", live.as_str()), (good.as_str(), live.as_str()), (good.as_str(), unused.as_str())] {
            let report = build(input, wires);
            let node = report.graph.node(ADD_GUID).unwrap();
            assert_eq!(node.kind, SCALAR_EXPRESSION_KIND);
            assert!(!node.params.contains_key("v0"));
            assert_eq!(report.graph.wires.iter().filter(|w| w.to_node == ADD_GUID && w.to_pin == "v0").count(), 1);
            assert_eq!(center(report.graph).unwrap(), 15.0);
        }
        for (input, wires) in [("", missing.as_str()), ("", &(live.clone() + &missing)),
            ("", wrong_global.as_str()), ("", target_conflict.as_str()), (wrong_embedded.as_str(), ""),
            (unresolved_embedded.as_str(), "")]
        {
            let report = build(input, wires);
            let node = report.graph.node(ADD_GUID).unwrap();
            assert_eq!(node.kind, "gh.unmapped");
            assert!(!node.params.contains_key("v0"));
            assert!(node.params["gh_expression_original"].as_str().unwrap().contains("3.5"));
            if !wires.is_empty() {
                assert!(node.params["gh_expression_external_wires"].as_str().unwrap().contains(X));
            }
            if wires.contains(SLIDER_GUID) && wires.contains(MISSING) {
                assert!(report.graph.wires.iter().any(|w| w.from_node == SLIDER_GUID && w.to_node == ADD_GUID));
                assert!(node.params["gh_expression_external_wires"].as_str().unwrap().contains(MISSING));
            }
            assert!(center(report.graph).is_err());
        }
    }

    // -- GHX / XML tests ----------------------------------------------------

    #[test]
    fn ghx_float_slider_value_min_max() {
        let report = parse_ghx_str(&ghx_with(&slider_object())).unwrap();
        assert_eq!(report.source_format, "ghx");
        assert_eq!(report.total_components, 1);
        assert_eq!(report.mapped_components, 1);
        assert_eq!(report.fallback_components, 0);
        let node = node_by_kind(&report, "input.float_slider");
        assert_eq!(node.params["value"], PinValue::Float(7.5));
        assert_eq!(node.params["min"], PinValue::Float(0.0));
        assert_eq!(node.params["max"], PinValue::Float(20.0));
        assert_eq!(node.params["decimals"], PinValue::Int(2));
        assert_eq!(node.label.as_deref(), Some("Height"));
    }

    #[test]
    fn ghx_int_slider_when_decimals_zero() {
        let report = parse_ghx_str(&ghx_with(&int_slider_object())).unwrap();
        let node = node_by_kind(&report, "input.int_slider");
        assert_eq!(node.params["value"], PinValue::Int(4));
        assert_eq!(node.params["min"], PinValue::Int(1));
        assert_eq!(node.params["max"], PinValue::Int(9));
    }

    #[test]
    fn ghx_pivot_position_parsed() {
        let report = parse_ghx_str(&ghx_with(&slider_object())).unwrap();
        let node = node_by_kind(&report, "input.float_slider");
        assert_eq!(node.position, [120.0, 240.0]);
    }

    #[test]
    fn ghx_source_guid_becomes_wire_to_height_pin() {
        let xml = ghx_with(&format!(
            "{}{}",
            slider_object(),
            box_object_with_height_source()
        ));
        let report = parse_ghx_str(&xml).unwrap();
        assert_eq!(report.mapped_components, 2);
        let wire = report
            .graph
            .wires
            .iter()
            .find(|w| w.to_pin == "height")
            .expect("wire into Box Height pin");
        assert_eq!(wire.from_node, SLIDER_GUID);
        assert_eq!(wire.from_pin, "value");
        assert_eq!(wire.to_node, ADD_GUID);
    }

    #[test]
    fn ghx_terminal_geometry_gets_event_and_viewport() {
        let xml = ghx_with(&format!(
            "{}{}",
            slider_object(),
            box_object_with_height_source()
        ));
        let report = parse_ghx_str(&xml).unwrap();
        let event = node_by_kind(&report, "event.on_build");
        assert_eq!(event.id, "gh_event");
        let viewport = node_by_kind(&report, "output.viewport");
        assert!(
            report
                .graph
                .wires
                .iter()
                .any(|w| w.from_node == ADD_GUID
                    && w.from_pin == "geometry"
                    && w.to_node == viewport.id
                    && w.to_pin == "geometry"),
            "geometry wire into viewport"
        );
        assert!(
            report
                .graph
                .wires
                .iter()
                .any(|w| w.from_node == "gh_event"
                    && w.from_pin == "exec"
                    && w.to_node == viewport.id
                    && w.to_pin == "exec"),
            "exec wire event -> viewport"
        );
    }

    #[test]
    fn gh_import_evaluates_to_geometry() {
        let xml = ghx_with(&box_object_with_height_source());
        let report = parse_ghx_str(&xml).unwrap();
        let result = crate::evaluate_graph(&report.graph);
        assert!(
            !result.meshes.is_empty(),
            "box graph should tessellate: {:?}",
            result.diagnostics
        );
    }

    #[test]
    fn ghx_boolean_toggle() {
        let guid = "44444444-4444-4444-4444-444444444444";
        let obj = format!(
            "<chunk name=\"Object\" index=\"0\">\
             <item name=\"InstanceGuid\">{guid}</item>\
             <chunk name=\"Container\">\
             <item name=\"Name\">Boolean Toggle</item><item name=\"NickName\">On</item>\
             <chunk name=\"Toggle\"><item name=\"Value\">True</item></chunk>\
             </chunk></chunk>"
        );
        let report = parse_ghx_str(&ghx_with(&obj)).unwrap();
        let node = node_by_kind(&report, "input.bool_toggle");
        assert_eq!(node.params["value"], PinValue::Bool(true));
    }

    #[test]
    fn ghx_panel_text_preserved_in_fallback() {
        let guid = "55555555-5555-5555-5555-555555555555";
        let obj = format!(
            "<chunk name=\"Object\" index=\"0\">\
             <item name=\"InstanceGuid\">{guid}</item>\
             <chunk name=\"Container\">\
             <item name=\"Name\">Panel</item><item name=\"NickName\">Note</item>\
             <item name=\"UserText\">Hello Grasshopper</item>\
             </chunk></chunk>"
        );
        let report = parse_ghx_str(&ghx_with(&obj)).unwrap();
        assert_eq!(report.fallback_components, 1);
        let node = node_by_kind(&report, FALLBACK_KIND);
        assert_eq!(
            node.params["text"],
            PinValue::String("Hello Grasshopper".to_string())
        );
        assert!(node.label.as_deref().unwrap_or("").contains("Panel"));
        assert!(node.label.as_deref().unwrap_or("").contains("Note"));
    }

    #[test]
    fn ghx_unmapped_component_falls_back_with_label_and_warning() {
        let guid = "66666666-6666-6666-6666-666666666666";
        let obj = format!(
            "<chunk name=\"Object\" index=\"0\">\
             <item name=\"InstanceGuid\">{guid}</item>\
             <chunk name=\"Container\">\
             <item name=\"Name\">Kangaroo Physics</item><item name=\"NickName\">K2</item>\
             <item name=\"GUID\">77777777-7777-7777-7777-777777777777</item>\
             </chunk>\
             <chunk name=\"Inputs\"><chunk name=\"Param\" index=\"0\">\
             <item name=\"Name\">Geometry</item>\
             </chunk></chunk></chunk>"
        );
        let report = parse_ghx_str(&ghx_with(&obj)).unwrap();
        assert_eq!(report.total_components, 1);
        assert_eq!(report.mapped_components, 0);
        assert_eq!(report.fallback_components, 1);
        let node = node_by_kind(&report, FALLBACK_KIND);
        let label = node.label.clone().unwrap_or_default();
        assert!(label.contains("Kangaroo Physics"), "label={label}");
        assert!(label.contains("K2"), "label={label}");
        assert_eq!(
            node.params["gh_name"],
            PinValue::String("Kangaroo Physics".to_string())
        );
        assert!(
            report
                .warnings
                .iter()
                .any(|w| w.contains("Kangaroo Physics")),
            "warnings={:?}",
            report.warnings
        );
    }

    #[test]
    fn ghx_group_counts_as_group_not_node() {
        let guid = "88888888-8888-8888-8888-888888888888";
        let obj = format!(
            "<chunk name=\"Object\" index=\"5\">\
             <item name=\"InstanceGuid\">{guid}</item>\
             <chunk name=\"Container\">\
             <item name=\"Name\">Group</item><item name=\"NickName\">Grp</item>\
             <chunk name=\"Members\">\
             <item name=\"Item0\">{SLIDER_GUID}</item>\
             <item name=\"Item1\">{BOX_GUID}</item>\
             </chunk></chunk></chunk>"
        );
        let xml = ghx_with(&format!("{}{obj}", slider_object()));
        let report = parse_ghx_str(&xml).unwrap();
        assert_eq!(report.groups_imported, 1);
        assert_eq!(report.total_components, 2);
        assert_eq!(report.mapped_components, 1);
        assert!(
            report.graph.nodes.iter().all(|n| n.id != guid),
            "group must not become a node"
        );
    }

    #[test]
    fn ghx_component_mapping_table_covers_spec_list() {
        // Every name from the spec mapping list must map to a catalog kind
        // (special slider/toggle/panel/group handled separately).
        let names = [
            "Construct Point",
            "Deconstruct",
            "Line",
            "Circle",
            "Rectangle",
            "Polygon",
            "Polyline",
            "Interpolate",
            "Box",
            "Center Box",
            "Sphere",
            "Cylinder",
            "Cone",
            "Extrude",
            "Loft",
            "Pipe",
            "Sweep1",
            "Sweep2",
            "Move",
            "Rotate",
            "Scale",
            "Mirror",
            "Series",
            "Range",
            "Cull Pattern",
            "Dispatch",
            "Shift List",
            "Weave",
            "Jitter",
            "SubList",
            "Addition",
            "Subtraction",
            "Multiplication",
            "Division",
            "Remap Numbers",
            "Voronoi",
            "Delaunay Mesh",
            "Boundary Surfaces",
            "Solid Union",
            "Solid Difference",
            "Solid Intersection",
            "Surface Closest Point",
            "Contour",
            "Section",
            "Divide Curve",
        ];
        assert!(names.len() >= 40);
        let catalog_kinds: HashSet<String> =
            node_catalog().iter().map(|s| s.kind.clone()).collect();
        for name in names {
            let norm = normalize_key(name);
            let kind = map_component_kind(&norm)
                .unwrap_or_else(|| panic!("{name} should map"));
            assert!(
                catalog_kinds.contains(kind),
                "{name} maps to {kind} which is not in the catalog"
            );
        }
    }

    #[test]
    fn ghx_mapped_kinds_exist_in_catalog() {
        let xml = ghx_with(&format!(
            "{}{}",
            slider_object(),
            box_object_with_height_source()
        ));
        let report = parse_ghx_str(&xml).unwrap();
        let catalog_kinds: HashSet<String> =
            node_catalog().iter().map(|s| s.kind.clone()).collect();
        for node in &report.graph.nodes {
            assert!(
                catalog_kinds.contains(&node.kind),
                "node kind {} missing from catalog",
                node.kind
            );
        }
    }

    #[test]
    fn ghx_xml_entities_decoded_in_panel_text() {
        let guid = "aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa";
        let obj = format!(
            "<chunk name=\"Object\" index=\"0\">\
             <item name=\"InstanceGuid\">{guid}</item>\
             <chunk name=\"Container\">\
             <item name=\"Name\">Panel</item><item name=\"NickName\">N</item>\
             <item name=\"UserText\">Fish &amp; Chips &lt;3</item>\
             </chunk></chunk>"
        );
        let report = parse_ghx_str(&ghx_with(&obj)).unwrap();
        let node = node_by_kind(&report, FALLBACK_KIND);
        assert_eq!(
            node.params["text"],
            PinValue::String("Fish & Chips <3".to_string())
        );
    }

    #[test]
    fn ghx_malformed_xml_errors() {
        assert!(parse_ghx_str("<Archive><chunk name=\"Definition\">").is_err());
        assert!(parse_ghx_str("").is_err());
        assert!(parse_ghx_str("not xml at all").is_err());
    }

    #[test]
    fn ghx_empty_archive_reports_warning_not_nodes() {
        let report = parse_ghx_str(&ghx_with("")).unwrap();
        assert_eq!(report.total_components, 0);
        assert!(report.graph.nodes.is_empty());
        assert!(!report.warnings.is_empty());
    }

    #[test]
    fn ghx_unresolved_source_warns_and_skips_wire() {
        let obj = format!(
            "<chunk name=\"Object\" index=\"0\">\
             <item name=\"InstanceGuid\">{ADD_GUID}</item>\
             <chunk name=\"Container\">\
             <item name=\"Name\">Box</item>\
             <chunk name=\"Inputs\"><chunk name=\"Param\" index=\"2\">\
             <item name=\"Name\">Height</item>\
             <item name=\"Source\">deadbeef-dead-beef-dead-beefdeadbeef</item>\
             <item name=\"SourceIndex\">0</item>\
             </chunk></chunk></chunk></chunk>"
        );
        let report = parse_ghx_str(&ghx_with(&obj)).unwrap();
        assert!(
            report.warnings.iter().any(|w| w.contains("Unresolved")),
            "{:?}",
            report.warnings
        );
        assert!(
            report.graph.wires.iter().all(|w| w.to_node != ADD_GUID || w.to_pin != "height"),
            "no wire should be created for an unresolved source"
        );
    }

    // -- GZip / Deflate tests ------------------------------------------------

    #[test]
    fn gzip_stored_round_trip_through_parse_gh_bytes() {
        let xml = ghx_with(&slider_object());
        let gz = gzip_store(xml.as_bytes());
        let report = parse_gh_bytes(&gz).unwrap();
        assert_eq!(report.source_format, "gh");
        assert_eq!(report.mapped_components, 1);
        let node = node_by_kind(&report, "input.float_slider");
        assert_eq!(node.params["value"], PinValue::Float(7.5));
    }

    #[test]
    fn gzip_fixed_huffman_vector_decompresses() {
        // zlib Z_FIXED output for the payload below (verified BTYPE=1).
        let hex = "1f8b08000000000000030bc94855282ccd4cce56482aca2fcf5348cbaf50c82acd2d2856c82f4b2d5228014ae72456552aa4e4a7eb29b81725161767e417140065128b923332cb521592334af3b215fc93b252934b149cf3f34a1233f380d27e89b9a90a618939a5a97a0a21a3768cda3144ed00002598726f20030000";
        let payload = "The quick brown fox jumps over the lazy dog. Grasshopper archive chunk Object Container Name Value. ".repeat(8);
        let out = gzip_decompress(&hex_bytes(hex)).unwrap();
        assert_eq!(String::from_utf8(out).unwrap(), payload);
    }

    #[test]
    fn gzip_dynamic_huffman_vector_decompresses() {
        // zlib default-strategy output for the payload below (BTYPE=2).
        let hex = "1f8b0800000000000003edcdb91180201005d0567e05366160a68963bee22a78b0c8e155bdb4e18cf10b5eab197b326a41efe5b418e5c29c361720077bc4cc2b3d3706990a549e42d0e25c16f24a9b83a174b20b9a7e6615518a8d646ce69a3646476be202ed7ffcc7478f172598726f20030000";
        let payload = "The quick brown fox jumps over the lazy dog. Grasshopper archive chunk Object Container Name Value. ".repeat(8);
        let out = gzip_decompress(&hex_bytes(hex)).unwrap();
        assert_eq!(String::from_utf8(out).unwrap(), payload);
    }

    #[test]
    fn gzip_bad_magic_errors() {
        assert!(gzip_decompress(&[1, 2, 3, 4]).is_err());
        assert!(parse_gh_bytes(&[]).is_err());
    }

    #[test]
    fn gzip_with_filename_field_decompresses() {
        let gz = gzip_store(b"<Archive/>");
        let mut rebuilt = vec![0x1f, 0x8b, 8, 0x08, 0, 0, 0, 0, 0, 255];
        rebuilt.extend_from_slice(b"definition.ghx\0");
        rebuilt.extend_from_slice(&gz[10..]);
        let out = gzip_decompress(&rebuilt).unwrap();
        assert_eq!(out, b"<Archive/>".to_vec());
    }

    // -- Binary GH_Archive tests ----------------------------------------------

    #[test]
    fn binary_archive_round_trip_maps_slider() {
        let bytes = binary_slider_archive();
        let report = parse_gh_bytes(&bytes).unwrap();
        assert_eq!(report.source_format, "gh");
        assert_eq!(report.mapped_components, 1);
        let node = node_by_kind(&report, "input.float_slider");
        assert_eq!(node.params["value"], PinValue::Float(3.25));
        assert_eq!(node.params["max"], PinValue::Float(10.0));
        assert_eq!(node.label.as_deref(), Some("Width"));
    }

    #[test]
    fn binary_archive_gzipped_round_trip() {
        let gz = gzip_store(&binary_slider_archive());
        let report = parse_gh_bytes(&gz).unwrap();
        assert_eq!(report.source_format, "gh");
        assert_eq!(report.mapped_components, 1);
        let node = node_by_kind(&report, "input.float_slider");
        assert_eq!(node.params["value"], PinValue::Float(3.25));
    }

    #[test]
    fn binary_archive_truncated_errors() {
        let bytes = binary_slider_archive();
        let cut = &bytes[..bytes.len() / 2];
        assert!(parse_gh_bytes(cut).is_err());
    }

    #[test]
    fn binary_guid_formatting_uses_dotnet_order() {
        // .NET Guid byte order: u32/u16/u16 little-endian, rest as-is.
        let mut b = vec![0u8; 16];
        b[0..4].copy_from_slice(&0x12345678u32.to_le_bytes());
        b[4..6].copy_from_slice(&0x9abcu16.to_le_bytes());
        b[6..8].copy_from_slice(&0xdef0u16.to_le_bytes());
        b[8] = 0x11;
        b[9] = 0x22;
        for (i, v) in b[10..].iter_mut().enumerate() {
            *v = 0x30 + i as u8;
        }
        assert_eq!(format_guid(&b), "12345678-9abc-def0-1122-303132333435");
    }

    #[test]
    fn import_gh_file_reads_ghx_from_disk() {
        let path = std::env::temp_dir().join(format!(
            "tomo3d_gh_import_test_{}.ghx",
            std::process::id()
        ));
        std::fs::write(&path, ghx_with(&slider_object())).unwrap();
        let report = import_gh_file(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(report.source_format, "ghx");
        assert_eq!(report.mapped_components, 1);
    }

    #[test]
    fn import_gh_file_reads_gzipped_gh_from_disk() {
        let path = std::env::temp_dir().join(format!(
            "tomo3d_gh_import_test_{}.gh",
            std::process::id()
        ));
        std::fs::write(&path, gzip_store(binary_slider_archive().as_slice())).unwrap();
        let report = import_gh_file(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(report.source_format, "gh");
        assert_eq!(report.mapped_components, 1);
    }

    #[test]
    fn import_gh_file_missing_errors_with_path() {
        let path = Path::new("definitely_missing_tomo3d_test_file.ghx");
        let err = import_gh_file(path).unwrap_err();
        assert!(err.contains("definitely_missing_tomo3d_test_file.ghx"), "{err}");
    }
}

#[cfg(test)]
mod stock_cull_import_tests {
    use super::*;
    const LINE: &str = "c0011000-1111-4111-8111-000000000001";
    const DIVIDE: &str = "c0011000-1111-4111-8111-000000000002";
    const POINTS: &str = "c0011000-1111-4111-8111-000000000003";
    const PANEL: &str = "c0011000-1111-4111-8111-000000000004";
    const ODD: &str = "c0011000-1111-4111-8111-000000000005";
    const EVEN: &str = "c0011000-1111-4111-8111-000000000006";
    const MISSING: &str = "c0011000-1111-4111-8111-000000000007";

    fn object(id: &str, kind: &str, name: &str, body: &str) -> String {
        format!(r#"<chunk name="Object"><item name="GUID">{kind}</item>
          <chunk name="Container"><item name="InstanceGuid">{id}</item><item name="Name">{name}</item>{body}
          </chunk></chunk>"#)
    }
    fn cull(id: &str, invert: bool, source: Option<&str>, leaves: &str, count: usize) -> String {
        let source = source.map(|id|format!(r#"<item name="SourceCount">1</item><item name="Source" index="0">{id}</item>"#)).unwrap_or_default();
        object(id, STOCK_CULL_GUID, "Cull Pattern", &format!(r#"
          <chunk name="param_input" index="0"><item name="Name">List</item><item name="Source">{POINTS}</item></chunk>
          <chunk name="param_input" index="1"><item name="Name">Cull Pattern</item><item name="InvertBooleans">{invert}</item>
            {source}<chunk name="PersistentData"><item name="Count">1</item>
             <chunk name="Branch"><item name="Path">{{0}}</item><item name="Count">{count}</item>{leaves}</chunk>
            </chunk>
          </chunk>"#))
    }
    fn fixture(body: &str, panel: &str) -> GhImportReport {
        let line = object(LINE, STOCK_LINE_PARAM_GUID, "Line", r#"
            <chunk name="PersistentData"><item name="Count">1</item><chunk name="Branch">
              <item name="Path">{0}</item><item name="Count">1</item>
              <chunk name="Item" index="0"><item name="Line" type_code="70">2,18,0,6,18,0</item></chunk>
            </chunk></chunk>"#);
        let divide = object(DIVIDE, STOCK_DIVIDE_GUID, "Divide Curve", &format!(r#"
            <chunk name="param_input" index="0"><item name="Name">Curve</item><item name="Source">{LINE}</item></chunk>
            <chunk name="param_input" index="1"><item name="Name">Count</item>
             <chunk name="PersistentData"><chunk name="Branch"><chunk name="Item" index="0"><item name="number" type_code="3">4</item></chunk></chunk></chunk></chunk>
            <chunk name="param_output" index="0"><item name="Name">Points</item><item name="InstanceGuid">{POINTS}</item></chunk>"#));
        let panel = object(PANEL, STOCK_PANEL_GUID, "Panel", &format!(r#"
            <item name="UserText"><![CDATA[{panel}]]></item>
            <chunk name="PanelProperties"><item name="Multiline">false</item></chunk>"#));
        parse_ghx_str(&format!(r#"<Archive><chunk name="DefinitionObjects">{line}{divide}{panel}{body}</chunk></Archive>"#)).unwrap()
    }
    fn centers(graph: &BlueprintGraph, cull: &str) -> (Vec<f64>, Vec<String>) {
        use crate::evaluator::brep_v2_bridge::{evaluate_exact_preview_batch, ExactOutputPin};
        use tomo_nurbs::brep::v2::BodyId;
        let mut graph = graph.clone();
        graph.nodes.push(NodeInstance { id: "scratch:sphere".into(), kind: "solid.sphere".into(),
            params: [("radius".into(), PinValue::Float(0.5))].into(), position:[0.,0.], label:None });
        graph.wires.push(Wire { id:"scratch:probe".into(), from_node:cull.into(), from_pin:"points".into(),
            to_node:"scratch:sphere".into(), to_pin:"center".into() });
        let result = evaluate_exact_preview_batch(&graph, &[ExactOutputPin {
            node:"scratch:sphere".into(), port:"geometry".into(), body:BodyId("probe".into()),
        }]).unwrap();
        let xs = result.bodies.iter().map(|b| {
            assert_eq!((b.placement.frame().origin.y, b.placement.frame().origin.z),(18.,0.));
            b.placement.frame().origin.x
        }).collect();
        (xs,result.diagnostics.into_iter().map(|d| d.message).collect())
    }

    #[test]
    fn line_divide_cull_reads_live_bool_panel_and_inverts_only_one_input() {
        // Inactive stored value must not override the authored connected Panel.
        let stale = r#"<chunk name="Item" index="0"><item name="boolean" type_code="1">True</item></chunk>"#;
        let report = fixture(&(cull(ODD, false, Some(PANEL), stale, 1)+&cull(EVEN, true, Some(PANEL), stale, 1)), "False\r\nTrue");
        let node = report.graph.nodes.iter().find(|n| n.id == PANEL).unwrap();
        assert_eq!(node.kind, "input.bool_list");
        assert_eq!(node.params["values"], PinValue::BoolList(vec![false,true]));
        assert_eq!(node.params["user_text"].as_str(), Some("False\r\nTrue"));
        assert_eq!(centers(&report.graph, ODD), (vec![3.,5.], vec![]));
        assert_eq!(centers(&report.graph, EVEN), (vec![2.,4.,6.], vec![]));
    }

    #[test]
    fn mask_empty_is_not_null_or_missing_and_never_falls_back_to_a_stale_value() {
        let null_and_true = r#"<chunk name="Item" index="0"/><chunk name="Item" index="1"><item name="boolean" type_code="1">True</item></chunk>"#;
        let stale = r#"<chunk name="Item" index="0"><item name="boolean" type_code="1">True</item></chunk>"#;
        let empty = fixture(&cull(ODD,false,None,"",0),"unused");
        let empty_node = empty.graph.nodes.iter().find(|n| n.id == ODD).unwrap();
        assert_eq!(empty_node.params["pattern"], PinValue::BoolList(vec![]));
        let (empty_centers, diagnostics) = centers(&empty.graph, ODD);
        assert!(empty_centers.is_empty() && diagnostics.is_empty(), "{diagnostics:?}");
        for report in [
            fixture(&cull(ODD,false,None,null_and_true,2),"unused"),
            fixture(&cull(ODD,false,Some(MISSING),stale,1),"unused"),
            fixture(&cull(ODD,false,Some(PANEL),stale,1),"False\r\n\r\nTrue"),
        ] {
            let node = report.graph.nodes.iter().find(|n| n.id == ODD).unwrap();
            assert!(node.params.contains_key("gh_cull_pattern_persistent"));
            let (xs,errors) = centers(&report.graph, ODD);
            assert!(xs.is_empty() && !errors.is_empty());
        }
    }
}
