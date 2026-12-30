//! Local file codec. Original bytes, not the decoded view, own source identity.
use super::{ExactDxfProfileError as Error, BYTES, P};
use std::borrow::Cow;

#[derive(Debug)]
pub struct LocalDxfText<'a> {
    raw: &'a [u8],
    text: Cow<'a, str>,
    codec: &'static str,
}
impl LocalDxfText<'_> {
    pub fn text(&self) -> &str { &self.text }
    pub fn original_bytes(&self) -> &[u8] { self.raw }
    pub fn source_encoding(&self) -> &'static str { self.codec }
    pub fn is_transcoded(&self) -> bool { self.codec != "UTF-8" }
}
pub(super) fn strict_dxf_text(raw: &[u8]) -> P<LocalDxfText<'_>> {
    if raw.len() > BYTES { return Err(Error::Limit); }
    utf8_dxf_text(raw)
}
fn utf8_dxf_text(raw: &[u8]) -> P<LocalDxfText<'_>> {
    Ok(LocalDxfText {raw,text:Cow::Borrowed(std::str::from_utf8(raw).map_err(|_|Error::Encoding)?),codec:"UTF-8"})
}

/// Inspect only ASCII group codes and HEADER variables before decoding values.
fn header(raw:&[u8])->P<(Option<&[u8]>,Option<&[u8]>)>{
    let mut lines=raw.split(|b|*b==b'\n');
    let mut in_header=false;
    let mut section=false;
    let mut variable=None;
    let (mut version,mut page)=(None,None);
    while let (Some(code),Some(value))=(lines.next(),lines.next()) {
        let (code,value)=(code.trim_ascii(),value.trim_ascii());
        if code==b"0" && value==b"SECTION" {section=true;continue;}
        if section { if code!=b"2" || value!=b"HEADER" {break;} in_header=true;section=false;continue; }
        if !in_header {continue;}
        if code==b"0" && value==b"ENDSEC" {break;}
        if code==b"9" {variable=Some(value);continue;}
        let slot=match (variable,code) {
            (Some(b"$ACADVER"),b"1")=>&mut version,
            (Some(b"$DWGCODEPAGE"),b"3")=>&mut page,
            _=>continue,
        };
        if slot.replace(value).is_some(){return Err(Error::Encoding);}
        variable=None;
    }
    Ok((version,page))
}

pub fn decode_local_dxf(raw:&[u8])->P<LocalDxfText<'_>> {
    if raw.len()>BYTES{return Err(Error::Limit);}
    decode_local_dxf_text(raw)
}
fn decode_local_dxf_text(raw:&[u8])->P<LocalDxfText<'_>> {
    if raw.starts_with(b"AutoCAD Binary DXF"){return Err(Error::Encoding);}
    if raw.is_ascii(){return utf8_dxf_text(raw);}
    let (v,p)=header(raw)?;
    if matches!(v,Some(b"AC1021"|b"AC1024"|b"AC1027"|b"AC1032")){return utf8_dxf_text(raw);}
    let page=p.ok_or(Error::Encoding)?.to_ascii_uppercase();
    let (encoding,codec)=match page.as_slice(){
        b"ANSI_936"|b"CP936"|b"GBK"=>(encoding_rs::GBK,"GBK"),
        b"ANSI_1252"|b"CP1252"|b"WINDOWS-1252"=>(encoding_rs::WINDOWS_1252,"windows-1252"),
        b"ANSI_950"|b"CP950"|b"BIG5"=>(encoding_rs::BIG5,"Big5"),
        b"ANSI_932"|b"CP932"|b"SHIFT_JIS"=>(encoding_rs::SHIFT_JIS,"Shift_JIS"),
        b"ANSI_949"|b"CP949"=>(encoding_rs::EUC_KR,"EUC-KR"),
        _=>return Err(Error::Encoding),
    };
    let text=encoding.decode_without_bom_handling_and_without_replacement(raw).ok_or(Error::Encoding)?;
    Ok(LocalDxfText{raw,text,codec})
}

/// Explicit source-only projection: callers cannot use this as a strict
/// import input. The raw bytes continue to own the drawing's identity.
#[derive(Debug)]
pub struct LocalDxfEvidence<'a> {
    source: LocalDxfText<'a>,
    repairs: std::collections::BTreeMap<usize, DxfTextEncodingEvidence>,
}
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct DxfTextEncodingEvidence {
    pub source_encoding: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub declared_codepage: Option<String>,
    pub status: &'static str,
    pub uncertified: bool,
    /// Original one-based physical value-line numbers, independent of
    /// character byte length or repeated block occurrences.
    pub invalid_value_lines: Vec<usize>,
}
impl LocalDxfEvidence<'_> {
    pub fn original_bytes(&self) -> &[u8] {
        self.source.original_bytes()
    }
    pub fn source_encoding(&self) -> &'static str {
        self.source.source_encoding()
    }
    pub fn is_transcoded(&self) -> bool {
        self.source.is_transcoded()
    }
    pub fn uncertified_text_count(&self) -> usize {
        self.lossy_text_count()
    }
    pub fn legacy_decoded_text_count(&self) -> usize {
        self.repairs
            .values()
            .filter(|r| r.status == "legacy_decoded")
            .count()
    }
    pub fn lossy_text_count(&self) -> usize {
        self.repairs
            .values()
            .filter(|r| r.status == "lossy_replacement")
            .count()
    }
    // Only source-inspection modules may borrow this internal representation;
    // no public conversion or strict import entry accepts LocalDxfEvidence.
    pub(super) fn source(&self) -> &LocalDxfText<'_> {
        &self.source
    }
    pub(super) fn mark(&self, row: &mut super::label_locator::DxfLabelLocator) {
        row.text_encoding = self.repairs.get(&row.source.line).cloned();
    }
}

fn evidence_codec(
    page: Option<&[u8]>,
) -> (
    Option<&'static encoding_rs::Encoding>,
    &'static str,
    &'static str,
) {
    let page = page.map(|p| p.to_ascii_uppercase());
    match page.as_deref() {
        None
        | Some(b"ANSI_936" | b"CP936" | b"GBK" | b"UTF-8" | b"UTF8" | b"ANSI_65001" | b"CP65001") => {
            (Some(encoding_rs::GBK), "GBK", "mixed-UTF-8+GBK")
        }
        Some(b"ANSI_1252" | b"CP1252" | b"WINDOWS-1252") => (
            Some(encoding_rs::WINDOWS_1252),
            "windows-1252",
            "mixed-UTF-8+windows-1252",
        ),
        Some(b"ANSI_950" | b"CP950" | b"BIG5") => {
            (Some(encoding_rs::BIG5), "Big5", "mixed-UTF-8+Big5")
        }
        Some(b"ANSI_932" | b"CP932" | b"SHIFT_JIS") => (
            Some(encoding_rs::SHIFT_JIS),
            "Shift_JIS",
            "mixed-UTF-8+Shift_JIS",
        ),
        Some(b"ANSI_949" | b"CP949" | b"EUC-KR") => {
            (Some(encoding_rs::EUC_KR), "EUC-KR", "mixed-UTF-8+EUC-KR")
        }
        // An unsupported explicit page is not proof of GBK. Preserve valid
        // UTF-8 spans and visibly replace only undecodable bytes in this value.
        _ => (None, "UTF-8 replacement", "mixed-UTF-8+replacement"),
    }
}

/// Strict modern UTF-8 remains the first choice. Only a malformed TEXT/MTEXT
/// value in an entity-bearing section may be decoded locally as source
/// evidence. All code, section, handle, numeric, layer, block and other value
/// lines must still be valid UTF-8. Neither strict DXF decode nor import has
/// been relaxed.
pub fn decode_local_dxf_evidence(raw: &[u8]) -> P<LocalDxfEvidence<'_>> {
    match decode_local_dxf_text(raw) {
        Ok(source) => {
            return Ok(LocalDxfEvidence {
                source,
                repairs: Default::default(),
            })
        }
        Err(Error::Encoding) => {}
        Err(error) => return Err(error),
    }
    if raw.starts_with(b"AutoCAD Binary DXF") {
        return Err(Error::Encoding);
    }
    let (version, page) = header(raw.strip_prefix(b"\xef\xbb\xbf").unwrap_or(raw))?;
    if !matches!(version, Some(b"AC1021" | b"AC1024" | b"AC1027" | b"AC1032")) {
        return Err(Error::Encoding);
    }
    if let Ok(source) = utf8_dxf_text(raw) {
        return Ok(LocalDxfEvidence {
            source,
            repairs: Default::default(),
        });
    }
    let (encoding, codec, mixed) = evidence_codec(page);
    let declared_codepage = page
        .and_then(|p| std::str::from_utf8(p).ok())
        .filter(|p| p.len() <= 128)
        .map(str::to_owned);
    let mut text = String::new();
    text.try_reserve(raw.len()).map_err(|_| Error::Allocation("source text projection"))?;
    let mut repairs = std::collections::BTreeMap::<usize, DxfTextEncodingEvidence>::new();
    let mut lines = raw.split_inclusive(|b| *b == b'\n').enumerate();
    let mut section_pending = false;
    let mut entities = false;
    let mut entity: Option<(usize, bool)> = None; // authored line, is MTEXT
    let mut control_depth = 0usize;
    let mut embedded = false;
    while let Some((i, code_line)) = lines.next() {
        let (j, value_line) = lines.next().ok_or(Error::Encoding)?;
        let code_text = std::str::from_utf8(code_line).map_err(|_| Error::Encoding)?;
        let code = if i == 0 {
            code_text.strip_prefix('\u{feff}').unwrap_or(code_text)
        } else {
            code_text
        };
        let code = code.trim().parse::<i32>().map_err(|_| Error::Encoding)?;
        text.try_reserve(code_text.len()).map_err(|_| Error::Allocation("source text projection"))?;
        text.push_str(code_text);
        if let Ok(value) = std::str::from_utf8(value_line) {
            let marker = value.trim();
            if code == 0 {
                if control_depth != 0 {
                    return Err(Error::Encoding);
                }
                entity = None;
                embedded = false;
                if marker == "SECTION" {
                    section_pending = true;
                    entities = false;
                } else if marker == "ENDSEC" || marker == "EOF" {
                    entities = false;
                    section_pending = false;
                } else if entities && matches!(marker, "TEXT" | "MTEXT") {
                    entity = Some((i + 1, marker == "MTEXT"));
                }
            } else if code == 102 && entity.is_some() {
                match marker.as_bytes().first() {
                    Some(b'{') if marker.len() > 1 => {
                        control_depth = control_depth.checked_add(1).ok_or(Error::Limit)?
                    }
                    Some(b'}') if marker == "}" && control_depth > 0 => control_depth -= 1,
                    _ => return Err(Error::Encoding),
                }
            } else if code == 101 && entity.is_some() {
                embedded = true;
            } else if section_pending && code == 2 {
                entities = matches!(marker, "ENTITIES" | "BLOCKS");
                section_pending = false;
            } else if section_pending && code != 999 {
                // A malformed section marker must not admit later text repair.
                return Err(Error::Encoding);
            }
            text.try_reserve(value.len()).map_err(|_| Error::Allocation("source text projection"))?;
            text.push_str(value);
        } else {
            let (line, _) = entity
                .filter(|(_, mtext)| {
                    control_depth == 0 && !embedded && (code == 1 || *mtext && code == 3)
                })
                .ok_or(Error::Encoding)?;
            // Isolate only this value: do not re-decode valid UTF-8 labels or
            // alter newline framing, including CRLF and missing final newline.
            let suffix = if value_line.ends_with(b"\r\n") {
                b"\r\n".as_slice()
            } else if value_line.ends_with(b"\n") {
                b"\n".as_slice()
            } else {
                b"".as_slice()
            };
            let value = &value_line[..value_line.len() - suffix.len()];
            if value.contains(&0) {
                return Err(Error::Encoding);
            }
            let (decoded, lossy) = match encoding {
                Some(encoding) => {
                    match encoding.decode_without_bom_handling_and_without_replacement(value) {
                        Some(decoded) => (decoded, false),
                        None => encoding.decode_without_bom_handling(value),
                    }
                }
                None => (String::from_utf8_lossy(value), true),
            };
            if decoded.contains(['\0', '\r', '\n']) {
                return Err(Error::Encoding);
            }
            text.try_reserve(decoded.len().saturating_add(suffix.len())).map_err(|_| Error::Allocation("source text projection"))?;
            text.push_str(&decoded);
            text.push_str(std::str::from_utf8(suffix).map_err(|_| Error::Encoding)?);
            let row = repairs
                .entry(line)
                .or_insert_with(|| DxfTextEncodingEvidence {
                    source_encoding: codec,
                    declared_codepage: declared_codepage.clone(),
                    status: "legacy_decoded",
                    uncertified: false,
                    invalid_value_lines: vec![],
                });
            if lossy {
                row.status = "lossy_replacement";
                row.uncertified = true;
            }
            row.invalid_value_lines.try_reserve(1).map_err(|_| Error::Allocation("source text repairs"))?;
            row.invalid_value_lines.push(j + 1);
        }
    }
    if repairs.is_empty() {
        return Err(Error::Encoding);
    }
    Ok(LocalDxfEvidence {
        source: LocalDxfText {
            raw,
            text: Cow::Owned(text),
            codec: mixed,
        },
        repairs,
    })
}

#[cfg(test)]
mod evidence_tests {
    use super::*;
    fn with_entity(entity: &[u8]) -> Vec<u8> {
        let mut raw=b"0\nSECTION\n2\nHEADER\n9\n$ACADVER\n1\nAC1032\n9\n$INSUNITS\n70\n4\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n".to_vec();
        raw.extend_from_slice(entity);
        raw.extend_from_slice(b"0\nENDSEC\n0\nEOF\n");
        raw
    }
    #[test]
    fn default_gbk_mtext_chunks_preserve_other_utf8_and_mark_one_authored_row() {
        use crate::exact_curves::ExactDxfUnitPolicy::RequireInsunits;
        use crate::exact_dxf_profile::label_locator::inspect_dxf_label_locators_evidence;
        let raw=with_entity(b"0\nMTEXT\n5\n42\n8\n0\n10\n2\n20\n3\n3\n\xbd\xa8\xd6\xfe\n3\nUTF8 \xe6\x8f\x90\xe7\xa4\xba\n1\n\x81\x20\xff\n");
        assert!(decode_local_dxf(&raw).is_err());
        let decoded = decode_local_dxf_evidence(&raw).unwrap();
        assert_eq!(decoded.uncertified_text_count(), 1);
        assert_eq!(decoded.legacy_decoded_text_count(), 0); // same authored label, one bad chunk
        assert_eq!(decoded.lossy_text_count(), 1);
        let rows = inspect_dxf_label_locators_evidence(&decoded, RequireInsunits, 0, 10)
            .unwrap()
            .rows;
        let label = &rows[0];
        assert!(label.raw_text.as_ref().unwrap().contains("建筑UTF8 提示"));
        let provenance = label.text_encoding.as_ref().unwrap();
        assert_eq!(provenance.invalid_value_lines.len(), 2);
        assert!(provenance.uncertified);
    }
    #[test]
    fn declared_non_gbk_and_unknown_codepages_keep_local_evidence() {
        use crate::exact_curves::ExactDxfUnitPolicy::RequireInsunits;
        use crate::exact_dxf_profile::label_locator::inspect_dxf_label_locators_evidence;
        for (page, expected, encoding, lossy) in [
            ("ANSI_1252", "Café", "windows-1252", false),
            ("UNKNOWN_VENDOR_PAGE", "Caf�", "UTF-8 replacement", true),
        ] {
            let mut raw = with_entity(b"0\nTEXT\n5\nA1\n8\n0\n10\n1\n20\n1\n40\n1\n1\nCaf\xe9\n");
            let marker = b"9\n$INSUNITS";
            let index = raw.windows(marker.len()).position(|w| w == marker).unwrap();
            raw.splice(
                index..index,
                format!("9\n$DWGCODEPAGE\n3\n{page}\n").bytes(),
            );
            assert!(decode_local_dxf(&raw).is_err());
            let evidence = decode_local_dxf_evidence(&raw).unwrap();
            let rows = inspect_dxf_label_locators_evidence(&evidence, RequireInsunits, 0, 10)
                .unwrap()
                .rows;
            assert_eq!(rows[0].raw_text.as_deref(), Some(expected));
            let mark = rows[0].text_encoding.as_ref().unwrap();
            assert_eq!(mark.source_encoding, encoding);
            assert_eq!(mark.declared_codepage.as_deref(), Some(page));
            assert_eq!(mark.uncertified, lossy);
            assert_eq!(evidence.uncertified_text_count(), if lossy { 1 } else { 0 });
        }
    }
    #[test]
    fn invalid_control_data_and_non_text_groups_are_not_repaired() {
        for entity in [
            b"0\nTEXT\n8\n0\n102\n{APP\n1\n\xff\n102\n}\n1\nvalid\n".as_slice(),
            b"0\nTEXT\n8\n0\n3\n\xff\n1\nvalid\n",
            b"0\nTEXT\n8\n\xff\n1\nvalid\n",
            b"0\nMTEXT\n8\n0\n101\nEmbedded Object\n1\n\xff\n",
        ] {
            assert!(decode_local_dxf_evidence(&with_entity(entity)).is_err());
        }
    }
}
