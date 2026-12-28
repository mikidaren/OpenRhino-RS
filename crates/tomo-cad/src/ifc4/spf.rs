//! Bounded, deterministic ISO 10303-21 record emitter for the IFC4 subset.
use super::Ifc4Error;
use std::fmt;

const MAX_ROWS: usize = super::MAX_IFC4_SPF_ROWS;
const MAX_BYTES: usize = 32 * 1024 * 1024;
const MAX_ARGS: usize = 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Ref(usize);
impl Ref {
    pub(super) fn from_row(n: usize) -> Self {
        Self(n)
    }
    pub(super) fn row(self) -> usize {
        self.0
    }
}
impl fmt::Display for Ref {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "#{}", self.0)
    }
}

pub(super) fn reference_list(refs: &[Ref]) -> String {
    format!(
        "({})",
        refs.iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join(",")
    )
}

/// ISO 10303-21 quoted label. Escape apostrophes, control/non-ASCII text and
/// reverse solidus without introducing any executable SPF delimiters.
pub(super) fn string(value: &str) -> Result<String, Ifc4Error> {
    if value.chars().count() > 255
        || value.is_empty()
        || value.trim().is_empty()
        || value.chars().any(char::is_control)
    {
        return Err(Ifc4Error::Invalid("invalid IFC label"));
    }
    let mut out = String::from("'");
    for c in value.chars() {
        if c == '\'' {
            out.push_str("''");
        } else if c.is_ascii() && c != '\\' {
            out.push(c);
        } else if (c as u32) <= 0xffff {
            use fmt::Write;
            write!(&mut out, "\\X2\\{:04X}\\X0\\", c as u32).unwrap();
        } else {
            use fmt::Write;
            write!(&mut out, "\\X4\\{:08X}\\X0\\", c as u32).unwrap();
        }
    }
    out.push('\'');
    Ok(out)
}

pub(super) fn real(value: f64) -> Result<String, Ifc4Error> {
    if !value.is_finite() {
        return Err(Ifc4Error::Invalid("nonfinite IFC real"));
    }
    let repr = format!("{value:e}");
    let (mantissa, exponent) = repr
        .split_once('e')
        .ok_or(Ifc4Error::Invalid("invalid real formatting"))?;
    Ok(format!(
        "{}{}E{}",
        mantissa,
        if mantissa.contains('.') { "" } else { "." },
        exponent
    ))
}

pub(super) struct Spf {
    contents: String,
    rows: usize,
}
impl Spf {
    pub(super) fn resume_generated(text: &str, rows: usize) -> Result<Self, Ifc4Error> {
        let contents = text
            .strip_suffix("ENDSEC;\nEND-ISO-10303-21;\n")
            .ok_or(Ifc4Error::Invalid("invalid generated IFC footer"))?
            .to_owned();
        Ok(Self { contents, rows })
    }
    pub(super) fn new() -> Self {
        Self { contents: "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION(('TOMO3D bounded IFC4 subset'),'2;1');\nFILE_NAME('model.ifc','1970-01-01T00:00:00',(''),(''),'TOMO3D','TOMO3D','');\nFILE_SCHEMA(('IFC4'));\nENDSEC;\nDATA;\n".into(), rows:0 }
    }

    /// References must point to an earlier record from this emitter. Raw
    /// format strings are internal certified syntax, never caller text.
    pub(super) fn entity(
        &mut self,
        keyword: &'static str,
        args: impl Into<String>,
    ) -> Result<Ref, Ifc4Error> {
        let args = args.into();
        if self.rows >= MAX_ROWS || args.len() > MAX_ARGS {
            return Err(Ifc4Error::ResourceLimit);
        }
        if !keyword.starts_with("IFC")
            || !keyword
                .bytes()
                .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
            || !args.is_ascii()
        {
            return Err(Ifc4Error::Invalid("invalid IFC internal record syntax"));
        }
        let b = args.as_bytes();
        let mut i = 0;
        let mut quoted = false;
        let mut depth = 0usize;
        while i < b.len() {
            match b[i] {
                b'\'' if quoted && b.get(i + 1) == Some(&b'\'') => {
                    i += 2;
                    continue;
                }
                b'\'' => quoted = !quoted,
                b'#' if !quoted => {
                    i += 1;
                    let start = i;
                    while i < b.len() && b[i].is_ascii_digit() {
                        i += 1;
                    }
                    let n = args[start..i]
                        .parse::<usize>()
                        .map_err(|_| Ifc4Error::Invalid("invalid IFC reference"))?;
                    if n == 0 || n > self.rows {
                        return Err(Ifc4Error::Invalid("unresolved IFC reference"));
                    }
                    continue;
                }
                b'(' if !quoted => {
                    depth += 1;
                    if depth > 64 {
                        return Err(Ifc4Error::ResourceLimit);
                    }
                }
                b')' if !quoted => {
                    depth = depth
                        .checked_sub(1)
                        .ok_or(Ifc4Error::Invalid("unbalanced IFC arguments"))?;
                }
                b';' | b'=' if !quoted => {
                    return Err(Ifc4Error::Invalid("invalid IFC record delimiter"))
                }
                c if c.is_ascii_control() => {
                    return Err(Ifc4Error::Invalid("control in IFC syntax"))
                }
                _ => {}
            }
            i += 1;
        }
        if quoted || depth != 0 {
            return Err(Ifc4Error::Invalid("unbalanced IFC arguments"));
        }
        let row = self.rows + 1;
        let line = format!("#{row}={keyword}({args});\n");
        if self
            .contents
            .len()
            .checked_add(line.len())
            .is_none_or(|n| n > MAX_BYTES - 32)
        {
            return Err(Ifc4Error::ResourceLimit);
        }
        self.contents.push_str(&line);
        self.rows = row;
        Ok(Ref(row))
    }
    pub(super) fn finish(mut self) -> String {
        self.contents.push_str("ENDSEC;\nEND-ISO-10303-21;\n");
        self.contents
    }
}
