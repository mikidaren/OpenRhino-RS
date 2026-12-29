//! Two owned, role-pinned drawing inputs to the embedded TOMOAI case worker.
//! A case never starts an edit on the formal native session.
use super::*;
use tomoai_core::dxf_case_mcp::{DxfCaseBinding, DxfCaseSource};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct DxfCaseStartRequest {
    start: StartRequest,
    architecture_id: String,
    structure_id: String,
    shared_units: Option<SharedUnits>,
    allow_local_fallback: bool,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
enum SharedUnits {
    Mm,
    Cm,
    M,
}
impl SharedUnits {
    fn as_str(self) -> &'static str {
        match self {
            Self::Mm => "mm",
            Self::Cm => "cm",
            Self::M => "m",
        }
    }
}

pub(super) struct DxfCaseRoles {
    architecture_id: String,
    structure_id: String,
    shared_units: Option<SharedUnits>,
    allow_local_fallback: bool,
}

pub(super) struct PinnedDxfCase {
    architecture: DxfCaseSource,
    structure: DxfCaseSource,
    shared_units: Option<SharedUnits>,
    allow_local_fallback: bool,
}

impl DxfCaseStartRequest {
    pub(super) fn into_parts(self) -> Result<(StartRequest, DxfCaseRoles), String> {
        let start = self.start;
        if start.settings.mode != "quick"
            || start.settings.scope != "project"
            || !start.source.selection_ids.is_empty()
        {
            return Err(
                "Use Quick project mode without a native edit selection for a DXF case.".into(),
            );
        }
        if !start.grants.text
            || !start.grants.derived_text
            || start.grants.images
            || start.grants.public_research
            || start.grants.supervisor_review
        {
            return Err("Approve task text and derived DXF case status only; the two original files stay local.".into());
        }
        if start.prompt.trim().is_empty() || start.prompt.contains('\0') {
            return Err("Enter valid DXF case modelling instructions.".into());
        }
        if self.architecture_id == self.structure_id || start.attachments.len() != 2 {
            return Err("Choose two distinct DXFs, one architectural and one structural.".into());
        }
        Ok((
            start,
            DxfCaseRoles {
                architecture_id: self.architecture_id,
                structure_id: self.structure_id,
                shared_units: self.shared_units,
                allow_local_fallback: self.allow_local_fallback,
            },
        ))
    }
}

impl DxfCaseRoles {
    pub(super) fn pin(
        self,
        refs: &[AttachmentRef],
        owned: &BTreeMap<String, StoredAttachment>,
    ) -> Result<PinnedDxfCase, String> {
        let pin_role = |role: &str, id: &str| -> Result<DxfCaseSource, String> {
            let selected = refs.iter().find(|a| a.id == id).ok_or_else(|| {
                format!("Select the {role} DXF from the currently attached files.")
            })?;
            let stored = owned
                .get(id)
                .ok_or_else(|| format!("The {role} DXF is no longer attached."))?;
            if selected.kind != AttachmentKind::Dxf
                || stored.description.kind != AttachmentKind::Dxf
                || selected.name != stored.description.name
                || selected.page.is_some()
                || selected.scale.is_some()
                || selected.units.is_some()
            {
                return Err(format!(
                    "Choose the original {role} DXF; set any unit assumption once for the case."
                ));
            }
            verify_pin(
                &stored.path,
                &stored.description.sha256,
                attachment_cap(AttachmentKind::Dxf),
            )?;
            Ok(DxfCaseSource {
                path: stored.path.clone(),
                sha256: stored.description.sha256.clone(),
            })
        };
        Ok(PinnedDxfCase {
            architecture: pin_role("architectural", &self.architecture_id)?,
            structure: pin_role("structural", &self.structure_id)?,
            shared_units: self.shared_units,
            allow_local_fallback: self.allow_local_fallback,
        })
    }
}

impl PinnedDxfCase {
    pub(super) fn start(
        self,
        config: &DesktopEmbeddedConfig,
        grant: &DesktopAgentGrant,
        source: DesktopSourceContext,
        root: &Path,
        prompt: &str,
    ) -> tomoai_core::types::Result<EmbeddedDesktopAgentRun> {
        let binding = DxfCaseBinding {
            architecture: self.architecture,
            structure: self.structure,
            instruction: prompt.to_owned(),
            shared_units: self.shared_units.map(|u| u.as_str().to_owned()),
            native: config.native.clone(),
            native_sha256: config.native_sha.clone(),
            export_native: None,
            out: root.to_path_buf(),
            axis_match_tolerance_mm: 1.0,
            source_time_budget_seconds: config.timeout_seconds,
            adjustable_window_sill_concept_mm: None,
            allow_isolated_draft: true,
            allow_local_preview: true,
        };
        EmbeddedDesktopAgentRun::start_dxf_case(
            config,
            grant,
            source,
            binding,
            prompt,
            true,
            self.allow_local_fallback,
        )
    }
}

pub(super) fn public_progress(status: &Value, cancelling: bool) -> Option<Value> {
    if status["desktop_dxf_case"] != true {
        return None;
    }
    let active = &status["dxf_case_progress"];
    let outcome = active["state"]
        .as_str()
        .or(status["cli_reported_state"].as_str());
    // Only project known stable names and receipt counts, never source paths,
    // raw summaries or tool payloads. An eligible native head is still partial.
    let state = match (cancelling, status["state"].as_str(), outcome) {
        (true, Some("running" | "cancellation_requested"), _) => "cancellation_requested",
        (true, _, _) => "cancelled",
        (_, Some("unknown_no_replay"), _) | (_, _, Some("unknown_no_replay")) => {
            "unknown_no_replay"
        }
        (_, Some("running"), Some("source_case_ready")) => "source_case_ready",
        (_, _, Some("running")) => "running",
        (_, _, Some("case_paused_at_completed_stage")) => "case_paused_at_completed_stage",
        (_, _, Some("source_bound_partial_ifc_ready")) => "source_bound_partial_ifc_ready",
        (_, _, Some("source_bound_native_candidate_ready")) => {
            "source_bound_native_candidate_ready"
        }
        (_, _, Some("source_evidence_only")) => "source_evidence_only",
        (_, Some("running"), _) => "source_case_ready",
        _ => "finished_without_verified_draft",
    };
    let mut progress = json!({"state":state});
    if let Some(receipts) = active["completed_stage_receipts"]
        .as_array()
        .or_else(|| active["case_summary"]["stages"].as_array())
        .or_else(|| status["case_summary"]["stages"].as_array())
    {
        progress["completedStages"] = json!(receipts
            .iter()
            .filter(|row| row["state"] == "completed")
            .count());
    }
    Some(progress)
}
