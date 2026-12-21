//! Structured ASCII DXF record exchange, separate from display-scene export.
use super::DxfWriter;
use crate::model::CadError;
mod authored;
pub use authored::DxfAuthoredCurve;

/// Editable ASCII DXF exchange document. Unlike `CadScenePayload` (a display
/// representation), this owns the ordered original group values: repeated
/// knots/weights, vertex bulges, block bases, INSERTs, DIMENSION graphics
/// blocks, LEADER vertices, linetype patterns and OBJECTS references do not
/// have to be reconstructed from a tessellation. Unknown records are opaque
/// and preserved, not advertised as geometry the modeler understands.
///
/// The writer serializes the current records, not a saved input string. An
/// exchange edit affects this document only; a separately derived display
/// mesh is never implicitly replayed back into exact drawing geometry.
#[derive(Clone, Debug, PartialEq)]
pub struct DxfExchangeDrawing {
    comments: Vec<String>,
    sections: Vec<DxfSection>,
}

type DxfTags = Vec<(i32, String)>;

#[derive(Clone, Debug, PartialEq)]
struct DxfSection {
    name: String,
    preamble: DxfTags, // HEADER variables, CLASSES preamble, etc.
    records: Vec<DxfRecord>,
}

#[derive(Clone, Debug, PartialEq)]
struct DxfRecord {
    kind: String,
    fields: DxfTags,
}

// DXF pre-2007 symbol table names often contain Unicode escapes; compare
// decoded spellings but never change the stored symbol referenced on disk.
fn same_symbol(left: &str, right: &str) -> bool {
    crate::model::dxf_unicode_name(left.trim())
        .eq_ignore_ascii_case(&crate::model::dxf_unicode_name(right.trim()))
}

fn invalid(msg: impl Into<String>) -> CadError {
    CadError::InvalidDxf(msg.into())
}

// Skip reactor/extension dictionaries and extended data when editing standard
// entity attributes: application groups may have the same group numbers.
impl DxfRecord {
    fn base_indices(&self) -> impl Iterator<Item = (usize, i32)> + Clone + '_ {
        let mut app_depth = 0usize;
        self.fields
            .iter()
            .enumerate()
            .take_while(|(_, (code, _))| *code < 1000)
            .filter_map(move |(i, (code, value))| {
                if *code == 102 {
                    if value.trim_start().starts_with('{') {
                        app_depth += 1;
                    } else if value.trim() == "}" {
                        app_depth = app_depth.saturating_sub(1);
                    }
                    None
                } else {
                    (app_depth == 0).then_some((i, *code))
                }
            })
    }
    fn index(&self, code: i32) -> Option<usize> {
        self.base_indices()
            .find(|(_, c)| *c == code)
            .map(|(i, _)| i)
    }
    fn value(&self, code: i32) -> Option<&str> {
        self.index(code).map(|i| self.fields[i].1.as_str())
    }
    fn set(&mut self, code: i32, value: impl ToString) {
        if let Some(i) = self.index(code) {
            self.fields[i].1 = value.to_string();
        } else {
            let i = self
                .fields
                .iter()
                .position(|(c, _)| *c >= 1000)
                .unwrap_or(self.fields.len());
            self.fields.insert(i, (code, value.to_string()));
        }
    }
}

fn next_pair<'a>(
    lines: &mut impl Iterator<Item = &'a str>,
    line_no: &mut usize,
) -> Result<Option<(i32, &'a str)>, CadError> {
    let Some(line) = lines.next() else {
        return Ok(None);
    };
    *line_no += 2;
    let fail = |why: &str| invalid(format!("DXF line {}: {why}", *line_no - 1));
    let code = line
        .trim()
        .parse::<i32>()
        .map_err(|_| fail("invalid group code"))?;
    if !(0..=1071).contains(&code) {
        return Err(fail("out-of-range group code"));
    }
    let val = lines.next().ok_or_else(|| fail("missing group value"))?;
    if val.contains(['\r', '\0']) {
        return Err(fail("unexpected control character in group value"));
    }
    if matches!(code, 10..=59 | 110..=149 | 210..=239 | 460..=469 | 1010..=1059)
        && !val.trim().parse::<f64>().is_ok_and(f64::is_finite)
    {
        return Err(fail("nonfinite or invalid real value"));
    }
    if matches!(code, 60..=79 | 90..=99 | 160..=179 | 270..=289 | 370..=389 | 400..=409 | 420..=429 | 440..=449 | 1060..=1071)
        && val.trim().parse::<i64>().is_err()
    {
        return Err(fail("invalid integer value"));
    }
    if matches!(code, 290..=299) && !matches!(val.trim(), "0" | "1") {
        return Err(fail("invalid boolean value"));
    }
    Ok(Some((code, val)))
}

impl DxfExchangeDrawing {
    /// Parse the record structure of a text DXF. Malformed envelopes, missing
    /// values, binary data, and nonfinite coordinates are errors, not skipped
    /// lines. This API does not decode a binary DWG or validate foreign proxy
    /// geometry. Pass the original text here, not scene-tessellated DXF.
    pub fn parse(input: &str) -> Result<Self, CadError> {
        let mut result = Self {
            comments: Vec::new(),
            sections: Vec::new(),
        };
        let mut lines = input.trim_start_matches('\u{feff}').lines();
        let mut line_no = 0;
        let mut current: Option<DxfSection> = None;
        loop {
            let (code, value) = next_pair(&mut lines, &mut line_no)?
                .ok_or_else(|| invalid("missing EOF record"))?;
            match (code, value.trim()) {
                (0, "SECTION") if current.is_none() => {
                    let (2, name) = next_pair(&mut lines, &mut line_no)?
                        .ok_or_else(|| invalid("missing SECTION name"))?
                    else {
                        return Err(invalid("SECTION must begin with group 2"));
                    };
                    let name = name.trim();
                    if name.is_empty() || result.sections.iter().any(|s| s.name == name) {
                        return Err(invalid(format!("empty or duplicate section: {name}")));
                    }
                    current = Some(DxfSection {
                        name: name.into(),
                        preamble: vec![],
                        records: vec![],
                    });
                }
                (0, "ENDSEC") => result.sections.push(
                    current
                        .take()
                        .ok_or_else(|| invalid("ENDSEC outside SECTION"))?,
                ),
                (0, "EOF") if current.is_none() => {
                    if lines.any(|line| !line.trim().is_empty()) {
                        return Err(invalid("trailing data after EOF"));
                    }
                    if !result.sections.iter().any(|s| s.name == "ENTITIES") {
                        return Err(invalid("missing ENTITIES section"));
                    }
                    result.validate_structure()?;
                    return Ok(result);
                }
                (0, "SECTION" | "EOF" | "") => return Err(invalid("misplaced or empty record")),
                (999, _) if current.is_none() && result.sections.is_empty() => {
                    result.comments.push(value.into())
                }
                _ => {
                    let sec = current
                        .as_mut()
                        .ok_or_else(|| invalid("data outside SECTION"))?;
                    if code == 0 {
                        sec.records.push(DxfRecord {
                            kind: value.trim().into(),
                            fields: vec![],
                        });
                    } else {
                        let fields = match sec.records.last_mut() {
                            Some(rec) => &mut rec.fields,
                            None => &mut sec.preamble,
                        };
                        fields.push((code, value.into()));
                    }
                }
            }
        }
    }

    fn validate_structure(&self) -> Result<(), CadError> {
        for section in &self.sections {
            let (start, end) = match section.name.as_str() {
                "BLOCKS" => ("BLOCK", "ENDBLK"),
                "TABLES" => ("TABLE", "ENDTAB"),
                _ => continue,
            };
            let mut open = false;
            for r in &section.records {
                if r.kind == start && !open {
                    open = true
                } else if r.kind == end && open {
                    open = false
                } else if !open || r.kind == start || r.kind == end {
                    return Err(invalid(format!("misplaced {} in {}", r.kind, section.name)));
                }
            }
            if open {
                return Err(invalid(format!("missing {end} in {}", section.name)));
            }
        }
        Ok(())
    }

    fn geometry_mut(&mut self, handle: &str) -> Result<&mut DxfRecord, CadError> {
        let r = self.entity_mut(handle)?;
        if r.fields
            .iter()
            .any(|(c, v)| *c == 102 && v.trim().eq_ignore_ascii_case("{ACAD_REACTORS"))
        {
            return Err(invalid(
                "entity with persistent reactors requires coordinated associative update",
            ));
        }
        Ok(r)
    }

    fn entity_mut(&mut self, handle: &str) -> Result<&mut DxfRecord, CadError> {
        if handle.is_empty() || !handle.bytes().all(|c| c.is_ascii_hexdigit()) {
            return Err(invalid("expected a hexadecimal entity handle"));
        }
        let mut hits = self
            .sections
            .iter_mut()
            .filter(|s| s.name == "ENTITIES" || s.name == "BLOCKS")
            .flat_map(|s| s.records.iter_mut())
            .filter(|r| {
                r.value(5)
                    .is_some_and(|s| s.trim().eq_ignore_ascii_case(handle))
            });
        let found = hits
            .next()
            .ok_or_else(|| invalid(format!("unknown entity handle {handle}")))?;
        if hits.next().is_some() {
            return Err(invalid(format!("ambiguous handle {handle}")));
        }
        Ok(found)
    }

    /// Toggle layer state without regenerating its ACI, truecolor, linetype,
    /// viewport freeze or XREF flags. A missing layer is never synthesized.
    pub fn set_layer_state(
        &mut self,
        name: &str,
        visible: bool,
        frozen: bool,
        locked: bool,
    ) -> Result<(), CadError> {
        let mut hits = self
            .sections
            .iter_mut()
            .filter(|s| s.name == "TABLES")
            .flat_map(|s| s.records.iter_mut())
            .filter(|r| r.kind == "LAYER" && r.value(2).is_some_and(|n| same_symbol(n, name)));
        let r = hits
            .next()
            .ok_or_else(|| invalid(format!("unknown layer {name}")))?;
        if hits.next().is_some() {
            return Err(invalid(format!("ambiguous layer {name}")));
        }
        let flags = r
            .value(70)
            .unwrap_or("0")
            .trim()
            .parse::<i16>()
            .map_err(|_| invalid("invalid LAYER flags"))?;
        let aci = r
            .value(62)
            .unwrap_or("7")
            .trim()
            .parse::<i16>()
            .ok()
            .and_then(i16::checked_abs)
            .filter(|v| (1..=255).contains(v))
            .ok_or_else(|| invalid("invalid LAYER ACI"))?;
        r.set(
            70,
            flags & !5 | i16::from(frozen) | (i16::from(locked) << 2),
        );
        r.set(62, if visible { aci } else { -aci });
        Ok(())
    }

    /// Move a graphical entity (including a DIMENSION, LEADER or HATCH) onto
    /// an existing layer without flattening it or touching its style/handles.
    pub fn set_entity_layer(&mut self, handle: &str, layer: &str) -> Result<(), CadError> {
        if layer.contains(['\r', '\n', '\0']) || layer.is_empty() {
            return Err(invalid("invalid layer name"));
        }
        let mut matches = self
            .sections
            .iter()
            .filter(|s| s.name == "TABLES")
            .flat_map(|s| &s.records)
            .filter(|r| r.kind == "LAYER")
            .filter_map(|r| r.value(2))
            .filter(|name| same_symbol(name, layer));
        let exact_name = match matches.next() {
            Some(name) => name.to_owned(),
            None if layer == "0" => "0".to_owned(),
            None => return Err(invalid(format!("unknown layer {layer}"))),
        };
        if matches.next().is_some() {
            return Err(invalid("ambiguous layer name"));
        }
        let r = self.entity_mut(handle)?;
        if matches!(
            r.kind.as_str(),
            "BLOCK" | "ENDBLK" | "VERTEX" | "SEQEND" | "ATTRIB"
        ) {
            return Err(invalid("cannot re-layer a structural or dependent record"));
        }
        if let Some(i) = r.index(8) {
            r.fields[i].1 = exact_name;
        } else {
            let i = r
                .base_indices()
                .find(|(i, c)| *c == 100 && r.fields[*i].1 == "AcDbEntity")
                .map_or(0, |(i, _)| i + 1);
            r.fields.insert(i, (8, exact_name));
        }
        Ok(())
    }

    /// Replace the raw DXF content of a TEXT or MTEXT entity. Backslashes,
    /// braces and control codes have their usual DXF meaning; physical newlines
    /// are not tag values (use MTEXT `\P`). Splits MTEXT on UTF-8 boundaries.
    /// Pre-2007 drawings receive ASCII Unicode escapes, not UTF-8-in-ANSI.
    pub fn set_text_content(&mut self, handle: &str, value: &str) -> Result<(), CadError> {
        if value.contains(['\0', '\r', '\n']) {
            return Err(invalid("text must be a single DXF field, not raw lines"));
        }
        let unicode = self
            .sections
            .iter()
            .find(|s| s.name == "HEADER")
            .and_then(|s| {
                s.preamble
                    .windows(2)
                    .find(|p| p[0].0 == 9 && p[0].1.trim() == "$ACADVER" && p[1].0 == 1)
            })
            .and_then(|p| p[1].1.trim().strip_prefix("AC"))
            .and_then(|n| n.parse::<u16>().ok())
            .is_some_and(|v| v >= 1021);
        let r = self.entity_mut(handle)?;
        if r.kind != "TEXT" && r.kind != "MTEXT" {
            return Err(invalid("expected TEXT or MTEXT"));
        }
        let mut parts = vec![String::new()];
        for ch in value.chars() {
            let token = if ch.is_ascii() || unicode {
                ch.to_string()
            } else {
                ch.encode_utf16(&mut [0; 2])
                    .iter()
                    .map(|n| format!("\\U+{n:04X}"))
                    .collect()
            };
            let current = parts
                .last_mut()
                .ok_or_else(|| invalid("missing text chunk"))?;
            if current.len() + token.len() > 250 {
                if r.kind == "TEXT" {
                    return Err(invalid("TEXT exceeds the single-field limit; use MTEXT"));
                }
                parts.push(token);
            } else {
                current.push_str(&token);
            }
        }
        // Entity fragments are group 3 continuations followed by group 1.
        // Remove only core fields and keep non-text fields, references and XDATA.
        let indices: Vec<_> = r
            .base_indices()
            .filter(|(_, c)| *c == 1 || (r.kind == "MTEXT" && *c == 3))
            .map(|(i, _)| i)
            .collect();
        let first = *indices
            .first()
            .ok_or_else(|| invalid("missing text group 1"))?;
        for i in indices.into_iter().rev() {
            r.fields.remove(i);
        }
        let last = parts.len() - 1;
        r.fields.splice(
            first..first,
            parts
                .into_iter()
                .enumerate()
                .map(|(i, s)| (if i == last { 1 } else { 3 }, s)),
        );
        Ok(())
    }

    /// Edit an explicitly authored control-point spline without changing its
    /// knots, weights or degree. Mixed fit/control definitions need a refit and
    /// are refused; a closed seam may not be broken by a single-pole edit.
    pub fn set_spline_control_point(
        &mut self,
        handle: &str,
        pole: usize,
        position: [f64; 3],
    ) -> Result<(), CadError> {
        if !position.iter().all(|v| v.is_finite()) {
            return Err(invalid("spline pole must be finite"));
        }
        let r = self.geometry_mut(handle)?;
        if r.kind != "SPLINE" {
            return Err(invalid("expected SPLINE"));
        }
        if r.index(11).is_some() {
            return Err(invalid("fit/constrained splines require refitting"));
        }
        let mut controls = r.base_indices().filter(|(_, c)| *c == 10).map(|(i, _)| i);
        let x = controls
            .nth(pole)
            .ok_or_else(|| invalid("spline control index out of range"))?;
        let end = controls.next().unwrap_or(r.fields.len());
        drop(controls);
        let coordinate = |code| {
            r.base_indices()
                .find(|(i, c)| *i > x && *i < end && *c == code)
                .map(|(i, _)| i)
                .ok_or_else(|| invalid("incomplete spline control triplet"))
        };
        let indices = [x, coordinate(20)?, coordinate(30)?];
        let mut next = r.clone();
        for (i, v) in indices.into_iter().zip(position) {
            next.fields[i].1 = v.to_string();
        }
        let fields: Vec<_> = next
            .base_indices()
            .map(|(i, _)| next.fields[i].clone())
            .collect();
        crate::exact_curves::read_exact_dxf_curve("SPLINE", &fields, 1.0)
            .map_err(|e| invalid(format!("edited spline rejected: {e}")))?;
        *r = next;
        Ok(())
    }

    /// Edit an ARC/CIRCLE radius by its model-space or block-definition
    /// entity handle. Center, OCS normal, arc angles and owner stay intact.
    pub fn set_radius(&mut self, handle: &str, radius: f64) -> Result<(), CadError> {
        if !radius.is_finite() || radius <= 0.0 {
            return Err(invalid("radius must be positive and finite"));
        }
        let r = self.geometry_mut(handle)?;
        if !matches!(r.kind.as_str(), "CIRCLE" | "ARC") {
            return Err(invalid("expected ARC or CIRCLE"));
        }
        r.set(40, radius);
        Ok(())
    }

    /// Edit an existing block reference in its DXF OCS without exploding
    /// the block; negative and nonuniform scales intentionally remain legal.
    pub fn set_insert_transform(
        &mut self,
        handle: &str,
        insertion: [f64; 3],
        scale: [f64; 3],
        rotation_deg: f64,
    ) -> Result<(), CadError> {
        if !insertion.iter().chain(&scale).all(|v| v.is_finite())
            || !rotation_deg.is_finite()
            || scale.contains(&0.0)
        {
            return Err(invalid(
                "INSERT needs finite coordinates, rotation and nonzero scales",
            ));
        }
        let r = self.geometry_mut(handle)?;
        if r.kind != "INSERT" {
            return Err(invalid("expected INSERT"));
        }
        if r.value(66).is_some_and(|v| v.trim() != "0") {
            return Err(invalid(
                "transforming attached ATTRIB coordinates requires attribute regeneration",
            ));
        }
        for (i, v) in insertion.into_iter().enumerate() {
            r.set(10 + 10 * i as i32, v);
        }
        for (i, v) in scale.into_iter().enumerate() {
            r.set(41 + i as i32, v);
        }
        r.set(50, rotation_deg);
        Ok(())
    }

    /// Change one outgoing lightweight-polyline bulge (including the last
    /// vertex of a closed loop). Never regenerate the other vertex groups.
    pub fn set_polyline_bulge(
        &mut self,
        handle: &str,
        vertex: usize,
        bulge: f64,
    ) -> Result<(), CadError> {
        if !bulge.is_finite() {
            return Err(invalid("nonfinite bulge"));
        }
        let r = self.geometry_mut(handle)?;
        if r.kind != "LWPOLYLINE" {
            return Err(invalid("expected LWPOLYLINE"));
        }
        let mut vertices = r.base_indices().filter(|(_, c)| *c == 10).map(|(i, _)| i);
        let start = vertices
            .nth(vertex)
            .ok_or_else(|| invalid("polyline vertex out of range"))?;
        let next = vertices.next();
        drop(vertices);
        if next.is_none()
            && r.value(70)
                .unwrap_or("0")
                .trim()
                .parse::<u16>()
                .map_err(|_| invalid("invalid polyline flags"))?
                & 1
                == 0
        {
            return Err(invalid("last open polyline vertex has no outgoing segment"));
        }
        let mut segment = r
            .base_indices()
            .filter(|(i, _)| *i > start && next.is_none_or(|n| *i < n));
        let y = segment
            .clone()
            .find(|(_, c)| *c == 20)
            .map(|(i, _)| i)
            .ok_or_else(|| invalid("missing vertex Y"))?;
        let old = segment.find(|(_, c)| *c == 42).map(|(i, _)| i);
        drop(segment);
        if let Some(i) = old {
            r.fields[i].1 = bulge.to_string();
        } else {
            r.fields.insert(y + 1, (42, bulge.to_string()));
        }
        Ok(())
    }
}

/// Serialize all current sections and records in original order. ASCII group
/// code whitespace/line endings are normalized; group string values are not.
/// This is an exchange writer, not a conversion of opaque objects into B-Reps.
pub fn export_drawing_to_dxf(drawing: &DxfExchangeDrawing) -> Result<String, CadError> {
    drawing.validate_structure()?;
    let mut w = DxfWriter::new();
    for comment in &drawing.comments {
        w.pair(999, comment);
    }
    for s in &drawing.sections {
        w.pair(0, "SECTION");
        w.pair(2, &s.name);
        for (code, value) in &s.preamble {
            w.pair(*code, value);
        }
        for r in &s.records {
            w.pair(0, &r.kind);
            for (code, value) in &r.fields {
                w.pair(*code, value);
            }
        }
        w.pair(0, "ENDSEC");
    }
    w.pair(0, "EOF");
    Ok(w.finish())
}
