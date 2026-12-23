//! Read-only facts from the process-owned registry. This is not an edit token:
//! neither a frontend selection nor a renderer-supplied ID proves a live native pick.
use super::NativeKernelSessionV2;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct SelectionContextRequest {
    document_id: String,
    expected_revision: u64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SelectionContext {
    document_id: String,
    revision: u64,
    native_window_focus: &'static str,
    native_focus: &'static str,
    selection_generation: Option<u64>,
    plane_generation: Option<u64>,
    selection_status: &'static str,
}

pub(crate) enum MainWindowChange {
    Focused,
    Unfocused,
    ViewInvalidated,
}

pub(crate) struct MainWindowObservation(Arc<()>);

impl NativeKernelSessionV2 {
    /// Called by the main Tauri window event handler, never an invoke.
    /// Re-focusing the OS window proves neither which canvas nor which
    /// registry document is painted there. Geometry events invalidate the
    /// old pixel mapping even while the native window remains focused.
    pub(crate) fn observe_main_window(&self, change: MainWindowChange) {
        let Ok(mut review) = self.1.lock() else { return };
        review.focused_window = match change {
            MainWindowChange::Focused => Some(Arc::new(())),
            MainWindowChange::Unfocused => None,
            MainWindowChange::ViewInvalidated => {
                review.focused_window.as_ref().map(|_| Arc::new(()))
            }
        };
        review.active = None;
        review.pending = None;
    }

    /// Capture at IPC entry, before queued registry work. Never serialized.
    pub(crate) fn observe_focused_window(&self) -> Result<MainWindowObservation, &'static str> {
        self.1.lock().map_err(|_| "nativeContextUnavailable")?
            .focused_window.clone().map(MainWindowObservation)
            .ok_or("nativeWindowNotFocused")
    }

    pub(crate) fn selection_context(
        &self,
        request: SelectionContextRequest,
        window: MainWindowObservation,
    ) -> Result<SelectionContext, &'static str> {
        // Lock in review order. No archive, full read/tessellation or mutation.
        let registry = self.0.lock().map_err(|_| "nativeContextUnavailable")?;
        let pin = registry
            .pin_native_document_revision(&request.document_id, request.expected_revision)
            .ok_or("staleDocumentOrRevision")?;
        let review = self.1.lock().map_err(|_| "nativeContextUnavailable")?;
        if !review.focused_window.as_ref().is_some_and(|active| Arc::ptr_eq(active, &window.0)) {
            return Err("nativeWindowChanged");
        }
        let active = review.active.as_ref().filter(|scope| {
            scope.document.same_incarnation(&pin)
                && registry.is_native_document_revision_current(&scope.document)
        });
        Ok(SelectionContext {
            document_id: request.document_id,
            revision: request.expected_revision,
            native_window_focus: "verified",
            native_focus: if active.is_some() { "verified" } else { "unavailable" },
            selection_generation: active.map(|scope| scope.selection_version),
            plane_generation: active.map(|scope| scope.plane_version),
            // The existing owner tracks generations but has no native pick
            // producer. Even a current revision and focus yield no target IDs.
            selection_status: "unavailable",
        })
    }
}
