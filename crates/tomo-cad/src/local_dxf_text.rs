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
    if raw.starts_with(b"AutoCAD Binary DXF"){return Err(Error::Encoding);}
    if raw.is_ascii(){return strict_dxf_text(raw);}
    let (v,p)=header(raw)?;
    if matches!(v,Some(b"AC1021"|b"AC1024"|b"AC1027"|b"AC1032")){return strict_dxf_text(raw);}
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
