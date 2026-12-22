//! In-process review of trusted native-selected source bytes, not a file
//! picker, renderer command, model import, or authority to edit a model.
//! The native owner must call the focus, selection, and CPlane hooks at its
//! actual accepted viewport events and confirm the reviewed summary itself.
use super::NativeKernelSessionV2;
use serde::Serialize;
use std::{
    sync::{Arc, Weak},
    time::{Duration, Instant},
};
use tomo_cad::{
    exact_curves::ExactDxfUnitPolicy,
    exact_dxf_candidate::{
        prepare_reviewed_dxf_with_source_evidence, ReviewedDxfCandidate, ReviewedDxfSourceBinding,
    },
    exact_dxf_profile::source_audit::DxfSourceAuditV1,
    ifc4::{prepare_ifc_file_source, IfcNativeSource, IfcSourceSchema, MAX_IFC4_SPF_BYTES},
};
use tomo_kernel_wasm::session_v2::{
    native_review_pin::NativeDocumentRevisionV2, KernelDocumentRegistryV2,
};

// The stricter host-side DXF source-evidence profile is capped independently
// of the geometry-only preparation route.
pub const MAX_NATIVE_DXF_REVIEW_BYTES: usize = 2 * 1024 * 1024;
const NATIVE_REVIEW_LIFETIME: Duration = Duration::from_secs(120);

type Result<T> = std::result::Result<T, NativeCadReviewError>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NativeCadReviewError {
    HostUnavailable,
    ContextUnavailable,
    InputBudget,
    SourceRejected,
    Busy,
    UnknownStamp,
    Stale,
}

/// Trusted bytes from a native source selection mechanism. Never derive this
/// from an unauthenticated renderer path, or add it as an IPC input.
pub enum NativeCadReviewInput {
    Dxf(Vec<u8>),
    Ifc(Vec<u8>),
}

/// Deliberately not serialized or constructible by an IPC payload.
#[must_use]
pub struct NativeCadReviewStamp(Arc<()>);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum NativeCadReviewFormat {
    Dxf,
    Ifc4,
    Ifc2x3,
}

/// The only serializable review result is fixed-size aggregate information.
/// Counts do not imply complete drawing import or authorize an edit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NativeCadReviewSummary {
    pub format: NativeCadReviewFormat,
    pub exact_entities: usize,
    pub source_omissions: usize,
    pub excluded_block_records: usize,
    pub session_omissions: usize,
}

/// Owned source, exact geometry and lineage kept together in Rust only.
pub struct NativeCadReviewDxf {
    source_utf8: String,
    geometry: ReviewedDxfCandidate,
    source_audit: DxfSourceAuditV1,
    source_bindings: Vec<ReviewedDxfSourceBinding>,
    exact_traversal_complete: bool,
}

impl NativeCadReviewDxf {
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

/// A successful native confirmation returns the read-only evidence, never a
/// commit lease. It has no renderer deserialization or serialization route.
#[must_use]
pub enum NativeCadReviewCandidate {
    Dxf(Box<NativeCadReviewDxf>),
    Ifc(Box<IfcNativeSource<'static>>),
}

impl NativeCadReviewCandidate {
    fn summary(&self) -> NativeCadReviewSummary {
        match self {
            Self::Dxf(dxf) => NativeCadReviewSummary {
                format: NativeCadReviewFormat::Dxf,
                exact_entities: dxf.geometry.entity_ids.len(),
                source_omissions: dxf
                    .geometry
                    .source_records
                    .iter()
                    .filter(|row| row.reason.is_some())
                    .count(),
                excluded_block_records: dxf
                    .geometry
                    .excluded_blocks
                    .iter()
                    .map(|block| block.records.len())
                    .sum(),
                session_omissions: dxf.geometry.session_omissions.len(),
            },
            Self::Ifc(ifc) => NativeCadReviewSummary {
                format: match ifc.source_format() {
                    IfcSourceSchema::Ifc4 => NativeCadReviewFormat::Ifc4,
                    IfcSourceSchema::Ifc2x3 => NativeCadReviewFormat::Ifc2x3,
                },
                exact_entities: ifc.source_products().len(),
                source_omissions: 0,
                excluded_block_records: 0,
                session_omissions: 0,
            },
        }
    }
}

impl NativeCadReviewInput {
    fn validate_budget(&self) -> Result<()> {
        let (n, max) = match self {
            Self::Dxf(bytes) => (bytes.len(), MAX_NATIVE_DXF_REVIEW_BYTES),
            Self::Ifc(bytes) => (bytes.len(), MAX_IFC4_SPF_BYTES),
        };
        if n == 0 || n > max {
            return Err(NativeCadReviewError::InputBudget);
        }
        Ok(())
    }

    fn prepare(self) -> Result<NativeCadReviewCandidate> {
        match self {
            Self::Dxf(bytes) => {
                let source_utf8 =
                    String::from_utf8(bytes).map_err(|_| NativeCadReviewError::SourceRejected)?;
                let evidence = prepare_reviewed_dxf_with_source_evidence(
                    source_utf8.as_bytes(),
                    ExactDxfUnitPolicy::RequireInsunits,
                )
                .map_err(|_| NativeCadReviewError::SourceRejected)?;
                let geometry = evidence.candidate;
                let source_audit = evidence.source_audit;
                let source_bindings = evidence.source_bindings;
                let exact_traversal_complete = evidence.exact_traversal_complete;
                Ok(NativeCadReviewCandidate::Dxf(Box::new(
                    NativeCadReviewDxf {
                        source_utf8,
                        geometry,
                        source_audit,
                        source_bindings,
                        exact_traversal_complete,
                    },
                )))
            }
            Self::Ifc(bytes) => {
                let source =
                    String::from_utf8(bytes).map_err(|_| NativeCadReviewError::SourceRejected)?;
                let ifc = prepare_ifc_file_source(source)
                    .map_err(|_| NativeCadReviewError::SourceRejected)?;
                Ok(NativeCadReviewCandidate::Ifc(Box::new(ifc)))
            }
        }
    }
}

struct ActiveScope {
    /// Pin taken on focus entry, used only for incarnation identity.
    document: NativeDocumentRevisionV2,
    activation: Arc<()>,
    selection_version: u64,
    plane_version: u64,
}

struct CapturedScope {
    /// Pin taken when the review starts, including its exact revision.
    document: NativeDocumentRevisionV2,
    activation: Arc<()>,
    selection_version: u64,
    plane_version: u64,
}

struct ParseTicket {
    permission: Arc<()>,
    scope: CapturedScope,
    expires: Instant,
}

struct PendingReview {
    stamp: Arc<()>,
    scope: CapturedScope,
    expires: Instant,
    candidate: NativeCadReviewCandidate,
}

#[derive(Default)]
pub(super) struct NativeCadReviewState {
    active: Option<ActiveScope>,
    // A dropped/failed parse releases its reservation via Arc, even on panic.
    // A scope change does not permit a second simultaneous expensive parse.
    parsing: Weak<()>,
    pending: Option<PendingReview>,
}

impl NativeCadReviewState {
    fn valid(
        &self,
        registry: &KernelDocumentRegistryV2,
        scope: &CapturedScope,
        expires: Instant,
        now: Instant,
    ) -> bool {
        now < expires
            && self.active.as_ref().is_some_and(|active| {
                Arc::ptr_eq(&active.activation, &scope.activation)
                    && active.selection_version == scope.selection_version
                    && active.plane_version == scope.plane_version
                    && active.document.same_incarnation(&scope.document)
            })
            && registry.is_native_document_revision_current(&scope.document)
    }
}

impl NativeKernelSessionV2 {
    /// Focus tracking is supplied by the trusted native owner, not by review
    /// inputs. Refreshing the same focused incarnation does not reset versions.
    pub fn set_native_cad_review_document(
        &self,
        document_id: &str,
        expected_revision: u64,
    ) -> Result<()> {
        // When both locks are needed, always acquire registry before review.
        let registry = self
            .0
            .lock()
            .map_err(|_| NativeCadReviewError::HostUnavailable)?;
        let document = registry
            .pin_native_document_revision(document_id, expected_revision)
            .ok_or(NativeCadReviewError::ContextUnavailable)?;
        let mut review = self
            .1
            .lock()
            .map_err(|_| NativeCadReviewError::HostUnavailable)?;
        if review
            .active
            .as_ref()
            .is_some_and(|active| active.document.same_incarnation(&document))
        {
            return Ok(());
        }
        review.active = Some(ActiveScope {
            document,
            activation: Arc::new(()),
            selection_version: 0,
            plane_version: 0,
        });
        Ok(())
    }

    /// Call on loss of trusted native focus or application disposal.
    pub fn clear_native_cad_review_document(&self) -> Result<()> {
        let mut review = self
            .1
            .lock()
            .map_err(|_| NativeCadReviewError::HostUnavailable)?;
        review.active = None;
        review.pending = None;
        Ok(())
    }

    /// Call only after a native selection change has actually been accepted.
    pub fn note_native_cad_review_selection_change(&self, document_id: &str) -> Result<()> {
        self.advance_review_view_version(document_id, true)
    }

    /// Call only after the native working plane has actually changed.
    pub fn note_native_cad_review_plane_change(&self, document_id: &str) -> Result<()> {
        self.advance_review_view_version(document_id, false)
    }

    fn advance_review_view_version(&self, document_id: &str, selection: bool) -> Result<()> {
        let mut review = self
            .1
            .lock()
            .map_err(|_| NativeCadReviewError::HostUnavailable)?;
        let active = review
            .active
            .as_mut()
            .filter(|active| active.document.document_id() == document_id)
            .ok_or(NativeCadReviewError::ContextUnavailable)?;
        let version = if selection {
            &mut active.selection_version
        } else {
            &mut active.plane_version
        };
        if let Some(next) = version.checked_add(1) {
            *version = next;
            Ok(())
        } else {
            review.active = None;
            review.pending = None;
            Err(NativeCadReviewError::ContextUnavailable)
        }
    }

    /// Prepare an immutable native candidate with bounded work and no model
    /// mutation. Expensive parsing is outside both host locks, and the exact
    /// capture is validated again before the stamp or summary can leave.
    pub fn prepare_native_cad_review(
        &self,
        document_id: &str,
        expected_revision: u64,
        input: NativeCadReviewInput,
    ) -> Result<(NativeCadReviewStamp, NativeCadReviewSummary)> {
        input.validate_budget()?;
        let ticket = self.begin_review(document_id, expected_revision, Instant::now)?;
        let candidate = input.prepare()?;
        self.finish_review(ticket, candidate, Instant::now)
    }

    fn begin_review(
        &self,
        document_id: &str,
        expected_revision: u64,
        clock: impl FnOnce() -> Instant,
    ) -> Result<ParseTicket> {
        let registry = self
            .0
            .lock()
            .map_err(|_| NativeCadReviewError::HostUnavailable)?;
        let document = registry
            .pin_native_document_revision(document_id, expected_revision)
            .ok_or(NativeCadReviewError::ContextUnavailable)?;
        let mut review = self
            .1
            .lock()
            .map_err(|_| NativeCadReviewError::HostUnavailable)?;
        let active = review
            .active
            .as_ref()
            .filter(|active| active.document.same_incarnation(&document))
            .ok_or(NativeCadReviewError::ContextUnavailable)?;
        let scope = CapturedScope {
            document,
            activation: Arc::clone(&active.activation),
            selection_version: active.selection_version,
            plane_version: active.plane_version,
        };
        let now = clock();
        if review.parsing.upgrade().is_some()
            || review.pending.as_ref().is_some_and(|pending| {
                review.valid(&registry, &pending.scope, pending.expires, now)
            })
        {
            return Err(NativeCadReviewError::Busy);
        }
        review.pending = None;
        let expires = now
            .checked_add(NATIVE_REVIEW_LIFETIME)
            .ok_or(NativeCadReviewError::ContextUnavailable)?;
        let permission = Arc::new(());
        review.parsing = Arc::downgrade(&permission);
        Ok(ParseTicket {
            permission,
            scope,
            expires,
        })
    }

    fn finish_review(
        &self,
        ticket: ParseTicket,
        candidate: NativeCadReviewCandidate,
        clock: impl FnOnce() -> Instant,
    ) -> Result<(NativeCadReviewStamp, NativeCadReviewSummary)> {
        let summary = candidate.summary();
        let registry = self
            .0
            .lock()
            .map_err(|_| NativeCadReviewError::HostUnavailable)?;
        let mut review = self
            .1
            .lock()
            .map_err(|_| NativeCadReviewError::HostUnavailable)?;
        let now = clock();
        if !review
            .parsing
            .upgrade()
            .is_some_and(|permission| Arc::ptr_eq(&permission, &ticket.permission))
            || !review.valid(&registry, &ticket.scope, ticket.expires, now)
        {
            return Err(NativeCadReviewError::Stale);
        }
        let stamp = Arc::new(());
        review.pending = Some(PendingReview {
            stamp: Arc::clone(&stamp),
            scope: ticket.scope,
            expires: ticket.expires,
            candidate,
        });
        Ok((NativeCadReviewStamp(stamp), summary))
    }

    /// Trusted native confirmation only, after the owner has actually shown
    /// this particular summary and received approval. Consumes the stamp and
    /// returns read-only native evidence, not permission to change geometry.
    pub fn confirm_native_cad_review(
        &self,
        stamp: &NativeCadReviewStamp,
    ) -> Result<NativeCadReviewCandidate> {
        self.confirm_review_at(stamp, Instant::now)
    }

    fn confirm_review_at(
        &self,
        stamp: &NativeCadReviewStamp,
        clock: impl FnOnce() -> Instant,
    ) -> Result<NativeCadReviewCandidate> {
        let registry = self
            .0
            .lock()
            .map_err(|_| NativeCadReviewError::HostUnavailable)?;
        let mut review = self
            .1
            .lock()
            .map_err(|_| NativeCadReviewError::HostUnavailable)?;
        if !review
            .pending
            .as_ref()
            .is_some_and(|pending| Arc::ptr_eq(&pending.stamp, &stamp.0))
        {
            return Err(NativeCadReviewError::UnknownStamp);
        }
        let pending = review
            .pending
            .take()
            .ok_or(NativeCadReviewError::UnknownStamp)?;
        if !review.valid(&registry, &pending.scope, pending.expires, clock()) {
            return Err(NativeCadReviewError::Stale);
        }
        Ok(pending.candidate)
    }

    pub fn cancel_native_cad_review(&self, stamp: &NativeCadReviewStamp) -> Result<()> {
        let mut review = self
            .1
            .lock()
            .map_err(|_| NativeCadReviewError::HostUnavailable)?;
        if !review
            .pending
            .as_ref()
            .is_some_and(|pending| Arc::ptr_eq(&pending.stamp, &stamp.0))
        {
            return Err(NativeCadReviewError::UnknownStamp);
        }
        review.pending = None;
        Ok(())
    }
}

#[cfg(test)]
#[path = "kernel_session_v2_native_cad_review_tests.rs"]
mod tests;
