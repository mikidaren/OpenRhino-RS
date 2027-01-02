//! Shared document transport for the exact v2 Rust kernel. The host owns one
//! registry; creation, edits, history and previews stay in KernelSessionV2.
//! Cold staging accepts native Rust history checkpoints and bounded legacy replay, not portable
//! kernel snapshots or implicit legacy migration.
use crate::profile_v2::{prepare_planar_srf_v2, prepare_profile_extrusion_v2};
use crate::session_v2_checkpoint::{JournaledSessionV2, ReplayErrorV2, MAX_ARCHIVE_BYTES};
use serde::{Deserialize, Serialize};
use serde_json::value::RawValue;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use tomo_geom::Vec3;
use tomo_nurbs::{ControlPoint, NurbsCurve};
use tomo_nurbs::brep::v2::{
    command::{EntityIdV2, KernelChangeV2, KernelCommandV2, KernelEntityV2, KernelMutationReceiptKindV2, KernelOutputV2, KernelReplyV2, PreviewLeaseV2},
    session::{KernelSessionErrorV2, KernelSessionV2},
    sweep_extrude::create_loft,
    tessellate, BodyId, Curve3D, ShellKind,
};

#[path = "session_v2_reviewed_dxf.rs"]
mod reviewed_dxf;
#[path = "session_v2_blueprint_topology_visual.rs"]
mod blueprint_topology_visual;
#[path = "session_v2_document_graph.rs"]
mod document_graph;
#[path = "session_v2_display_pages.rs"]
mod display_pages;
#[path = "session_v2_wall_parameters.rs"]
mod wall_parameters;
#[path = "session_v2_exchange.rs"]
mod exchange;
#[path = "session_v2_mass.rs"]
mod mass;
#[path = "session_v2_angle.rs"]
mod angle;
#[path = "session_v2_curve_length.rs"]
mod curve_length;
#[path = "session_v2_face_query.rs"]
mod face_query;
#[path = "session_v2_native_preview_display.rs"]
mod native_preview_display;
pub use native_preview_display::preview_display_views;
use angle::AnglePointV2;
use tomo_nurbs::brep::v2::workbench_quantities::{self, MeasureScope};

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum PointMeasurement {
    Distance { start: AnglePointV2, end: AnglePointV2 },
    Angle { from1: AnglePointV2, to1: AnglePointV2, from2: AnglePointV2, to2: AnglePointV2 },
}
#[path = "session_v2_translated_copy.rs"]
mod translated_copy;
#[cfg(not(target_arch = "wasm32"))]
#[path = "session_v2_native_project.rs"]
pub mod native_project;
#[cfg(not(target_arch = "wasm32"))]
#[path = "session_v2_native_review_pin.rs"]
pub mod native_review_pin;

const PROTOCOL: u16 = 2;
const MAX_SAFE_REVISION: u64 = (1_u64 << 53) - 1;
const MAX_OPEN_DOCUMENTS: usize = 64;
const MAX_DOCUMENT_INCARNATIONS: usize = 16_384;
const MAX_PREVIEW_OUTPUTS: usize = 256;
const MAX_PENDING_DXF_BYTES: usize = 64 * 1024 * 1024;
const MAX_PREVIEW_DISPLAY_POINTS: usize = 350_000;

/// A document ID identifies one incarnation, not a saved filename or model
/// ID. Never reuse it after close or across host restarts with pending calls.
#[derive(Default)]
pub struct KernelDocumentRegistryV2 {
    open: BTreeMap<String, JournaledSessionV2>,
    retired: BTreeSet<String>,
    pending_dxf: BTreeMap<String,reviewed_dxf::Pending>,
}

struct PreviewEntityIds(Vec<EntityIdV2>);

impl<'de> Deserialize<'de> for PreviewEntityIds {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct Ids;
        impl<'de> serde::de::Visitor<'de> for Ids {
            type Value = PreviewEntityIds;
            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("1 to 256 staged preview entity IDs")
            }
            fn visit_seq<A: serde::de::SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                let mut ids = Vec::new();
                while let Some(id) = seq.next_element::<EntityIdV2>()? {
                    if ids.len() == MAX_PREVIEW_OUTPUTS {
                        return Err(serde::de::Error::custom("preview entity ID limit"));
                    }
                    ids.push(id);
                }
                if ids.is_empty() {
                    return Err(serde::de::Error::custom("empty preview entity IDs"));
                }
                Ok(PreviewEntityIds(ids))
            }
        }
        d.deserialize_seq(Ids)
    }
}

#[derive(Deserialize)]
#[serde(
    tag = "op",
    rename_all = "snake_case",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
enum Request {
    Open {
        protocol_version: u16,
        document_id: String,
    },
    StageOpen {
        protocol_version: u16,
        document_id: String,
        archive: String,
    },
    Checkpoint {
        protocol_version: u16,
        document_id: String,
        expected_revision: u64,
    },
    ExtrudeProfile {
        protocol_version: u16,
        document_id: String,
        expected_revision: u64,
        #[serde(rename = "profile")]
        _profile: serde::de::IgnoredAny,
    },
    PlanarSrf {
        protocol_version: u16,
        document_id: String,
        expected_revision: u64,
        #[serde(rename = "profile")]
        _profile: serde::de::IgnoredAny,
    },
    LoftSections {
        protocol_version: u16,
        document_id: String,
        expected_revision: u64,
        #[serde(rename = "loft")]
        _loft: serde::de::IgnoredAny,
    },
    ReviewDxf {protocol_version:u16, document_id:String, expected_revision:u64, source:String, options:reviewed_dxf::Options},
    DiscardDxf {protocol_version:u16, document_id:String, expected_revision:u64, review:DxfAcceptance},
    AcceptDxf {protocol_version:u16, document_id:String, expected_revision:u64, review:DxfAcceptance},
    PrepareSurfaceFeature {
        protocol_version: u16,
        document_id: String,
        expected_revision: u64,
        #[serde(rename = "feature")]
        _feature: serde::de::IgnoredAny,
    },
    CopyBodiesTranslated {
        protocol_version: u16,
        document_id: String,
        expected_revision: u64,
        transfers: Vec<translated_copy::Transfer>,
    },
    BakeBlueprintExact {
        protocol_version: u16,
        document_id: String,
        expected_revision: u64,
        #[serde(rename = "blueprint")]
        _blueprint: serde::de::IgnoredAny,
    },
    ExportExact {
        protocol_version: u16,
        document_id: String,
        expected_revision: u64,
        export: exchange::ExportRequest,
    },
    QueryCardinalFaceHit {
        protocol_version: u16,
        document_id: String,
        expected_revision: u64,
        view: face_query::CardinalView,
        near_world: face_query::RayPoint,
        far_world: face_query::RayPoint,
        display: face_query::Display,
    },
    QueryOffsetPreviewSide {
        protocol_version: u16,
        document_id: String,
        expected_revision: u64,
        preview_lease: PreviewLeaseV2,
        source: EntityIdV2,
        pick: [f64; 2],
    },
    QuerySubdConversionQuality {
        protocol_version:u16,
        document_id:String,
        expected_revision:u64,
        conversion:tomo_nurbs::brep::v2::extra_subd_ops::ExtraSubdOpV2,
        output_prefix:String,
    },
    QueryControlLattice {
        protocol_version: u16,
        document_id: String,
        expected_revision: u64,
        entity_ids: PreviewEntityIds,
    },
    QuerySurfaceCurvature {
        protocol_version: u16,
        document_id: String,
        expected_revision: u64,
        body_ids: PreviewEntityIds,
        chord_tolerance: f64,
    },
    InspectDefinitionWallThickness {
        protocol_version: u16,
        document_id: String,
        expected_revision: u64,
        query: wall_parameters::Query,
    },
    InspectMassProperties {
        protocol_version: u16,
        document_id: String,
        expected_revision: u64,
        entity_id: Option<EntityIdV2>,
        scope: Option<MeasureScope>,
        measurement: Option<PointMeasurement>,
    },
    MeasureAngle {
        protocol_version: u16,
        document_id: String,
        expected_revision: u64,
        from1: AnglePointV2,
        to1: AnglePointV2,
        from2: AnglePointV2,
        to2: AnglePointV2,
    },
    MeasureCurveLength {
        protocol_version: u16,
        document_id: String,
        expected_revision: u64,
        entity_id: EntityIdV2,
    },
    Execute {
        protocol_version: u16,
        document_id: String,
        expected_revision: u64,
        command: KernelCommandV2,
        delta_chord_tolerance: Option<f64>,
        copy_receipt_id: Option<String>,
        mutation_receipt_id: Option<String>,
    },
    ReadMutationReceipt {
        protocol_version: u16,
        document_id: String,
        expected_revision: u64,
        mutation_receipt_id: String,
        mutation_kind: KernelMutationReceiptKindV2,
        #[serde(default)]
        include_topology: bool,
    },
    ReadCopyReceipt {
        protocol_version: u16,
        document_id: String,
        expected_revision: u64,
        copy_receipt_id: String,
        #[serde(default)]
        include_topology: bool,
    },
    ReadDisplayIndex {
        protocol_version: u16,
        document_id: String,
        expected_revision: u64,
    },
    ReadDisplayPage {
        protocol_version: u16,
        document_id: String,
        expected_revision: u64,
        chord_tolerance: f64,
        entity_ids: Vec<EntityIdV2>,
        definition_object_ids: Vec<tomo_nurbs::brep::v2::session_document::DocumentIdV2>,
    },
    Read {
        protocol_version: u16,
        document_id: String,
        expected_revision: u64,
        chord_tolerance: f64,
        entity_id: Option<EntityIdV2>,
        entity_ids: Option<PreviewEntityIds>,
        pencil: Option<KernelCommandV2>,
        box_draft: Option<KernelCommandV2>,
        creation_draft: Option<KernelCommandV2>,
        preview_lease: Option<PreviewLeaseV2>,
        base_revision: Option<u64>,
        base_chord_tolerance: Option<f64>,
        base_graph_patch_version: Option<u16>,
    },
    Close {
        protocol_version: u16,
        document_id: String,
        expected_revision: u64,
    },
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DxfAcceptance {token:String}

impl Request {
    fn header(&self) -> (u16, &str, Option<u64>) {
        match self {
            Self::Open { protocol_version, document_id }
            | Self::StageOpen { protocol_version, document_id, .. } => (*protocol_version, document_id, None),
            Self::Execute { protocol_version, document_id, expected_revision, .. }
            | Self::ReadCopyReceipt { protocol_version, document_id, expected_revision, .. }
            | Self::ReadMutationReceipt { protocol_version, document_id, expected_revision, .. }
            | Self::Checkpoint { protocol_version, document_id, expected_revision }
            | Self::ExtrudeProfile { protocol_version, document_id, expected_revision, .. }
            | Self::PlanarSrf { protocol_version, document_id, expected_revision, .. }
            | Self::LoftSections { protocol_version, document_id, expected_revision, .. }
            | Self::ReviewDxf {protocol_version,document_id,expected_revision,..}
            | Self::DiscardDxf {protocol_version,document_id,expected_revision,..}
            | Self::AcceptDxf {protocol_version,document_id,expected_revision,..}
            | Self::PrepareSurfaceFeature { protocol_version, document_id, expected_revision, .. }
            | Self::CopyBodiesTranslated { protocol_version, document_id, expected_revision, .. }
            | Self::BakeBlueprintExact { protocol_version, document_id, expected_revision, .. }
            | Self::ExportExact { protocol_version, document_id, expected_revision, .. }
            | Self::QuerySubdConversionQuality { protocol_version, document_id, expected_revision, .. }
            | Self::QueryControlLattice { protocol_version, document_id, expected_revision, .. }
            | Self::QuerySurfaceCurvature { protocol_version, document_id, expected_revision, .. }
            | Self::InspectDefinitionWallThickness { protocol_version, document_id, expected_revision, .. }
            | Self::InspectMassProperties { protocol_version, document_id, expected_revision, .. }
            | Self::QueryOffsetPreviewSide { protocol_version, document_id, expected_revision, .. }
            | Self::QueryCardinalFaceHit { protocol_version, document_id, expected_revision, .. }
            | Self::MeasureAngle { protocol_version, document_id, expected_revision, .. }
            | Self::MeasureCurveLength { protocol_version, document_id, expected_revision, .. }
            | Self::ReadDisplayIndex {protocol_version,document_id,expected_revision}
            | Self::ReadDisplayPage {protocol_version,document_id,expected_revision,..}
            | Self::Read { protocol_version, document_id, expected_revision, .. }
            | Self::Close { protocol_version, document_id, expected_revision } => {
                (*protocol_version, document_id, Some(*expected_revision))
            }
        }
    }
}

fn failure(document_id: Option<&str>, revision: Option<u64>, code: &str, message: &str) -> Value {
    let mut error = json!({
        "protocolVersion": PROTOCOL, "ok": false, "error": {"code": code, "message": message},
    });
    if let Some(id) = document_id {
        error["documentId"] = json!(id);
    }
    if let Some(n) = revision {
        error["revision"] = json!(n);
    }
    error
}

fn success(id: &str, revision: u64, result: Value) -> Value {
    let mut reply = json!({
        "protocolVersion": PROTOCOL, "documentId": id, "ok": true,
        "revision": revision,
    });
    // Move the already-built value instead of serializing it into another
    // Value tree. A full display/graph or checkpoint can be tens of MiB.
    reply["result"] = result;
    reply
}

#[derive(Serialize)]
struct CopySummaryChange<'a> {
    upserted: &'a [EntityIdV2],
    removed: &'a [EntityIdV2],
    document_changed: bool,
    document_upserted: &'a [tomo_nurbs::brep::v2::session_document::DocumentIdV2],
    document_removed: &'a [tomo_nurbs::brep::v2::session_document::DocumentIdV2],
}

fn compact_copy_result(op: &str, receipt_id: &str, reply: &KernelReplyV2) -> Value {
    let change = match &reply.output {
        KernelOutputV2::Edited { change: KernelChangeV2 {
            upserted, removed, document_changed, document_upserted, document_removed, ..
        } } => Some(CopySummaryChange {
            upserted, removed, document_changed: *document_changed, document_upserted, document_removed,
        }),
        _ => None,
    };
    let output = match change {
        Some(change) => json!({"kind":"edited","change":change}),
        None => json!({"kind":"unchanged"}),
    };
    json!({
        "op":op,
        "copyReceipt":{"id":receipt_id,"revision":reply.revision,"topology":"on_demand"},
        "reply":{"base_revision":reply.base_revision,"revision":reply.revision,"output":output},
    })
}

fn mutation_receipt_result(
    op: &str, id: &str, kind: KernelMutationReceiptKindV2,
    reply: &KernelReplyV2, include_topology: bool,
) -> Value {
    let mut wire = json!(reply);
    let edited = matches!(&reply.output, KernelOutputV2::Edited { .. });
    if edited && !include_topology {
        if let Some(change) = wire["output"]["change"].as_object_mut() {
            change.remove("topology");
        }
    }
    let mut result = json!({"op":op,"reply":wire});
    if edited {
        result["mutationReceipt"] = json!({"id":id,"kind":kind,"revision":reply.revision,
            "topology":if include_topology {"included"} else {"on_demand"}});
    }
    result
}

fn valid_receipt_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 &&
        id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

fn kernel_failure(id: &str, revision: u64, e: &KernelSessionErrorV2) -> Value {
    let code = match e {
        KernelSessionErrorV2::InvalidId(_) => "invalidIdentifier",
        KernelSessionErrorV2::DuplicateEntity(_) => "duplicateEntity",
        KernelSessionErrorV2::RetiredTopology(_) => "retiredTopology",
        KernelSessionErrorV2::MissingEntity(_) => "missingEntity",
        KernelSessionErrorV2::NotABody(_) => "notABody",
        KernelSessionErrorV2::StaleRevision { .. } => "staleRevision",
        KernelSessionErrorV2::PreviewOwned => "previewOwned",
        KernelSessionErrorV2::StalePreview => "stalePreview",
        KernelSessionErrorV2::NotPreviewable => "notPreviewable",
        KernelSessionErrorV2::PreviewUnchanged => "previewUnchanged",
        KernelSessionErrorV2::NoUndo => "noUndo",
        KernelSessionErrorV2::NoRedo => "noRedo",
        KernelSessionErrorV2::CounterExhausted => "counterExhausted",
        KernelSessionErrorV2::Geometry(_) => "geometryRejected",
    };
    failure(Some(id), Some(revision), code, &e.to_string())
}

#[derive(Deserialize)]
struct AnalyticProfileBytes<'a> {
    #[serde(borrow)]
    profile: &'a RawValue,
}

#[derive(Deserialize)]
struct SurfaceFeatureBytes<'a> {
    #[serde(borrow)]
    feature: &'a RawValue,
}

#[derive(Deserialize)]
struct LoftBytes<'a> {
    #[serde(borrow)]
    loft: &'a RawValue,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct LoftInput {
    body_id: BodyId,
    sections: Vec<LoftSection>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct LoftSection {
    degree: usize,
    knots: Vec<f64>,
    control_points: Vec<LoftControlPoint>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LoftControlPoint {
    position: [f64; 3],
    weight: f64,
}

fn prepare_loft(raw: &str) -> Result<KernelCommandV2, String> {
    const MAX_INPUT_BYTES: usize = 64 * 1024;
    const MAX_SECTIONS: usize = 8;
    const MAX_POINTS: usize = 48;
    const MAX_DEGREE: usize = 7;
    const TOLERANCE_METRES: f64 = 1e-8;
    if raw.len() > MAX_INPUT_BYTES {
        return Err("Exact Loft exceeds its 64 KiB input limit.".into());
    }
    let LoftInput { body_id, sections } = serde_json::from_str(raw).map_err(|e| e.to_string())?;
    if !(2..=MAX_SECTIONS).contains(&sections.len()) {
        return Err("Exact Loft requires 2–8 explicit open sections.".into());
    }
    let sections = sections.into_iter().map(|section| {
        if !(1..=MAX_DEGREE).contains(&section.degree)
            || !(2..=MAX_POINTS).contains(&section.control_points.len())
            || section.knots.len() != section.control_points.len() + section.degree + 1
        {
            return Err("Exact Loft section has invalid degree, control point count, or full knot count.".into());
        }
        let points = section.control_points.into_iter().map(|cp| {
            let [x, y, z] = cp.position;
            ControlPoint::new(Vec3::new(x, y, z), cp.weight)
        }).collect();
        NurbsCurve::new(section.degree, section.knots, points, false).map_err(|e| e.to_string())
    }).collect::<Result<Vec<_>, String>>()?;
    let body = create_loft(body_id, &sections, TOLERANCE_METRES).map_err(|e| e.to_string())?;
    if body.shells.len() != 1 || body.shells[0].kind != ShellKind::Open {
        return Err("Exact Loft did not produce the expected open surface shell.".into());
    }
    let archive = serde_json::to_string(&body).map_err(|e| e.to_string())?;
    // Use the existing strict BRep import for one CAS mutation and the same
    // replay record as native/worker edits. The loft never becomes a solid.
    Ok(KernelCommandV2::ImportBrep { archive })
}

fn checkpoint_failure(doc: &str, rev: Option<u64>, err: &ReplayErrorV2) -> Value {
    let code = match err {
        ReplayErrorV2::UnsupportedArchive => "unsupportedCheckpoint",
        ReplayErrorV2::InvalidArchive => "invalidCheckpoint",
        ReplayErrorV2::IncompatibleRevision(_) => "checkpointIncompatible",
        ReplayErrorV2::Unavailable => "checkpointUnavailable",
    };
    failure(Some(doc), rev, code, &err.to_string())
}

/// Transport-neutral strict JSON command entry. Commands are deserialized
/// directly from input text to retain serde duplicate-field checks.
pub fn run_session_command_v2(registry: &mut KernelDocumentRegistryV2, input: &str) -> String {
    // Reject oversized wire input before serde allocates its nested archive.
    if input.len() > 2 * MAX_ARCHIVE_BYTES + 4_096 {
        return failure(None, None, "requestTooLarge", "Exact request exceeds the transport byte limit").to_string();
    }
    match serde_json::from_str::<Request>(input) {
        Ok(request) => registry.dispatch(request, input),
        Err(e) => failure(None, None, "invalidRequest", &e.to_string()),
    }
    .to_string()
}

impl KernelDocumentRegistryV2 {
    fn dispatch(&mut self, request: Request, input: &str) -> Value {
        let (version, id, expected) = request.header();
        if version != PROTOCOL {
            return failure(None, None, "unsupportedProtocol", "Expected protocolVersion 2");
        }
        if id.len() > 128 || id.trim().is_empty() || id.chars().any(char::is_control) {
            return failure(None, None, "invalidDocumentId", "Invalid document incarnation ID");
        }
        if expected.is_some_and(|n| n > MAX_SAFE_REVISION) {
            return failure(Some(id), None, "invalidRevision", "Revision exceeds the safe wire range");
        }
        if matches!(request, Request::Open { .. } | Request::StageOpen { .. }) {
            if let Some(session) = self.open.get(id) {
                return failure(Some(id), Some(session.session().revision()), "documentAlreadyOpen", "Document incarnation already open");
            }
            if self.retired.contains(id) {
                return failure(Some(id), None, "documentRetired", "Do not reuse a retired incarnation ID");
            }
            if self.open.len() >= MAX_OPEN_DOCUMENTS
                || self.open.len() + self.retired.len() >= MAX_DOCUMENT_INCARNATIONS
            {
                return failure(Some(id), None, "documentCapacity", "Document registry capacity reached");
            }
            let (session, op) = match &request {
                Request::Open { .. } => match JournaledSessionV2::new(id) {
                    Ok(session) => (session, "open"),
                    Err(e) => return kernel_failure(id, 0, &e),
                },
                Request::StageOpen { archive, .. } => match JournaledSessionV2::restore(id, archive) {
                    Ok(session) => (session, "stage_open"),
                    Err(e) => return checkpoint_failure(id, None, &e),
                },
                _ => unreachable!("only open operations own a vacant slot"),
            };
            let revision = session.session().revision();
            self.open.insert(id.to_owned(), session);
            return success(id, revision, json!({"op": op}));
        }
        let Some(session) = self.open.get_mut(id) else {
            return failure(Some(id), None, "documentNotOpen", "Document incarnation is not open");
        };
        let revision = session.session().revision();
        #[cfg(not(target_arch = "wasm32"))]
        // Make2D borrows only the pinned session and returns derived drawing bytes.
        // Never route an arbitrary export or editing command through this read exemption.
        if session.managed && !matches!(request,
            Request::Read { .. } | Request::ReadDisplayIndex { .. } | Request::ReadDisplayPage { .. } | Request::Checkpoint { .. } | Request::QueryCardinalFaceHit { .. }
            | Request::QueryOffsetPreviewSide { .. } | Request::InspectDefinitionWallThickness { .. } | Request::InspectMassProperties { .. }
            | Request::QuerySubdConversionQuality { .. }
            | Request::QueryControlLattice { .. }
            | Request::QuerySurfaceCurvature { .. }
            | Request::ExportExact { export: exchange::ExportRequest::Make2d(_) | exchange::ExportRequest::Rhino { .. } | exchange::ExportRequest::Step { .. } | exchange::ExportRequest::Ifc { .. } | exchange::ExportRequest::Skp { .. } | exchange::ExportRequest::PrepareImport { .. }, .. }
        ) {
            return failure(Some(id), Some(revision), "nativeProjectAuthorityRequired",
                "Managed exact projects accept mutations only through the bound native authority");
        }
        #[cfg(not(target_arch = "wasm32"))]
        if session.native_preview_is_live()
            && matches!(&request, Request::Close { .. } | Request::Execute {
                command: KernelCommandV2::Preview { .. } | KernelCommandV2::CommitPreview { .. }
                    | KernelCommandV2::CancelPreview { .. },
                ..
            })
        {
            return failure(Some(id), Some(revision), "nativeProjectAuthorityRequired",
                "This exact draft can only be replaced, committed, or cancelled by its native authority");
        }
        if let Some(n) = expected.filter(|n| *n != revision) {
            return kernel_failure(id, revision, &KernelSessionErrorV2::StaleRevision {
                expected: n, actual: revision,
            });
        }
        // Preserve the correlation ID without borrowing the moved request.
        let id = id.to_owned();
        match request {
            Request::Checkpoint { .. } => match session.checkpoint() {
                Ok(archive) => {
                    let mut result=json!({"op":"checkpoint"});
                    result["archive"]=Value::String(archive);
                    success(&id,revision,result)
                },
                Err(e) => checkpoint_failure(&id, Some(revision), &e),
            },
            Request::ExtrudeProfile { expected_revision, .. } => {
                // Internally tagged serde enums buffer fields. Recover the
                // original bytes without Value, retaining nested duplicate keys.
                let raw = match serde_json::from_str::<AnalyticProfileBytes>(input) {
                    Ok(raw) => raw.profile,
                    Err(e) => return failure(Some(&id), Some(revision), "profileRejected", &e.to_string()),
                };
                let command = match prepare_profile_extrusion_v2(raw.get()) {
                    Ok(command) => command,
                    Err(e) => return failure(Some(&id), Some(revision), "profileRejected", &e),
                };
                match session.execute_at(expected_revision, command) {
                    Ok(reply) => success(&id, reply.revision, json!({"op": "extrude_profile", "reply": reply})),
                    Err(e) => kernel_failure(&id, revision, &e),
                }
            }
            Request::PlanarSrf { expected_revision, .. } => {
                let raw = match serde_json::from_str::<AnalyticProfileBytes>(input) {
                    Ok(raw) => raw.profile,
                    Err(e) => return failure(Some(&id), Some(revision), "profileRejected", &e.to_string()),
                };
                let command = match prepare_planar_srf_v2(raw.get()) {
                    Ok(command) => command,
                    Err(e) => return failure(Some(&id), Some(revision), "profileRejected", &e),
                };
                match session.execute_at(expected_revision, command) {
                    Ok(reply) => success(&id, reply.revision, json!({"op": "planar_srf", "reply": reply})),
                    Err(e) => kernel_failure(&id, revision, &e),
                }
            }
            Request::LoftSections { expected_revision, .. } => {
                let raw = match serde_json::from_str::<LoftBytes>(input) {
                    Ok(raw) => raw.loft,
                    Err(e) => return failure(Some(&id), Some(revision), "loftRejected", &e.to_string()),
                };
                let command = match prepare_loft(raw.get()) {
                    Ok(command) => command,
                    Err(e) => return failure(Some(&id), Some(revision), "loftRejected", &e),
                };
                match session.execute_at(expected_revision, command) {
                    Ok(reply) => success(&id, reply.revision, json!({"op": "loft_sections", "reply": reply})),
                    Err(e) => kernel_failure(&id, revision, &e),
                }
            }
            Request::ReviewDxf { source,options,.. }=>{
                self.pending_dxf.remove(&id);
                match reviewed_dxf::prepare(&id,session.session(),&source,options){
                    Ok((pending,summary))=>{
                        if self.pending_dxf.values().map(|p|p.cost).sum::<usize>().saturating_add(pending.cost)>MAX_PENDING_DXF_BYTES{
                            return failure(Some(&id),Some(revision),"dxfReviewBusy","Finish or cancel another native DXF review.");
                        }
                        self.pending_dxf.insert(id.clone(),pending);success(&id,revision,json!({"op":"review_dxf","summary":summary}))}
                    Err(e)=>failure(Some(&id),Some(revision),"dxfReviewRejected",&e),
                }
            }
            Request::DiscardDxf {review,..}=>{
                if self.pending_dxf.get(&id).is_some_and(|p|p.token==review.token){self.pending_dxf.remove(&id);}
                success(&id,revision,json!({"op":"discard_dxf"}))
            }
            Request::AcceptDxf {review,..}=>{
                if !self.pending_dxf.get(&id).is_some_and(|p|p.token==review.token){
                    return failure(Some(&id),Some(revision),"staleDxfReview","Choose and review the DXF again.");
                }
                let p=self.pending_dxf.remove(&id).expect("matched pending DXF");
                match reviewed_dxf::accept(session,p){
                    Ok(reply)=>success(&id,reply.revision,json!({"op":"accept_dxf","reply":reply})),
                    Err(e)=>failure(Some(&id),Some(revision),"dxfReviewRejected",&e),
                }
            }
            Request::PrepareSurfaceFeature { .. } => {
                let raw = match serde_json::from_str::<SurfaceFeatureBytes>(input) {
                    Ok(raw) if raw.feature.get().len() <= 4096 => raw.feature,
                    _ => return failure(Some(&id), Some(revision), "surfaceFeatureRejected", "Invalid exact surface feature input"),
                };
                match crate::surface_feature_v2::prepare_surface_feature(session.session(), raw.get()) {
                    Ok(command) => success(&id, revision, json!({"op": "prepare_surface_feature", "command": command})),
                    Err(e) => failure(Some(&id), Some(revision), "surfaceFeatureRejected", &e),
                }
            }
            Request::CopyBodiesTranslated { expected_revision, transfers, .. } => {
                let command = match translated_copy::prepare(session.session(), transfers) {
                    Ok(command) => command,
                    Err(e) => return failure(Some(&id), Some(revision), "translatedCopyRejected", &e),
                };
                match session.execute_at(expected_revision, command) {
                    Ok(reply) => success(&id, reply.revision, json!({"op":"copy_bodies_translated","reply":reply})),
                    Err(e) => kernel_failure(&id, revision, &e),
                }
            }
            Request::BakeBlueprintExact { expected_revision, .. } => {
                #[derive(Deserialize)]
                struct BlueprintBytes<'a> {
                    #[serde(borrow)]
                    blueprint: &'a RawValue,
                }
                let raw=match serde_json::from_str::<BlueprintBytes>(input) {
                    Ok(raw) => raw.blueprint,
                    Err(e) => return failure(Some(&id), Some(revision), "blueprintRejected", &e.to_string()),
                };
                match session.bake_blueprint_exact(expected_revision, raw.get()) {
                    Ok(reply) => success(&id, reply.revision, json!({"op":"bake_blueprint_exact","reply":reply})),
                    Err(e) => failure(Some(&id), Some(revision), "blueprintRejected", &e),
                }
            }
            Request::ExportExact { export, .. } => {
                match exchange::export_exact(session.session(), export) {
                    Ok(receipt) => success(&id, revision, receipt),
                    Err(e) => failure(Some(&id), Some(revision), e.code, &e.message),
                }
            }
            Request::QueryCardinalFaceHit {
                expected_revision, view, near_world, far_world, display, ..
            } => success(&id, revision, face_query::query(session.session(), &id, expected_revision, view, near_world, far_world, display)),
            Request::QueryOffsetPreviewSide { preview_lease, source, pick, .. } => {
                match session.session().query_offset_preview_side(&preview_lease, &source, pick) {
                    Ok(side) => success(&id, revision, json!({"op":"query_offset_preview_side","side":side,
                        "source":source,"pick":pick,"previewLease":preview_lease})),
                    Err(e) => kernel_failure(&id, revision, &e),
                }
            }
            Request::QuerySubdConversionQuality { conversion,output_prefix,.. } => {
                let get_body=|body_id:&BodyId|session.session().body(&EntityIdV2::from(body_id)).cloned().map_err(|e|
                    tomo_nurbs::brep::v2::BrepV2Error::InvalidParameter{field:"subd",reason:e.to_string()});
                match tomo_nurbs::brep::v2::extra_subd_ops::conversion_quality(&conversion,&output_prefix,get_body){
                    Ok(rows)=>success(&id,revision,json!({"op":"query_subd_conversion_quality","rows":rows})),
                    Err(e)=>failure(Some(&id),Some(revision),"subdConversion", &e.to_string()),
                }
            }
            Request::QueryControlLattice { entity_ids, .. } => {
                let lattices: Vec<_> = entity_ids.0.iter().filter_map(|id| session.session().entity(id))
                    .flat_map(tomo_nurbs::brep::v2::control_lattice::read_control_lattices).collect();
                success(&id, revision, json!({"op":"query_control_lattice","lattices":lattices}))
            }
            Request::QuerySurfaceCurvature { body_ids, chord_tolerance, .. } => {
                if !chord_tolerance.is_finite() || chord_tolerance <= 0.0 {
                    return failure(Some(&id),Some(revision),"invalidTolerance","Use a positive chord tolerance for surface analysis");
                }
                let mut bodies=Vec::new();
                for body_id in body_ids.0 {
                    let Ok(body)=session.session().body(&body_id) else {continue;};
                    if tomo_nurbs::brep::v2::native_subd::candidate(body){continue;}
                    let tolerance=adaptive_body_display_tolerance(body,chord_tolerance);
                    let Ok(display)=tessellate::tessellate(body,tolerance) else {continue;};
                    if let Some(principal)=tessellate::curvature::principal_at_display_vertices(body,&display,tolerance) {
                        bodies.push(json!({"bodyId":body_id,"vertexCount":display.mesh.positions.len(),"principal":principal}));
                    }
                }
                success(&id,revision,json!({"op":"query_surface_curvature","bodies":bodies}))
            }
            Request::InspectDefinitionWallThickness { query, .. } => {
                match wall_parameters::inspect(session.session(), query) {
                    Ok(state) => success(&id, revision, json!({"op":"inspect_definition_wall_thickness","state":state})),
                    Err(e) => failure(Some(&id), Some(revision), "wallControlUnavailable", &e),
                }
            }
            Request::InspectMassProperties { entity_id, scope, measurement, .. } => {
                match (entity_id, scope, measurement) {
                    (Some(entity_id), None, None) => match session.session().body(&entity_id) {
                        Ok(body) => success(&id, revision, mass::inspect(&entity_id.0, body)),
                        Err(e) => kernel_failure(&id, revision, &e),
                    },
                    (None, None, Some(measurement)) => {
                        let result = match measurement {
                            PointMeasurement::Distance { start, end } => workbench_quantities::point_distance(start.0, end.0)
                                .map(|metres| json!({"kind":"distance","metres":metres})),
                            PointMeasurement::Angle { from1, to1, from2, to2 } => angle::measure_angle_v2(from1,to1,from2,to2)
                                .map(|m|json!({"kind":"angle","radians":m.radians,"degrees":m.degrees})),
                        };
                        match result {
                            Some(measurement) => success(&id, revision, json!({"op":"inspect_mass_properties","measurement":measurement})),
                            None => failure(Some(&id), Some(revision), "measurementRejected", "Pick finite points and two nonzero directions for an angle"),
                        }
                    }
                    (None, scope, None) => success(&id, revision, json!({"op":"inspect_mass_properties","report":workbench_quantities::report(session.session(),scope.as_ref())})),
                    _ => failure(Some(&id), Some(revision), "ambiguousMeasurement", "Choose a single quantity query or a point measurement"),
                }
            }
            Request::MeasureAngle { from1, to1, from2, to2, .. } => {
                match angle::measure_angle_v2(from1, to1, from2, to2) {
                    Some(m) => success(&id, revision, json!({
                        "op":"measure_angle","radians":m.radians,"degrees":m.degrees,
                    })),
                    None => failure(Some(&id), Some(revision), "angleRejected", "Angle needs two representable nonzero directions"),
                }
            }
            Request::MeasureCurveLength { entity_id, .. } => {
                match session.session().entity(&entity_id) {
                    Some(KernelEntityV2::Curve { curve, .. }) => match curve_length::exact_curve_length_v2(curve) {
                        Ok(metres) => success(&id, revision, json!({
                            "op":"measure_curve_length","entityId":entity_id,"metres":metres,
                        })),
                        Err(e) => failure(Some(&id), Some(revision), "curveLengthUnsupported", &e.to_string()),
                    },
                    Some(_) => failure(Some(&id), Some(revision), "curveRequired", "Length needs a standalone exact curve"),
                    None => kernel_failure(&id, revision, &KernelSessionErrorV2::MissingEntity(entity_id)),
                }
            }
            Request::ReadMutationReceipt {
                expected_revision, mutation_receipt_id, mutation_kind, include_topology, ..
            } => {
                if !valid_receipt_id(&mutation_receipt_id) {
                    return failure(Some(&id), Some(revision), "invalidMutationReceipt", "Invalid mutation receipt ID");
                }
                match session.mutation_receipt_at(expected_revision, &mutation_receipt_id, mutation_kind, include_topology) {
                    Some(reply) => success(&id, revision, mutation_receipt_result(
                        "read_mutation_receipt", &mutation_receipt_id, mutation_kind, &reply, include_topology)),
                    None => failure(Some(&id), Some(revision), "mutationReceiptUnavailable", "No matching committed mutation at this revision"),
                }
            }
            Request::ReadCopyReceipt { expected_revision, copy_receipt_id, include_topology, .. } => {
                if !valid_receipt_id(&copy_receipt_id) {
                    return failure(Some(&id), Some(revision), "invalidCopyReceipt", "Invalid copy receipt ID");
                }
                match session.copy_receipt_at(expected_revision, &copy_receipt_id, include_topology) {
                    Some(reply) if include_topology => success(&id, revision, json!({
                        "op":"read_copy_receipt",
                        "copyReceipt":{"id":copy_receipt_id,"revision":revision,"topology":"included"},
                        "reply":reply
                    })),
                    Some(reply) => success(&id, revision, compact_copy_result("read_copy_receipt", &copy_receipt_id, &reply)),
                    None => failure(Some(&id), Some(revision), "copyReceiptUnavailable", "No matching committed copy at this revision"),
                }
            }
            Request::Execute {
                expected_revision, command, delta_chord_tolerance, copy_receipt_id, mutation_receipt_id, ..
            } => {
                if delta_chord_tolerance.is_some_and(|t| !t.is_finite() || t <= 0.) {
                    return failure(Some(&id), Some(revision), "invalidTolerance", "Chord tolerance must be finite and positive");
                }
                if let Some(receipt_id) = mutation_receipt_id {
                    let Some(kind) = KernelMutationReceiptKindV2::for_command(&command).filter(|_| {
                        valid_receipt_id(&receipt_id) && copy_receipt_id.is_none() && delta_chord_tolerance.is_none()
                    }) else {
                        return failure(Some(&id), Some(revision), "invalidMutationReceipt",
                            "A compact mutation receipt requires a direct root batch or Undo/Redo and a valid operation ID");
                    };
                    return match session.execute_mutation_summary_at(expected_revision, command, receipt_id.clone(), kind) {
                        Ok(reply) => success(&id, reply.revision, mutation_receipt_result("execute", &receipt_id, kind, &reply, false)),
                        Err(e) => kernel_failure(&id, revision, &e),
                    };
                }
                if let Some(receipt_id) = copy_receipt_id {
                    if !valid_receipt_id(&receipt_id) || delta_chord_tolerance.is_some()
                        || !KernelSessionV2::supports_root_copy_summary(&command) {
                        return failure(Some(&id), Some(revision), "invalidCopyReceipt", "A compact receipt requires an exact copy or staged translation array and a valid operation ID");
                    }
                    return match session.execute_copy_summary_at(expected_revision, command, receipt_id.clone()) {
                        Ok(reply) => success(&id, reply.revision, compact_copy_result("execute", &receipt_id, &reply)),
                        Err(e) => kernel_failure(&id, revision, &e),
                    };
                }
                match session.execute_at(expected_revision, command) {
                    Ok(reply) => {
                        let mut result = json!({"op": "execute", "reply": reply});
                        // Same retained change set and display contract as an explicit read.
                        // A missing span or unbounded dirty set falls back to a full read.
                        if reply.revision != expected_revision {
                            if let Some(delta) = delta_chord_tolerance.and_then(|t| delta_read(session, expected_revision, t, false)) {
                                result["delta"] = delta;
                            }
                        }
                        success(&id, reply.revision, result)
                    },
                    Err(e) => kernel_failure(&id, revision, &e),
                }
            }
            Request::ReadDisplayIndex { .. } => match display_pages::index(session.session()) {
                Ok(result)=>success(&id,revision,result),
                Err(message)=>failure(Some(&id),Some(revision),"displayIndexInvalid",message),
            },
            Request::ReadDisplayPage { chord_tolerance,entity_ids,definition_object_ids,.. } => {
                if !chord_tolerance.is_finite() || chord_tolerance<=0. {
                    return failure(Some(&id),Some(revision),"invalidTolerance","Chord tolerance must be finite and positive");
                }
                match display_pages::page(session.session(),chord_tolerance,&entity_ids,&definition_object_ids) {
                    Ok(result)=>success(&id,revision,result),
                    Err(message)=>failure(Some(&id),Some(revision),"displayPageInvalid",&message),
                }
            },
            Request::Read {
                chord_tolerance, entity_id, entity_ids, pencil, box_draft, creation_draft, preview_lease, base_revision, base_chord_tolerance, base_graph_patch_version, ..
            } => {
                if !chord_tolerance.is_finite() || chord_tolerance <= 0. {
                    return failure(Some(&id), Some(revision), "invalidTolerance", "Chord tolerance must be finite and positive");
                }
                if box_draft.is_some() || creation_draft.is_some() {
                    if (box_draft.is_some() && creation_draft.is_some()) || entity_id.is_some() || entity_ids.is_some() || pencil.is_some() || preview_lease.is_some() || base_revision.is_some() || base_chord_tolerance.is_some() || base_graph_patch_version.is_some() {
                        return failure(Some(&id), Some(revision), "previewScopeRejected", "A detached creation draft read has its own scope");
                    }
                    let session = session.session();
                    let candidate = match (box_draft, creation_draft) {
                        (Some(command), None) => session.box_draft_candidate(command),
                        (None, Some(command)) => session.creation_draft_candidate(command),
                        _ => unreachable!("mixed or empty draft scope rejected above"),
                    };
                    let (entity, value) = match candidate {
                        Ok(candidate) => candidate,
                        Err(e) => return kernel_failure(&id, revision, &e),
                    };
                    let (undo_depth, redo_depth) = session.history_depths();
                    return success(&id, revision, json!({"op":"read","undoDepth":undo_depth,"redoDepth":redo_depth,"views":[display(&entity, &value, chord_tolerance)]}));
                }
                if let Some(stroke) = pencil {
                    if entity_id.is_some() || entity_ids.is_some() || preview_lease.is_some() || base_revision.is_some() || base_chord_tolerance.is_some() {
                        return failure(Some(&id), Some(revision), "previewScopeRejected", "A pencil read has its own scope");
                    }
                    let session = session.session();
                    let candidates = match session.pencil_candidates(stroke) {
                        Ok(rows) => rows,
                        Err(e) => return kernel_failure(&id, revision, &e),
                    };
                    let mut views = Vec::new();
                    let mut points = 0usize;
                    for (entity, value) in candidates {
                        let row = display(&entity, &value, chord_tolerance);
                        points += ["positions", "edges"].into_iter()
                            .map(|key| row["display"][key].as_array().map_or(0, Vec::len)).sum::<usize>();
                        if points > MAX_PREVIEW_DISPLAY_POINTS {
                            return failure(Some(&id), Some(revision), "previewDisplayBudget", "Preview outputs exceed the display point budget");
                        }
                        views.push(row);
                    }
                    let (undo_depth, redo_depth) = session.history_depths();
                    return success(&id, revision, json!({"op":"read","undoDepth":undo_depth,"redoDepth":redo_depth,"views":views}));
                }
                let full = entity_id.is_none() && entity_ids.is_none() && preview_lease.is_none();
                if full && base_chord_tolerance == Some(chord_tolerance) {
                    if let Some(result) = base_revision.and_then(|base| delta_read(session, base, chord_tolerance, base_graph_patch_version == Some(1))) {
                        return success(&id, revision, result);
                    }
                }
                let session = session.session();
                let mut views = Vec::new();
                if let Some(PreviewEntityIds(ids)) = entity_ids {
                    let Some(lease) = preview_lease.as_ref().filter(|_| entity_id.is_none()) else {
                        return failure(Some(&id), Some(revision), "previewScopeRejected", "Batch preview requires a lease and no singular entityId");
                    };
                    let staged = match session.preview_entities(lease, &ids) {
                        Ok(entities) => entities,
                        Err(e) => return kernel_failure(&id, revision, &e),
                    };
                    let mut points = 0usize;
                    for (entity, value) in ids.iter().zip(staged) {
                        let row = display(entity, value, chord_tolerance);
                        points += ["positions", "edges"].into_iter()
                            .map(|key| row["display"][key].as_array().map_or(0, Vec::len)).sum::<usize>();
                        if points > MAX_PREVIEW_DISPLAY_POINTS {
                            return failure(Some(&id), Some(revision), "previewDisplayBudget",
                                "Preview outputs exceed the display point budget");
                        }
                        views.push(row);
                    }
                    let (undo_depth, redo_depth) = session.history_depths();
                    let mut result=json!({"op":"read","undoDepth":undo_depth,"redoDepth":redo_depth,"views":views});
                    match session.bound_offset_preview_rows(lease,&ids) {
                        Ok(Some([source,left,right])) => result["offsetPairBinding"]=json!({
                            "previewLease":lease,"source":source,"outputs":[left,right]}),
                        Ok(None)=>{},
                        Err(e)=>return kernel_failure(&id,revision,&e),
                    }
                    return success(&id,revision,result);
                }
                match (entity_id, preview_lease) {
                    (Some(entity), Some(lease)) => match session.preview_entity(&lease, &entity) {
                        Ok(Some(e)) => views.push(display(&entity, e, chord_tolerance)),
                        Ok(None) => {}
                        Err(e) => return kernel_failure(&id, revision, &e),
                    },
                    (Some(entity), None) => match session.entity(&entity) {
                        Some(e) => views.push(display(&entity, e, chord_tolerance)),
                        None => return kernel_failure(&id, revision, &KernelSessionErrorV2::MissingEntity(entity)),
                    },
                    (None, None) => views.extend(session.entities().map(|(id, e)| display(id, e, chord_tolerance))),
                    (None, Some(_)) => return failure(Some(&id), Some(revision), "previewEntityRequired", "Preview read requires entityId"),
                }
                let (undo_depth, redo_depth) = session.history_depths();
                let mut result=json!({
                    "op": "read", "undoDepth": undo_depth, "redoDepth": redo_depth,
                });
                result["views"]=Value::Array(views);
                if full {
                    result["supportsDelta"] = json!(true);
                    result["graphPatchVersion"] = json!(1);
                    if let Some(graph) = session.document_graph() {
                        result["documentGraph"] = document_graph::document_graph_display(graph, chord_tolerance);
                        if let Some(rows)=session.ifc_assignments() { result["documentGraph"]["ifc"]=json!(rows.values().collect::<Vec<_>>()); }
                    }
                }
                success(&id, revision, result)
            }
            Request::Close { .. } => {
                self.pending_dxf.remove(&id);
                self.open.remove(&id);
                self.retired.insert(id.clone());
                success(&id, revision, json!({"op": "close"}))
            }
            Request::Open { .. } | Request::StageOpen { .. } => unreachable!("open was handled before dispatch"),
        }
    }
}

/// A sparse reply only makes sense on a whole committed view at the same
/// tessellation tolerance. Missing or evicted receipts use the normal read.
fn delta_read(document: &JournaledSessionV2, base: u64, tolerance: f64, supports_graph_patch: bool) -> Option<Value> {
    let delta = document.read_changes_since(base)?;
    let session = document.session();
    let mut views = Vec::new();
    let mut removed = Vec::new();
    for (id, upserted) in delta.entities {
        if upserted {
            views.push(display(id, session.entity(id)?, tolerance));
        } else {
            removed.push(id);
        }
    }
    let (undo_depth, redo_depth) = session.history_depths();
    let mut result = json!({
        "op": "read", "baseRevision": base, "removedEntityIds": removed,
        "undoDepth": undo_depth, "redoDepth": redo_depth,
    });
    result["views"]=Value::Array(views);
    if delta.graph_changed {
        let patch = if supports_graph_patch && !delta.force_full_graph {
            session.document_graph().and_then(|graph| {
                let instances: Vec<_> = graph.instances.iter().filter(|r| delta.instances.contains(&r.id))
                    .map(|r| json!({"id":r.id,"native_transform":r.native_transform,"metre_transform":r.metre_transform})).collect();
                let layers: Vec<_> = graph.layers.iter().filter(|r| delta.layers.contains(&r.id))
                    .map(|r| json!({"id":r.id,"visible":r.visible,"locked":r.locked})).collect();
                (instances.len() == delta.instances.len() && layers.len() == delta.layers.len())
                    .then(|| json!({"version":1,"instances":instances,"layers":layers}))
            })
        } else { None };
        if let Some(patch) = patch {
            result["documentGraphPatch"] = patch;
        } else {
            result["documentGraph"] = session.document_graph()
                .map_or(Value::Null, |graph| document_graph::document_graph_display(graph, tolerance));
            if let Some(rows)=session.ifc_assignments() { result["documentGraph"]["ifc"]=json!(rows.values().collect::<Vec<_>>()); }
        }
    }
    Some(result)
}

// Apply a display-only world offset before using the kernel's certified
// rational subdivision. The authored control net and entity ID never change.
fn display_rational_curve(curve: &NurbsCurve, tolerance: f64) -> Option<Value> {
    const MAX_RENDER_POINTS: usize = 32_769;
    curve.validate().ok()?;
    let anchor = curve.control_points.first()?.pos;
    let mut local = curve.clone();
    for p in &mut local.control_points {
        let world = p.pos;
        p.pos = world - anchor;
        let shift_error = (p.pos + anchor).distance(world);
        if !shift_error.is_finite() || shift_error > tolerance * 0.125 {
            return None;
        }
    }
    // A linear spline is exactly the chain of its nonempty knot spans.
    // Sampling the whole domain at dyadic fractions can alias every bend.
    let points = if local.degree == 1 {
        let mut chain = Vec::with_capacity(local.control_points.len());
        for (i, pair) in local.control_points.windows(2).enumerate() {
            if local.knots[i + 1] == local.knots[i + 2] {
                continue;
            }
            if chain.is_empty() {
                chain.push(pair[0].pos);
            } else if chain.last() != Some(&pair[0].pos) {
                return None; // a single line strip cannot represent a discontinuity
            }
            if pair[0].pos != pair[1].pos {
                chain.push(pair[1].pos);
            }
        }
        chain
    } else { tessellate::tessellate_standalone_nurbs(&local,tolerance).ok()? };
    if !(2..=MAX_RENDER_POINTS).contains(&points.len()) { return None; }
    // The first control pole is a stable origin for tessellation, but is
    // not the start of an unclamped/periodic curve. Hand the viewport local
    // offsets from the actual native seam, just as for a conic endpoint.
    let start = *points.first()?;
    let origin = anchor + start;
    let mut positions = Vec::with_capacity(points.len());
    let mut previous = None;
    for p in points {
        let offset = p - start;
        let world = anchor + p;
        let roundtrip_error = (origin + offset).distance(world);
        let packed = offset.to_f32();
        if !roundtrip_error.is_finite() || roundtrip_error > tolerance * 0.125
            || packed.iter().any(|v| !v.is_finite()) || previous == Some(packed)
        { return None; }
        previous = Some(packed);
        positions.push([offset.x,offset.y,offset.z]);
    }
    Some(json!({
        "kind":"curve","status":"ready","representation":"nurbs_polyline",
        "placement":{"origin":origin,
            "x_axis":{"x":1.0,"y":0.0,"z":0.0},
            "y_axis":{"x":0.0,"y":1.0,"z":0.0},
            "normal":{"x":0.0,"y":0.0,"z":1.0}},
        "positions":positions,
    }))
}

/// Sample only the derived view using the standard Rust tessellator.
/// Move the analytic frame before tessellation so distant survey origins
/// never pass through Float32. Keep an exact-world start and local offsets.
fn display_conic_curve(
    mut frame: tomo_geom::Plane, radius: f64, domain: tomo_nurbs::brep::v2::ParameterRange,
    circle: bool, tolerance: f64,
) -> Option<Value> {
    use tomo_nurbs::brep::v2::{Edge, EdgeId, VertexId};
    let center = frame.origin;
    frame.origin = Vec3::new(0.,0.,0.);
    let curve = if circle { Curve3D::Circle { frame, radius } }
        else { Curve3D::Arc { frame, radius, angles: domain } };
    let edge = Edge { id: EdgeId("curve-display".into()), start: VertexId("start".into()),
        end: VertexId("end".into()), curve, domain };
    let points = tessellate::tessellate_edge(&edge, tolerance).ok()?;
    if !(2..=32_769).contains(&points.len()) { return None; }
    let start = *points.first()?;
    let origin = center + start;
    let mut positions = Vec::with_capacity(points.len());
    let mut previous = None;
    for p in points {
        let offset = p - start;
        let world = center + p;
        let roundtrip_error = (origin + offset).distance(world);
        let shift_error = (world - center).distance(p);
        let packed = offset.to_f32();
        if !roundtrip_error.is_finite() || roundtrip_error > tolerance * 0.125
            || !shift_error.is_finite() || shift_error > tolerance * 0.125
            || packed.iter().any(|v| !v.is_finite()) || previous == Some(packed)
        { return None; }
        previous = Some(packed);
        positions.push([offset.x,offset.y,offset.z]);
    }
    Some(json!({
        "kind":"curve","status":"ready","representation":"conic_polyline",
        "placement":{"origin":origin,
            "x_axis":{"x":1.0,"y":0.0,"z":0.0},
            "y_axis":{"x":0.0,"y":1.0,"z":0.0},
            "normal":{"x":0.0,"y":0.0,"z":1.0}},
        "positions":positions,
    }))
}

/// A display error belongs to the derived view, not the committed kernel
/// command. Never discard or emulate committed geometry to repair display.
pub(crate) fn evaluate_blueprint_display_v2(input: &str) -> String {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase", deny_unknown_fields)]
    struct Preview<'a> {
        #[serde(borrow)]
        graph: &'a RawValue,
        #[serde(borrow)]
        outputs: &'a RawValue,
        chord_tolerance: f64,
    }
    let result = (|| -> Result<Value, String> {
        let p: Preview = serde_json::from_str(input).map_err(|e| e.to_string())?;
        if !p.chord_tolerance.is_finite() || p.chord_tolerance <= 0.0 {
            return Err("Preview chord tolerance must be finite and positive.".into());
        }
        let output_count = serde_json::from_str::<Vec<&RawValue>>(p.outputs.get())
            .map_err(|e| e.to_string())?.len();
        if output_count > 32 {
            return Err("Preview at most 32 exact Blueprint outputs at once.".into());
        }
        let mut batch = crate::blueprint_exact_v2::prepare_exact_blueprint_preview(p.graph.get(),p.outputs.get())?;
        // A transport chunk is not the whole graph. Even when every pin
        // in this chunk failed, keep its diagnostics correlated so the
        // frontend can publish healthy pins from sibling chunks.
        let mut views = Vec::with_capacity(batch.bodies.len());
        let mut positions = 0usize;
        for body in batch.bodies {
            let entity = KernelEntityV2::Body { body };
            let row = display(&entity.id(), &entity, p.chord_tolerance);
            positions += row["display"]["positions"].as_array().map_or(0, Vec::len);
            if positions > 350_000 {
                return Err("Exact Blueprint preview exceeds its display budget.".into());
            }
            views.push(row);
        }
        use tomo_blueprint::evaluator::brep_v2_bridge::{ExactPreviewVisualValue, ExactPinDiagnostic};
        for visual in batch.visuals {
            let id=visual.pin.body.clone();
            let row=match visual.value {
                ExactPreviewVisualValue::MassProperties(rows)=>json!({"entityId":id,"display":{"kind":"blueprint_mass_properties","status":"ready","rows":rows}}),
                ExactPreviewVisualValue::Native(entity)=>display(&entity.id(), &entity, p.chord_tolerance),
                ExactPreviewVisualValue::Curves(entities)=>{
                    let rows=entities.iter().map(|entity|display(&entity.id(),entity,p.chord_tolerance)).collect::<Vec<_>>();
                    if let Some(unavailable)=rows.iter().find(|row|row["display"]["status"]!="ready"){
                        json!({"entityId":id,"display":{"kind":"blueprint_curves","status":"unavailable",
                            "code":"matchedCurveDisplayUnavailable","message":unavailable["display"]["code"]}})
                    }else{
                        json!({"entityId":id,"display":{"kind":"blueprint_curves","status":"ready","curves":rows}})
                    }
                },
                ExactPreviewVisualValue::Points(points)=>json!({"entityId":id,"display":{"kind":"blueprint_points","status":"ready","points":points}}),
                ExactPreviewVisualValue::Vectors(arrows)=>json!({"entityId":id,"display":{"kind":"blueprint_vectors","status":"ready","arrows":arrows}}),
                ExactPreviewVisualValue::Mesh{points,triangles,edges}=>json!({"entityId":id,"display":{"kind":"blueprint_mesh","status":"ready","points":points,"triangles":triangles,"edges":edges}}),
                ExactPreviewVisualValue::Topology{kind,members}=>match blueprint_topology_visual::display(kind,&members,p.chord_tolerance) {
                    Ok(d)=>json!({"entityId":id,"display":d}),
                    Err(message)=>json!({"entityId":id,"display":{"kind":"blueprint_topology","status":"unavailable","code":"topologyDisplayUnavailable","message":message}}),
                },
            };
            let d=&row["display"];
            if d["status"]!="ready" {
                batch.diagnostics.push(ExactPinDiagnostic{node:visual.pin.node,port:visual.pin.port,body:id,message:format!("Native visual preview unavailable: {}",d["message"].as_str().or_else(||d["code"].as_str()).unwrap_or("unknown display error"))});
                continue;
            }
            positions+= match d["kind"].as_str(){
                Some("point")=>1,
                Some("blueprint_points")=>d["points"].as_array().map_or(0,Vec::len),
                Some("blueprint_vectors")=>d["arrows"].as_array().map_or(0,|a|a.len()*2),
                Some("blueprint_mesh")=>d["points"].as_array().map_or(0,Vec::len)+d["triangles"].as_array().map_or(0,|a|a.len()*3)+d["edges"].as_array().map_or(0,|a|a.len()*2),
                Some("blueprint_topology")=>blueprint_topology_visual::position_count(d),
                Some("blueprint_curves")=>d["curves"].as_array().into_iter().flatten()
                    .map(|row|row["display"]["positions"].as_array().map_or(0,Vec::len)).sum(),
                _=>d["positions"].as_array().map_or(0,Vec::len),
            };
            if positions>350_000{return Err("Exact Blueprint preview exceeds its display budget.".into());}
            views.push(row);
        }
        let mut reply = json!({"ok":true,"views":views});
        if !batch.physics_reports.is_empty() {
            reply["physicsReports"] = json!(batch.physics_reports);
        }
        if !batch.groups.is_empty() {
            reply["groups"] = json!(batch.groups);
        }
        if !batch.diagnostics.is_empty() {
            reply["partial"] = json!(true);
            reply["diagnostics"] = json!(batch.diagnostics);
        }
        Ok(reply)
    })();
    match result {
        Ok(value) => value,
        Err(message) => json!({"ok":false,"error":{"code":"blueprintRejected","message":message}}),
    }.to_string()
}

fn bbox_span<I: Iterator<Item = Vec3>>(points: I) -> f64 {
    let mut min = Vec3::new(f64::INFINITY, f64::INFINITY, f64::INFINITY);
    let mut max = Vec3::new(f64::NEG_INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    let mut any = false;
    for p in points {
        if !p.x.is_finite() || !p.y.is_finite() || !p.z.is_finite() {
            continue;
        }
        any = true;
        min.x = min.x.min(p.x);
        min.y = min.y.min(p.y);
        min.z = min.z.min(p.z);
        max.x = max.x.max(p.x);
        max.y = max.y.max(p.y);
        max.z = max.z.max(p.z);
    }
    if any {
        min.distance(max)
    } else {
        0.0
    }
}

/// Rhino-style scale-adaptive display chord tolerance (render mesh only).
/// Never changes authoritative Rust NURBS math or strict export/analysis tolerances.
fn adaptive_body_display_tolerance(body: &tomo_nurbs::brep::v2::BrepBodyV2, base_tol: f64) -> f64 {
    use tomo_nurbs::brep::v2::Surface3D;
    let mut span = bbox_span(
        body.vertices.iter().map(|v| v.position).chain(
            body.faces.iter().flat_map(|f| match &f.surface {
                Surface3D::NurbsSurface { surface } => {
                    surface.control_points.iter().map(|cp| cp.pos).collect::<Vec<_>>()
                }
                _ => Vec::new(),
            }),
        ),
    );
    for f in &body.faces {
        let bound = match &f.surface {
            Surface3D::Sphere { radius, .. } | Surface3D::Cylinder { radius, .. } => 2.0 * radius.abs(),
            Surface3D::Torus {
                major_radius,
                minor_radius,
                ..
            } => 2.0 * (major_radius.abs() + minor_radius.abs()),
            _ => 0.0,
        };
        if bound.is_finite() {
            span = span.max(bound);
        }
    }
    if span.is_finite() && span > 0.0 {
        base_tol.max(span * 0.002)
    } else {
        base_tol
    }
}

fn adaptive_curve_display_tolerance(span: f64, base_tol: f64) -> f64 {
    if span.is_finite() && span > 0.0 {
        base_tol.max(span * 0.0005)
    } else {
        base_tol
    }
}

// Native trim-domain midpoint, independent of the display chord tolerance.
fn edge_snap_point(edge: &tomo_nurbs::brep::v2::Edge) -> Value {
    let t = edge.domain.min * 0.5 + edge.domain.max * 0.5;
    let p = match &edge.curve {
        Curve3D::Line { start, end } => start.lerp(*end, t),
        Curve3D::Arc { frame, radius, .. } | Curve3D::Circle { frame, radius } => {
            let (s, c) = t.sin_cos();
            frame.point_at(*radius * c, *radius * s)
        }
        Curve3D::Ellipse { frame, radius_x, radius_y } => {
            let (s, c) = t.sin_cos();
            frame.point_at(*radius_x * c, *radius_y * s)
        }
        Curve3D::NurbsCurve { curve } => curve.evaluate(t),
    };
    json!({"id":edge.id,"start":edge.start,"end":edge.end,"midpoint":[p.x,p.y,p.z]})
}

fn display(id: &EntityIdV2, entity: &KernelEntityV2, tolerance: f64) -> Value {
    let data = match entity {
        KernelEntityV2::Point { point, .. } => json!({"kind":"point","status":"ready","point":point}),
        KernelEntityV2::Body { body } => match tessellate::tessellate(body, adaptive_body_display_tolerance(body, tolerance)) {
            Ok(d) => {
                let sheet_normal = tomo_nurbs::brep::v2::session::planar_sheet_extrusion_normal(body);
                let mut row=json!({
                    "kind":"body", "status":"ready", "placement":d.placement,
                "rimQuadrants":tomo_nurbs::brep::v2::circular_wall::CircularWall::read(body).map(|wall|{
                    let r=wall.radius();
                    wall.bounds().into_iter().flat_map(|p|[[r,0.,p.z],[0.,r,p.z],[-r,0.,p.z],[0.,-r,p.z]]).collect::<Vec<_>>()
                }),
                "insertFaceIds":body.planar_insert_faces(),
                "panelFaceIds":body.cylindrical_panels(),
                    "openShell":body.shells.iter().any(|s| s.kind==ShellKind::Open),
                    "planarSheet":sheet_normal.is_some(),
                    "planarSheetNormal":sheet_normal.map(|n|[n.x,n.y,n.z]),
                    "positions":d.mesh.positions, "normals":d.mesh.normals,
                    "indices":d.mesh.indices, "edges":d.mesh.edges,
                    "triangleFaceIds":d.triangle_face_ids, "edgeSegmentIds":d.edge_segment_ids,
                    "topologyVertices":body.vertices.iter().map(|v|json!({"id":v.id,"position":[v.position.x,v.position.y,v.position.z]})).collect::<Vec<_>>(),
                    "topologyEdgeSnaps":body.edges.iter().map(edge_snap_point).collect::<Vec<_>>(),
                });
                if let tomo_nurbs::brep::v2::BrepSchemaV2::SubD(meta)=&body.schema {
                    row["bodyClass"]=json!("subd");
                    row["subdFlat"]=json!(meta.mode==tomo_nurbs::brep::v2::SubdDisplayModeV2::Flat);
                    row["subdCage"]=json!({"vertexCount":body.vertices.len(),"faceCount":body.faces.len(),"edgeCount":body.edges.len()});
                    row["planarSheet"]=json!(false);
                    row["planarSheetNormal"]=Value::Null;
                }
                row
            },
            Err(e) => json!({"kind":"body","status":"unavailable","code":"tessellationRejected","message":e.to_string()}),
        },
        KernelEntityV2::Curve { curve: Curve3D::Line { start, end }, .. } => {
            // Keep world geometry in the exact session. Only the two-point
            // display buffer is relative to the original world start.
            let local_end = [end.x - start.x, end.y - start.y, end.z - start.z];
            let display_end = local_end.map(|component| component as f32);
            if [start.x, start.y, start.z].iter().any(|n| !n.is_finite())
                || display_end.iter().any(|n| !n.is_finite())
                || display_end.iter().all(|n| *n == 0.0)
            {
                json!({"kind":"curve","status":"unavailable","code":"lineDisplayUnrepresentable"})
            } else {
                json!({
                    "kind":"curve", "status":"ready", "representation":"line",
                    "placement":{
                        "origin":start,
                        "x_axis":{"x":1.0,"y":0.0,"z":0.0},
                        "y_axis":{"x":0.0,"y":1.0,"z":0.0},
                        "normal":{"x":0.0,"y":0.0,"z":1.0},
                    },
                    "positions":[[0.0,0.0,0.0],local_end],
                })
            }
        }
        KernelEntityV2::Curve { curve: Curve3D::NurbsCurve { curve }, .. } => {
            let span = bbox_span(curve.control_points.iter().map(|cp| cp.pos));
            display_rational_curve(curve, adaptive_curve_display_tolerance(span, tolerance)).unwrap_or_else(||
                json!({"kind":"curve","status":"unavailable","code":"nurbsDisplayUnrepresentable"}))
        }
        KernelEntityV2::Curve { curve: Curve3D::Circle { frame, radius }, .. } => {
            display_conic_curve(*frame,*radius,tomo_nurbs::brep::v2::ParameterRange{
                min:0.,max:std::f64::consts::TAU},true,adaptive_curve_display_tolerance(2.0 * radius.abs(), tolerance)).unwrap_or_else(||
                json!({"kind":"curve","status":"unavailable","code":"conicDisplayUnrepresentable"}))
        }
        KernelEntityV2::Curve { curve: Curve3D::Arc { frame, radius, angles }, .. } => {
            display_conic_curve(*frame,*radius,*angles,false,adaptive_curve_display_tolerance(2.0 * radius.abs(), tolerance)).unwrap_or_else(||
                json!({"kind":"curve","status":"unavailable","code":"conicDisplayUnrepresentable"}))
        }
        KernelEntityV2::Curve { .. } => {
            json!({"kind":"curve","status":"unavailable","code":"curveDisplayUnsupported"})
        }
    };
    let mut row=json!({"entityId":id});
    // Selection classification belongs to the native entity, not the
    // sampled display polyline or triangle count. Keep this additive
    // metadata on the outer row: older hosts' strict curve-display shape
    // remains unchanged.
    if data["status"]=="ready" {
        let selection=match entity {
            KernelEntityV2::Body { body } => {
                let kind=if matches!(&body.schema,tomo_nurbs::brep::v2::BrepSchemaV2::SubD(_)) { "subd" }
                    else if body.faces.len()==1 { "surface" } else { "polysurface" };
                Some(json!({"kind":kind,"faceCount":body.faces.len()}))
            }
            KernelEntityV2::Curve { curve,.. } => {
                let (kind,closed)=match curve {
                    Curve3D::Line { .. } => ("line",false),
                    Curve3D::Arc { angles,.. } => ("arc",angles.max-angles.min==std::f64::consts::TAU),
                    Curve3D::Circle { .. } => ("circle",true),
                    Curve3D::Ellipse { .. } => ("ellipse",true),
                    Curve3D::NurbsCurve { curve } => {
                        let polyline=curve.degree==1&&curve.knots.windows(2).skip(curve.degree)
                            .take(curve.control_points.len().saturating_sub(curve.degree))
                            .filter(|pair|pair[0]<pair[1]).take(2).count()==2;
                        (if polyline {"polyline"} else {"nurbs"},curve.closed)
                    }
                };
                Some(json!({"kind":kind,"closed":closed}))
            }
            KernelEntityV2::Point { .. } => None
        };
        if let Some(selection)=selection { row["nativeSelection"]=selection; }
    }
    row["display"]=data;
    row
}

#[cfg(test)]
#[path = "session_v2_loft_test.rs"]
mod loft_tests;

#[cfg(test)]
#[path = "session_v2_line_display_test.rs"]
mod line_display_tests;
#[cfg(test)]
#[path = "session_v2_native_selection_tests.rs"]
mod native_selection_tests;
