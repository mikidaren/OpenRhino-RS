//! Opaque, read-only native identity for an exact live document revision.
//! This does not create a preview lease, snapshot or edit permission.
use super::KernelDocumentRegistryV2;
use std::sync::Arc;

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

    pub fn is_native_document_revision_current(&self, pin: &NativeDocumentRevisionV2) -> bool {
        self.open.get(&pin.document_id).is_some_and(|session| {
            Arc::ptr_eq(&session.native_incarnation, &pin.incarnation)
                && session.session().revision() == pin.revision
        })
    }
}
