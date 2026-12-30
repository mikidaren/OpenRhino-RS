//! Native transport for the shared Rust v2 document registry.

use std::sync::Mutex;
use tomo_kernel_wasm::session_v2::{
    native_project::{
        exact_store::{NativeExactProjectBinding, NativeExactProjectFile},
        NativeProjectError,
    },
    run_session_command_v2, KernelDocumentRegistryV2,
};

pub use tomo_kernel_wasm::session_v2::native_project::exact_store::{
    NativeExactProjectId, NativeExactProjectRoot,
};

#[path = "project_ifc_sources.rs"]
pub(crate) mod ifc_sources;

#[path = "kernel_session_v2_project_library.rs"]
mod project_library;
pub(crate) use project_library::{LibrarySaved, LibraryStage};
#[path = "kernel_session_v2_program_brief.rs"]
mod program_brief;
pub(crate) use program_brief::LibraryProgramBrief;
#[path = "kernel_session_v2_lineage.rs"]
mod lineage;
pub(crate) use lineage::LibraryLineage;
#[path = "kernel_session_v2_professions.rs"]
mod professions;
pub(crate) use professions::{ProfessionInspection, ProfessionStage};
pub(crate) use professions::merge::{NativeDisciplineBaseline, NativeDisciplineCommit, NativeMergePreview};
pub(crate) use professions::release::{NativeReviewBranch, NativeReleaseCheckout};

#[path = "kernel_session_v2_native_cad_review.rs"]
mod native_cad_review;
pub use native_cad_review::{
    NativeCadReviewCandidate, NativeCadReviewDxf, NativeCadReviewError, NativeCadReviewFormat,
    NativeCadReviewInput, NativeCadReviewStamp, NativeCadReviewSummary, NativePickedCadFile, MAX_NATIVE_DXF_REVIEW_BYTES,
};

#[path = "kernel_session_v2_tomoai_scope.rs"]
mod tomoai_scope;
pub(crate) use tomoai_scope::{AgentDocumentScope, AgentSource};

#[path = "kernel_session_v2_ifc_block_export.rs"]
mod ifc_block_export;

#[path = "kernel_session_v2_mixed_3dm_export.rs"]
mod mixed_3dm_export;

const SESSION_UNAVAILABLE: &str = "kernelSessionUnavailable";

#[derive(Default)]
pub struct NativeKernelSessionV2(
    Mutex<KernelDocumentRegistryV2>,
    Mutex<native_cad_review::NativeCadReviewState>,
    Mutex<project_library::OwnedHandles>,
);

/// Native-only authority for one admitted path and one live incarnation.
/// This is not IPC data and cannot be reconstructed from a document ID.
#[must_use]
pub struct NativeExactProjectHandleV2 {
    file: NativeExactProjectFile,
    binding: NativeExactProjectBinding,
    program: program_brief::ProgramPersistence,
    profession: Option<professions::ProfessionBinding>,
    lineage: lineage::LineagePersistence,
}

impl NativeExactProjectHandleV2 {
    pub fn document_id(&self) -> &str {
        self.binding.document_id()
    }

    pub fn project_id(&self) -> &str {
        self.binding.project_id()
    }
}

impl NativeKernelSessionV2 {
    /// Native-only explicit creation. Use the root and registry from the
    /// actual Tauri app state. This is not ordinary Save or a webview invoke.
    pub fn create_owned_native_exact(
        &self,
        root: &NativeExactProjectRoot,
        document_id: &str,
        expected_revision: u64,
        metadata_json: &str,
    ) -> Result<NativeExactProjectHandleV2, NativeProjectError> {
        program_brief::ensure_no_brief(metadata_json)?;
        let registry = self.0.lock().map_err(|_| NativeProjectError::DocumentUnavailable)?;
        for _ in 0..8 {
            let id = NativeExactProjectId::generate();
            match root.create_live(&registry, &id, document_id, expected_revision, metadata_json) {
                Ok((file, binding)) => return Ok(NativeExactProjectHandleV2 {
                    file, binding, program: program_brief::ProgramPersistence {
                        metadata: Some(metadata_json.to_owned()), ..Default::default()
                    }, profession: None, lineage: Default::default()
                }),
                Err(NativeProjectError::AlreadyInitialized) => continue,
                Err(error) => return Err(error),
            }
        }
        Err(NativeProjectError::AlreadyInitialized)
    }

    /// A native caller explicitly reopens an owned project, not an arbitrary
    /// filesystem path, in the same ordinary dispatch registry.
    pub fn reopen_owned_native_exact(
        &self,
        root: &NativeExactProjectRoot,
        project: &NativeExactProjectId,
        document_id: &str,
    ) -> Result<NativeExactProjectHandleV2, NativeProjectError> {
        let mut registry = self.0.lock().map_err(|_| NativeProjectError::DocumentUnavailable)?;
        let mut observed_lineage = lineage::LineagePersistence::default();
        let (file, binding, (metadata, ifc_sources)) =
            root.reopen_with_ifc_sources(&mut registry, project, document_id,
                64 * 1024 * 1024, |archive| {
                    let (clean, ledger) = lineage::split_metadata(archive.project_metadata_json())?;
                    observed_lineage = lineage::LineagePersistence::restored_archive(ledger, archive)?;
                    program_brief::split_metadata(&clean)?;
                    let raw = archive.ifc_sources_json();
                    if raw.is_some_and(|s| !ifc_sources::validate_managed(s, archive.revision())) {
                        return Err(NativeProjectError::InvalidProject);
                    }
                    Ok(raw.map(str::to_owned))
                })?;
        let (clean, _) = lineage::split_metadata(&metadata)?;
        let (metadata, brief) = program_brief::split_metadata(&clean)?;
        Ok(NativeExactProjectHandleV2 { file, binding, program: program_brief::ProgramPersistence {
            metadata: Some(metadata), brief, ifc_sources,
        }, profession: None, lineage: observed_lineage })
    }

    /// Called by a trusted native owner after explicit approval to adopt the
    /// active document's saved file. Use the host from Tauri managed state, not
    /// a second registry. The caller must keep the returned handle for Save.
    pub fn adopt_saved_native_exact(
        &self,
        file: NativeExactProjectFile,
        project_id: &str,
        document_id: &str,
        expected_revision: u64,
    ) -> Result<NativeExactProjectHandleV2, NativeProjectError> {
        let registry = self
            .0
            .lock()
            .map_err(|_| NativeProjectError::DocumentUnavailable)?;
        let binding = file.adopt_live_v2(&registry, project_id, document_id, expected_revision)?;
        Ok(NativeExactProjectHandleV2 { file, binding, program: Default::default(), profession: None, lineage: Default::default() })
    }

    /// Save the same ordinary document used by dispatch. No caller-supplied
    /// checkpoint or receipt is accepted; the archive retains its native ledger.
    pub fn save_owned_native_exact(
        &self,
        project: &mut NativeExactProjectHandleV2,
        expected_revision: u64,
        metadata_json: &str,
    ) -> Result<(), NativeProjectError> {
        let mut registry = self
            .0
            .lock()
            .map_err(|_| NativeProjectError::DocumentUnavailable)?;
        let merged = project.merge_metadata(metadata_json, project.program.brief.as_ref())?;
        project.file.save_ordinary(
            &mut registry,
            &mut project.binding,
            expected_revision,
            &merged,
        )?;
        project.program.metadata = Some(metadata_json.to_owned());
        Ok(())
    }

    pub(crate) fn dispatch(&self, request: &str) -> Result<String, String> {
        // A poisoned registry may have an unknown committed revision. Do not reset it.
        let mut handles = self.2.lock().map_err(|_| SESSION_UNAVAILABLE.to_owned())?;
        let mut registry = self.0.lock().map_err(|_| SESSION_UNAVAILABLE.to_owned())?;
        let response = lineage::dispatch(&mut registry, &mut handles, request);
        drop(handles);
        // Preserve the existing WASM contract first. Only a missing generated
        // native block factor manifest on an otherwise valid IFC source export
        // may enter the detached, source-preserving desktop exchange route.
        if response.len() < 8192 && response.contains("No factor manifest for native block") {
            if let Some(result) = ifc_block_export::retry_unmapped_ifc_blocks(&mut registry, request, &response) {
                return Ok(result);
            }
        }
        if response.len() < 8192 && response.contains("session contains extra entities without document attributes") {
            if let Some(result) = mixed_3dm_export::retry_unbound_rhino(&mut registry, request, &response) {
                return Ok(result);
            }
        }
        Ok(response)
    }
}

#[cfg(test)]
#[path = "kernel_session_v2_live_project_tests.rs"]
mod live_project_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};
    use tomo_kernel_wasm::session_v2::{run_session_command_v2, KernelDocumentRegistryV2};

    #[test]
    fn native_v2_dispatch_forwards_bytes_and_keeps_documents_isolated() {
        let host = NativeKernelSessionV2::default();
        let mut shared = KernelDocumentRegistryV2::default();
        for (request, expected) in [
            (json!({"protocolVersion":2,"op":"open","documentId":"window-a"}), true),
            (json!({"protocolVersion":2,"op":"open","documentId":"window-b"}), true),
            (json!({"protocolVersion":2,"op":"read","documentId":"window-a","expectedRevision":1,"chordTolerance":0.001}), false),
            (json!({"protocolVersion":1,"op":"open","documentId":"old-version"}), false),
            (json!({"protocolVersion":2,"op":"execute","documentId":"window-b","expectedRevision":0,"command":{"type":"inventedCommand"}}), false),
            (json!({"protocolVersion":2,"op":"close","documentId":"window-a","expectedRevision":0}), true),
            (json!({"protocolVersion":2,"op":"open","documentId":"window-a"}), false),
            (json!({"protocolVersion":2,"op":"read","documentId":"window-b","expectedRevision":0,"chordTolerance":0.001}), true),
        ] {
            let input = request.to_string();
            let actual = host.dispatch(&input).unwrap();
            assert_eq!(actual, run_session_command_v2(&mut shared, &input));
            assert_eq!(serde_json::from_str::<Value>(&actual).unwrap()["ok"], expected);
        }
    }

    #[test]
    fn poisoned_native_v2_registry_fails_closed() {
        let host = NativeKernelSessionV2::default();
        let request = r#"{"protocolVersion":2,"op":"open","documentId":"window-a"}"#;
        host.dispatch(request).unwrap();
        assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _guard = host.0.lock().unwrap();
            panic!("interrupt a command while it owns the v2 registry");
        })).is_err());
        assert_eq!(host.dispatch(request).unwrap_err(), SESSION_UNAVAILABLE);
    }
}
