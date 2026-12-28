//! Non-geometric annotation semantics. Preserve original entity tags as well
//! as a typed view; display text is never the source for DXF re-export.

use super::CadError;
use serde::{Deserialize, Serialize};
use std::borrow::Cow;

type Pair = (i32, String);

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CadAnnotation {
    /// None means the ENTITIES section. A named block is a definition, not an instance.
    pub block_name: Option<String>,
    pub layer: String,
    pub handle: Option<String>,
    pub paper_space: bool,
    pub layout: Option<String>,
    pub data: CadAnnotationData,
    /// Ordered, undecoded DXF group values, including subclass markers and xdata.
    pub fields: Vec<(i32, String)>,
}

impl CadAnnotation {
    pub fn is_dimension_or_leader(&self) -> bool {
        matches!(
            self.data,
            CadAnnotationData::Dimension { .. } | CadAnnotationData::Leader { .. }
        )
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CadAnnotationData {
    Text {
        multiline: bool,
        raw_text: String,
        display_text: String,
        style: Option<String>,
    },
    Dimension {
        type_flags: i32,
        graphics_block: Option<String>,
        style: Option<String>,
        /// Distinguish missing, empty, " ", and "<>" (different AutoCAD semantics).
        text_override: Option<String>,
        actual_measurement: Option<f64>,
        definition_point_wcs: Option<[f64; 3]>,
        text_midpoint_ocs: Option<[f64; 3]>,
    },
    Leader {
        style: Option<String>,
        annotation_handle: Option<String>,
        arrow_enabled: Option<bool>,
        path_type: Option<i32>,
        vertices_wcs: Vec<[f64; 3]>,
    },
}

fn unit_escape(s: &[char]) -> Option<u16> {
    let [slash, u, plus, a, b, c, d, ..] = s else {
        return None;
    };
    if *slash != '\\' || *u != 'U' || *plus != '+' {
        return None;
    }
    [a, b, c, d]
        .into_iter()
        .try_fold(0u16, |n, ch| Some((n << 4) | ch.to_digit(16)? as u16))
}

fn unicode_escape(s: &[char]) -> Option<(char, usize)> {
    let a = unit_escape(s)?;
    if (0xD800..=0xDBFF).contains(&a) {
        let b = unit_escape(&s[7..])?;
        if !(0xDC00..=0xDFFF).contains(&b) {
            return None;
        }
        let c = 0x10000 + (((a as u32 - 0xD800) << 10) | (b as u32 - 0xDC00));
        Some((char::from_u32(c)?, 14))
    } else {
        Some((char::from_u32(a as u32)?, 7))
    }
}

// Autodesk AdCharFormatter::getMIFCodePage defines identifiers 1..5.
// Legacy MIF is a two-byte character, not a Unicode code point. Preserve
// malformed/unavailable code pages (including Johab) as original literal text.
fn mif_escape(s: &[char]) -> Option<(char, usize)> {
    let ['\\', 'M', '+', page, a, b, c, d, ..] = s else {
        return None;
    };
    let encoding = match page {
        '1' => encoding_rs::SHIFT_JIS,
        '2' => encoding_rs::BIG5,
        '3' => encoding_rs::EUC_KR,
        '5' => encoding_rs::GBK,
        _ => return None,
    };
    let byte = |hi: &char, lo: &char| Some(((hi.to_digit(16)? << 4) | lo.to_digit(16)?) as u8);
    let bytes = [byte(a, b)?, byte(c, d)?];
    let decoded = encoding.decode_without_bom_handling_and_without_replacement(&bytes)?;
    let mut chars = decoded.chars();
    let ch = chars.next()?;
    if chars.next().is_some() {
        return None;
    }
    Some((ch, 8))
}

pub(crate) fn dxf_unicode_name(raw: &str) -> String {
    if !raw.contains("\\U+") {
        return raw.to_owned();
    }
    let chars: Vec<char> = raw.chars().collect();
    let mut i = 0;
    let mut out = String::with_capacity(raw.len());
    while i < chars.len() {
        if let Some((c, n)) = unicode_escape(&chars[i..]) {
            out.push(c);
            i += n;
        } else {
            out.push(chars[i]);
            i += 1;
        }
    }
    out
}

/// Flatten only documented display switches. Preserve malformed/unknown codes
/// rather than discarding the rest of a note. The raw content remains separate.
pub(crate) fn dxf_display_text(raw: &str, multiline: bool) -> String {
    let s: Vec<char> = raw.chars().collect();
    let mut out = String::with_capacity(raw.len());
    let mut i = 0;
    while i < s.len() {
        if let Some((ch, n)) = unicode_escape(&s[i..]).or_else(|| mif_escape(&s[i..])) {
            out.push(ch);
            i += n;
            continue;
        }
        if s[i] == '%' && s.get(i + 1) == Some(&'%') {
            let mark = match s.get(i + 2).map(char::to_ascii_lowercase) {
                Some('d') => Some('°'),
                Some('p') => Some('±'),
                Some('c') => Some('Ø'),
                Some('u' | 'o' | 'k') => {
                    i += 3;
                    continue;
                }
                _ => None,
            };
            if let Some(ch) = mark {
                out.push(ch);
                i += 3;
                continue;
            }
        }
        if multiline {
            if matches!(s[i], '{' | '}') {
                i += 1;
                continue;
            }
            if s[i] == '\\' {
                match s.get(i + 1).copied() {
                    Some(ch @ ('\\' | '{' | '}')) => {
                        out.push(ch);
                        i += 2;
                        continue;
                    }
                    Some('P' | 'X' | '~') => {
                        out.push(' ');
                        i += 2;
                        continue;
                    }
                    Some('L' | 'l' | 'O' | 'o' | 'K' | 'k') => {
                        i += 2;
                        continue;
                    }
                    Some(
                        cmd @ ('A' | 'C' | 'c' | 'F' | 'f' | 'H' | 'Q' | 'T' | 'W' | 'p' | 'S'),
                    ) => {
                        // Do not consume a subsequent command if a terminator is missing.
                        let start = i + 2;
                        let end =
                            (start..s.len()).find(|&j| matches!(s[j], ';' | '\\' | '{' | '}'));
                        if let Some(j) = end.filter(|&j| s[j] == ';') {
                            if cmd == 'S' {
                                for &ch in &s[start..j] {
                                    out.push(if matches!(ch, '#' | '^') { '/' } else { ch });
                                }
                            }
                            i = j + 1;
                            continue;
                        }
                    }
                    _ => {}
                }
            }
        }
        out.push(s[i]);
        i += 1;
    }
    out
}

fn field(fields: &[Pair], code: i32) -> Option<&str> {
    fields
        .iter()
        .find_map(|(c, v)| (*c == code).then_some(v.as_str()))
}

/// Strip application-owned fields only in the interpretation view. Group 102
/// blocks may legally contain ordinary numeric or text tags (not entity data).
pub(crate) fn drawing_standard_fields(fields: &[Pair]) -> Result<Cow<'_, [Pair]>, CadError> {
    if !fields.iter().any(|(code, _)| *code == 102 || *code >= 1000) {
        return Ok(Cow::Borrowed(fields));
    }
    let mut depth = 0usize;
    let mut standard = Vec::new();
    for (code, value) in fields {
        if *code == 102 {
            if value.starts_with('{') {
                depth += 1;
            } else if value == "}" && depth > 0 {
                depth -= 1;
            } else {
                return Err(CadError::InvalidDxf(
                    "invalid application control in group 102".into(),
                ));
            }
        } else if depth == 0 && *code < 1000 {
            standard.push((*code, value.clone()));
        }
    }
    if depth != 0 {
        return Err(CadError::InvalidDxf(
            "unterminated application control in group 102".into(),
        ));
    }
    Ok(Cow::Owned(standard))
}

struct Record<'a> {
    kind: &'a str,
    fields: &'a [Pair],
}

impl Record<'_> {
    fn error(&self, code: i32, why: &str) -> CadError {
        CadError::InvalidDxf(format!(
            "{} handle {} group {}: {}",
            self.kind,
            field(self.fields, 5).unwrap_or("(none)"),
            code,
            why
        ))
    }
    fn string(&self, code: i32) -> Option<String> {
        field(self.fields, code).map(str::to_owned)
    }
    fn name(&self, code: i32) -> Option<String> {
        field(self.fields, code).map(dxf_unicode_name)
    }
    fn integer(&self, code: i32) -> Result<Option<i32>, CadError> {
        field(self.fields, code)
            .map(|v| {
                v.trim()
                    .parse()
                    .map_err(|_| self.error(code, "invalid integer"))
            })
            .transpose()
    }
    fn scalar(&self, code: i32, value: &str) -> Result<f64, CadError> {
        value
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|v| v.is_finite())
            .ok_or_else(|| self.error(code, "invalid or nonfinite coordinate/value"))
    }
    fn number(&self, code: i32) -> Result<Option<f64>, CadError> {
        field(self.fields, code)
            .map(|v| self.scalar(code, v))
            .transpose()
    }
    /// Coordinate components are correlated by occurrence, not by tag adjacency.
    fn points(&self, x: i32) -> Result<Vec<[f64; 3]>, CadError> {
        let coords = |code: i32| {
            self.fields
                .iter()
                .filter(|(c, _)| *c == code)
                .map(|(_, v)| self.scalar(code, v))
                .collect::<Result<Vec<_>, _>>()
        };
        let xs = coords(x)?;
        let ys = coords(x + 10)?;
        let zs = coords(x + 20)?;
        if xs.len() != ys.len() || (!zs.is_empty() && xs.len() != zs.len()) {
            return Err(self.error(x, "unpaired point components"));
        }
        Ok(xs
            .into_iter()
            .zip(ys)
            .enumerate()
            .map(|(i, (x, y))| [x, y, zs.get(i).copied().unwrap_or(0.)])
            .collect())
    }
    fn point(&self, x: i32) -> Result<Option<[f64; 3]>, CadError> {
        let pts = self.points(x)?;
        if pts.len() > 1 {
            return Err(self.error(x, "duplicate definition point"));
        }
        Ok(pts.first().copied())
    }
    fn annotation(
        &self,
        block_name: Option<&str>,
        raw_fields: &[Pair],
    ) -> Result<CadAnnotation, CadError> {
        let data = match self.kind {
            "TEXT" | "MTEXT" => {
                let multiline = self.kind == "MTEXT";
                let mut raw_text = String::new();
                if multiline {
                    for (_, v) in self.fields.iter().filter(|(c, _)| *c == 3) {
                        raw_text.push_str(v);
                    }
                }
                raw_text.push_str(field(self.fields, 1).unwrap_or(""));
                let display_text = dxf_display_text(&raw_text, multiline);
                CadAnnotationData::Text {
                    multiline,
                    raw_text,
                    display_text,
                    style: self.name(7),
                }
            }
            "DIMENSION" => CadAnnotationData::Dimension {
                type_flags: self
                    .integer(70)?
                    .ok_or_else(|| self.error(70, "missing dimension type"))?,
                graphics_block: self.name(2),
                style: self.name(3),
                text_override: self.string(1),
                actual_measurement: self.number(42)?,
                definition_point_wcs: self.point(10)?,
                text_midpoint_ocs: self.point(11)?,
            },
            "LEADER" => {
                let vertices_wcs = self.points(10)?;
                if vertices_wcs.len() < 2 {
                    return Err(self.error(10, "leader needs at least two vertices"));
                }
                if let Some(n) = self.integer(76)? {
                    if usize::try_from(n).ok() != Some(vertices_wcs.len()) {
                        return Err(self.error(76, "leader vertex count mismatch"));
                    }
                }
                let arrow_enabled = match self.integer(71)? {
                    None => None,
                    Some(0) => Some(false),
                    Some(1) => Some(true),
                    _ => return Err(self.error(71, "expected 0 or 1")),
                };
                CadAnnotationData::Leader {
                    style: self.name(3),
                    annotation_handle: self.string(340),
                    arrow_enabled,
                    path_type: match self.integer(72)? {
                        v @ (None | Some(0 | 1)) => v,
                        _ => {
                            return Err(self.error(72, "expected straight or spline path (0 or 1)"))
                        }
                    },
                    vertices_wcs,
                }
            }
            _ => return Err(self.error(0, "not an annotation")),
        };
        Ok(CadAnnotation {
            block_name: block_name.map(str::to_owned),
            layer: self.name(8).unwrap_or_else(|| "0".into()),
            handle: self.string(5),
            paper_space: match self.integer(67)? {
                None | Some(0) => false,
                Some(1) => true,
                _ => return Err(self.error(67, "expected model or paper space (0 or 1)")),
            },
            layout: self.name(410),
            data,
            fields: raw_fields.to_vec(),
        })
    }
}

/// Scan annotated records alongside the geometry importer. Layout/definition
/// ownership is explicit: a BLOCK's contents are never duplicated per INSERT.
pub(crate) fn drawing_annotations(tokens: &[Pair]) -> Result<Vec<CadAnnotation>, CadError> {
    let mut result = Vec::new();
    let mut section = "";
    let mut block: Option<String> = None;
    // Record fields extend *after* their group 0, so use indices rather than
    // treating the following record's marker as part of a retained field list.
    let mut i = 0;
    while i < tokens.len() {
        if tokens[i].0 != 0 {
            i += 1;
            continue;
        }
        let kind = tokens[i].1.as_str();
        let start = i + 1;
        i = start;
        while i < tokens.len() && tokens[i].0 != 0 {
            i += 1;
        }
        let fields = &tokens[start..i];
        match kind {
            "SECTION" => {
                section = field(fields, 2).unwrap_or("");
                block = None;
            }
            "ENDSEC" => {
                section = "";
                block = None;
            }
            "BLOCK" if section == "BLOCKS" => {
                let standard = drawing_standard_fields(fields)?;
                block = field(standard.as_ref(), 2).map(dxf_unicode_name);
            }
            "ENDBLK" if section == "BLOCKS" => {
                block = None;
            }
            "DIMENSION" | "LEADER" | "TEXT" | "MTEXT"
                if section == "ENTITIES" || (section == "BLOCKS" && block.is_some()) =>
            {
                let standard = drawing_standard_fields(fields)?;
                result.push(
                    Record {
                        kind,
                        fields: standard.as_ref(),
                    }
                    .annotation(block.as_deref(), fields)?,
                );
            }
            _ => {}
        }
    }
    Ok(result)
}
