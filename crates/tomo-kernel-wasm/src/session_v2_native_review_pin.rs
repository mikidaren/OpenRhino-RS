//! Opaque, read-only native identity for an exact live document revision.
//! This does not create a preview lease, snapshot or edit permission.
use super::KernelDocumentRegistryV2;
use std::sync::Arc;

#[derive(Clone)]
pub struct NativeDocumentRevisionV2 {
    document_id: String,
    incarnation: Arc<()>,
    revision: u64,
}

impl NativeDocumentRevisionV2 {
    pub fn document_id(&self) -> &str {
        &self.document_id
    }

    pub fn same_incarnation(&self, other: &Self) -> bool {
        self.document_id == other.document_id && Arc::ptr_eq(&self.incarnation, &other.incarnation)
    }
}

impl KernelDocumentRegistryV2 {
    pub fn pin_native_document_revision(
        &self,
        document_id: &str,
        expected_revision: u64,
    ) -> Option<NativeDocumentRevisionV2> {
        let session = self.open.get(document_id)?;
        if session.session().revision() != expected_revision {
            return None;
        }
        Some(NativeDocumentRevisionV2 {
            document_id: document_id.into(),
            incarnation: Arc::clone(&session.native_incarnation),
            revision: expected_revision,
        })
    }

    /// Read-only membership test on the pinned live registry without
    /// tessellating selection. An embedded definition ID is only provenance;
    /// this does not authorize changing all instances of that geometry.
    pub fn native_document_has_selection_ids(
        &self,
        pin: &NativeDocumentRevisionV2,
        ids: &[String],
    ) -> bool {
        use tomo_nurbs::brep::v2::{command::EntityIdV2, session_document::DocumentGeometryV2};
        if !self.is_native_document_revision_current(pin) {
            return false;
        }
        let Some(doc) = self.open.get(&pin.document_id) else {
            return false;
        };
        let session = doc.session();
        ids.iter().all(|id| {
            session.entity(&EntityIdV2(id.clone())).is_some()
                || session.document_graph().is_some_and(|graph| {
                    graph.objects.iter().any(|o| {
                        &o.id.0 == id
                            || match &o.geometry {
                                DocumentGeometryV2::SessionEntity { id: entity } => &entity.0 == id,
                                DocumentGeometryV2::DefinitionEntity { entity } => {
                                    &entity.id().0 == id
                                }
                            }
                    }) || graph.instances.iter().any(|i| &i.id.0 == id)
                        || graph.groups.iter().any(|g| &g.id.0 == id)
                })
        })
    }
    pub fn is_native_document_revision_current(&self, pin: &NativeDocumentRevisionV2) -> bool {
        self.open.get(&pin.document_id).is_some_and(|session| {
            Arc::ptr_eq(&session.native_incarnation, &pin.incarnation)
                && session.session().revision() == pin.revision
        })
    }
}

#[path = "session_v2_native_agent_append.rs"]
mod agent_append;
pub use agent_append::{
    NativeAgentAppendSourceV2, NativeAgentAppendV2, NativeAppendRootSelectionV2,
};

#[path = "session_v2_native_agent_selected.rs"]
mod agent_selected;
pub use agent_selected::NativeSelectedEditV2;

#[path = "session_v2_native_progress_viewport.rs"]
mod progress_viewport;
pub use progress_viewport::{read_native_agent_progress_viewport, NATIVE_PROGRESS_CHECKPOINT_CAP};
