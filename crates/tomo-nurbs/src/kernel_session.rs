//! Target-independent exact document authority for native and WASM transports.
//! Only validated canonical bodies are stored; render buffers never enter a
//! transaction or its persisted history.
use crate::brep::{body::BrepBody, placement::RigidPlacement, PrismError};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, sync::Arc};
use tomo_geom::{Plane, Vec3};

const PROTOCOL: u32 = 1;
// This revision is sent through JavaScript as a JSON number.
const MAX_REVISION: u64 = (1 << 53) - 1;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionRequest {
    pub protocol_version: u32,
    pub document_id: String,
    #[serde(flatten)]
    pub operation: SessionOperation,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "op", rename_all = "camelCase", rename_all_fields = "camelCase", deny_unknown_fields)]
pub enum SessionOperation {
    Open {
        #[serde(default)]
        bodies: Vec<BrepBody>,
        #[serde(default, deserialize_with = "present")]
        checkpoint: Option<SessionCheckpoint>,
    },
    Read,
    Checkpoint,
    Close { expected_revision: u64 },
    /// Detached display only. Confirm via ordinary Apply of the same
    /// command and expected revision, never by sending the preview body.
    Preview { expected_revision: u64, command: BodyCommand },
    Apply { expected_revision: u64, command: BodyCommand },
    Undo { expected_revision: u64 },
    Redo { expected_revision: u64 },
    /// Read-only admission check. The caller must freeze the same checkpoint
    /// and still hold its current document lease at the final Restore.
    ValidateRestore { expected_revision: u64, checkpoint: SessionCheckpoint },
    Restore { expected_revision: u64, checkpoint: SessionCheckpoint },
}

// No caller body or render buffer is accepted in an edit. Resolve the named
// entity from the current document, then let the existing B-Rep kernel edit it.
#[derive(Debug, Deserialize)]
#[serde(tag = "op", rename_all = "camelCase", rename_all_fields = "camelCase", deny_unknown_fields)]
pub enum BodyCommand {
    CreateBox {
        shell_id: String,
        dims: [f64; 3],
        #[serde(default, deserialize_with = "present")]
        placement: Option<RigidPlacement>,
    },
    CreateProfile {
        shell_id: String,
        outer: Vec<[f64; 2]>,
        #[serde(default, deserialize_with = "present")]
        inner: Option<Vec<[f64; 2]>>,
        #[serde(default, deserialize_with = "present")]
        inner_rings: Option<Vec<Vec<[f64; 2]>>>,
        height: f64,
        #[serde(default, deserialize_with = "present")]
        placement: Option<RigidPlacement>,
    },
    CreateWorldProfile {
        shell_id: String,
        outer: Vec<[f64; 3]>,
        #[serde(default)]
        inner_rings: Vec<Vec<[f64; 3]>>,
        height: f64,
        placement: RigidPlacement,
    },
    ResizeFace { shell_id: String, face_id: String, distance: f64 },
    OpenRectThrough {
        shell_id: String,
        face_id: String,
        local_min: [f64; 2],
        local_max: [f64; 2],
    },
    Translate { shell_id: String, delta: [f64; 3] },
    Delete { shell_id: String },
}

fn present<'de, D: serde::Deserializer<'de>, T: Deserialize<'de>>(d: D) -> std::result::Result<Option<T>, D::Error> {
    T::deserialize(d).map(Some)
}

#[derive(Debug, Serialize, Deserialize)]
enum CheckpointFormat {
    #[serde(rename = "tomo.kernel.session/1")]
    V1,
}

/// One explicit session checkpoint, never a second B-Rep archive type.
#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SessionCheckpoint {
    format: CheckpointFormat,
    document_id: String,
    revision: u64,
    bodies: Vec<BrepBody>,
    undo: Vec<Vec<BrepBody>>,
    redo: Vec<Vec<BrepBody>>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionReply {
    pub protocol_version: u32,
    pub document_id: String,
    pub ok: bool,
    pub revision: u64,
    pub bodies: Vec<BodyView>,
    /// Provisional single-body overlay. The outer revision and bodies
    /// still describe live authority and cannot publish the candidate.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preview: Option<BodyView>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub checkpoint: Option<SessionCheckpoint>,
    /// Present only on the non-mutating ValidateRestore response. The outer
    /// revision and bodies still describe the current, not the candidate.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub restore_validation: Option<RestoreValidation>,
}

/// A prediction, not a token or authority. Restore validates again.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RestoreValidation {
    pub checkpoint_revision: u64,
    pub next_revision: u64,
}

#[derive(Debug, Serialize)]
pub struct BodyView {
    pub body: BrepBody,
    pub display: BodyDisplay,
}

/// All coordinates are body-local; apply the body's rigid placement to the
/// fill and wire together. Mapping arrays index triangles and edge pairs.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BodyDisplay {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub indices: Vec<u32>,
    pub edges: Vec<[f32; 3]>,
    pub triangle_face_ids: Vec<String>,
    pub edge_segment_ids: Vec<String>,
    pub volume: f64,
}

#[derive(Debug, thiserror::Error)]
pub enum SessionError {
    #[error("expected a valid session request")]
    InvalidRequest,
    #[error("unsupported session protocol")]
    UnsupportedVersion,
    #[error("invalid document ID")]
    InvalidDocumentId,
    #[error("document already open")]
    DocumentAlreadyOpen,
    #[error("document is not open")]
    UnknownDocument,
    #[error("document revision does not match")]
    StaleRevision,
    #[error("revision cannot advance")]
    RevisionOverflow,
    #[error("unknown shell in this document")]
    UnknownBody,
    #[error("shell ID already exists in this document")]
    DuplicateBody,
    #[error("only exact resize and translate can be previewed")]
    UnsupportedPreview,
    #[error("no undo transaction")]
    NothingToUndo,
    #[error("no redo transaction")]
    NothingToRedo,
    #[error("invalid session checkpoint")]
    InvalidCheckpoint,
    #[error(transparent)]
    Geometry(#[from] PrismError),
}

impl SessionError {
    fn code(&self) -> String {
        match self {
            Self::InvalidRequest => "invalidRequest",
            Self::UnsupportedVersion => "unsupportedVersion",
            Self::InvalidDocumentId => "invalidDocumentId",
            Self::DocumentAlreadyOpen => "documentAlreadyOpen",
            Self::UnknownDocument => "unknownDocument",
            Self::StaleRevision => "staleRevision",
            Self::RevisionOverflow => "revisionOverflow",
            Self::UnknownBody => "unknownBody",
            Self::DuplicateBody => "duplicateBody",
            Self::UnsupportedPreview => "unsupportedPreview",
            Self::NothingToUndo => "nothingToUndo",
            Self::NothingToRedo => "nothingToRedo",
            Self::InvalidCheckpoint => "invalidCheckpoint",
            Self::Geometry(error) => return serde_json::to_value(error)
                .ok().and_then(|value| value.as_str().map(str::to_owned))
                .unwrap_or_else(|| "invalidBody".to_owned()),
        }.to_owned()
    }
}

type Result<T> = std::result::Result<T, SessionError>;
// Snapshots share unmodified canonical bodies and contain no render buffers.
type Snapshot = BTreeMap<String, Arc<BrepBody>>;

struct Document {
    revision: u64,
    bodies: Snapshot,
    undo: Vec<Snapshot>,
    redo: Vec<Snapshot>,
}

#[derive(Default)]
pub struct KernelSession {
    documents: BTreeMap<String, Document>,
    // Prevent old packets targeting a closed generation from becoming valid
    // when the same document ID is reopened within this runtime.
    closed_revisions: BTreeMap<String, u64>,
}

fn next_revision(revision: u64) -> Result<u64> {
    if revision < MAX_REVISION { Ok(revision + 1) } else { Err(SessionError::RevisionOverflow) }
}

fn valid_document_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 256 && !id.chars().any(char::is_control)
        && id.trim() == id
}

fn canonical_snapshot(bodies: Vec<BrepBody>) -> Result<Snapshot> {
    let mut snapshot = Snapshot::new();
    for body in bodies {
        let id = body.shell_id().to_owned();
        if snapshot.insert(id, Arc::new(body)).is_some() {
            return Err(SessionError::DuplicateBody);
        }
    }
    Ok(snapshot)
}

fn body_records(snapshot: &Snapshot) -> Vec<BrepBody> {
    snapshot.values().map(|body| body.as_ref().clone()).collect()
}

fn body_view(body: &BrepBody) -> Result<BodyView> {
    let view = body.display()?;
    let (edges, edge_segment_ids) = body.display_edges()?;
    let mesh = view.local_mesh;
    Ok(BodyView {
        body: body.clone(),
        display: BodyDisplay {
            positions: mesh.positions,
            normals: mesh.normals,
            indices: mesh.indices,
            edges,
            triangle_face_ids: view.triangle_face_ids,
            edge_segment_ids,
            volume: view.volume,
        },
    })
}

fn body_views(snapshot: &Snapshot) -> Result<Vec<BodyView>> {
    snapshot.values().map(|body| body_view(body)).collect()
}

fn reply(id: String, revision: u64, bodies: Vec<BodyView>) -> SessionReply {
    SessionReply {
        protocol_version: PROTOCOL,
        document_id: id,
        ok: true,
        revision,
        bodies,
        preview: None,
        checkpoint: None,
        restore_validation: None,
    }
}

impl Document {
    fn from_checkpoint(id: &str, checkpoint: SessionCheckpoint) -> Result<Self> {
        if checkpoint.document_id != id || checkpoint.revision > MAX_REVISION
            || (checkpoint.undo.len() + checkpoint.redo.len()) as u64 > checkpoint.revision
        {
            return Err(SessionError::InvalidCheckpoint);
        }
        let read = |bodies| {
            let snapshot = canonical_snapshot(bodies).map_err(|_| SessionError::InvalidCheckpoint)?;
            // Validate all frames, not only the current state. A successful
            // cold Open/Restore never installs an unreadable Undo target.
            body_views(&snapshot).map_err(|_| SessionError::InvalidCheckpoint)?;
            Ok(snapshot)
        };
        Ok(Self {
            revision: checkpoint.revision,
            bodies: read(checkpoint.bodies)?,
            undo: checkpoint.undo.into_iter().map(read).collect::<Result<_>>()?,
            redo: checkpoint.redo.into_iter().map(read).collect::<Result<_>>()?,
        })
    }

    fn prepare_restore(&self, id: &str, checkpoint: SessionCheckpoint) -> Result<Self> {
        let mut candidate = Self::from_checkpoint(id, checkpoint)?;
        candidate.revision = next_revision(self.revision.max(candidate.revision))?;
        Ok(candidate)
    }

    fn checkpoint(&self, document_id: String) -> SessionCheckpoint {
        SessionCheckpoint {
            format: CheckpointFormat::V1,
            document_id,
            revision: self.revision,
            bodies: body_records(&self.bodies),
            undo: self.undo.iter().map(body_records).collect(),
            redo: self.redo.iter().map(body_records).collect(),
        }
    }

    fn check_revision(&self, expected: u64) -> Result<()> {
        if self.revision == expected { Ok(()) } else { Err(SessionError::StaleRevision) }
    }

    fn preview(&self, command: BodyCommand) -> Result<BodyView> {
        next_revision(self.revision)?;
        let shell_id = match &command {
            BodyCommand::ResizeFace { shell_id, .. } | BodyCommand::Translate { shell_id, .. } => {
                shell_id.clone()
            }
            _ => return Err(SessionError::UnsupportedPreview),
        };
        let mut candidate = self.bodies.clone();
        command.apply(&mut candidate)?;
        body_view(candidate.get(&shell_id).ok_or(SessionError::UnknownBody)?)
    }

    fn apply(&mut self, command: BodyCommand) -> Result<Vec<BodyView>> {
        let revision = next_revision(self.revision)?;
        let mut candidate = self.bodies.clone();
        command.apply(&mut candidate)?;
        let views = body_views(&candidate)?;
        self.undo.push(std::mem::replace(&mut self.bodies, candidate));
        self.redo.clear();
        self.revision = revision;
        Ok(views)
    }

    fn history(&mut self, redo: bool) -> Result<Vec<BodyView>> {
        let revision = next_revision(self.revision)?;
        let (from, to, missing) = if redo {
            (&mut self.redo, &mut self.undo, SessionError::NothingToRedo)
        } else {
            (&mut self.undo, &mut self.redo, SessionError::NothingToUndo)
        };
        let views = body_views(from.last().ok_or(missing)?)?;
        let next = from.pop().expect("history frame validated above");
        to.push(std::mem::replace(&mut self.bodies, next));
        self.revision = revision;
        Ok(views)
    }
}

impl BodyCommand {
    fn apply(self, snapshot: &mut Snapshot) -> Result<()> {
        use BodyCommand::*;
        let get = |id: &str| snapshot.get(id).ok_or(SessionError::UnknownBody);
        let placement = |frame: Option<RigidPlacement>| {
            frame.or_else(|| RigidPlacement::try_from(Plane::xy()).ok())
                .ok_or(SessionError::InvalidRequest)
        };
        let (body, create) = match self {
            CreateBox { shell_id, dims, placement: frame } => {
                (BrepBody::create_box(&shell_id, dims, placement(frame)?)?, true)
            }
            CreateProfile { shell_id, outer, inner, inner_rings, height, placement: frame } => {
                let rings = match (inner, inner_rings) {
                    (Some(_), Some(_)) => return Err(SessionError::InvalidRequest),
                    (Some(ring), None) => vec![ring],
                    (None, rings) => rings.unwrap_or_default(),
                };
                let rings: Vec<_> = rings.iter().map(Vec::as_slice).collect();
                (BrepBody::create_profile_rings(&shell_id, &outer, &rings, height, placement(frame)?)?, true)
            }
            CreateWorldProfile { shell_id, outer, inner_rings, height, placement } => {
                let rings: Vec<_> = inner_rings.iter().map(Vec::as_slice).collect();
                (BrepBody::create_world_profile(&shell_id, &outer, &rings, height, placement)?, true)
            }
            ResizeFace { shell_id, face_id, distance } => {
                (get(&shell_id)?.resize_face(&face_id, distance)?, false)
            }
            OpenRectThrough { shell_id, face_id, local_min, local_max } => {
                (get(&shell_id)?.open_rect_through(&face_id, local_min, local_max)?, false)
            }
            Translate { shell_id, delta: [x, y, z] } => {
                (get(&shell_id)?.translated(Vec3::new(x, y, z))?, false)
            }
            Delete { shell_id } => {
                snapshot.remove(&shell_id).ok_or(SessionError::UnknownBody)?;
                return Ok(());
            }
        };
        if create && snapshot.contains_key(body.shell_id()) {
            return Err(SessionError::DuplicateBody);
        }
        snapshot.insert(body.shell_id().to_owned(), Arc::new(body));
        Ok(())
    }
}

impl KernelSession {
    /// A synchronous mutation has no partial output: derive all projected
    /// bodies before changing the revision, history or document map.
    pub fn execute(&mut self, request: SessionRequest) -> Result<SessionReply> {
        if request.protocol_version != PROTOCOL {
            return Err(SessionError::UnsupportedVersion);
        }
        let id = request.document_id;
        if !valid_document_id(&id) {
            return Err(SessionError::InvalidDocumentId);
        }
        use SessionOperation::*;
        if let Open { bodies, checkpoint } = request.operation {
            if self.documents.contains_key(&id) {
                return Err(SessionError::DocumentAlreadyOpen);
            }
            let mut doc = match checkpoint {
                Some(saved) if bodies.is_empty() => Document::from_checkpoint(&id, saved)?,
                Some(_) => return Err(SessionError::InvalidRequest),
                None => Document { revision: 0, bodies: canonical_snapshot(bodies)?, undo: vec![], redo: vec![] },
            };
            if let Some(previous) = self.closed_revisions.get(&id) {
                doc.revision = doc.revision.max(next_revision(*previous)?);
            }
            let result = reply(id.clone(), doc.revision, body_views(&doc.bodies)?);
            self.documents.insert(id.clone(), doc);
            self.closed_revisions.remove(&id);
            return Ok(result);
        }
        let doc = self.documents.get_mut(&id).ok_or(SessionError::UnknownDocument)?;
        let views = match request.operation {
            Open { .. } => unreachable!("open handled before mutable lookup"),
            Read => body_views(&doc.bodies)?,
            Checkpoint => {
                let mut result = reply(id.clone(), doc.revision, body_views(&doc.bodies)?);
                result.checkpoint = Some(doc.checkpoint(id));
                return Ok(result);
            }
            Close { expected_revision } => {
                doc.check_revision(expected_revision)?;
                let revision = doc.revision;
                self.documents.remove(&id);
                self.closed_revisions.insert(id.clone(), revision);
                return Ok(reply(id, revision, vec![]));
            }
            Preview { expected_revision, command } => {
                doc.check_revision(expected_revision)?;
                let preview = doc.preview(command)?;
                let mut current = reply(id, doc.revision, body_views(&doc.bodies)?);
                current.preview = Some(preview);
                return Ok(current);
            }
            Apply { expected_revision, command } => {
                doc.check_revision(expected_revision)?;
                doc.apply(command)?
            }
            Undo { expected_revision } => {
                doc.check_revision(expected_revision)?;
                doc.history(false)?
            }
            Redo { expected_revision } => {
                doc.check_revision(expected_revision)?;
                doc.history(true)?
            }
            ValidateRestore { expected_revision, checkpoint } => {
                doc.check_revision(expected_revision)?;
                let checkpoint_revision = checkpoint.revision;
                let candidate = doc.prepare_restore(&id, checkpoint)?;
                let mut current = reply(id, doc.revision, body_views(&doc.bodies)?);
                current.restore_validation = Some(RestoreValidation {
                    checkpoint_revision,
                    next_revision: candidate.revision,
                });
                return Ok(current);
            }
            Restore { expected_revision, checkpoint } => {
                doc.check_revision(expected_revision)?;
                let candidate = doc.prepare_restore(&id, checkpoint)?;
                let views = body_views(&candidate.bodies)?;
                *doc = candidate;
                views
            }
        };
        Ok(reply(id, doc.revision, views))
    }
}

/// The Native IPC and WASM Worker adapters call this same JSON entry point.
pub fn run_session_command(kernel: &mut KernelSession, input: &str) -> String {
    use serde_json::json;
    let failure = |document_id: Option<&str>, error: SessionError| {
        let mut reply = json!({
            "protocolVersion": PROTOCOL,
            "ok": false,
            "error": {"code": error.code(), "message": error.to_string()},
        });
        if let Some(id) = document_id {
            reply["documentId"] = json!(id);
        }
        reply.to_string()
    };
    let request: SessionRequest = match serde_json::from_str(input) {
        Ok(request) => request,
        Err(_) => return failure(None, SessionError::InvalidRequest),
    };
    let id = request.document_id.clone();
    match kernel.execute(request) {
        Ok(reply) => serde_json::to_string(&reply)
            .expect("validated bodies and finite caches serialize to JSON"),
        Err(error) => failure(Some(&id), error),
    }
}
