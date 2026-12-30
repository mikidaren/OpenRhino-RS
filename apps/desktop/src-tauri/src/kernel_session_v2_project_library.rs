//! App-private exact projects. Each live incarnation retains its own native
//! file authority; the current viewport and one staged replacement may coexist.
use super::*;
use serde::Serialize;
use std::collections::HashMap;
use tomo_cad::program_brief::ProgramBrief;

const MAX_METADATA_BYTES: usize = 48 * 1024;
pub(super) type OwnedHandles = HashMap<String, NativeExactProjectHandleV2>;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct LibrarySaved {
    pub project_id: String,
    pub document_id: String,
    pub revision: u64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct LibraryStage {
    #[serde(flatten)]
    pub saved: LibrarySaved,
    pub metadata_json: String,
    #[serde(skip_serializing_if="Option::is_none")]
    pub ifc_sources_json: Option<String>,
    #[serde(skip_serializing_if="Option::is_none")]
    pub program_brief: Option<ProgramBrief>,
    #[serde(skip_serializing_if="Option::is_none")]
    pub program_brief_sha256: Option<String>,
}

fn receipt(handle: &NativeExactProjectHandleV2) -> LibrarySaved {
    LibrarySaved {
        project_id: handle.project_id().to_owned(),
        document_id: handle.document_id().to_owned(),
        revision: handle.binding.saved_revision(),
    }
}

impl NativeKernelSessionV2 {
    pub(crate) fn library_save(
        &self,
        root: &NativeExactProjectRoot,
        document_id: &str,
        revision: u64,
        metadata_json: &str,
    ) -> Result<LibrarySaved, NativeProjectError> {
        self.library_save_with_ifc_sources(root,document_id,revision,metadata_json,None)
    }
    pub(crate) fn library_save_with_ifc_sources(
        &self,root:&NativeExactProjectRoot,document_id:&str,revision:u64,metadata_json:&str,ifc_sources:Option<&str>,
    )->Result<LibrarySaved,NativeProjectError>{
        if ifc_sources.is_some_and(|raw| !super::ifc_sources::validate_managed(raw,revision)) {
            return Err(NativeProjectError::InvalidProject);
        }
        program_brief::ensure_no_brief(metadata_json)?;
        NativeExactProjectId::parse(document_id)?;
        if metadata_json.len() > MAX_METADATA_BYTES {
            return Err(NativeProjectError::InvalidProject);
        }
        // Both commands lock handles before the registry. Ordinary kernel
        // dispatch uses only the registry. Never call dispatch recursively.
        let mut handles = self
            .2
            .lock()
            .map_err(|_| NativeProjectError::DocumentUnavailable)?;
        let mut registry = self
            .0
            .lock()
            .map_err(|_| NativeProjectError::DocumentUnavailable)?;
        handles.retain(|_, h| h.binding.is_open_in(&registry));
        if let Some(handle) = handles.get_mut(document_id) {
            // A selected compartment is an outer archive transaction, not
            // an independently writable ordinary native project.
            if handle.profession.is_some() {
                return Err(NativeProjectError::DocumentUnavailable);
            }
            handle.lineage.reconcile_save(&mut registry, document_id, revision)?;
            let merged = handle.merge_metadata(metadata_json, handle.program.brief.as_ref())?;
            handle.file.save_ordinary_with_ifc_sources(
                &mut registry,
                &mut handle.binding,
                revision,
                &merged,
                ifc_sources,
            )?;
            handle.program.metadata = Some(metadata_json.to_owned());
            if let Some(raw) = ifc_sources { handle.program.ifc_sources = Some(raw.to_owned()); }
            return Ok(receipt(handle));
        }
        if handles.values().filter(|h| h.profession.is_none()).count() >= 2 {
            return Err(NativeProjectError::DocumentUnavailable);
        }
        for _ in 0..8 {
            let id = NativeExactProjectId::generate();
            match root.create_live_with_ifc_sources(&registry, &id, document_id, revision, metadata_json, ifc_sources) {
                Ok((file, binding)) => {
                    let handle = NativeExactProjectHandleV2 { file, binding,
                        program: program_brief::ProgramPersistence {
                            metadata: Some(metadata_json.to_owned()), brief: None,
                            ifc_sources: ifc_sources.map(str::to_owned),
                        }, profession: None, lineage: Default::default(),
                    };
                    let saved = receipt(&handle);
                    handles.insert(document_id.to_owned(), handle);
                    return Ok(saved);
                }
                Err(NativeProjectError::AlreadyInitialized) => continue,
                Err(error) => return Err(error),
            }
        }
        Err(NativeProjectError::AlreadyInitialized)
    }

    pub(crate) fn library_stage(
        &self,
        root: &NativeExactProjectRoot,
        project_id: &str,
        fresh_document_id: &str,
    ) -> Result<LibraryStage, NativeProjectError> {
        let id = NativeExactProjectId::parse(project_id)?;
        NativeExactProjectId::parse(fresh_document_id)?;
        let mut handles = self
            .2
            .lock()
            .map_err(|_| NativeProjectError::DocumentUnavailable)?;
        let mut registry = self
            .0
            .lock()
            .map_err(|_| NativeProjectError::DocumentUnavailable)?;
        handles.retain(|_, h| h.binding.is_open_in(&registry));
        if handles.values().filter(|h| h.profession.is_none()).count() >= 2 || handles.contains_key(fresh_document_id) {
            return Err(NativeProjectError::DocumentUnavailable);
        }
        let mut observed_lineage = lineage::LineagePersistence::default();
        let (file, binding, (metadata_json,ifc_sources_json)) =
            root.reopen_with_ifc_sources(&mut registry, &id, fresh_document_id, MAX_METADATA_BYTES + program_brief::MAX_BRIEF_BYTES + lineage::MAX_LINEAGE_BYTES + 256,
                |archive|{
                    let (unwrapped, ledger) = lineage::split_metadata(archive.project_metadata_json())?;
                    observed_lineage = lineage::LineagePersistence::restored_archive(ledger, archive)?;
                    let (clean, _) = program_brief::split_metadata(&unwrapped)?;
                    if clean.len() > MAX_METADATA_BYTES { return Err(NativeProjectError::InvalidProject); }
                    if let Some(raw)=archive.ifc_sources_json(){
                        if !super::ifc_sources::validate_managed(raw,archive.revision()){
                            return Err(NativeProjectError::InvalidProject);
                        }
                        return Ok(Some(raw.to_owned()));
                    }
                    // Legacy native /4 review evidence is independently retained.
                    // It owns loose bodies, not the editable workbench IFC graph.
                    Ok(None)
                })?;
        let (unwrapped, _) = lineage::split_metadata(&metadata_json)?;
        let (metadata_json, program_brief) = program_brief::split_metadata(&unwrapped)?;
        let program_brief_sha256 = program_brief.as_ref().map(program_brief::brief_sha).transpose()?;
        let handle = NativeExactProjectHandleV2 { file, binding,
            program: program_brief::ProgramPersistence {
                metadata: Some(metadata_json.clone()), brief: program_brief.clone(),
                ifc_sources: ifc_sources_json.clone(),
            }, profession: None, lineage: observed_lineage,
        };
        let saved = receipt(&handle);
        handles.insert(fresh_document_id.to_owned(), handle);
        Ok(LibraryStage {
            saved,
            metadata_json,
            ifc_sources_json,
            program_brief,
            program_brief_sha256,
        })
    }
}

#[cfg(test)]
#[path = "kernel_session_v2_project_library_tests.rs"]
mod tests;
