//! Source-level evidence, separate from the exact geometry diagnostic.
//! This does not promote an annotation or attributed INSERT into a curve,
//! a building component, or a persisted native document identity.
#[path = "dxf_paper_space_audit.rs"]
pub mod paper_space;
use super::*;
use crate::model::{
    drawing_annotations, drawing_standard_fields, CadAnnotation, CadError, CadUnits,
};

const MAX_AUDIT_BYTES: usize = 2 * 1024 * 1024;
const MAX_EVIDENCE_ROWS: usize = 512;
const MAX_EXPANDED_ANNOTATION_BYTES: usize = 2 * 1024 * 1024;
const MAX_ATTRIBUTES_PER_INSERT: usize = 64;

#[derive(Debug, thiserror::Error)]
pub enum DxfSourceAuditError {
    #[error(transparent)]
    Exact(#[from] ExactDxfProfileError),
    #[error(transparent)]
    Annotation(#[from] CadError),
    #[error("source audit record on line {line}: {reason}")]
    Invalid { line: usize, reason: &'static str },
    #[error("source audit exceeds evidence budget")]
    Limit,
}

type A<T> = Result<T, DxfSourceAuditError>;
fn bad(line: usize, reason: &'static str) -> DxfSourceAuditError {
    DxfSourceAuditError::Invalid { line, reason }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RawSourceKey {
    pub handle: String,
    pub line: usize,
}
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct AttributeEvidence {
    pub source: RawSourceKey,
    pub layer: String,
    pub tag: String,
    pub raw_value: String,
    pub raw_owner: Option<String>,
}
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct AttributedInsert {
    pub source: RawSourceKey,
    pub block_name: String,
    pub layer: String,
    pub raw_owner: Option<String>,
    pub attributes: Vec<AttributeEvidence>,
    pub seqend: RawSourceKey,
}
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ReachableAnnotation {
    pub source: RawSourceKey,
    pub occurrence_path: Vec<RawSourceKey>,
    pub exact_ordinal: usize,
    /// Effective occurrence layer from exact traversal, distinct from the authored layer in annotation.
    pub effective_layer: String,
    pub annotation: CadAnnotation,
}
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DxfSourceAuditV1 {
    pub schema: &'static str,
    pub source_bytes: usize,
    pub source_insunits: Option<i32>,
    pub resolved_units: CadUnits,
    pub metres_per_source_unit: f64,
    pub exact_profile_complete: bool,
    pub exact_omitted: usize,
    pub attributed_root_inserts: Vec<AttributedInsert>,
    /// Other root SEQEND markers are not attached as attributed INSERTs.
    pub other_model_seqend_count: usize,
    pub reachable_model_annotations: Vec<ReachableAnnotation>,
    pub coverage: &'static str,
}

pub(super) fn canonical_handle(raw: &str, line: usize) -> A<String> {
    if raw.is_empty() || raw.len() > 16 || !raw.bytes().all(|c| c.is_ascii_hexdigit()) {
        return Err(bad(line, "invalid handle"));
    }
    let n = u64::from_str_radix(raw, 16).map_err(|_| bad(line, "invalid handle"))?;
    if n == 0 {
        return Err(bad(line, "zero handle"));
    }
    Ok(format!("{n:X}"))
}
fn one<'a>(f: &'a [Field], code: i32, line: usize) -> A<Option<&'a str>> {
    scalar(f, code).map_err(|_| bad(line, "duplicate scalar group"))
}
fn key(f: &[Field], line: usize) -> A<RawSourceKey> {
    Ok(RawSourceKey {
        handle: canonical_handle(
            one(f, 5, line)?.ok_or_else(|| bad(line, "missing handle"))?,
            line,
        )?,
        line,
    })
}
pub(super) fn owner(f: &[Field], line: usize) -> A<Option<String>> {
    one(f, 330, line)?
        .map(|v| canonical_handle(v, line))
        .transpose()
}
fn name(f: &[Field], code: i32, line: usize, default: Option<&str>) -> A<String> {
    one(f, code, line)?
        .or(default)
        .and_then(decoded_name)
        .ok_or_else(|| bad(line, "missing or invalid name"))
}
fn exact_fields(raw: &[TextPair<'_>], line: usize) -> A<Vec<Field>> {
    entity_geometry_fields(raw).map_err(|_| bad(line, "invalid entity fields"))
}
fn raw_fields(raw: &[TextPair<'_>], lines: &[&str]) -> A<Vec<Field>> {
    raw.iter()
        .map(|p| {
            Ok((
                p.code,
                lines
                    .get(p.line)
                    .ok_or_else(|| bad(p.line, "missing raw value"))?
                    .to_string(),
            ))
        })
        .collect()
}
pub(super) fn normalized_annotation_fields(raw: &[TextPair<'_>], lines: &[&str]) -> A<Vec<Field>> {
    let mut f = raw_fields(raw, lines)?;
    for ((code, value), p) in f.iter_mut().zip(raw) {
        if !matches!(code, 1 | 3) {
            *value = p.value.to_owned();
        }
    }
    Ok(f)
}
fn model_scope(f: &[Field], line: usize) -> A<bool> {
    let paper = integer(f, 67, Some(0)).map_err(|_| bad(line, "invalid model/paper flag"))?;
    if !(0..=1).contains(&paper) {
        return Err(bad(line, "invalid model/paper flag"));
    }
    Ok(paper == 0 && !one(f, 410, line)?.is_some_and(|n| !n.eq_ignore_ascii_case("Model")))
}
pub(super) fn sequence(rows: &[Record<'_, '_>], start: usize, lines: &[&str]) -> A<(AttributedInsert, usize)> {
    sequence_impl(rows,start,lines,None).map(|(a,end,_)|(a,end))
}
/// DXF's physical SEQEND ends the contiguous attribute sequence. Its group
/// 330 can identify the owning BLOCK_RECORD rather than the INSERT itself.
/// The source-only alternative requires the same verified containing owner.
/// Strict reviewed import keeps its existing narrower owner proof.
pub(super) fn sequence_for_source(
    rows:&[Record<'_, '_>], start:usize, lines:&[&str], block_record_handles:&BTreeSet<String>,
) -> A<(AttributedInsert,usize,bool)> {
    sequence_impl(rows,start,lines,Some(block_record_handles))
}
fn sequence_impl(
    rows:&[Record<'_, '_>], start:usize, lines:&[&str], block_record_handles:Option<&BTreeSet<String>>,
) -> A<(AttributedInsert,usize,bool)> {
    let (r, raw) = rows[start];
    let f = exact_fields(raw, r.line)?;
    let source = key(&f, r.line)?;
    let raw_owner = owner(&f, r.line)?;
    if integer(&f, 70, Some(1)).map_err(|_| bad(r.line, "invalid INSERT columns"))? != 1
        || integer(&f, 71, Some(1)).map_err(|_| bad(r.line, "invalid INSERT rows"))? != 1
    {
        return Err(bad(r.line, "attributed INSERT array is not admitted"));
    }
    let mut attributes = Vec::new();
    let mut i = start + 1;
    while let Some((ar, a_raw)) = rows.get(i).copied() {
        if ar.value != "ATTRIB" {
            break;
        }
        if attributes.len() == MAX_ATTRIBUTES_PER_INSERT {
            return Err(DxfSourceAuditError::Limit);
        }
        let af = exact_fields(a_raw, ar.line)?;
        if !model_scope(&af, ar.line)? {
            return Err(bad(ar.line, "ATTRIB scope differs from root INSERT"));
        }
        let a_owner = owner(&af, ar.line)?;
        if a_owner
            .as_ref()
            .is_some_and(|o| *o != source.handle && Some(o) != raw_owner.as_ref())
        {
            return Err(bad(
                ar.line,
                "ATTRIB owner contradicts ordered INSERT attachment",
            ));
        }
        let norm = normalized_annotation_fields(a_raw, lines)?;
        let standard = drawing_standard_fields(&norm)?;
        let values: Vec<_> = standard.iter().filter(|(c, _)| *c == 1).collect();
        if values.len() != 1 {
            return Err(bad(ar.line, "ATTRIB requires exactly one value"));
        }
        attributes.push(AttributeEvidence {
            source: key(&af, ar.line)?,
            layer: name(&af, 8, ar.line, Some("0"))?,
            tag: name(&af, 2, ar.line, None)?,
            raw_value: values[0].1.clone(),
            raw_owner: a_owner,
        });
        i += 1;
    }
    if attributes.is_empty() {
        return Err(bad(r.line, "attributed INSERT missing ATTRIB"));
    }
    let (end, e_raw) = rows
        .get(i)
        .copied()
        .ok_or_else(|| bad(r.line, "missing SEQEND"))?;
    if end.value != "SEQEND" {
        return Err(bad(
            end.line,
            "expected SEQEND immediately after attributes",
        ));
    }
    let ef = exact_fields(e_raw, end.line)?;
    if !model_scope(&ef, end.line)? {
        return Err(bad(end.line, "SEQEND scope differs from root INSERT"));
    }
    let seqend_owner=owner(&ef,end.line)?;
    let same_container=seqend_owner.as_ref().is_some_and(|o| {
        *o!=source.handle && raw_owner.as_ref()==Some(o)
            && block_record_handles.is_some_and(|known|known.contains(o))
    });
    if seqend_owner.as_ref().is_some_and(|o|*o!=source.handle) && !same_container {
        return Err(bad(end.line, "SEQEND owner contradicts INSERT"));
    }
    Ok((
        AttributedInsert {
            source,
            block_name: name(&f, 2, r.line, None)?,
            layer: name(&f, 8, r.line, Some("0"))?,
            raw_owner,
            attributes,
            seqend: key(&ef, end.line)?,
        },
        i + 1,
        same_container,
    ))
}

pub fn inspect_dxf_source_audit(input: &[u8], policy: ExactDxfUnitPolicy) -> A<DxfSourceAuditV1> {
    if input.len() > MAX_AUDIT_BYTES {
        return Err(DxfSourceAuditError::Limit);
    }
    let report = inspect_exact_dxf_geometry(input, policy)?;
    audit_from_report(input, &report)
}

/// One exact traversal of the same immutable source byte buffer, retaining
/// the reviewed-partial geometry profile and the source-only audit.
pub fn inspect_reviewed_with_source_evidence(
    input: &[u8],
    policy: ExactDxfUnitPolicy,
) -> A<(
    ExactDxfProfileReport,
    Vec<ExactDxfExcludedBlock>,
    DxfSourceAuditV1,
)> {
    if input.len() > MAX_AUDIT_BYTES {
        return Err(DxfSourceAuditError::Limit);
    }
    let (report, excluded) = inspect_exact_dxf_for_review(input, policy)?;
    let audit = audit_from_report(input, &report)?;
    Ok((report, excluded, audit))
}
/// Explicit reviewed-only curve expansion, using checked physical source
/// sequencing, never promoting attributes themselves into geometry or a complete drawing.
pub fn inspect_reviewed_attributed_with_source_evidence(
    input: &[u8],
    policy: ExactDxfUnitPolicy,
) -> A<(
    ExactDxfProfileReport,
    Vec<ExactDxfExcludedBlock>,
    DxfSourceAuditV1,
)> {
    if input.len() > MAX_AUDIT_BYTES {
        return Err(DxfSourceAuditError::Limit);
    }
    let old = inspect_exact_dxf_geometry(input, policy)?;
    let evidence = audit_from_report(input, &old)?;
    let (report, excluded) =
        inspect_profile(input, policy, true, &evidence.attributed_root_inserts)?;
    let audit = audit_from_report(input, &report)?;
    Ok((report, excluded, audit))
}
fn audit_from_report(input: &[u8], report: &ExactDxfProfileReport) -> A<DxfSourceAuditV1> {
    let text = std::str::from_utf8(input).map_err(|_| ExactDxfProfileError::Encoding)?;
    let lines: Vec<_> = text.lines().collect();
    let pairs = exact_text_pairs(text).map_err(ExactDxfProfileError::from)?;
    let ss = sections(&pairs)?;
    let roots = records(ss["ENTITIES"])?;
    let blocks = records(ss.get("BLOCKS").copied().unwrap_or_default())?;
    let mut by_line = BTreeMap::new();
    let mut known_handles = BTreeMap::new();
    let mut block: Option<String> = None;
    for (rows, in_blocks) in [(&roots, false), (&blocks, true)] {
        for (r, raw) in rows.iter().copied() {
            let f = exact_fields(raw, r.line)?;
            if in_blocks && r.value == "BLOCK" {
                block = Some(name(&f, 2, r.line, None)?);
            }
            if let Some(h) = one(&f, 5, r.line)? {
                let h = canonical_handle(h, r.line)?;
                if known_handles.insert(h, r.line).is_some() {
                    return Err(bad(r.line, "duplicate authored handle"));
                }
            }
            if by_line.insert(r.line, ((r, raw), block.clone())).is_some() {
                return Err(bad(r.line, "duplicate physical record"));
            }
            if in_blocks && r.value == "ENDBLK" {
                block = None;
            }
        }
    }
    let mut attributed_root_inserts = Vec::new();
    let mut other_model_seqend_count = 0usize;
    let mut i = 0;
    while let Some((r, raw)) = roots.get(i).copied() {
        let f = exact_fields(raw, r.line)?;
        if !model_scope(&f, r.line)? {
            i += 1;
            continue;
        }
        if r.value == "INSERT" {
            let flag =
                integer(&f, 66, Some(0)).map_err(|_| bad(r.line, "invalid attribute flag"))?;
            if flag == 1 {
                let (insert, next) = sequence(&roots, i, &lines)?;
                attributed_root_inserts.push(insert);
                if attributed_root_inserts.len() > MAX_EVIDENCE_ROWS {
                    return Err(DxfSourceAuditError::Limit);
                }
                i = next;
                continue;
            }
            if flag != 0 {
                return Err(bad(r.line, "invalid attribute flag"));
            }
        }
        if r.value == "ATTRIB" {
            return Err(bad(r.line, "orphan root ATTRIB"));
        }
        if r.value == "SEQEND" {
            other_model_seqend_count += 1;
        }
        i += 1;
    }
    let mut reachable_model_annotations = Vec::new();
    let mut expanded_annotation_bytes = 0usize;
    for row in &report.source_records {
        if !matches!(row.kind.as_str(), "TEXT" | "MTEXT" | "DIMENSION" | "LEADER") {
            continue;
        }
        let ((r, raw), block) = by_line
            .get(&row.line)
            .ok_or_else(|| bad(row.line, "unmatched exact report line"))?;
        let f = exact_fields(raw, r.line)?;
        if !model_scope(&f, r.line)? {
            continue;
        }
        let charge = raw
            .iter()
            .try_fold(0usize, |n, p| {
                n.checked_add(lines.get(p.line)?.len().checked_add(32)?)
            })
            .ok_or(DxfSourceAuditError::Limit)?;
        expanded_annotation_bytes = expanded_annotation_bytes
            .checked_add(charge)
            .ok_or(DxfSourceAuditError::Limit)?;
        if expanded_annotation_bytes > MAX_EXPANDED_ANNOTATION_BYTES {
            return Err(DxfSourceAuditError::Limit);
        }
        if row.kind == "DIMENSION" {
            for k in [1, 42, 70] {
                one(&f, k, r.line)?;
            }
        }
        let source = key(&f, r.line)?;
        if row
            .handle
            .as_ref()
            .map(|h| canonical_handle(h, r.line))
            .transpose()?
            != Some(source.handle.clone())
        {
            return Err(bad(r.line, "annotation handle differs from exact report"));
        }
        let mut path = Vec::new();
        for (i, ord) in row.occurrence_path.iter().enumerate() {
            let parent = ord
                .checked_sub(1)
                .and_then(|x| report.source_records.get(x))
                .ok_or_else(|| bad(r.line, "invalid exact occurrence ordinal"))?;
            if parent.ordinal != *ord
                || parent.kind != "INSERT"
                || parent.occurrence_path != row.occurrence_path[..i]
            {
                return Err(bad(r.line, "invalid INSERT occurrence path"));
            }
            path.push(RawSourceKey {
                line: parent.line,
                handle: canonical_handle(
                    parent
                        .handle
                        .as_deref()
                        .ok_or_else(|| bad(parent.line, "missing INSERT handle"))?,
                    parent.line,
                )?,
            });
        }
        let mut tokens = vec![
            (0, "SECTION".into()),
            (
                2,
                if block.is_some() {
                    "BLOCKS"
                } else {
                    "ENTITIES"
                }
                .into(),
            ),
        ];
        if let Some(b) = block {
            tokens.extend([(0, "BLOCK".into()), (2, b.clone())]);
        }
        tokens.push((0, r.value.into()));
        tokens.extend(normalized_annotation_fields(raw, &lines)?);
        if block.is_some() {
            tokens.push((0, "ENDBLK".into()));
        }
        tokens.push((0, "ENDSEC".into()));
        let mut parsed = drawing_annotations(&tokens)?;
        if parsed.len() != 1 {
            return Err(bad(r.line, "typed annotation count differs"));
        }
        let mut annotation = parsed
            .pop()
            .ok_or_else(|| bad(r.line, "missing annotation"))?;
        annotation.fields = raw_fields(raw, &lines)?;
        reachable_model_annotations.push(ReachableAnnotation {
            source,
            occurrence_path: path,
            exact_ordinal: row.ordinal,
            effective_layer: row.layer.clone(),
            annotation,
        });
        if reachable_model_annotations.len() > MAX_EVIDENCE_ROWS {
            return Err(DxfSourceAuditError::Limit);
        }
    }
    Ok(DxfSourceAuditV1 {
        schema: "tomo.dxf.source-audit/1",
        source_bytes: input.len(),
        source_insunits: report.source_insunits,
        resolved_units: report.resolved_units,
        metres_per_source_unit: report.metres_per_source_unit,
        exact_profile_complete: report.complete,
        exact_omitted: report
            .source_records
            .iter()
            .filter(|r| r.disposition == "omitted")
            .count(),
        attributed_root_inserts,
        other_model_seqend_count,
        reachable_model_annotations,
        coverage:
            "root_model_attributed_inserts_and_annotations_reached_by_exact_v1_traversal_only",
    })
}
