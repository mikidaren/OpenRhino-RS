//! Native-only program brief attachment and read-only measurement. The
//! renderer's strict project options remain unchanged; a reserved attachment
//! travels inside the exact managed archive and is carried by its live handle.
use super::*;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use tomo_cad::{
    ifc4::{read_program_spatial_catalog, ProgramSpatialCatalog},
    program_brief::{evaluate_program_brief, validate_program_brief, ProgramBrief, ProgramReport},
};
use tomo_nurbs::brep::v2::session::KernelSessionV2;

const KEY: &str = "programBrief";
pub(super) const MAX_BRIEF_BYTES: usize = 128 * 1024;

#[derive(Default)]
pub(super) struct ProgramPersistence {
    pub(super) metadata: Option<String>,
    pub(super) brief: Option<ProgramBrief>,
    pub(super) ifc_sources: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct LibraryProgramBrief {
    pub brief: ProgramBrief,
    pub brief_sha256: String,
    pub revision: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub profession_manifest: Option<tomo_cad::profession_container::ProfessionManifest>,
}

fn invalid<T>() -> Result<T, NativeProjectError> {
    Err(NativeProjectError::InvalidProject)
}

fn checked_brief(brief: &ProgramBrief) -> Result<Vec<u8>, NativeProjectError> {
    validate_program_brief(brief).map_err(|_| NativeProjectError::InvalidProject)?;
    let raw = serde_json::to_vec(brief).map_err(|_| NativeProjectError::InvalidProject)?;
    if raw.len() > MAX_BRIEF_BYTES {
        return invalid();
    }
    Ok(raw)
}

pub(super) fn brief_sha(brief: &ProgramBrief) -> Result<String, NativeProjectError> {
    Ok(Sha256::digest(checked_brief(brief)?)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect())
}

/// Reserved attachment is never accepted from ordinary renderer metadata.
pub(super) fn ensure_no_brief(raw: &str) -> Result<(), NativeProjectError> {
    let value: Value = serde_json::from_str(raw).map_err(|_| NativeProjectError::InvalidProject)?;
    lineage::ensure_no_lineage(&value)?;
    if value["options"].get(KEY).is_some() {
        return invalid();
    }
    Ok(())
}

/// Read only an already admitted archive's metadata. Preserve the original
/// byte spelling of ordinary metadata when no attachment is present.
pub(super) fn split_metadata(
    raw: &str,
) -> Result<(String, Option<ProgramBrief>), NativeProjectError> {
    let mut value: Value =
        serde_json::from_str(raw).map_err(|_| NativeProjectError::InvalidProject)?;
    let Some(options) = value.get_mut("options").and_then(Value::as_object_mut) else {
        return Ok((raw.to_owned(), None));
    };
    let Some(brief_value) = options.remove(KEY) else {
        return Ok((raw.to_owned(), None));
    };
    let brief: ProgramBrief =
        serde_json::from_value(brief_value).map_err(|_| NativeProjectError::InvalidProject)?;
    checked_brief(&brief)?;
    if options.is_empty() {
        value
            .as_object_mut()
            .ok_or(NativeProjectError::InvalidProject)?
            .remove("options");
    }
    let metadata = serde_json::to_string(&value).map_err(|_| NativeProjectError::InvalidProject)?;
    Ok((metadata, Some(brief)))
}

pub(super) fn merge_metadata(
    raw: &str,
    brief: Option<&ProgramBrief>,
) -> Result<String, NativeProjectError> {
    ensure_no_brief(raw)?;
    let Some(brief) = brief else {
        return Ok(raw.to_owned());
    };
    // Validate the original bytes before rebuilding the JSON object. In
    // particular an escaped duplicate key cannot disappear during merging.
    crate::project_storage::validate_project(raw.as_bytes())
        .map_err(|_| NativeProjectError::InvalidProject)?;
    let mut value: Value =
        serde_json::from_str(raw).map_err(|_| NativeProjectError::InvalidProject)?;
    let options = value
        .as_object_mut()
        .ok_or(NativeProjectError::InvalidProject)?
        .entry("options")
        .or_insert_with(|| json!({}))
        .as_object_mut()
        .ok_or(NativeProjectError::InvalidProject)?;
    options.insert(
        KEY.into(),
        serde_json::from_slice(&checked_brief(brief)?)
            .map_err(|_| NativeProjectError::InvalidProject)?,
    );
    serde_json::to_string(&value).map_err(|_| NativeProjectError::InvalidProject)
}

pub(super) fn catalogs(raw: Option<&str>) -> Result<Vec<ProgramSpatialCatalog>, NativeProjectError> {
    let Some(raw) = raw else {
        return Ok(vec![]);
    };
    // IFC JSON text contains escape sequences, so own strings on parse.
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct OwnedAttachment {
        source_utf8: String,
        sha256: String,
    }
    let rows: Vec<OwnedAttachment> =
        serde_json::from_str(raw).map_err(|_| NativeProjectError::InvalidProject)?;
    let mut result = Vec::new();
    for row in rows {
        let actual: String = Sha256::digest(row.source_utf8.as_bytes())
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        if actual != row.sha256 {
            return invalid();
        }
        // A historical attachment outside the bounded spatial parser may
        // still be retained by the project. Its selectors stay unresolved;
        // never invent a catalog or obstruct unrelated native measurements.
        if let Ok(catalog) = read_program_spatial_catalog(row.source_utf8.as_bytes(), &actual) {
            result.push(catalog);
        }
    }
    Ok(result)
}

pub(super) fn live_checkpoint(
    registry: &mut KernelDocumentRegistryV2,
    document_id: &str,
    revision: u64,
) -> Result<String, NativeProjectError> {
    let request = json!({
        "protocolVersion": 2, "op": "checkpoint", "documentId": document_id,
        "expectedRevision": revision,
    });
    let raw = run_session_command_v2(registry, &request.to_string());
    let reply: Value =
        serde_json::from_str(&raw).map_err(|_| NativeProjectError::InvalidProject)?;
    if reply["ok"] != true || reply["revision"].as_u64() != Some(revision) {
        return Err(NativeProjectError::StaleGeneration);
    }
    let archive = reply["result"]["archive"]
        .as_str()
        .ok_or(NativeProjectError::InvalidProject)?;
    Ok(archive.to_owned())
}

impl NativeKernelSessionV2 {
    /// Apply an explicit brief update using the actual live bound project
    /// and independently pinned prior brief content. Native file CAS and
    /// checkpoint publication remain the existing project-library transaction.
    pub(crate) fn library_set_program_brief(
        &self,
        document_id: &str,
        expected_revision: u64,
        expected_brief_sha256: Option<&str>,
        brief: ProgramBrief,
    ) -> Result<LibraryProgramBrief, NativeProjectError> {
        let new_sha = brief_sha(&brief)?;
        let mut handles = self
            .2
            .lock()
            .map_err(|_| NativeProjectError::DocumentUnavailable)?;
        let mut registry = self
            .0
            .lock()
            .map_err(|_| NativeProjectError::DocumentUnavailable)?;
        let handle = handles
            .get_mut(document_id)
            .filter(|h| h.binding.is_open_in(&registry))
            .ok_or(NativeProjectError::DocumentUnavailable)?;
        let prior_sha = handle.program.brief.as_ref().map(brief_sha).transpose()?;
        if prior_sha.as_deref() != expected_brief_sha256 {
            return Err(NativeProjectError::StaleGeneration);
        }
        let metadata = handle
            .program
            .metadata
            .as_deref()
            .ok_or(NativeProjectError::InvalidProject)?;
        handle.lineage.reconcile_save(&mut registry, document_id, expected_revision)?;
        let mut ledger = handle.lineage.checked_ledger()?.cloned();
        if let Some(ledger) = &mut ledger {
            let cursor = lineage::exact_session(&mut registry, document_id, expected_revision)?.history_depths().0;
            ledger.record_program_bindings(handle.program.brief.as_ref(), &brief, expected_revision, cursor)
                .map_err(|_| NativeProjectError::InvalidProject)?;
        }
        let next = lineage::LineagePersistence::restored(ledger);
        let merged = next.merge_metadata(&merge_metadata(metadata, Some(&brief))?)?;
        if let Some(compartment) = &handle.profession {
            compartment.check_current()?;
        }
        handle.file.save_ordinary(
            &mut registry,
            &mut handle.binding,
            expected_revision,
            &merged,
        )?;
        let profession_manifest = if let Some(compartment) = &mut handle.profession {
            // The typed brief is part of the outer atomic archive update.
            Some(compartment.publish(expected_revision)?)
        } else {
            None
        };
        handle.program.brief = Some(brief.clone());
        handle.lineage.ledger = next.ledger;
        Ok(LibraryProgramBrief {
            brief,
            brief_sha256: new_sha,
            revision: expected_revision,
            profession_manifest,
        })
    }

    /// Read actual current geometry, not a saved stale quantity cache.
    /// The trusted host retains historical IFC source bytes; the request
    /// cannot submit substitute catalog rows or checkpoints.
    pub(crate) fn library_program_report(
        &self,
        document_id: &str,
        expected_revision: u64,
    ) -> Result<ProgramReport, NativeProjectError> {
        let mut handles = self
            .2
            .lock()
            .map_err(|_| NativeProjectError::DocumentUnavailable)?;
        let mut registry = self
            .0
            .lock()
            .map_err(|_| NativeProjectError::DocumentUnavailable)?;
        let handle = handles
            .get_mut(document_id)
            .filter(|h| h.binding.is_open_in(&registry))
            .ok_or(NativeProjectError::DocumentUnavailable)?;
        let brief = handle
            .program
            .brief
            .clone()
            .ok_or(NativeProjectError::InvalidProject)?;
        let sources = handle.program.ifc_sources.clone();
        handle.lineage.reconcile_save(&mut registry, document_id, expected_revision)?;
        let ledger = handle.lineage.checked_ledger()?.cloned();
        let archive = live_checkpoint(&mut registry, document_id, expected_revision)?;
        // The returned report is labelled with this measured revision.
        // Heavy read-only reporting must not keep interactive edits blocked.
        drop(registry);
        drop(handles);
        let session = KernelSessionV2::import_checkpoint_json("program-brief-measure", &archive)
            .map_err(|_| NativeProjectError::InvalidProject)?;
        drop(archive);
        let catalogs = catalogs(sources.as_deref())?;
        if let Some(ledger) = ledger {
            tomo_cad::reference_lineage::evaluate_program_brief_with_lineage(&session, &brief, &catalogs, &ledger)
                .map_err(|_| NativeProjectError::InvalidProject)
        } else {
            evaluate_program_brief(&session, &brief, &catalogs).map_err(|_| NativeProjectError::InvalidProject)
        }
    }
}
