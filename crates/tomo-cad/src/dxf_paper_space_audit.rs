//! Local source-only inventory of paper-space ENTITIES and named layout block
//! contents. No block expansion, viewport projection, geometry, or mutations.
use super::*;

#[derive(Debug, Serialize)]
pub struct PaperSpaceSourceAudit {
    pub schema: &'static str,
    pub coverage: &'static str,
    pub source_bytes: usize,
    /// Drawing units are metadata only; paper fields are not converted.
    pub drawing_insunits: Option<i32>,
    pub drawing_units: CadUnits,
    pub records: Vec<PaperSourceRecord>,
}

#[derive(Debug, Serialize)]
pub struct PaperSourceRecord {
    pub line: usize,
    pub kind: String,
    pub handle: Option<String>,
    pub section: &'static str,
    pub block: Option<String>,
    pub layer: String,
    pub layout: Option<String>,
    pub paper_flag: Option<usize>,
    /// Authored fields in order, without normalizing text whitespace. DXF
    /// group 999 comments and record markers are not entity fields.
    pub fields: Vec<(i32, String)>,
}

fn is_layout_block(block: &str) -> bool {
    block
        .to_ascii_uppercase()
        .strip_prefix("*PAPER_SPACE")
        .is_some_and(|s| s.bytes().all(|b| b.is_ascii_digit()))
}

/// Inspect each physical source record exactly once, never each instance.
/// Without explicit layout markers or a named layout block, do not guess a
/// layout from an owner ID or a viewport. Never return model-space geometry.
pub fn inspect_paper_space(input: &[u8], policy: ExactDxfUnitPolicy) -> A<PaperSpaceSourceAudit> {
    if input.len() > MAX_AUDIT_BYTES {
        return Err(DxfSourceAuditError::Limit);
    }
    let text = std::str::from_utf8(input).map_err(|_| ExactDxfProfileError::Encoding)?;
    let pairs = exact_text_pairs(text).map_err(ExactDxfProfileError::from)?;
    let sections = sections(&pairs)?;
    let (drawing_insunits, drawing_units) = checked_header(
        text,
        sections.get("HEADER").copied().unwrap_or_default(),
        policy,
    )?;
    let lines: Vec<_> = text.lines().collect();
    let mut result = Vec::new();
    let mut names = BTreeSet::new();
    let mut field_count = 0usize;
    let mut repeated_block_bytes = 0usize;
    for section in ["BLOCKS", "ENTITIES"] {
        let mut block: Option<String> = None;
        let mut in_paper_block = false;
        for (marker, raw) in records(sections.get(section).copied().unwrap_or_default())? {
            let line = marker.line;
            if section == "BLOCKS" {
                match marker.value {
                    "BLOCK" => {
                        if block.is_some() {
                            return Err(bad(line, "nested BLOCK declaration"));
                        }
                        let n = name(&exact_fields(raw, line)?, 2, line, None)?;
                        if !names.insert(n.to_ascii_uppercase()) {
                            return Err(bad(line, "duplicate block name"));
                        }
                        in_paper_block = is_layout_block(&n);
                        block = Some(n);
                        continue;
                    }
                    "ENDBLK" => {
                        if block.take().is_none() {
                            return Err(bad(line, "orphan ENDBLK"));
                        }
                        continue;
                    }
                    _ if block.is_none() => return Err(bad(line, "record outside block")),
                    _ if !in_paper_block => continue,
                    _ => {}
                }
            }
            let f = exact_fields(raw, line)?;
            let flag = one(&f, 67, line)?
                .map(|_| {
                    integer(&f, 67, None)
                        .ok()
                        .filter(|n| *n <= 1)
                        .ok_or_else(|| bad(line, "invalid model/paper flag"))
                })
                .transpose()?;
            let layout = one(&f, 410, line)?
                .map(|n| decoded_name(n).ok_or_else(|| bad(line, "invalid layout name")))
                .transpose()?;
            let paper_layout = layout.as_deref().map(|n| !n.eq_ignore_ascii_case("Model"));
            if matches!(
                (flag, paper_layout),
                (Some(0), Some(true)) | (Some(1), Some(false))
            ) || (block.is_some() && (flag == Some(0) || paper_layout == Some(false)))
            {
                return Err(bad(line, "contradictory paper-space markers"));
            }
            if block.is_none() && flag != Some(1) && paper_layout != Some(true) {
                continue;
            }
            field_count = field_count.saturating_add(raw.len());
            repeated_block_bytes =
                repeated_block_bytes.saturating_add(block.as_ref().map_or(0, String::len));
            if result.len() >= MAX_EVIDENCE_ROWS
                || field_count > 32768
                || repeated_block_bytes > MAX_AUDIT_BYTES
            {
                return Err(DxfSourceAuditError::Limit);
            }
            result.push(PaperSourceRecord {
                line,
                kind: marker.value.to_owned(),
                handle: one(&f, 5, line)?
                    .map(|v| canonical_handle(v, line))
                    .transpose()?,
                section,
                block: block.clone(),
                paper_flag: flag,
                layout,
                layer: name(&f, 8, line, Some("0"))?,
                fields: raw_fields(raw, &lines)?,
            });
        }
        if block.is_some() {
            return Err(bad(lines.len(), "missing ENDBLK"));
        }
    }
    result.sort_by_key(|row| row.line);
    Ok(PaperSpaceSourceAudit {
        schema: "tomo.dxf.paper-space-source/1",
        coverage: "physical_rows_in_named_paper_space_blocks_and_explicit_paper_entities_only",
        source_bytes: input.len(),
        drawing_insunits,
        drawing_units,
        records: result,
    })
}
