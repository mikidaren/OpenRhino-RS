//! Native owning-registry pin for a TOMOAI run. No checkpoint is exported to
//! the model, and a pin is not a native write lease.
use super::NativeKernelSessionV2;
use serde::{Deserialize, Serialize};
#[cfg(test)]
use serde_json::{json, Value};
use std::collections::BTreeSet;
use tomo_kernel_wasm::session_v2::native_review_pin::{
    NativeAgentAppendSourceV2, NativeAgentAppendV2, NativeAppendRootSelectionV2,
    NativeDocumentRevisionV2,
};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct AgentSource {
    pub(crate) document_id: String,
    pub(crate) revision: u64,
    pub(crate) selection_ids: Vec<String>,
    #[serde(default)]
    pub(crate) selection_version: Option<u64>,
    #[serde(default)]
    pub(crate) plane_version: Option<u64>,
}

/// The selection IDs are the trusted UI snapshot, not a native selection
/// tracking service. The registry proves the actual incarnation/revision and
/// validates selected loose entities against that exact document. An isolated
/// new draft never acquires authority over those entities.
#[derive(Clone)]
pub(crate) struct AgentDocumentScope {
    pub(crate) source: AgentSource,
    pub(crate) pin: NativeDocumentRevisionV2,
}

impl NativeKernelSessionV2 {
    pub(crate) fn capture_tomoai_scope(
        &self,
        source: AgentSource,
    ) -> Result<AgentDocumentScope, String> {
        if source.document_id.is_empty()
            || source.document_id.len() > 256
            || source.selection_ids.len() > 1024
            || source
                .selection_ids
                .iter()
                .any(|id| id.is_empty() || id.len() > 256)
            || source.selection_ids.iter().collect::<BTreeSet<_>>().len()
                != source.selection_ids.len()
        {
            return Err("invalid native document or selection scope".into());
        }
        let registry = self
            .0
            .lock()
            .map_err(|_| "native document unavailable".to_owned())?;
        let pin = registry
            .pin_native_document_revision(&source.document_id, source.revision)
            .ok_or_else(|| "native document changed or is unavailable".to_owned())?;
        if !registry.native_document_has_selection_ids(&pin, &source.selection_ids) {
            return Err("selection is not in the pinned native document".into());
        }
        Ok(AgentDocumentScope { source, pin })
    }

    pub(crate) fn tomoai_scope_is_current(&self, scope: &AgentDocumentScope) -> bool {
        self.0
            .lock()
            .is_ok_and(|registry| registry.is_native_document_revision_current(&scope.pin))
    }

    pub(crate) fn tomoai_loose_selection(&self, scope: &AgentDocumentScope) -> bool {
        scope.source.selection_ids.len() == 1
            && self.0.lock().is_ok_and(|registry| {
                registry.native_selection_is_loose_body(&scope.pin, &scope.source.selection_ids[0])
            })
    }
    pub(crate) fn preview_tomoai_selected(
        &self,
        scope: &AgentDocumentScope,
        owner: String,
        edit: tomo_kernel_wasm::session_v2::native_review_pin::NativeSelectedEditV2,
    ) -> Result<NativeAgentAppendV2, String> {
        if scope.source.selection_ids.len() != 1 {
            return Err("Select one native body".into());
        }
        self.0
            .lock()
            .map_err(|_| "native document unavailable".to_owned())?
            .preview_native_selected_edit(&scope.pin, owner, &scope.source.selection_ids[0], edit)
    }
    pub(crate) fn cold_tomoai_append_source(
        &self,
        scope: &AgentDocumentScope,
        source_archive: &str,
    ) -> Result<NativeAgentAppendSourceV2, String> {
        self.0
            .lock()
            .map_err(|_| "native document unavailable".to_owned())?
            .cold_native_agent_append_source(&scope.pin, source_archive)
    }
    pub(crate) fn preview_tomoai_append_cached(
        &self,
        scope: &AgentDocumentScope,
        owner: String,
        source: &NativeAgentAppendSourceV2,
        roots: Option<&NativeAppendRootSelectionV2>,
    ) -> Result<NativeAgentAppendV2, String> {
        self.0
            .lock()
            .map_err(|_| "native document unavailable".to_owned())?
            .preview_native_agent_append_cached(&scope.pin, owner, source, roots)
    }
    pub(crate) fn tomoai_append_viewport_preview(
        &self,
        draft: &NativeAgentAppendV2,
    ) -> Result<serde_json::Value, String> {
        self.0
            .lock()
            .map_err(|_| "native document unavailable".to_owned())?
            .read_native_agent_append(draft)
    }
    pub(crate) fn tomoai_append_commit_view_ready(
        &self,
        draft: &NativeAgentAppendV2,
    ) -> Result<(), String> {
        self.0
            .lock()
            .map_err(|_| "native document unavailable".to_owned())?
            .native_agent_append_commit_view_ready(draft)
    }
    pub(crate) fn commit_tomoai_append(
        &self,
        draft: &NativeAgentAppendV2,
    ) -> Result<tomo_nurbs::brep::v2::command::KernelReplyV2, String> {
        use tomo_nurbs::brep::v2::command::KernelOutputV2;
        let mut handles = self.2.lock().map_err(|_| "native document unavailable".to_owned())?;
        let mut registry = self.0.lock().map_err(|_| "native document unavailable".to_owned())?;
        let preview = draft.preview_reply();
        let observed = if let KernelOutputV2::Preview { lease, .. } = &preview.output {
            handles.get_mut(&lease.session).filter(|h| h.binding.is_open_in(&registry)).map(|handle| {
                let cursor = handle.lineage.external_cursor(&mut registry, &lease.session, preview.base_revision);
                (&mut handle.lineage, cursor)
            })
        } else { None };
        let reply = registry.confirm_native_agent_append(draft)?;
        if let Some((lineage, cursor)) = observed {
            lineage.forward_external(cursor, &reply);
        }
        Ok(reply)
    }
    pub(crate) fn cancel_tomoai_append(&self, draft: &NativeAgentAppendV2) -> Result<(), String> {
        self.0
            .lock()
            .map_err(|_| "native document unavailable".to_owned())?
            .cancel_native_agent_append(draft)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn dispatch(host: &NativeKernelSessionV2, req: Value) -> Value {
        let reply: Value = serde_json::from_str(&host.dispatch(&req.to_string()).unwrap()).unwrap();
        assert_eq!(reply["ok"], true, "{reply}");
        reply
    }
    #[test]
    fn captured_scope_binds_actual_document_revision_without_mutating_history() {
        let host = NativeKernelSessionV2::default();
        dispatch(
            &host,
            json!({"protocolVersion":2,"op":"open","documentId":"source-a"}),
        );
        dispatch(
            &host,
            json!({"protocolVersion":2,"op":"open","documentId":"source-b"}),
        );
        dispatch(
            &host,
            json!({"protocolVersion":2,"op":"execute","documentId":"source-a","expectedRevision":0,
            "command":{"type":"line","id":"source-line","start":{"x":0,"y":0,"z":0},"end":{"x":1,"y":0,"z":0}}}),
        );
        let checkpoint = || json!({"protocolVersion":2,"op":"checkpoint","documentId":"source-a","expectedRevision":1});
        let before = dispatch(&host, checkpoint());
        let source = AgentSource {
            document_id: "source-a".into(),
            revision: 1,
            selection_ids: vec!["source-line".into()],
            selection_version: None,
            plane_version: None,
        };
        let scope = host.capture_tomoai_scope(source.clone()).unwrap();
        assert!(host.tomoai_scope_is_current(&scope));
        assert_eq!(before, dispatch(&host, checkpoint()));
        let wrong = AgentSource {
            document_id: "source-b".into(),
            revision: 0,
            ..source.clone()
        };
        assert!(host.capture_tomoai_scope(wrong).is_err());
        let wrong = AgentSource {
            revision: 0,
            ..source.clone()
        };
        assert!(host.capture_tomoai_scope(wrong).is_err());
        dispatch(
            &host,
            json!({"protocolVersion":2,"op":"execute","documentId":"source-a","expectedRevision":1,"command":{"type":"undo"}}),
        );
        assert!(!host.tomoai_scope_is_current(&scope));
        dispatch(
            &host,
            json!({"protocolVersion":2,"op":"execute","documentId":"source-a","expectedRevision":2,"command":{"type":"redo"}}),
        );
        assert!(!host.tomoai_scope_is_current(&scope));
        assert!(host
            .capture_tomoai_scope(AgentSource {
                revision: 3,
                ..source
            })
            .is_ok());
    }
}
