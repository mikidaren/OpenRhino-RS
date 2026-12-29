//! Two owned, role-pinned drawing inputs to the embedded TOMOAI case worker.
//! A case never starts an edit on the formal native session.
use super::*;
use tomoai_core::{
    agent_provider::compatible::{DxfCaseVisualGrant, GoCatalogModel},
    dxf_case_mcp::{DxfCaseBinding, DxfCaseSource},
};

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
        catalog: Option<GoCatalogModel>,
    ) -> tomoai_core::types::Result<EmbeddedDesktopAgentRun> {
        let binding = DxfCaseBinding {
            architecture: self.architecture,
            structure: self.structure,
            instruction: prompt.to_owned(),
            shared_units: self.shared_units.map(|u| u.as_str().to_owned()),
            native: config.native.clone(),
            native_sha256: config.native_sha.clone(),
            // The same SHA-pinned native carrier writes the isolated IFC
            // exchange and source mapping; no formal project write is implied.
            export_native: Some((config.native.clone(), config.native_sha.clone())),
            out: root.to_path_buf(),
            axis_match_tolerance_mm: 1.0,
            source_time_budget_seconds: config.timeout_seconds,
            adjustable_window_sill_concept_mm: None,
            allow_isolated_draft: true,
            allow_local_preview: true,
        };
        // The provider receives only the explicitly granted text/status. A
        // local or source raster is not automatically approved for egress.
        EmbeddedDesktopAgentRun::start_dxf_case_with_vision(
            config,
            grant,
            source,
            binding,
            prompt,
            true,
            self.allow_local_fallback,
            DxfCaseVisualGrant::default(),
            catalog,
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
        (_, _, Some("case_registration_selection_required")) => "case_registration_selection_required",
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
        progress["stages"] = json!(receipts.iter().filter_map(|row| {
            let stage = safe_identifier(&row["stage"])?;
            let state = row["state"].as_str().filter(|s| matches!(*s,
                "completed" | "unresolved" | "local_stage_failed" | "interrupted_uncommitted"))?;
            let mut summary = json!({"stage":stage,"state":state});
            if let Some(receipt_state) = safe_identifier(&row["receipt_state"]) {
                summary["receiptState"] = json!(receipt_state);
            }
            if let Some(count) = row["unresolved_candidate_count"].as_u64() {
                summary["unresolvedCandidateCount"] = json!(count);
            }
            Some(summary)
        }).collect::<Vec<_>>());
    }
    let summary = active.get("case_summary").unwrap_or(&status["case_summary"]);
    if let Some(count) = summary["native_head"]["logical_component_count"].as_u64() {
        progress["logicalComponentCount"] = json!(count);
    }
    if let Some(count) = summary["native_head"]["native_occurrence_count"].as_u64() {
        progress["nativeOccurrenceCount"] = json!(count);
    }
    if let Some(performed) = summary["ifc_export_performed"].as_bool() {
        progress["ifcExportPerformed"] = json!(performed);
    }
    for (source, field) in [
        ("physical_registration_verified", "physicalRegistrationVerified"),
        ("measurement_verified", "measurementVerified"),
        ("complete_reconstruction_claim", "completeReconstructionClaim"),
    ] {
        if let Some(actual) = summary[source].as_bool() {
            progress[field] = json!(actual);
        }
    }
    let result = if active.is_object() { active } else { status };
    if let Some(state) = result["native_preview_state"].as_str().filter(|s| matches!(*s,"not_started"|"not_verified"|"captured")) {
        progress["nativePreviewState"] = json!(state);
    }
    if let Some(review) = result["registration_catalog"]["review"].as_object() {
        let mut registration = json!({});
        for (source, field) in [
            ("state","state"),
            ("registration_receipt_state","receiptState"),
            ("registration_selection_state","selectionState"),
            ("active_source","activeSource"),
        ] {
            if let Some(value) = review.get(source).and_then(safe_identifier) {
                registration[field] = json!(value);
            }
        }
        if let Some(count) = review.get("scope_count").and_then(Value::as_u64) {
            registration["scopeCount"] = json!(count);
        }
        let sources: Vec<_> = review.get("sources").and_then(Value::as_array).into_iter().flatten()
            .filter_map(|row| {
                let id = row["source_id"].as_str().filter(|id| matches!(*id,"architectural"|"structural"))?;
                let mut source = json!({"sourceId":id});
                if let Some(state) = safe_identifier(&row["state"]) {
                    source["state"] = json!(state);
                }
                for (from,to) in [("scope_count","scopeCount"),("nominal_mapping_scope_count","nominalMappingScopeCount")] {
                    if let Some(n) = row[from].as_u64() { source[to]=json!(n); }
                }
                Some(source)
            }).collect();
        registration["sources"] = json!(sources);
        registration["ownerSelectionRequired"] = json!(state=="case_registration_selection_required");
        registration["desktopContinuationAvailable"] = json!(false);
        progress["registration"] = registration;
    }
    Some(progress)
}

fn safe_identifier(value: &Value) -> Option<&str> {
    value.as_str().filter(|s| !s.is_empty() && s.len() <= 128 &&
        s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-'))
}

/// The desktop notice panel consumes concise, local review notices, not
/// arbitrary upstream artifacts (which can include paths and source schedules).
pub(super) fn public_design_notices(value: &Value) -> Value {
    let Some(rows) = value.as_array() else { return Value::Null; };
    json!(rows.iter().filter(|r|r.is_object()).map(|r| {
        let mut row = json!({});
        for key in ["kind","classification","source_stage","component_id","foundation_component_id",
            "prior_column_component_id","source_component_candidate_id","source_id","source_scope_id"] {
            if let Some(id) = safe_identifier(&r[key]) { row[key]=json!(id); }
        }
        for key in ["confirmation_required","requires_architect_confirmation","physical_registration_verified",
            "measurement_verified","actual_sill_verified","source_inconsistency_verified","model_error_verified",
            "structural_support_verified"] {
            if let Some(actual)=r[key].as_bool() { row[key]=json!(actual); }
        }
        for key in ["nominal_sill_mm","actual_vertical_gap_mm"] {
            if r[key].is_number() { row[key]=r[key].clone(); }
        }
        if let Some(notice) = r["notice"].as_str().filter(|s|s.len()<=1024 &&
            !s.contains('/') && !s.contains('\\') && !s.contains(':') && !s.chars().any(char::is_control)) {
            row["notice"]=json!(notice);
        } else {
            // Use the known native notice's meaning, not unvalidated raw text.
            row["notice"] = json!(match row["kind"].as_str() {
                Some("adjustable_window_sill_concept") => "Window sill elevation is unresolved in the source; the proposed sill needs architect confirmation.",
                Some("explicit_adjustable_nominal_alignment_proposal") => "The proposed nominal source alignment is unverified; confirm before engineering use.",
                Some("opening_and_prior_structural_material_clash") => "The source opening conflicts with retained structural material. Review both; neither a drawing inconsistency nor an AI error has been verified.",
                Some("column_outline_extends_outside_source_raft_plan_boundary") => "A column outline extends outside the source raft plan boundary; verify support before engineering use.",
                _ => "Review the retained source evidence and proposed values before applying."
            });
        }
        row
    }).collect::<Vec<_>>())
}


#[cfg(test)]
mod projection_tests {
    use super::*;

    #[test]
    fn registration_review_keeps_actual_stage_receipts_without_private_paths() {
        let status = json!({
            "desktop_dxf_case":true,"state":"finished_without_verified_draft",
            "cli_reported_state":"case_registration_selection_required","append_eligible":false,
            "case_summary":{"stages":[
              {"stage":"sources","state":"completed","receipt_state":"full_case_sources_ready","receipt_path":"C:/private/arch.dxf"},
              {"stage":"registration-selection-offer","state":"completed","receipt_state":"awaiting_owner_selection"},
              {"stage":"bad/path","state":"unresolved","fault":"/private/source"}],
              "physical_registration_verified":false,"measurement_verified":false,
              "complete_reconstruction_claim":false,"ifc_export_performed":false},
            "registration_catalog":{"review":{"state":"awaiting_owner_selection","scope_count":3,
              "sources":[{"source_id":"architectural","state":"pinned_inventory_ready","scope_count":2,"scope_example":{"inventory":"/private/arch"}},
                         {"source_id":"structural","state":"pinned_inventory_ready","scope_count":1}]},
              "scopes":[{"inventory_pin":{"inventory":"/private/arch"}}]}
        });
        let progress = public_progress(&status, false).unwrap();
        assert_eq!(progress["state"],"case_registration_selection_required");
        assert_eq!(progress["completedStages"],2);
        assert_eq!(progress["stages"][0]["receiptState"], "full_case_sources_ready");
        assert_eq!(progress["stages"].as_array().unwrap().len(),2);
        assert_eq!(progress["registration"]["scopeCount"],3);
        assert_eq!(progress["registration"]["ownerSelectionRequired"],true);
        assert_eq!(progress["registration"]["desktopContinuationAvailable"],false);
        assert_eq!(progress["ifcExportPerformed"],false);
        assert!(!progress.to_string().contains("private"));
    }

    #[test]
    fn case_native_candidate_stats_and_notice_are_not_a_complete_reconstruction_claim() {
        let status = json!({"desktop_dxf_case":true,"state":"isolated_native_draft_verified",
            "cli_reported_state":"source_bound_partial_ifc_ready","native_preview_state":"captured",
            "case_summary":{"native_head":{"logical_component_count":4,"native_occurrence_count":10000,
            "checkpoint_path":"/private/native.json"},"ifc_export_performed":true,"complete_reconstruction_claim":false}});
        let progress = public_progress(&status, false).unwrap();
        assert_eq!(progress["nativeOccurrenceCount"],10000);
        assert_eq!(progress["logicalComponentCount"],4);
        assert_eq!(progress["nativePreviewState"],"captured");
        assert_eq!(progress["completeReconstructionClaim"],false);
        assert!(!progress.to_string().contains("private"));
        let notices=public_design_notices(&json!([{"kind":"column_outline_extends_outside_source_raft_plan_boundary",
            "classification":"source_geometry_review","confirmation_required":true,
            "notice":"Inspect /private/data","actual_source_schedule":{"path":"/private/arch.dxf"},
            "structural_support_verified":false}]));
        assert_eq!(notices[0]["confirmation_required"],true);
        assert_eq!(notices[0]["structural_support_verified"],false);
        assert!(!notices.to_string().contains("private"));
    }
}
