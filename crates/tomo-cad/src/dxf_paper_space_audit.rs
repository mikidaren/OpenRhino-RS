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

#[derive(Debug, Serialize)]
pub struct PaperSpaceSourceAuditPage {
    pub schema: &'static str,
    pub page_offset: usize,
    pub page_limit: usize,
    pub record_count: usize,
    pub next_offset: Option<usize>,
    pub report: PaperSpaceSourceAudit,
}

/// Inspect each physical source record exactly once, never each instance.
/// Without explicit layout markers or a named layout block, do not guess a
/// layout from an owner ID or a viewport. Never return model-space geometry.
pub fn inspect_paper_space(input: &[u8], policy: ExactDxfUnitPolicy) -> A<PaperSpaceSourceAudit> {
    check_input(input)?;
    inspect_paper_space_local(&strict_dxf_text(input)?, policy)
}

pub fn inspect_paper_space_local(source: &LocalDxfText<'_>, policy: ExactDxfUnitPolicy) -> A<PaperSpaceSourceAudit> {
    inspect_window(source, policy, Window::ALL).map(|(report, _)| report)
}

/// Return an ordered page of exact source records. The entire source is
/// validated even when only the first page is requested.
pub fn inspect_paper_space_page(
    input: &[u8],
    policy: ExactDxfUnitPolicy,
    offset: usize,
    limit: usize,
) -> A<PaperSpaceSourceAuditPage> {
    check_input(input)?;
    inspect_paper_space_page_local(&strict_dxf_text(input)?, policy, offset, limit)
}

pub fn inspect_paper_space_page_local(
    source: &LocalDxfText<'_>,
    policy: ExactDxfUnitPolicy,
    offset: usize,
    limit: usize,
) -> A<PaperSpaceSourceAuditPage> {
    let window = Window::new(offset, limit)?;
    let (report, record_count) = inspect_window(source, policy, window)?;
    Ok(PaperSpaceSourceAuditPage {
        schema: "tomo.dxf.paper-space-source-page/1",
        page_offset: offset,
        page_limit: limit,
        record_count,
        next_offset: window.next(record_count),
        report,
    })
}

fn inspect_window(
    source: &LocalDxfText<'_>,
    policy: ExactDxfUnitPolicy,
    window: Window,
) -> A<(PaperSpaceSourceAudit, usize)> {
    let text = source.text();
    let pairs = profile_text_pairs(text)?;
    let sections = sections(&pairs)?;
    let (drawing_insunits, drawing_units) = checked_header(
        !source.is_transcoded() && !text.is_ascii(),
        sections.get("HEADER").copied().unwrap_or_default(),
        policy,
    )?;
    let lines: Vec<_> = text.lines().collect();
    let mut result = Vec::new();
    let mut names = BTreeSet::new();
    let mut retained = RetainedEvidence::default();
    let mut record_count = 0;
    let mut ordered_sections = ["BLOCKS", "ENTITIES"];
    ordered_sections.sort_by_key(|section| {
        sections.get(section).and_then(|rows| rows.first()).map_or(usize::MAX, |row| row.line)
    });
    for section in ordered_sections {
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
            let handle = one(&f, 5, line)?
                .map(|v| canonical_handle(v, line))
                .transpose()?;
            let layer = name(&f, 8, line, Some("0"))?;
            if window.keeps(record_count) {
                retained.charge(raw_payload_charge(raw, &lines)?)?;
                retained.charge(block.as_ref().map_or(0, String::len))?;
                retained.charge(layer.len() + layout.as_ref().map_or(0, String::len))?;
                result.push(PaperSourceRecord {
                    line,
                    kind: marker.value.to_owned(),
                    handle,
                    section,
                    block: block.clone(),
                    paper_flag: flag,
                    layout,
                    layer,
                    fields: raw_fields(raw, &lines)?,
                });
            }
            record_count += 1;
        }
        if block.is_some() {
            return Err(bad(lines.len(), "missing ENDBLK"));
        }
    }
    Ok((PaperSpaceSourceAudit {
        schema: "tomo.dxf.paper-space-source/1",
        coverage: "physical_rows_in_named_paper_space_blocks_and_explicit_paper_entities_only",
        source_bytes: source.original_bytes().len(),
        drawing_insunits,
        drawing_units,
        records: result,
    }, record_count))
}
