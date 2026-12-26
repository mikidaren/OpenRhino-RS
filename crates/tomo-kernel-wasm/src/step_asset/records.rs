//! Part 21 record index for selecting a component's dependency closure.
//! Keep quoted strings opaque: labels can contain delimiters and fake references.
use super::*;
use std::fmt::Write;
pub struct Row {
    pub raw: String,
    pub code: String,
    pub refs: Vec<Id>,
    pub label: String,
}
impl Row {
    pub fn kind(&self) -> &str {
        self.code.split('(').next().unwrap_or("")
    }
    pub fn at(&self, n: usize) -> R<Id> {
        self.refs
            .get(n)
            .copied()
            .ok_or_else(|| format!("{} missing reference", self.kind()))
    }
    pub fn numbers(&self) -> R<Vec<f64>> {
        let (_, tuple) = self.code.split_once(",(").ok_or("missing coordinates")?;
        tuple
            .trim_end_matches(')')
            .split(',')
            .map(|x| {
                x.parse::<f64>()
                    .ok()
                    .filter(|x| x.is_finite())
                    .ok_or("invalid coordinate".into())
            })
            .collect()
    }
}
pub struct File {
    pub header: String,
    pub rows: BTreeMap<Id, Row>,
}
impl File {
    pub fn parse(text: &str) -> R<Self> {
        let mut rows = BTreeMap::new();
        let mut chars = text.trim_start_matches('\u{feff}').chars().peekable();
        let (mut raw, mut code, mut label, mut header) =
            (String::new(), String::new(), String::new(), String::new());
        let mut data = false;
        let mut ended = false;
        while let Some(c) = chars.next() {
            if c == '/' && chars.peek() == Some(&'*') {
                chars.next();
                loop {
                    match chars.next() {
                        Some('*') if chars.peek() == Some(&'/') => {
                            chars.next();
                            break;
                        }
                        None => return Err("unclosed comment".into()),
                        _ => {}
                    }
                }
                continue;
            }
            if c == '\'' {
                raw.push(c);
                code.push_str("''");
                let mut value = String::new();
                loop {
                    let ch = chars.next().ok_or("unclosed string")?;
                    raw.push(ch);
                    if ch == '\'' {
                        if chars.peek() != Some(&ch) {
                            break;
                        }
                        raw.push(chars.next().unwrap());
                    }
                    value.push(ch);
                }
                if label.is_empty() {
                    label = value
                }
            } else if c == ';' {
                if !data {
                    header.push_str(&raw);
                    header.push(';');
                    data = code == "DATA";
                } else if code == "ENDSEC" {
                    ended = true
                } else if ended {
                    if code != "END-ISO-10303-21" || !header.starts_with("ISO-10303-21;") {
                        return Err("invalid STEP envelope".into());
                    }
                    return Ok(Self { header, rows });
                } else {
                    let (left, right) = code.split_once('=').ok_or("expected record")?;
                    let id = left
                        .strip_prefix('#')
                        .ok_or("missing id")?
                        .parse()
                        .map_err(|_| "invalid id")?;
                    let refs = right
                        .split('#')
                        .skip(1)
                        .map(|s| {
                            s.split(|c: char| !c.is_ascii_digit())
                                .next()
                                .unwrap_or("")
                                .parse::<Id>()
                                .map_err(|_| "invalid reference")
                        })
                        .collect::<Result<Vec<_>, _>>()?;
                    let row = Row {
                        raw: std::mem::take(&mut raw),
                        code: right.to_owned(),
                        refs,
                        label: std::mem::take(&mut label),
                    };
                    if rows.insert(id, row).is_some() {
                        return Err(format!("duplicate #{id}"));
                    }
                }
                code.clear();
                raw.clear();
                label.clear()
            } else if !c.is_whitespace() {
                raw.push(c);
                code.push(c.to_ascii_uppercase())
            }
        }
        Err("incomplete STEP file".into())
    }
    pub fn row(&self, id: Id) -> R<&Row> {
        self.rows.get(&id).ok_or_else(|| format!("missing #{id}"))
    }
    pub fn xyz(&self, id: Id) -> R<Vec3> {
        let values = self.row(id)?.numbers()?;
        let [x, y, z] = values[..] else {
            return Err(format!("expected XYZ #{id}"));
        };
        Ok(Vec3::new(x, y, z))
    }
    pub fn scale(&self, context: Id) -> R<f64> {
        for id in &self.row(context)?.refs {
            let r = self.row(*id)?;
            if !r.code.contains("LENGTH_UNIT(") {
                continue;
            }
            for (unit, m) in [
                ("$", 1.),
                (".MILLI.", 0.001),
                (".CENTI.", 0.01),
                (".DECI.", 0.1),
                (".MICRO.", 1e-6),
                (".KILO.", 1000.),
            ] {
                if r.code.contains(&format!("SI_UNIT({unit},.METRE.)")) {
                    return Ok(m);
                }
            }
            if r.code.contains("CONVERSION_BASED_UNIT(") {
                match r.label.to_ascii_lowercase().as_str() {
                    "inch" | "inches" | "in" => return Ok(0.0254),
                    "foot" | "feet" | "ft" => return Ok(0.3048),
                    _ => {}
                }
            }
        }
        Err(format!("unknown length unit in #{context}"))
    }
    pub fn component(&self, rep: Id, part: Id, ctx: Id) -> R<String> {
        let mut text = self.header.clone();
        let mut todo = vec![part, ctx];
        let mut seen = BTreeSet::new();
        while let Some(id) = todo.pop() {
            if seen.insert(id) {
                let row = self.row(id)?;
                todo.extend(&row.refs);
                text.push_str(&row.raw);
                text.push(';')
            }
        }
        let kind = if self.row(part)?.kind() == "SHELL_BASED_SURFACE_MODEL" {
            "MANIFOLD_SURFACE_SHAPE_REPRESENTATION"
        } else {
            "ADVANCED_BREP_SHAPE_REPRESENTATION"
        };
        write!(
            text,
            "#{rep}={kind}('',(#{part}),#{ctx});ENDSEC;END-ISO-10303-21;"
        )
        .unwrap();
        Ok(text)
    }
}
impl Row {
    pub fn radius(&self) -> R<f64> {
        self.code
            .trim_end_matches(')')
            .rsplit(',')
            .next()
            .and_then(|n| n.parse::<f64>().ok())
            .filter(|x| x.is_finite() && *x > 0.)
            .ok_or("invalid radius".into())
    }
}
