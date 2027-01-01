//! Read-only, explicitly requested preparation of a partial exact DXF candidate.
//! No access to the active document, storage, file paths or display conversion.
use crate::{
    exact_curves::ExactDxfUnitPolicy,
    exact_dxf_profile::{
        inspect_exact_dxf_for_review, inspect_exact_dxf_for_review_local, LocalDxfText,
        source_audit::{
            inspect_reviewed_attributed_with_source_evidence, inspect_reviewed_attributed_with_source_evidence_local,
            inspect_reviewed_with_source_evidence_local,
            inspect_reviewed_with_source_evidence, DxfSourceAuditError, DxfSourceAuditV1,
        },
        ExactDxfExcludedBlock, ExactDxfProfileCurve, ExactDxfProfileError, ExactDxfProfileReport,
        SourceDisposition,
    },
    CadUnits,
};
use serde::Serialize;
use tomo_nurbs::brep::v2::{
    command::{EntityIdV2, KernelEntityV2},
    session::{KernelSessionErrorV2, KernelSessionV2},
    Curve3D, ParameterRange,
};

pub const REVIEWED_DXF_SCHEMA: &str = "tomo.dxf-reviewed-import/1";
/// Existing Web review carrier budget; large source files use the native
/// local-file entry points rather than widening the browser reply.
pub const MAX_REVIEWED_DXF_BYTES: usize = 8 * 1024 * 1024;
const MAX_REVIEWED_DXF_EVIDENCE_BYTES: usize = 2 * 1024 * 1024;
/// Independent native checkpoint capacity, not a DXF source or IPC limit.
pub const MAX_REVIEWED_DXF_CHECKPOINT_BYTES: usize = 128 * 1024 * 1024;

#[derive(Debug, thiserror::Error)]
pub enum ReviewedDxfError {
    #[error("reviewed DXF input must be between 1 byte and 8 MiB")]
    InputBudget,
    #[error("DXF checkpoint exceeds output budget")]
    CheckpointBudget,
    #[error("no admitted exact curves")]
    Empty,
    #[error("reviewed DXF cold checkpoint mismatch")]
    ColdMismatch,
    #[error(transparent)]
    Profile(#[from] ExactDxfProfileError),
    #[error(transparent)]
    Evidence(#[from] DxfSourceAuditError),
    #[error("{0}")]
    InvalidBinding(&'static str),
    #[error(transparent)]
    Native(#[from] KernelSessionErrorV2),
}

#[derive(Debug, Serialize)]
pub struct ReviewedDxfEntity {
    pub entity: EntityIdV2,
    pub source_record: usize,
    pub segment: usize,
}

#[derive(Debug, Serialize)]
pub struct ReviewedDxfOmission {
    pub source_record: usize,
    pub segment: usize,
    pub reason: &'static str,
    pub domain: ParameterRange,
    pub boundary: Option<(usize, usize)>,
}

/// Keep the geometry checkpoint and source dispositions together. This is
/// not a full drawing, a live document approval, or evidence of a file path.
#[derive(Debug, Serialize)]
pub struct ReviewedDxfCandidate {
    pub schema: &'static str,
    pub geometry_only: bool,
    pub complete_drawing: bool,
    pub revision: u64,
    pub source_bytes: usize,
    pub source_insunits: Option<i32>,
    pub resolved_units: CadUnits,
    pub metres_per_source_unit: f64,
    pub exact_profile_complete: bool,
    pub source_scope: &'static str,
    pub source_records: Vec<SourceDisposition>,
    pub excluded_blocks: Vec<ExactDxfExcludedBlock>,
    pub session_omissions: Vec<ReviewedDxfOmission>,
    pub entity_ids: Vec<ReviewedDxfEntity>,
    pub unreferenced_blocks: Vec<String>,
    pub checkpoint: String,
}

#[derive(Debug, Serialize)]
pub struct ReviewedDxfOccurrence {
    pub ordinal: usize,
    pub physical_line: usize,
    pub handle: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub array_cell: Option<crate::model::CadInsertCell>,
}

#[derive(Debug, Serialize)]
pub struct ReviewedDxfSourceBinding {
    pub entity: EntityIdV2,
    pub source_record: usize,
    pub segment: usize,
    pub physical_line: usize,
    pub handle: Option<String>,
    pub effective_layer: String,
    pub source_kind: String,
    pub occurrence_path: Vec<ReviewedDxfOccurrence>,
}

/// An explicit source-evidence result. Intentionally not serializable as a
/// product candidate: this retains private authored text for local audit.
pub struct ReviewedDxfSourceEvidence<'a> {
    pub candidate: ReviewedDxfCandidate,
    pub source_utf8: &'a str,
    pub original_source_bytes: &'a [u8],
    pub source_encoding: &'static str,
    pub source_transcoded: bool,
    pub source_audit: DxfSourceAuditV1,
    pub source_bindings: Vec<ReviewedDxfSourceBinding>,
    pub exact_traversal_complete: bool,
}

/// Layer metadata for the same admitted/omitted source evidence. Unlike the
/// strict scene importer this never decodes an unsupported INSERT a second
/// time; its omission stays accounted for by the candidate.
pub fn reviewed_dxf_layer_inventory(evidence:&ReviewedDxfSourceEvidence<'_>)
    ->Result<Vec<crate::CadLayer>,crate::CadError>{
    let names=evidence.candidate.source_records.iter().map(|r|r.layer.as_str())
        .chain(evidence.source_bindings.iter().map(|b|b.effective_layer.as_str()));
    crate::dxf_import::reviewed_layer_inventory(evidence.source_utf8,names)
}

fn native_omission(c: &ExactDxfProfileCurve) -> Option<&'static str> {
    let bounds = match &c.curve {
        Curve3D::Ellipse { .. } => {
            return Some("exact ellipse session representation unavailable; source domain retained")
        }
        Curve3D::Line { .. } => (0., 1.),
        Curve3D::Circle { .. } => (0., std::f64::consts::TAU),
        Curve3D::Arc { angles, .. } => (angles.min, angles.max),
        Curve3D::NurbsCurve { curve } => curve.domain(),
    };
    (bounds != (c.domain.min, c.domain.max))
        .then_some("separately trimmed source domain cannot be stored as a standalone exact curve")
}

pub fn prepare_reviewed_dxf(
    source: &[u8],
    units: ExactDxfUnitPolicy,
) -> Result<ReviewedDxfCandidate, ReviewedDxfError> {
    if source.is_empty() || source.len() > MAX_REVIEWED_DXF_BYTES {
        return Err(ReviewedDxfError::InputBudget);
    }
    prepare_reviewed_geometry(source, units, MAX_REVIEWED_DXF_BYTES)
}

/// Large native file review with the same exact candidate and source ledger
/// as Web. The DXF profile owns source limits; the checkpoint is independent.
pub fn prepare_reviewed_dxf_local_file(
    source: &[u8],
    units: ExactDxfUnitPolicy,
) -> Result<ReviewedDxfCandidate, ReviewedDxfError> {
    prepare_reviewed_geometry(source, units, MAX_REVIEWED_DXF_CHECKPOINT_BYTES)
}

fn prepare_reviewed_geometry(
    source: &[u8],
    units: ExactDxfUnitPolicy,
    max_checkpoint_bytes: usize,
) -> Result<ReviewedDxfCandidate, ReviewedDxfError> {
    let (report, excluded_blocks) = inspect_exact_dxf_for_review(source, units)?;
    let (candidate, _) =
        compile_candidate(source.len(), report, excluded_blocks, false, max_checkpoint_bytes)?;
    Ok(candidate)
}

/// Small reviewed-source carrier used by existing Web/desktop sessions.
pub fn prepare_reviewed_dxf_with_source_evidence(
    source: &[u8],
    units: ExactDxfUnitPolicy,
) -> Result<ReviewedDxfSourceEvidence<'_>, ReviewedDxfError> {
    if source.len() > MAX_REVIEWED_DXF_EVIDENCE_BYTES {
        return Err(DxfSourceAuditError::Limit.into());
    }
    compile_reviewed_evidence(
        source,
        inspect_reviewed_with_source_evidence(source, units)?,
        MAX_REVIEWED_DXF_BYTES,
    )
}

/// Opt-in local file review with exact authored source evidence. No browser
/// transport is expanded; one profile traversal feeds the same compiler.
pub fn prepare_reviewed_dxf_with_source_evidence_local_file(
    source: &[u8],
    units: ExactDxfUnitPolicy,
) -> Result<ReviewedDxfSourceEvidence<'_>, ReviewedDxfError> {
    compile_reviewed_evidence(
        source,
        inspect_reviewed_with_source_evidence(source, units)?,
        MAX_REVIEWED_DXF_CHECKPOINT_BYTES,
    )
}

/// Independently reviewed attributed-block candidate. Never a committed project.
pub fn prepare_dxf_attributed_review(
    source: &[u8],
    units: ExactDxfUnitPolicy,
) -> Result<ReviewedDxfSourceEvidence<'_>, ReviewedDxfError> {
    compile_reviewed_evidence(
        source,
        inspect_reviewed_attributed_with_source_evidence(source, units)?,
        MAX_REVIEWED_DXF_CHECKPOINT_BYTES,
    )
}
pub fn prepare_reviewed_dxf_local_decoded(
    source:&LocalDxfText<'_>,units:ExactDxfUnitPolicy,
)->Result<ReviewedDxfCandidate,ReviewedDxfError>{
    let (report,excluded)=inspect_exact_dxf_for_review_local(source,units)?;
    compile_candidate(source.original_bytes().len(),report,excluded,false,MAX_REVIEWED_DXF_CHECKPOINT_BYTES)
        .map(|(candidate,_)|candidate)
}
pub fn prepare_reviewed_dxf_with_source_evidence_local_decoded<'a>(
    source:&'a LocalDxfText<'_>,units:ExactDxfUnitPolicy,
)->Result<ReviewedDxfSourceEvidence<'a>,ReviewedDxfError>{
    compile_decoded_evidence(source,inspect_reviewed_with_source_evidence_local(source,units)?)
}
pub fn prepare_dxf_attributed_review_local_decoded<'a>(
    source:&'a LocalDxfText<'_>,units:ExactDxfUnitPolicy,
)->Result<ReviewedDxfSourceEvidence<'a>,ReviewedDxfError>{
    compile_decoded_evidence(source,inspect_reviewed_attributed_with_source_evidence_local(source,units)?)
}
fn compile_decoded_evidence<'a>(
    source:&'a LocalDxfText<'_>,(report,excluded,source_audit):(ExactDxfProfileReport,Vec<ExactDxfExcludedBlock>,DxfSourceAuditV1)
)->Result<ReviewedDxfSourceEvidence<'a>,ReviewedDxfError>{
    let exact_traversal_complete=report.complete;
    let (candidate,source_bindings)=compile_candidate(source.original_bytes().len(),report,excluded,true,MAX_REVIEWED_DXF_CHECKPOINT_BYTES)?;
    Ok(ReviewedDxfSourceEvidence{candidate,source_utf8:source.text(),original_source_bytes:source.original_bytes(),
        source_encoding:source.source_encoding(),source_transcoded:source.is_transcoded(),source_audit,source_bindings,exact_traversal_complete})
}
fn compile_reviewed_evidence(
    source: &[u8],
    (report, excluded_blocks, source_audit): (
        ExactDxfProfileReport,
        Vec<ExactDxfExcludedBlock>,
        DxfSourceAuditV1,
    ),
    max_checkpoint_bytes: usize,
) -> Result<ReviewedDxfSourceEvidence<'_>, ReviewedDxfError> {
    let source_utf8 = std::str::from_utf8(source)
        .map_err(|_| ReviewedDxfError::InvalidBinding("source bytes lost certified UTF-8"))?;
    let exact_traversal_complete = report.complete;
    let (candidate, source_bindings) =
        compile_candidate(source.len(), report, excluded_blocks, true, max_checkpoint_bytes)?;
    Ok(ReviewedDxfSourceEvidence {
        candidate,
        source_utf8,
        original_source_bytes:source,
        source_encoding:"UTF-8",
        source_transcoded:false,
        source_audit,
        source_bindings,
        exact_traversal_complete,
    })
}

fn compile_candidate(
    source_bytes: usize,
    report: ExactDxfProfileReport,
    excluded_blocks: Vec<ExactDxfExcludedBlock>,
    bind_source: bool,
    max_checkpoint_bytes: usize,
) -> Result<(ReviewedDxfCandidate, Vec<ReviewedDxfSourceBinding>), ReviewedDxfError> {
    let mut entities = Vec::new();
    let mut entity_ids = Vec::new();
    let mut session_omissions = Vec::new();
    for c in &report.curves {
        if let Some(reason) = native_omission(c) {
            session_omissions.push(ReviewedDxfOmission {
                source_record: c.source_record,
                segment: c.segment,
                reason,
                domain: c.domain,
                boundary: c.boundary,
            });
            continue;
        }
        let id = EntityIdV2(format!("dxf-{}-{}", c.source_record, c.segment));
        entity_ids.push(ReviewedDxfEntity {
            entity: id.clone(),
            source_record: c.source_record,
            segment: c.segment,
        });
        entities.push(KernelEntityV2::Curve {
            id,
            curve: c.curve.clone(),
        });
    }
    if entities.is_empty() {
        return Err(ReviewedDxfError::Empty);
    }

    let mut session = KernelSessionV2::new("native-dxf")?;
    session.import_entities_atomic_at(0, entities)?;
    let checkpoint = session.export_checkpoint_json()?;
    if checkpoint.len() > max_checkpoint_bytes {
        return Err(ReviewedDxfError::CheckpointBudget);
    }
    let cold = KernelSessionV2::import_checkpoint_json("native-dxf-cold", &checkpoint)?;
    if cold.revision() != session.revision()
        || cold.entities().ne(session.entities())
        || cold.export_checkpoint_json()? != checkpoint
    {
        return Err(ReviewedDxfError::ColdMismatch);
    }
    let bindings = if bind_source {
        source_bindings(&report, &cold, &entity_ids)?
    } else {
        Vec::new()
    };
    let candidate = ReviewedDxfCandidate {
        schema: REVIEWED_DXF_SCHEMA,
        geometry_only: true,
        complete_drawing: false,
        revision: session.revision(),
        source_bytes,
        source_insunits: report.source_insunits,
        resolved_units: report.resolved_units,
        metres_per_source_unit: report.metres_per_source_unit,
        exact_profile_complete: report.complete && session_omissions.is_empty(),
        source_scope: "Source records cover ENTITIES and certified reachable block expansion; accepted_segments are geometry-profile counts before session omissions. Unexpanded block rows are inventoried separately. The checkpoint has metre geometry only, not drawing tables, annotation, HATCH fill, layout placement, block identity, or raw attributes.",
        source_records: report.source_records,
        excluded_blocks,
        session_omissions,
        entity_ids,
        unreferenced_blocks: report.unreferenced_blocks,
        checkpoint,
    };
    Ok((candidate, bindings))
}

fn source_bindings(
    report: &ExactDxfProfileReport,
    cold: &KernelSessionV2,
    ids: &[ReviewedDxfEntity],
) -> Result<Vec<ReviewedDxfSourceBinding>, ReviewedDxfError> {
    use ReviewedDxfError::InvalidBinding;
    let by_ordinal = |ordinal: usize| {
        ordinal
            .checked_sub(1)
            .and_then(|i| report.source_records.get(i))
            .filter(|row| row.ordinal == ordinal)
    };
    // Admission and its source binding share the same admitted-ID sequence.
    let admitted = report
        .curves
        .iter()
        .filter(|curve| native_omission(curve).is_none());
    let mut ids_iter = ids.iter();
    let bindings = admitted
        .map(|curve| {
            let id = ids_iter
                .next()
                .filter(|id| id.source_record == curve.source_record && id.segment == curve.segment)
                .ok_or(InvalidBinding("source binding inventory inconsistent"))?;
            let source =
                by_ordinal(curve.source_record).ok_or(InvalidBinding("invalid source ordinal"))?;
            let occurrence_path = source
                .occurrence_path
                .iter()
                .map(|ord| {
                    let row = by_ordinal(*ord)
                        .filter(|row| row.kind == "INSERT")
                        .ok_or(InvalidBinding("invalid occurrence parent"))?;
                    Ok(ReviewedDxfOccurrence {
                        ordinal: row.ordinal,
                        physical_line: row.line,
                        handle: row.handle.clone(),
                        array_cell: source.array_cells.iter().find(|cell|cell.insert_ordinal==*ord).map(|cell|cell.cell),
                    })
                })
                .collect::<Result<Vec<_>, ReviewedDxfError>>()?;
            let Some(KernelEntityV2::Curve { curve: actual, .. }) = cold.entity(&id.entity) else {
                return Err(InvalidBinding("source fragment has no native curve"));
            };
            if actual != &curve.curve {
                return Err(InvalidBinding("source fragment differs from native curve"));
            }
            Ok(ReviewedDxfSourceBinding {
                entity: id.entity.clone(),
                source_record: source.ordinal,
                segment: curve.segment,
                physical_line: source.line,
                handle: source.handle.clone(),
                effective_layer: source.layer.clone(),
                source_kind: source.kind.clone(),
                occurrence_path,
            })
        })
        .collect::<Result<Vec<_>, _>>()?;
    if ids_iter.next().is_some() || bindings.len() != cold.entities().count() {
        return Err(InvalidBinding("source binding inventory inconsistent"));
    }
    Ok(bindings)
}
