//! Bounded, deterministic ISO 10303-21 record emitter for the IFC4 subset.
use super::Ifc4Error;
use std::fmt::{self, Write as _};

const MAX_ROWS: usize = super::MAX_IFC4_SPF_ROWS;
const MAX_BYTES: usize = super::MAX_IFC4_SPF_BYTES;
const MAX_ARGS: usize = 1024 * 1024;
pub(super) const FOOTER: &str = "ENDSEC;\nEND-ISO-10303-21;\n";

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
    let mut out = String::with_capacity(2 + refs.len().saturating_mul(7));
    out.push('(');
    for (i, r) in refs.iter().enumerate() {
        if i != 0 {
            out.push(',');
        }
        // Infallible for String.
        let _ = write!(&mut out, "{r}");
    }
    out.push(')');
    out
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
            let _ = write!(&mut out, "\\X2\\{:04X}\\X0\\", c as u32);
        } else {
            let _ = write!(&mut out, "\\X4\\{:08X}\\X0\\", c as u32);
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
    prefix_len: usize,
}
impl Spf {
    /// Extend an already parsed generated file without duplicating its original
    /// records. The caller merges these emitted rows into the final SPF.
    pub(super) fn continuation(prefix_len: usize, rows: usize) -> Self {
        Self { contents: String::new(), rows, prefix_len }
    }
    pub(super) fn new() -> Self {
        Self { contents: "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION(('TOMO3D bounded IFC4 subset'),'2;1');\nFILE_NAME('model.ifc','1970-01-01T00:00:00',(''),(''),'TOMO3D','TOMO3D','');\nFILE_SCHEMA(('IFC4'));\nENDSEC;\nDATA;\n".into(), rows:0, prefix_len:0 }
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
        // "#", "=" and "();\n" together add six delimiter bytes. Count
        // before writing, without constructing a second copy of the row.
        let line_len = row.ilog10() as usize + 1 + keyword.len() + args.len() + 6;
        let end = self.contents.len() + line_len + FOOTER.len();
        if self.prefix_len + end > MAX_BYTES {
            return Err(Ifc4Error::ResourceLimit);
        }
        if end > self.contents.capacity() {
            let capacity = self.contents.capacity().saturating_mul(2)
                .min(MAX_BYTES - self.prefix_len).max(end);
            self.contents.try_reserve_exact(capacity - self.contents.len())
                .map_err(|_| Ifc4Error::ResourceLimit)?;
        }
        writeln!(&mut self.contents, "#{row}={keyword}({args});")
            .map_err(|_| Ifc4Error::ResourceLimit)?;
        self.rows = row;
        Ok(Ref(row))
    }
    pub(super) fn finish(mut self) -> String {
        self.contents.push_str(FOOTER);
        self.contents
    }
}
