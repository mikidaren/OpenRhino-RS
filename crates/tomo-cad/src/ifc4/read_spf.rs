//! Strict bounded IFC Part 21 exchange syntax. Entity schema and semantic
//! graph admission belong to the consuming importer, not to this lexer.
//! Forward references and cycles are syntactically legal: semantic consumers
//! must reject cycles in acyclic ownership/placement paths specifically.
use super::{Ifc4Error, IfcSourceSchema};
use std::collections::BTreeMap;

const MAX_BYTES: usize = super::MAX_IFC4_SPF_BYTES;
const MAX_ROWS: usize = super::MAX_IFC4_SPF_ROWS;
// Each product creates dozens of records with several parameters apiece.
// Bound decoded allocation separately from row count and source bytes.
const MAX_VALUES: usize = 16_000_000;
const MAX_LIST: usize = 200_000;
const MAX_DEPTH: usize = 32;
const MAX_STRING_BYTES: usize = 64 * 1024;
const MAX_TOKEN: usize = 128;

#[derive(Debug, Clone, PartialEq)]
pub(super) enum SpfValue {
    Null,
    Derived,
    Ref(usize),
    String(String),
    Integer(i64),
    Real(f64),
    Enum(String),
    List(Vec<SpfValue>),
    Typed(String, Vec<SpfValue>),
}
#[derive(Debug, Clone, PartialEq)]
pub(super) struct SpfRow {
    pub(super) keyword: String,
    pub(super) args: Vec<SpfValue>,
}
#[derive(Debug, Clone, PartialEq)]
pub(super) struct SpfDocument {
    pub(super) schema: IfcSourceSchema,
    pub(super) rows: BTreeMap<usize, SpfRow>,
}
type R<T> = Result<T, Ifc4Error>;
fn bad(s: &'static str) -> Ifc4Error {
    Ifc4Error::Invalid(s)
}
fn limit() -> Ifc4Error {
    Ifc4Error::ResourceLimit
}

struct Parser<'a> {
    input: &'a str,
    i: usize,
    values: usize,
}
impl<'a> Parser<'a> {
    fn b(&self) -> &'a [u8] {
        self.input.as_bytes()
    }
    fn peek(&self) -> Option<u8> {
        self.b().get(self.i).copied()
    }
    fn starts(&self, s: &[u8]) -> bool {
        self.b()[self.i..].starts_with(s)
    }
    fn ws(&mut self) -> R<()> {
        loop {
            while matches!(self.peek(), Some(b' ' | b'\t' | b'\r' | b'\n')) {
                self.i += 1;
            }
            if !self.starts(b"/*") {
                return Ok(());
            }
            self.i += 2;
            let end = self.b()[self.i..]
                .windows(2)
                .position(|x| x == b"*/")
                .ok_or_else(|| bad("unterminated SPF comment"))?;
            self.i += end + 2;
        }
    }
    fn eat(&mut self, token: &[u8]) -> R<()> {
        self.ws()?;
        if !self.starts(token) {
            return Err(bad("unexpected SPF token"));
        }
        self.i += token.len();
        Ok(())
    }
    fn keyword(&mut self) -> R<String> {
        self.ws()?;
        let start = self.i;
        if !matches!(self.peek(), Some(b'A'..=b'Z')) {
            return Err(bad("invalid SPF keyword"));
        }
        while matches!(self.peek(), Some(b'A'..=b'Z' | b'0'..=b'9' | b'_')) {
            self.i += 1;
            if self.i - start > MAX_TOKEN {
                return Err(limit());
            }
        }
        Ok(self.input[start..self.i].to_owned())
    }
    fn keyword_is(&mut self, s: &str) -> R<()> {
        if self.keyword()? != s {
            return Err(bad("unexpected SPF keyword"));
        }
        Ok(())
    }
    fn reference(&mut self) -> R<usize> {
        self.eat(b"#")?;
        let start = self.i;
        while matches!(self.peek(), Some(b'0'..=b'9')) {
            self.i += 1;
            if self.i - start > 20 {
                return Err(limit());
            }
        }
        let n = self.input[start..self.i]
            .parse::<u64>()
            .map_err(|_| bad("invalid SPF reference"))?;
        // Stable across 32/64-bit execution, and no zero or leading-zero alias.
        if n == 0 || n > u32::MAX as u64 || self.b()[start] == b'0' {
            return Err(bad("invalid SPF reference"));
        }
        Ok(n as usize)
    }
    fn list(&mut self, depth: usize) -> R<Vec<SpfValue>> {
        if depth > MAX_DEPTH {
            return Err(limit());
        }
        self.eat(b"(")?;
        self.ws()?;
        let mut values = Vec::new();
        if self.peek() == Some(b')') {
            self.i += 1;
            return Ok(values);
        }
        loop {
            if values.len() >= MAX_LIST {
                return Err(limit());
            }
            values.push(self.value(depth)?);
            self.ws()?;
            match self.peek() {
                Some(b',') => self.i += 1,
                Some(b')') => {
                    self.i += 1;
                    return Ok(values);
                }
                _ => return Err(bad("invalid SPF parameter list")),
            }
        }
    }
    fn value(&mut self, depth: usize) -> R<SpfValue> {
        self.ws()?;
        self.values += 1;
        if self.values > MAX_VALUES || depth > MAX_DEPTH {
            return Err(limit());
        }
        Ok(match self.peek() {
            Some(b'$') => {
                self.i += 1;
                SpfValue::Null
            }
            Some(b'*') => {
                self.i += 1;
                SpfValue::Derived
            }
            Some(b'#') => SpfValue::Ref(self.reference()?),
            Some(b'\'') => SpfValue::String(self.string()?),
            Some(b'(') => SpfValue::List(self.list(depth + 1)?),
            Some(b'.') if matches!(self.b().get(self.i + 1), Some(b'A'..=b'Z')) => {
                self.i += 1;
                // Unlike keywords, an enumeration may not contain comments/space between dots.
                let start = self.i;
                let name = self.keyword()?;
                if self.i - start != name.len() || self.peek() != Some(b'.') {
                    return Err(bad("invalid SPF enumeration"));
                }
                self.i += 1;
                SpfValue::Enum(name)
            }
            Some(b'+' | b'-' | b'.' | b'0'..=b'9') => self.number()?,
            Some(b'A'..=b'Z') => {
                let name = self.keyword()?;
                let args = self.list(depth + 1)?;
                if args.len() != 1 {
                    return Err(bad("typed SPF value requires one argument"));
                }
                SpfValue::Typed(name, args)
            }
            _ => return Err(bad("unsupported SPF value syntax")),
        })
    }
    fn number(&mut self) -> R<SpfValue> {
        let start = self.i;
        if matches!(self.peek(), Some(b'+' | b'-')) {
            self.i += 1;
        }
        let mut digits = 0usize;
        let mut nonzero = false;
        while matches!(self.peek(), Some(b'0'..=b'9')) {
            nonzero |= self.peek() != Some(b'0');
            self.i += 1;
            digits += 1;
            if self.i - start > MAX_TOKEN {
                return Err(limit());
            }
        }
        if digits == 0 {
            return Err(bad("invalid SPF number"));
        }
        let mut real = false;
        if self.peek() == Some(b'.') {
            self.i += 1;
            real = true;
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                nonzero |= self.peek() != Some(b'0');
                self.i += 1;
                digits += 1;
                if self.i - start > MAX_TOKEN {
                    return Err(limit());
                }
            }
        }
        if digits == 0 {
            return Err(bad("invalid SPF number"));
        }
        if self.peek() == Some(b'E') {
            if !real {
                return Err(bad("SPF real exponent requires decimal point"));
            }
            self.i += 1;
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.i += 1;
            }
            let exp = self.i;
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.i += 1;
                if self.i - start > MAX_TOKEN {
                    return Err(limit());
                }
            }
            if self.i == exp {
                return Err(bad("invalid SPF exponent"));
            }
        }
        if self.i - start > MAX_TOKEN {
            return Err(limit());
        }
        let s = &self.input[start..self.i];
        if real {
            let x = s.parse::<f64>().map_err(|_| bad("invalid SPF real"))?;
            if !x.is_finite() || (x == 0. && nonzero) {
                return Err(bad("SPF real outside finite binary64 range"));
            }
            Ok(SpfValue::Real(x))
        } else {
            Ok(SpfValue::Integer(
                s.parse()
                    .map_err(|_| bad("SPF integer outside i64 range"))?,
            ))
        }
    }
    fn hex(&mut self, n: usize) -> R<u32> {
        let end = self.i.checked_add(n).ok_or_else(limit)?;
        let raw = self
            .b()
            .get(self.i..end)
            .ok_or_else(|| bad("truncated SPF Unicode escape"))?;
        if !raw.iter().all(|c| matches!(c,b'0'..=b'9'|b'A'..=b'F')) {
            return Err(bad("invalid SPF hex escape"));
        }
        let code = u32::from_str_radix(&self.input[self.i..end], 16)
            .map_err(|_| bad("invalid SPF hex escape"))?;
        self.i = end;
        Ok(code)
    }
    fn append(s: &mut String, c: char) -> R<()> {
        if c.is_control() {
            return Err(bad("control in SPF string"));
        }
        s.push(c);
        if s.len() > MAX_STRING_BYTES {
            return Err(limit());
        }
        Ok(())
    }
    fn string(&mut self) -> R<String> {
        self.eat(b"'")?;
        let mut s = String::new();
        let start = self.i;
        loop {
            if self.i - start > MAX_STRING_BYTES * 12 {
                return Err(limit());
            }
            match self.peek() {
                Some(b'\'') => {
                    self.i += 1;
                    if self.peek() == Some(b'\'') {
                        self.i += 1;
                        Self::append(&mut s, '\'')?;
                    } else {
                        return Ok(s);
                    }
                }
                Some(b'\\') => {
                    if self.starts(b"\\\\") {
                        self.i += 2;
                        Self::append(&mut s, '\\')?;
                    } else if self.starts(b"\\X\\") {
                        self.i += 3;
                        let c = self.hex(2)?;
                        Self::append(
                            &mut s,
                            char::from_u32(c).ok_or_else(|| bad("invalid SPF codepoint"))?,
                        )?;
                    } else if self.starts(b"\\X2\\") {
                        self.i += 4;
                        let mut count = 0;
                        while !self.starts(b"\\X0\\") {
                            let hi = self.hex(4)? as u16;
                            count += 1;
                            let c = if (0xd800..=0xdbff).contains(&hi) {
                                let lo = self.hex(4)? as u16;
                                if !(0xdc00..=0xdfff).contains(&lo) {
                                    return Err(bad("invalid SPF surrogate pair"));
                                }
                                char::from_u32(
                                    0x10000 + (((hi as u32) - 0xd800) << 10) + (lo as u32) - 0xdc00,
                                )
                            } else {
                                char::from_u32(hi as u32)
                            };
                            Self::append(
                                &mut s,
                                c.ok_or_else(|| bad("invalid SPF Unicode scalar"))?,
                            )?;
                        }
                        if count == 0 {
                            return Err(bad("empty SPF escape"));
                        }
                        self.i += 4;
                    } else if self.starts(b"\\X4\\") {
                        self.i += 4;
                        let mut count = 0;
                        while !self.starts(b"\\X0\\") {
                            let c = self.hex(8)?;
                            count += 1;
                            Self::append(
                                &mut s,
                                char::from_u32(c)
                                    .ok_or_else(|| bad("invalid SPF Unicode scalar"))?,
                            )?;
                        }
                        if count == 0 {
                            return Err(bad("empty SPF escape"));
                        }
                        self.i += 4;
                    } else {
                        return Err(Ifc4Error::Unsupported("unsupported SPF string escape"));
                    }
                }
                Some(c @ b' '..=b'~') => {
                    self.i += 1;
                    Self::append(&mut s, c as char)?;
                }
                _ => return Err(bad("invalid or unterminated SPF string")),
            }
        }
    }
    fn row(&mut self) -> R<SpfRow> {
        let keyword = self.keyword()?;
        let args = self.list(1)?;
        self.eat(b";")?;
        Ok(SpfRow { keyword, args })
    }
}
fn is_string(x: &SpfValue) -> bool {
    matches!(x, SpfValue::String(_))
}
fn string_list(x: &SpfValue) -> bool {
    matches!(x,SpfValue::List(xs) if !xs.is_empty() && xs.iter().all(is_string))
}
pub(super) fn parse_spf(input: &str) -> R<SpfDocument> {
    parse_spf_with_policy(input, false, true)
}

pub(super) fn parse_native_source_spf(input: &str) -> R<SpfDocument> {
    parse_spf_with_policy(input, true, true)
}

/// A lint reader must retain authored dangling DATA references so the graph
/// checker can identify their owning #row and the missing target. All framing,
/// schema, numeric/string and resource bounds are otherwise identical to the
/// native source reader. Import and authoring continue to reject dangling refs.
pub(super) fn parse_lint_spf(input: &str) -> R<SpfDocument> {
    parse_spf_with_policy(input, true, false)
}

fn parse_spf_with_policy(
    input: &str,
    allow_ifc2x3: bool,
    require_data_refs: bool,
) -> R<SpfDocument> {
    if input.len() > MAX_BYTES {
        return Err(limit());
    }
    if !input.is_ascii() {
        return Err(Ifc4Error::Unsupported(
            "requires ASCII SPF with explicit Unicode escapes",
        ));
    }
    let mut p = Parser {
        input,
        i: 0,
        values: 0,
    };
    p.eat(b"ISO-10303-21")?;
    p.eat(b";")?;
    p.keyword_is("HEADER")?;
    p.eat(b";")?;
    let desc = p.row()?;
    if desc.keyword != "FILE_DESCRIPTION"
        || desc.args.len() != 2
        || !string_list(&desc.args[0])
        || desc.args[1] != SpfValue::String("2;1".into())
    {
        return Err(bad("invalid SPF FILE_DESCRIPTION"));
    }
    let name = p.row()?;
    if name.keyword != "FILE_NAME"
        || name.args.len() != 7
        || ![0, 1, 4, 5, 6]
            .into_iter()
            .all(|i| is_string(&name.args[i]))
        || !string_list(&name.args[2])
        || !string_list(&name.args[3])
    {
        return Err(bad("invalid SPF FILE_NAME"));
    }
    let row = p.row()?;
    let declared = match row.args.as_slice() {
        [SpfValue::List(names)] if row.keyword == "FILE_SCHEMA" => match names.as_slice() {
            [SpfValue::String(name)] => Some(name.as_str()),
            _ => None,
        },
        _ => None,
    };
    let schema = match declared {
        Some("IFC4") => IfcSourceSchema::Ifc4,
        Some("IFC2X3") if allow_ifc2x3 => IfcSourceSchema::Ifc2x3,
        _ if allow_ifc2x3 => {
            return Err(Ifc4Error::Unsupported(
                "requires a single IFC4 or IFC2X3 schema",
            ));
        }
        _ => return Err(Ifc4Error::Unsupported("requires IFC4 schema")),
    };
    p.keyword_is("ENDSEC")?;
    p.eat(b";")?;
    p.keyword_is("DATA")?;
    p.eat(b";")?;
    let mut rows = BTreeMap::new();
    loop {
        p.ws()?;
        if p.peek() != Some(b'#') {
            break;
        }
        if rows.len() >= MAX_ROWS {
            return Err(limit());
        }
        let id = p.reference()?;
        p.eat(b"=")?;
        let row = p.row()?;
        if !row.keyword.starts_with("IFC") {
            return Err(Ifc4Error::Unsupported("requires IFC entity keyword"));
        }
        if rows.insert(id, row).is_some() {
            return Err(bad("duplicate SPF row identifier"));
        }
    }
    p.keyword_is("ENDSEC")?;
    p.eat(b";")?;
    p.eat(b"END-ISO-10303-21")?;
    p.eat(b";")?;
    p.ws()?;
    if p.i != input.len() {
        return Err(bad("trailing SPF content"));
    }
    if rows.is_empty() {
        return Err(bad("empty SPF DATA"));
    }
    // Check typed/nested references directly instead of retaining a duplicate
    // side list proportional to every reference in the full-size document.
    let valid = |value: &SpfValue| references_resolve(value, &rows);
    if !desc
        .args
        .iter()
        .chain(&name.args)
        .chain(&row.args)
        .all(valid)
        || (require_data_refs && rows.values().any(|r| !r.args.iter().all(valid)))
    {
        return Err(bad("unresolved SPF reference"));
    }
    Ok(SpfDocument { schema, rows })
}

fn references_resolve(value: &SpfValue, rows: &BTreeMap<usize, SpfRow>) -> bool {
    match value {
        SpfValue::Ref(id) => rows.contains_key(id),
        // The parser has already bounded parameter nesting to MAX_DEPTH.
        SpfValue::List(values) | SpfValue::Typed(_, values) => {
            values.iter().all(|value| references_resolve(value, rows))
        }
        _ => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn file(rows: &str) -> String {
        format!("ISO-10303-21;HEADER;FILE_DESCRIPTION(('x'),'2;1');FILE_NAME('x','1970-01-01T00:00:00',(''),(''),'x','x','');FILE_SCHEMA(('IFC4'));ENDSEC;DATA;{rows}ENDSEC;END-ISO-10303-21;")
    }
    #[test]
    fn actual_values_forward_refs_and_cycle_policy() {
        let doc = parse_spf(&file("#1=IFCFoo();")).unwrap_err();
        assert!(matches!(doc, Ifc4Error::Invalid(_)));
        let d=parse_spf(&file("#2=IFCFOO(#1,$,*,.T.,IFCLENGTHMEASURE(-1.25E2),('O''Neil \\X2\\5899\\X0\\ \\X4\\0001F600\\X0\\ \\X2\\D83DDE00\\X0\\',17));/*c*/#1=IFCFOO(#2);")).unwrap();
        let a = &d.rows[&2].args;
        assert_eq!(a[0], SpfValue::Ref(1));
        assert_eq!(
            a[4],
            SpfValue::Typed("IFCLENGTHMEASURE".into(), vec![SpfValue::Real(-125.)])
        );
        assert_eq!(
            a[5],
            SpfValue::List(vec![
                SpfValue::String("O'Neil 墙 😀 😀".into()),
                SpfValue::Integer(17)
            ])
        );
    }
    #[test]
    fn malformed_records_fail_closed() {
        for rows in [
            "#1=IFCFOO(#2);",
            "#1=IFCFOO();#1=IFCFOO();",
            "#0=IFCFOO();",
            "#01=IFCFOO();",
            "#4294967296=IFCFOO();",
            "#1=IFCFOO(1,);",
            "#1=IFCFOO(,1);",
            "#1=IFCFOO(1E+);",
            "#1=IFCFOO(1.E999);",
            "#1=IFCFOO(1.E-999);",
            "#1=IFCFOO(9223372036854775808);",
            "#1=IFCFOO(. T.);",
            "#1=IFCFOO('bad);",
            "#1=IFCFOO('\\X2\\D800\\X0\\');",
            "#1=IFCFOO('\\X4\\00110000\\X0\\');",
            "#1=IFCFOO('\\X2\\\\X0\\');",
            "#1=IFCFOO('\\S\\A');",
            "#1=IFCFOO('é');",
            "#1=IFCFOO();/*",
            "#1=IFCFOO(1)",
            "#1=IFCFOO(\"00\");",
        ] {
            assert!(parse_spf(&file(rows)).is_err(), "{rows}");
        }
    }
    #[test]
    fn malformed_header_and_trailing_rejected() {
        let x = file("#1=IFCFOO();");
        for y in [
            x.replace("IFC4", "IFC2X3"),
            x.replace("FILE_NAME", "FILE_NAMES"),
            x.replace("HEADER;", "HEADER;;"),
            x.replace("DATA;", "DATA(1);"),
            format!("{x}#2=IFCFOO();"),
            x.replace("END-ISO-10303-21;", ""),
        ] {
            assert!(parse_spf(&y).is_err());
        }
    }
    #[test]
    fn resource_limits_and_finite_numeric_boundaries() {
        let nested = format!(
            "#1=IFCFOO({}1{});",
            "(".repeat(MAX_DEPTH),
            ")".repeat(MAX_DEPTH)
        );
        assert!(matches!(
            parse_spf(&file(&nested)),
            Err(Ifc4Error::ResourceLimit)
        ));
        let long = format!("#1=IFCFOO('{}');", "a".repeat(MAX_STRING_BYTES + 1));
        assert!(matches!(
            parse_spf(&file(&long)),
            Err(Ifc4Error::ResourceLimit)
        ));
        let long = format!("#1=IFCFOO({});", "1".repeat(MAX_TOKEN + 1));
        assert!(matches!(
            parse_spf(&file(&long)),
            Err(Ifc4Error::ResourceLimit)
        ));
        assert!(parse_spf(&file(
            "#1=IFCFOO(-0.,4.9406564584124654E-324,9223372036854775807);"
        ))
        .is_ok());
    }

    #[test]
    fn missing_data_reference() {
        assert!(parse_spf(&file("#1=IFCREL(#9);")).is_err());
    }
    #[test]
    fn lint_retains_dangling_data_refs_without_relaxing_native_admission() {
        let source = file(concat!(
            "#1=IFCRELDEFINESBYTYPE('id',$,$,$,(#2,#9),#3);",
            "#2=IFCDOOR('child',$,$,$,$,$,$,$,$,$,$,$,$);",
            "#3=IFCDOORTYPE('type',$,$,$,$,$,(#4),$,$,.DOOR.,.NOTDEFINED.,$,$);",
            "#4=IFCREPRESENTATIONMAP(#88,#99);"
        ));
        let d = parse_lint_spf(&source).unwrap();
        assert_eq!(d.schema, IfcSourceSchema::Ifc4);
        assert_eq!(
            d.rows[&1].args[4],
            SpfValue::List(vec![SpfValue::Ref(2), SpfValue::Ref(9)])
        );
        assert_eq!(d.rows[&4].args, vec![SpfValue::Ref(88), SpfValue::Ref(99)]);
        assert!(!d.rows.contains_key(&9));
        assert!(parse_spf(&source).is_err());
        assert!(parse_native_source_spf(&source).is_err());
        let legacy = source.replace("FILE_SCHEMA(('IFC4'))", "FILE_SCHEMA(('IFC2X3'))");
        assert_eq!(
            parse_lint_spf(&legacy).unwrap().schema,
            IfcSourceSchema::Ifc2x3
        );
        assert!(parse_native_source_spf(&legacy).is_err());
        assert!(parse_lint_spf(&source.replace("IFC4", "IFC4X3")).is_err());
        assert!(parse_lint_spf(&source.replace("IFC4", "IFC2X3','IFC4")).is_err());
    }

    #[test]
    fn lint_framing_and_resource_checks_stay_strict() {
        for rows in [
            "#1=IFCX(#0);",
            "#1=IFCX(#4294967296);",
            "#1=IFCX(#9);#1=IFCY();",
            "#1=IFCX(#9,1.E999);",
            "#1=IFCX(#9);/*unterminated",
        ] {
            assert!(parse_lint_spf(&file(rows)).is_err(), "{rows}");
        }
        let nested = format!(
            "#1=IFCX({}#9{});",
            "(".repeat(MAX_DEPTH),
            ")".repeat(MAX_DEPTH)
        );
        assert!(matches!(
            parse_lint_spf(&file(&nested)),
            Err(Ifc4Error::ResourceLimit)
        ));
    }
    #[test]
    fn duplicate_row_id() {
        assert!(parse_spf(&file("#1=IFCX();#1=IFCY();")).is_err());
    }
    #[test]
    fn row_id_portable_range() {
        assert!(parse_spf(&file("#18446744073709551615=IFCX();")).is_err());
    }
    #[test]
    fn invalid_typed_arity() {
        for x in [
            "#1=IFCX(IFCLENGTHMEASURE());",
            "#1=IFCX(IFCLENGTHMEASURE(1.,2.));",
        ] {
            assert!(parse_spf(&file(x)).is_err());
        }
    }
    #[test]
    fn unsupported_implementation_level() {
        assert!(parse_spf(&file("#1=IFCX();").replace("'2;1'", "'3;1'")).is_err());
    }
    #[test]
    fn strict_real_grammar() {
        for x in ["#1=IFCX(.5);", "#1=IFCX(1E2);", "#1=IFCX(1.e2);"] {
            assert!(parse_spf(&file(x)).is_err());
        }
    }
    #[test]
    fn list_limit() {
        let x = format!("#1=IFCX({}0);", "0,".repeat(MAX_LIST));
        assert!(matches!(
            parse_spf(&file(&x)),
            Err(Ifc4Error::ResourceLimit)
        ));
    }
    #[test]
    fn whole_input_limit() {
        let x = " ".repeat(MAX_BYTES + 1);
        assert!(matches!(parse_spf(&x), Err(Ifc4Error::ResourceLimit)));
    }
    #[test]
    fn invalid_unicode_literal_and_escape() {
        for x in [
            "#1=IFCX('é');",
            "#1=IFCX('\\X4\\0000D800\\X0\\');",
            "#1=IFCX('\\X2\\DC00\\X0\\');",
        ] {
            assert!(parse_spf(&file(x)).is_err());
        }
    }
}
