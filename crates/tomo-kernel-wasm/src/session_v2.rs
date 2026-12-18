//! Shared document transport for the exact v2 Rust kernel. The host owns one
//! registry; creation, edits, history and previews stay in KernelSessionV2.
//! This is an in-memory contract. It deliberately accepts no saved checkpoint.
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use tomo_nurbs::brep::v2::{
    command::{EntityIdV2, KernelCommandV2, KernelEntityV2, PreviewLeaseV2},
    session::{KernelSessionErrorV2, KernelSessionV2},
    tessellate,
};

const PROTOCOL: u16 = 2;
const MAX_SAFE_REVISION: u64 = (1_u64 << 53) - 1;
const MAX_OPEN_DOCUMENTS: usize = 64;
const MAX_DOCUMENT_INCARNATIONS: usize = 16_384;

/// A document ID identifies one incarnation, not a saved filename or model
/// ID. Never reuse it after close or across host restarts with pending calls.
#[derive(Default)]
pub struct KernelDocumentRegistryV2 {
    open: BTreeMap<String, KernelSessionV2>,
    retired: BTreeSet<String>,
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
    Execute {
        protocol_version: u16,
        document_id: String,
        expected_revision: u64,
        command: KernelCommandV2,
    },
    Read {
        protocol_version: u16,
        document_id: String,
        expected_revision: u64,
        chord_tolerance: f64,
        entity_id: Option<EntityIdV2>,
        preview_lease: Option<PreviewLeaseV2>,
    },
    Close {
        protocol_version: u16,
        document_id: String,
        expected_revision: u64,
    },
}

impl Request {
    fn header(&self) -> (u16, &str, Option<u64>) {
        match self {
            Self::Open { protocol_version, document_id } => (*protocol_version, document_id, None),
            Self::Execute { protocol_version, document_id, expected_revision, .. }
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
    json!({
        "protocolVersion": PROTOCOL, "documentId": id, "ok": true,
        "revision": revision, "result": result,
    })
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

/// Transport-neutral strict JSON command entry. Commands are deserialized
/// directly from input text to retain serde duplicate-field checks.
pub fn run_session_command_v2(registry: &mut KernelDocumentRegistryV2, input: &str) -> String {
    match serde_json::from_str::<Request>(input) {
        Ok(request) => registry.dispatch(request),
        Err(e) => failure(None, None, "invalidRequest", &e.to_string()),
    }
    .to_string()
}

impl KernelDocumentRegistryV2 {
    fn dispatch(&mut self, request: Request) -> Value {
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
        if matches!(request, Request::Open { .. }) {
            if let Some(session) = self.open.get(id) {
                return failure(Some(id), Some(session.revision()), "documentAlreadyOpen", "Document incarnation already open");
            }
            if self.retired.contains(id) {
                return failure(Some(id), None, "documentRetired", "Do not reuse a retired incarnation ID");
            }
            if self.open.len() >= MAX_OPEN_DOCUMENTS
                || self.open.len() + self.retired.len() >= MAX_DOCUMENT_INCARNATIONS
            {
                return failure(Some(id), None, "documentCapacity", "Document registry capacity reached");
            }
            return match KernelSessionV2::new(id) {
                Ok(session) => {
                    self.open.insert(id.to_owned(), session);
                    success(id, 0, json!({"op": "open"}))
                }
                Err(e) => kernel_failure(id, 0, &e),
            };
        }
        let Some(session) = self.open.get_mut(id) else {
            return failure(Some(id), None, "documentNotOpen", "Document incarnation is not open");
        };
        let revision = session.revision();
        if let Some(n) = expected.filter(|n| *n != revision) {
            return kernel_failure(id, revision, &KernelSessionErrorV2::StaleRevision {
                expected: n, actual: revision,
            });
        }
        // Preserve the correlation ID without borrowing the moved request.
        let id = id.to_owned();
        match request {
            Request::Execute { expected_revision, command, .. } => {
                match session.execute_at(expected_revision, command) {
                    Ok(reply) => success(&id, reply.revision, json!({"op": "execute", "reply": reply})),
                    Err(e) => kernel_failure(&id, revision, &e),
                }
            }
            Request::Read { chord_tolerance, entity_id, preview_lease, .. } => {
                if !chord_tolerance.is_finite() || chord_tolerance <= 0. {
                    return failure(Some(&id), Some(revision), "invalidTolerance", "Chord tolerance must be finite and positive");
                }
                let mut views = Vec::new();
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
                success(&id, revision, json!({
                    "op": "read", "undoDepth": undo_depth, "redoDepth": redo_depth, "views": views,
                }))
            }
            Request::Close { .. } => {
                self.open.remove(&id);
                self.retired.insert(id.clone());
                success(&id, revision, json!({"op": "close"}))
            }
            Request::Open { .. } => unreachable!("open was handled before dispatch"),
        }
    }
}

/// A display error belongs to the derived view, not the committed kernel
/// command. Never discard or emulate committed geometry to repair display.
fn display(id: &EntityIdV2, entity: &KernelEntityV2, tolerance: f64) -> Value {
    let data = match entity {
        KernelEntityV2::Body { body } => match tessellate::tessellate(body, tolerance) {
            Ok(d) => json!({
                "kind":"body", "status":"ready", "placement":d.placement,
                "positions":d.mesh.positions, "normals":d.mesh.normals,
                "indices":d.mesh.indices, "edges":d.mesh.edges,
                "triangleFaceIds":d.triangle_face_ids, "edgeSegmentIds":d.edge_segment_ids,
            }),
            Err(e) => json!({"kind":"body","status":"unavailable","code":"tessellationRejected","message":e.to_string()}),
        },
        KernelEntityV2::Curve { .. } => {
            json!({"kind":"curve","status":"unavailable","code":"curveDisplayUnsupported"})
        }
    };
    json!({"entityId": id, "display": data})
}
