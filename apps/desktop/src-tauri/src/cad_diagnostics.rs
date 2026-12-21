//! Read-only diagnostics. No live document, arbitrary path, or importer fallback.
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicBool, Ordering};
use tomo_cad::dwg_native::object_directory::{
    inspect_plain_logical_directory, DwgUnitsPolicy, LogicalAdmission, PlainLogicalDirectoryInput,
};
use tomo_cad::dwg_native::DwgVersion;

const MAX_INPUT_BYTES: usize = 32 * 1024 * 1024;
static ACTIVE: AtomicBool = AtomicBool::new(false);
pub(crate) struct AuditPermit(());
impl AuditPermit {
    pub(crate) fn acquire() -> Result<Self, AuditError> {
        ACTIVE
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .map(|_| Self(()))
            .map_err(|_| {
                AuditError::new(
                    "audit_busy",
                    "Another native exchange audit or preparation is running.",
                )
            })
    }
}
impl Drop for AuditPermit {
    fn drop(&mut self) {
        ACTIVE.store(false, Ordering::Release);
    }
}

#[derive(Debug, Serialize)]
pub(crate) struct AuditError {
    pub code: &'static str,
    pub message: String,
}
impl AuditError {
    pub(crate) fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
}
fn bounded(len: usize) -> Result<(), AuditError> {
    if len == 0 || len > MAX_INPUT_BYTES {
        Err(AuditError::new(
            "input_size",
            "Supply between 1 byte and 32 MiB.",
        ))
    } else {
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum AuditFormat {
    Dxf,
    Dwg,
    Skp,
    #[serde(rename = "3dm")]
    ThreeDm,
}

/// Each format has its own counting semantics: no invented zero for an
/// unmeasured occurrence count, nor a shared flag implying full archive fidelity.
#[derive(Debug, Serialize)]
#[serde(tag = "format", rename_all_fields = "camelCase")]
pub(crate) enum ExchangeAudit {
    #[serde(rename = "dxf")]
    Dxf {
        layers: Vec<tomo_cad::CadLayer>,
        definition_count: usize,
        /// Stored INSERT records across ENTITIES and BLOCKS, not recursively expanded occurrences.
        authored_insert_count: usize,
        repeated_authored_inserts: usize,
        annotation_count: usize,
        warnings: Vec<String>,
        exact_curve_count: Option<usize>,
        /// Other top-level record kinds from the exact profile, not skipped by the whole application.
        outside_exact_profile: Option<BTreeMap<String, usize>>,
        exact_profile_refusal: Option<String>,
    },
    #[serde(rename = "skp")]
    Skp {
        layers: Vec<tomo_skp::SkpAppearanceTag>,
        material_count: usize,
        definition_count: usize,
        certified_body_count: usize,
        occurrences: tomo_skp::SkpOccurrenceStatistics,
        scope: &'static str,
    },
    #[serde(rename = "3dm")]
    ThreeDm {
        layers: Vec<tomo_nurbs::brep::v2::session_document::DocumentLayerV2>,
        object_count: usize,
        definition_count: usize,
        authored_instance_count: usize,
        repeated_authored_instances: usize,
        material_count: usize,
        omitted_tables: Vec<tomo_nurbs::brep::v2::session_document::DocumentSourceOmissionV2>,
    },
}

pub(crate) fn architectural_plan(
    bytes: &[u8],
    ns: &str,
) -> Result<tomo_skp::SkpPreparedBatch, AuditError> {
    bounded(bytes.len())?;
    // Include hidden layers in this opt-in whole-model plan; no display mesh fallback.
    tomo_skp::prepare_skp_architectural_vff_batch(
        ns,
        bytes,
        &tomo_skp::SkpImportOptions {
            include_hidden_layers: true,
            ..Default::default()
        },
    )
    .map_err(|e| AuditError::new("skp_architectural_refused", e.to_string()))
}

pub(crate) fn inspect(format: AuditFormat, bytes: &[u8]) -> Result<ExchangeAudit, AuditError> {
    bounded(bytes.len())?;
    match format {
        AuditFormat::Dwg => Err(AuditError::new("whole_dwg_unsupported",
            "Whole DWG input is not decoded. Only separately supplied public, unprotected logical Handles/Objects can be audited.")),
        AuditFormat::Dxf => {
            let text = std::str::from_utf8(bytes).map_err(|_| AuditError::new("dxf_encoding", "UTF-8 ASCII DXF text required."))?;
            // Bounds the temporary group arrays even for input dominated by tiny records.
            if text.lines().take(500_001).count() > 500_000 {
                return Err(AuditError::new("dxf_line_limit", "DXF audit limit is 500,000 lines."));
            }
            let doc = tomo_cad::inspect_dxf(text).map_err(|e| AuditError::new("dxf_refused", e.to_string()))?;
            let mut inserts = 0;
            let mut targets = BTreeSet::new();
            for entity in doc.entities.iter().chain(doc.blocks.values().flat_map(|b| &b.entities)) {
                if let tomo_cad::CadEntity::Insert { block_name, .. } = entity {
                    inserts += 1;
                    targets.insert(block_name.to_ascii_uppercase());
                }
            }
            let exact = tomo_cad::exact_curves::read_exact_dxf_document(text, Default::default());
            let (exact_curve_count, outside_exact_profile, exact_profile_refusal) = match exact {
                Ok(e) => (Some(e.curves.len()), Some(e.other_entity_counts), None),
                Err(e) => (None, None, Some(e.to_string())),
            };
            Ok(ExchangeAudit::Dxf { definition_count: doc.blocks.len(), authored_insert_count: inserts,
                repeated_authored_inserts: inserts - targets.len(), annotation_count: doc.annotations.len(),
                layers: doc.layers, warnings: doc.warnings, exact_curve_count, outside_exact_profile, exact_profile_refusal })
        }
        AuditFormat::Skp => {
            let plan = architectural_plan(bytes, "audit")?;
            let occurrences = plan.occurrence_statistics();
            let certified_body_count = plan.bodies.len();
            drop(plan);
            let appearance = tomo_skp::read_skp_appearance(bytes)
                .map_err(|e| AuditError::new("skp_appearance_refused", e.to_string()))?;
            Ok(ExchangeAudit::Skp { layers: appearance.tags, material_count: appearance.materials.len(),
                definition_count: appearance.definitions.len(), certified_body_count, occurrences,
                scope:"Native architectural VFF solids, reachable placements and tag inventory; not a complete archive or texture transfer." })
        }
        AuditFormat::ThreeDm => {
            let (g, _) = tomo_nurbs::io_3dm_v2::prepare_native_3dm_document(bytes)
                .map_err(|e| AuditError::new("3dm_refused", e.to_string()))?;
            let used: BTreeSet<_> = g.instances.iter().map(|i| &i.definition.0).collect();
            Ok(ExchangeAudit::ThreeDm { layers: g.layers, object_count: g.objects.len(),
                definition_count: g.definitions.len(), authored_instance_count: g.instances.len(),
                repeated_authored_instances: g.instances.len() - used.len(), material_count: g.materials.len(),
                omitted_tables: g.source_omissions })
        }
    }
}

/// The provider must establish clear logical provenance; an enum is not proof
/// of that provenance. This wrapper never opens an original DWG or infers units.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct LogicalDwgInput {
    pub admission: PublicAdmission,
    pub version: String,
    pub source_insunits: u16,
    pub handles: Vec<u8>,
    pub objects: Vec<u8>,
}
#[derive(Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum PublicAdmission {
    VerifiedUnprotected,
    Protected,
    Unverified,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct LogicalDwgAudit {
    scope: &'static str,
    whole_file_supported: bool,
    version: String,
    source_insunits: u16,
    complete_supplied_directory: bool,
    layers: Vec<DwgLayer>,
    exact_entity_count: usize,
    exact_curve_count: usize,
    excluded: Vec<DwgExclusion>,
    unindexed_object_bytes: usize,
    unindexed_ranges: Vec<[usize; 2]>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct DwgLayer {
    handle: String,
    name: String,
    flags: u16,
    color_index: u16,
}
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct DwgExclusion {
    handle: String,
    object_type: u16,
    reason: &'static str,
    related_layer_handle: Option<String>,
    byte_range: [usize; 2],
}

pub(crate) fn inspect_logical(input: &LogicalDwgInput) -> Result<LogicalDwgAudit, AuditError> {
    match input.admission {
        PublicAdmission::Protected => {
            return Err(AuditError::new(
                "protected_input",
                "Protected sections are not admitted.",
            ))
        }
        PublicAdmission::Unverified => {
            return Err(AuditError::new(
                "unverified_input",
                "Public unprotected logical provenance is required.",
            ))
        }
        PublicAdmission::VerifiedUnprotected => {}
    }
    bounded(input.handles.len().saturating_add(input.objects.len()))?;
    let version = DwgVersion::try_from(input.version.as_bytes())
        .map_err(|_| AuditError::new("dwg_version", "Expected AC1024, AC1027 or AC1032."))?;
    let inv = inspect_plain_logical_directory(
        PlainLogicalDirectoryInput {
            admission: LogicalAdmission::VerifiedUnprotected,
            version,
            handles: &input.handles,
            objects: &input.objects,
            source_insunits: Some(input.source_insunits),
        },
        DwgUnitsPolicy::RequireInsunits,
    )
    .map_err(|e| {
        use tomo_cad::dwg_native::object_directory::LogicalDirectoryError as E;
        let code = match e {
            E::WholeFileNotSupported => "whole_dwg_unsupported",
            E::ResourceLimit => "dwg_resource_limit",
            E::UnitsRequired | E::UnsupportedInsunits(_) => "dwg_units",
            _ => "dwg_directory_refused",
        };
        AuditError::new(code, format!("{e:?}"))
    })?;
    Ok(LogicalDwgAudit {
        scope: "Supplied public logical Handles/Objects only; no original file or block occurrence reconstruction.",
        whole_file_supported: false, version: input.version.clone(), source_insunits: input.source_insunits,
        complete_supplied_directory: inv.is_complete(), exact_entity_count: inv.selected.entities.len(),
        exact_curve_count: inv.selected.entities.iter().map(|e| e.curves.len()).sum(),
        layers: inv.selected.layers.into_values().map(|l| DwgLayer { handle: l.handle.to_string(),
            name: l.name, flags: l.flags, color_index: l.color_index }).collect(),
        excluded: inv.excluded.into_iter().map(|x| DwgExclusion { handle: x.handle.to_string(),
            object_type: x.object_type, reason: x.reason, related_layer_handle: x.related_layer_handle.map(|h| h.to_string()),
            byte_range: [x.byte_range.start, x.byte_range.end] }).collect(),
        unindexed_object_bytes: inv.coverage.unindexed_bytes,
        unindexed_ranges: inv.unindexed.into_iter().map(|r| [r.start, r.end]).collect(),
    })
}

#[cfg(test)]
#[path = "cad_diagnostics_tests.rs"]
mod tests;
