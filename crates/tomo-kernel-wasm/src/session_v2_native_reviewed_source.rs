//! Native-only, historical source evidence. The current editable geometry is
//! not the original exchange document, even if entity identifiers survive.
use super::{NativeProjectError, Result};
use crate::session_v2_checkpoint::{bounded_json, JournaledSessionV2};
use serde::{Deserialize, Serialize};
use serde_json::value::RawValue;
use tomo_cad::{
    exact_curves::ExactDxfUnitPolicy,
    exact_dxf_candidate::{
        prepare_reviewed_dxf_with_source_evidence, ReviewedDxfCandidate, ReviewedDxfSourceBinding,
    },
    exact_dxf_profile::source_audit::DxfSourceAuditV1,
    ifc4::{
        prepare_ifc_file_source, Ifc4ImportedQuantity, Ifc4Model, Ifc4OpeningBinding,
        IfcNativeSource, IfcSourceProduct, IfcSourceSchema, MAX_IFC4_SPF_BYTES,
    },
};

pub const MAX_NATIVE_DXF_REVIEW_BYTES: usize = 2 * 1024 * 1024;
const MAX_HISTORICAL_EVIDENCE_BYTES: usize = 16 * 1024 * 1024;
const SOURCE_SCHEMA: &str = "tomo3d.reviewed-cad-source/1";
pub(super) const IMPORT_REVISION: u64 = 1;

/// Kept entirely in trusted native Rust. No deserialization or IPC contract.
#[must_use]
pub enum NativeReviewedCadSource {
    Dxf(Box<NativeReviewedDxf>),
    Ifc(Box<IfcNativeSource<'static>>),
}

pub struct NativeReviewedDxf {
    source_utf8: String,
    geometry: ReviewedDxfCandidate,
    source_audit: DxfSourceAuditV1,
    source_bindings: Vec<ReviewedDxfSourceBinding>,
    exact_traversal_complete: bool,
}

impl NativeReviewedDxf {
    pub fn source_utf8(&self) -> &str {
        &self.source_utf8
    }
    pub fn geometry(&self) -> &ReviewedDxfCandidate {
        &self.geometry
    }
    pub fn source_audit(&self) -> &DxfSourceAuditV1 {
        &self.source_audit
    }
    pub fn source_bindings(&self) -> &[ReviewedDxfSourceBinding] {
        &self.source_bindings
    }
    pub fn exact_traversal_complete(&self) -> bool {
        self.exact_traversal_complete
    }
}

impl NativeReviewedCadSource {
    pub fn prepare_dxf(source_utf8: String) -> Result<Self> {
        if source_utf8.is_empty() || source_utf8.len() > MAX_NATIVE_DXF_REVIEW_BYTES {
            return Err(NativeProjectError::InvalidProject);
        }
        let reviewed = prepare_reviewed_dxf_with_source_evidence(
            source_utf8.as_bytes(),
            ExactDxfUnitPolicy::RequireInsunits,
        )
        .map_err(|_| NativeProjectError::InvalidProject)?;
        Ok(Self::Dxf(Box::new(NativeReviewedDxf {
            geometry: reviewed.candidate,
            source_audit: reviewed.source_audit,
            source_bindings: reviewed.source_bindings,
            exact_traversal_complete: reviewed.exact_traversal_complete,
            source_utf8,
        })))
    }

    pub fn prepare_ifc(source_utf8: String) -> Result<Self> {
        if source_utf8.is_empty() || source_utf8.len() > MAX_IFC4_SPF_BYTES {
            return Err(NativeProjectError::InvalidProject);
        }
        prepare_ifc_file_source(source_utf8)
            .map(|source| Self::Ifc(Box::new(source)))
            .map_err(|_| NativeProjectError::InvalidProject)
    }

    pub fn original_checkpoint(&self) -> &str {
        match self {
            Self::Dxf(source) => &source.geometry().checkpoint,
            Self::Ifc(source) => source.checkpoint(),
        }
    }

    fn format(&self) -> SourceFormat {
        match self {
            Self::Dxf(_) => SourceFormat::Dxf,
            Self::Ifc(source) => match source.source_format() {
                IfcSourceSchema::Ifc4 => SourceFormat::Ifc4,
                IfcSourceSchema::Ifc2x3 => SourceFormat::Ifc2x3,
            },
        }
    }

    fn evidence(&self) -> Result<String> {
        #[derive(Serialize)]
        #[serde(rename_all = "camelCase")]
        struct DxfEvidence<'a> {
            candidate: &'a ReviewedDxfCandidate,
            source_audit: &'a DxfSourceAuditV1,
            source_bindings: &'a [ReviewedDxfSourceBinding],
            exact_traversal_complete: bool,
        }
        #[derive(Serialize)]
        #[serde(rename_all = "camelCase")]
        struct IfcEvidence<'a> {
            original_checkpoint: &'a str,
            model: &'a Ifc4Model,
            openings: &'a [Ifc4OpeningBinding],
            quantities: &'a [Ifc4ImportedQuantity],
            products: &'a [IfcSourceProduct],
        }
        match self {
            Self::Dxf(source) => bounded_json(
                &DxfEvidence {
                    candidate: source.geometry(),
                    source_audit: source.source_audit(),
                    source_bindings: source.source_bindings(),
                    exact_traversal_complete: source.exact_traversal_complete(),
                },
                MAX_HISTORICAL_EVIDENCE_BYTES,
            ),
            Self::Ifc(source) => bounded_json(
                &IfcEvidence {
                    original_checkpoint: source.checkpoint(),
                    model: source.model(),
                    openings: source.openings(),
                    quantities: source.quantities(),
                    products: source.source_products(),
                },
                MAX_HISTORICAL_EVIDENCE_BYTES,
            ),
        }
        .ok_or(NativeProjectError::InvalidProject)
    }

    pub(super) fn stage(&self, document_id: &str) -> Result<JournaledSessionV2> {
        let checkpoint = self.original_checkpoint();
        let staged = JournaledSessionV2::restore(document_id, checkpoint)
            .map_err(|_| NativeProjectError::InvalidProject)?;
        if staged.session().revision() != IMPORT_REVISION
            || staged.session().history_depths() != (1, 0)
            || staged
                .checkpoint()
                .map_err(|_| NativeProjectError::InvalidProject)?
                != checkpoint
        {
            return Err(NativeProjectError::InvalidProject);
        }
        Ok(staged)
    }
}

#[derive(Clone, Copy, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "lowercase")]
enum SourceFormat {
    Dxf,
    Ifc4,
    Ifc2x3,
}

/// A frozen receipt from the /1 source parser. It is not editable source
/// geometry. Re-derive and compare it on cold validation, so altered records
/// cannot be accepted just because their source IDs happen to exist.
#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct ReviewedSourceFrame {
    schema: String,
    format: SourceFormat,
    source_utf8: String,
    historical_evidence: Box<RawValue>,
}

impl ReviewedSourceFrame {
    pub(super) fn capture(source: &NativeReviewedCadSource) -> Result<Self> {
        let source_utf8 = match source {
            NativeReviewedCadSource::Dxf(input) => input.source_utf8(),
            NativeReviewedCadSource::Ifc(input) => input.source_spf(),
        };
        Ok(Self {
            schema: SOURCE_SCHEMA.into(),
            format: source.format(),
            source_utf8: source_utf8.into(),
            historical_evidence: RawValue::from_string(source.evidence()?)
                .map_err(|_| NativeProjectError::InvalidProject)?,
        })
    }

    pub(super) fn restore(&self) -> Result<NativeReviewedCadSource> {
        if self.schema != SOURCE_SCHEMA
            || self.historical_evidence.get().len() > MAX_HISTORICAL_EVIDENCE_BYTES
            || self.source_utf8.is_empty()
            || self.source_utf8.len()
                > match self.format {
                    SourceFormat::Dxf => MAX_NATIVE_DXF_REVIEW_BYTES,
                    _ => MAX_IFC4_SPF_BYTES,
                }
        {
            return Err(NativeProjectError::InvalidProject);
        }
        let source = match self.format {
            SourceFormat::Dxf => NativeReviewedCadSource::prepare_dxf(self.source_utf8.clone())?,
            _ => NativeReviewedCadSource::prepare_ifc(self.source_utf8.clone())?,
        };
        if source.format() != self.format || source.evidence()? != self.historical_evidence.get() {
            return Err(NativeProjectError::InvalidProject);
        }
        Ok(source)
    }
}
