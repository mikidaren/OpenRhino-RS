//! One isolated, trusted local request slot with a single immutable terminal
//! envelope holding checkpoint + receipt. Not a live desktop write path,
//! authentication service, general project database or power-loss guarantee.
use crate::{
    exact_io::{publish_new, read_limited_utf8},
    named_json::Unique,
    scene::CliResult,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
};
use tomo_nurbs::brep::v2::{
    command::{EntityIdV2, KernelCommandV2, KernelOutputV2, KernelReplyV2},
    session::{dependent_draft::DependentDraftStepV1, KernelSessionV2},
    transform,
};
use uuid::Uuid;

const CHECKPOINT_BYTES: usize = 8 * 1024 * 1024;
const REQUEST_BYTES: usize = 64 * 1024;
const ENVELOPE_BYTES: usize = 32 * 1024 * 1024;
const MAX_SAFE: u64 = (1 << 53) - 1;
const BASE: &str = "tomo.cli.durable-request-base/1";
const REQUEST: &str = "tomo.cli.durable-request/1";
const STARTED: &str = "tomo.cli.durable-request-started/1";
const TERMINAL: &str = "tomo.cli.durable-request-terminal/1";
const TOL: f64 = 1e-9;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Base {
    schema: String,
    document_id: String,
    incarnation: String,
    revision: u64,
    checkpoint: String,
}
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    schema: String,
    document_id: String,
    incarnation: String,
    expected_revision: u64,
    request_id: String,
    command: Value,
}
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Started {
    schema: String,
    base_bytes: String,
    request_bytes: String,
}
#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum Outcome {
    Committed { reply: KernelReplyV2 },
    Refused { reason: String },
}
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Terminal {
    schema: String,
    request_bytes: String,
    base_bytes: String,
    checkpoint: String,
    outcome: Outcome,
}

fn parse<T: serde::de::DeserializeOwned>(raw: &str) -> CliResult<T> {
    let Unique(value) = serde_json::from_str::<Unique>(raw)
        .map_err(|_| "invalid or duplicate durable request JSON".to_string())?;
    if !value.is_object() {
        return Err("expected a named durable request record".into());
    }
    serde_json::from_value(value).map_err(|_| "invalid durable request fields".into())
}
fn wire<T: Serialize>(value: &T) -> CliResult<Vec<u8>> {
    let bytes = serde_json::to_vec(value).map_err(|e| e.to_string())?;
    if bytes.len() > ENVELOPE_BYTES {
        return Err("durable request packet exceeds limit".into());
    }
    Ok(bytes)
}
fn regular(path: &Path, limit: usize) -> CliResult<String> {
    let meta = fs::symlink_metadata(path).map_err(|e| e.to_string())?;
    if !meta.file_type().is_file() {
        return Err("durable request slot must be a regular non-symlink file".into());
    }
    read_limited_utf8(path, limit)
}
fn exists(path: &Path) -> CliResult<bool> {
    match fs::symlink_metadata(path) {
        Ok(_) => Ok(true),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e.to_string()),
    }
}
fn store(path: &Path) -> CliResult<PathBuf> {
    if !fs::symlink_metadata(path)
        .map_err(|e| e.to_string())?
        .file_type()
        .is_dir()
    {
        return Err("durable store must be a non-symlink directory".into());
    }
    path.canonicalize().map_err(|e| e.to_string())
}
fn is_uuid(s: &str) -> bool {
    Uuid::parse_str(s)
        .ok()
        .is_some_and(|x| !x.is_nil() && x.to_string() == s)
}
fn load_checkpoint(raw: &str) -> CliResult<KernelSessionV2> {
    if raw.is_empty() || raw.len() > CHECKPOINT_BYTES {
        return Err("checkpoint exceeds bounded durable profile".into());
    }
    let session = KernelSessionV2::import_checkpoint_json(format!("cold-{}", Uuid::new_v4()), raw)
        .map_err(|e| e.to_string())?;
    if session.document_graph().is_some() {
        return Err("authored document graph not supported in durable slot v1".into());
    }
    if session
        .export_checkpoint_json_legacy()
        .map_err(|e| e.to_string())?
        != raw
    {
        return Err("checkpoint does not canonically round-trip".into());
    }
    Ok(session)
}
fn read_base(store: &Path) -> CliResult<(String, Base, KernelSessionV2)> {
    let raw = regular(&store.join("base.json"), ENVELOPE_BYTES)?;
    let b: Base = parse(&raw)?;
    if b.schema != BASE
        || !is_uuid(&b.document_id)
        || !is_uuid(&b.incarnation)
        || b.document_id == b.incarnation
        || b.revision >= MAX_SAFE - 1
    {
        return Err("invalid durable base identity".into());
    }
    let session = load_checkpoint(&b.checkpoint)?;
    if session.revision() != b.revision || session.history_depths().1 != 0 {
        return Err("durable base revision or redo state differs".into());
    }
    Ok((raw, b, session))
}
fn request(raw: &str, b: &Base) -> CliResult<Request> {
    let r: Request = parse(raw)?;
    if r.schema != REQUEST
        || r.document_id != b.document_id
        || r.incarnation != b.incarnation
        || r.expected_revision != b.revision
        || !is_uuid(&r.request_id)
    {
        return Err("durable request identity or base revision mismatch".into());
    }
    request_edit(&r.command)?;
    Ok(r)
}
enum RequestEdit {
    Move(KernelCommandV2),
    Dependent(Vec<DependentDraftStepV1>),
}
fn request_edit(v: &Value) -> CliResult<RequestEdit> {
    if let Some(obj) = v.as_object() {
        if obj.get("type").and_then(Value::as_str) == Some("dependent_creation") {
            if obj.len() != 2 || !obj.contains_key("steps") {
                return Err("dependent command fields refused".into());
            }
            let steps: Vec<DependentDraftStepV1> = serde_json::from_value(v["steps"].clone())
                .map_err(|_| "invalid typed dependent steps")?;
            if !(2..=4).contains(&steps.len()) {
                return Err("dependent step budget".into());
            }
            return Ok(RequestEdit::Dependent(steps));
        }
    }
    let command: KernelCommandV2 =
        serde_json::from_value(v.clone()).map_err(|_| "invalid typed native command")?;
    if matches!(command, KernelCommandV2::Move { .. }) {
        Ok(RequestEdit::Move(command))
    } else {
        Err("durable slot supports only a body move or bounded dependent creation".into())
    }
}
fn execute_isolated(session: &mut KernelSessionV2, r: &Request) -> Result<KernelReplyV2, String> {
    match request_edit(&r.command)? {
        RequestEdit::Move(command) => session
            .execute_at(r.expected_revision, command)
            .map_err(|e| e.to_string()),
        RequestEdit::Dependent(steps) => {
            let output = session
                .preview_dependent_draft_at(
                    "isolated-native-request".into(),
                    r.expected_revision,
                    steps,
                )
                .map_err(|e| e.to_string())?;
            let KernelOutputV2::Preview { lease, .. } = output else {
                return Err("missing exact dependent preview".into());
            };
            session
                .execute_at(
                    r.expected_revision,
                    KernelCommandV2::CommitPreview { lease },
                )
                .map_err(|e| e.to_string())
        }
    }
}
fn init(args: &[String]) -> CliResult<Value> {
    if args.len() != 2 {
        return Err(
            "usage: tomo3d kernel request-store init <new store directory> <exact checkpoint>"
                .into(),
        );
    }
    let cp = regular(Path::new(&args[1]), CHECKPOINT_BYTES)?;
    let session = load_checkpoint(&cp)?;
    if session.history_depths().1 != 0 || session.revision() >= MAX_SAFE - 1 {
        return Err("redo or revision is outside durable profile".into());
    }
    let b = Base {
        schema: BASE.into(),
        document_id: Uuid::new_v4().to_string(),
        incarnation: Uuid::new_v4().to_string(),
        revision: session.revision(),
        checkpoint: cp,
    };
    let path = Path::new(&args[0]);
    fs::create_dir(path)
        .map_err(|e| format!("cannot exclusively initialize durable store: {e}"))?;
    let path = store(path)?;
    publish_new(&path.join("base.json"), &wire(&b)?)?;
    Ok(
        json!({"schema":BASE,"status":"initialized","document_id":b.document_id,"incarnation":b.incarnation,"revision":b.revision,
        "scope":"isolated_native_slot","power_loss_certified":false}),
    )
}
fn unknown(reason: &str) -> Value {
    json!({"schema":TERMINAL,"status":"unknown","reason":reason,"retry_allowed":false})
}
fn conflict() -> Value {
    json!({"schema":TERMINAL,"status":"conflict","reason":"slot already reserved for different request bytes","retry_allowed":false})
}

/// Cold verification is read-only with respect to the store/project. An
/// already present terminal is checked against an independently restored,
/// disposable in-memory kernel. An unknown slot is never reconstructed or
/// published. The exact Move outcome is also compared to the pure transform.
fn verify_terminal(
    base: &Base,
    original: &KernelSessionV2,
    r: &Request,
    t: &Terminal,
) -> CliResult<()> {
    if t.schema != TERMINAL {
        return Err("unexpected terminal schema".into());
    }
    let cold = load_checkpoint(&t.checkpoint)?;
    // Check the complete canonical journal/allocations, not merely current
    // body equality or history indices. This deterministic computation is
    // confined to an unregistered disposable kernel, with no store access or
    // external effects; it is never attempted for a missing terminal.
    let mut expected = load_checkpoint(&base.checkpoint)?;
    let expected_reply = execute_isolated(&mut expected, r);
    let expected_checkpoint = expected
        .export_checkpoint_json_legacy()
        .map_err(|e| e.to_string())?;
    if expected_checkpoint != t.checkpoint {
        return Err("terminal differs from independently reconstructed canonical journal".into());
    }
    match (&t.outcome, expected_reply) {
        (Outcome::Committed { reply }, Ok(witness))
            if serde_json::to_value(reply).map_err(|e| e.to_string())?
                == serde_json::to_value(&witness).map_err(|e| e.to_string())? => {}
        (Outcome::Refused { reason }, Ok(witness))
            if witness.revision == base.revision && reason == "command made no edit" => {}
        (Outcome::Refused { reason }, Err(witness)) if *reason == witness => {}
        _ => return Err("terminal outcome differs from independently reconstructed result".into()),
    }
    match &t.outcome {
        Outcome::Refused { reason } => {
            if reason.trim().is_empty() || reason.len() > 4096 || t.checkpoint != base.checkpoint {
                return Err("refusal checkpoint differs from base".into());
            }
        }
        Outcome::Committed { reply } => {
            let KernelOutputV2::Edited { change } = &reply.output else {
                return Err("missing native edited receipt".into());
            };
            if reply.base_revision != base.revision
                || reply.revision != base.revision + 1
                || cold.revision() != reply.revision
                || cold.history_depths() != (original.history_depths().0 + 1, 0)
                || !change.removed.is_empty()
                || change.document_changed
                || !change.document_upserted.is_empty()
                || !change.document_removed.is_empty()
            {
                return Err("terminal is not exactly one native edit".into());
            }
            let prev: Value = serde_json::from_str(&base.checkpoint).map_err(|e| e.to_string())?;
            let next: Value = serde_json::from_str(&t.checkpoint).map_err(|e| e.to_string())?;
            match request_edit(&r.command)? {
                RequestEdit::Move(KernelCommandV2::Move {
                    body,
                    world_displacement,
                }) => {
                    let id = EntityIdV2::from(&body);
                    let before = original.body(&id).map_err(|e| e.to_string())?;
                    let expected = transform::move_body(before, world_displacement, TOL)
                        .map_err(|e| e.to_string())?;
                    if expected.body == *before
                        || change.upserted != [id.clone()]
                        || change.topology != expected.evolution
                        || cold.entities().count() != original.entities().count()
                    {
                        return Err("terminal move receipt differs".into());
                    }
                    for (entity_id, old) in original.entities() {
                        if *entity_id == id {
                            if cold.body(&id).map_err(|e| e.to_string())? != &expected.body {
                                return Err("moved entity differs".into());
                            }
                        } else if cold.entity(entity_id) != Some(old) {
                            return Err("protected entity changed".into());
                        }
                    }
                    for field in ["allocated", "allocated_topology"] {
                        if prev[field] != next[field] {
                            return Err("move changed lifetime allocation".into());
                        }
                    }
                }
                RequestEdit::Dependent(steps) => {
                    // Re-derive only an isolated read-only draft, not a
                    // public replay or repeated commit. The native journal
                    // decoder validates the final lifetime reservations.
                    let mut source = load_checkpoint(&base.checkpoint)?;
                    let KernelOutputV2::Preview {
                        lease,
                        change: expected,
                    } = source
                        .preview_dependent_draft_at("terminal-verify".into(), base.revision, steps)
                        .map_err(|e| e.to_string())?
                    else {
                        return Err("dependent preview absent".into());
                    };
                    if &expected != change
                        || cold.entities().count()
                            != original.entities().count() + change.upserted.len()
                    {
                        return Err("dependent receipt differs".into());
                    }
                    for (id, old) in original.entities() {
                        if cold.entity(id) != Some(old) {
                            return Err("protected entity changed".into());
                        }
                    }
                    let preview = source
                        .preview_entities(&lease, &change.upserted)
                        .map_err(|e| e.to_string())?;
                    for (id, entity) in change.upserted.iter().zip(preview) {
                        if cold.entity(id) != Some(entity) {
                            return Err("terminal differs from exact dependent draft".into());
                        }
                    }
                    if source.export_checkpoint_json_legacy().map_err(|e| e.to_string())?
                        != base.checkpoint
                    {
                        return Err("verification draft modified base".into());
                    }
                }
                _ => return Err("unsupported terminal command".into()),
            }
            let old_edits = prev["edits"].as_array().ok_or("missing old history")?;
            let new_edits = next["edits"].as_array().ok_or("missing new history")?;
            let old_snapshots = prev["snapshots"]
                .as_array()
                .ok_or("missing old snapshots")?;
            let new_snapshots = next["snapshots"]
                .as_array()
                .ok_or("missing new snapshots")?;
            if new_edits.len() != old_edits.len() + 1
                || !new_edits.starts_with(old_edits)
                || !new_snapshots.starts_with(old_snapshots)
            {
                return Err("prior history changed".into());
            }
            // Validate the single appended journal entry against raw before/
            // after by restoring it in an isolated cold session only (no
            // executing the original request, no external side effects).
            let mut check = cold;
            check
                .execute(KernelCommandV2::Undo {})
                .map_err(|e| e.to_string())?;
            if check.entities().ne(original.entities()) {
                return Err("terminal undo does not restore all source records".into());
            }
        }
    }
    Ok(())
}
fn result(t: &Terminal) -> Value {
    match &t.outcome {
        Outcome::Committed { reply } => {
            json!({"schema":TERMINAL,"status":"committed","reply":reply,"retry_allowed":false,"checkpoint_in_terminal":true,"power_loss_certified":false})
        }
        Outcome::Refused { reason } => {
            json!({"schema":TERMINAL,"status":"refused","reason":reason,"retry_allowed":false,"power_loss_certified":false})
        }
    }
}
/// None means no marker and no terminal in the trusted immutable store.
/// Presence of either without coherent counterpart freezes the slot.
fn inspect(
    path: &Path,
    base_raw: &str,
    b: &Base,
    s: &KernelSessionV2,
    raw: &str,
    r: &Request,
) -> CliResult<Option<Value>> {
    let marker = path.join("started.json");
    let term = path.join("terminal.json");
    if !exists(&marker)? {
        return Ok(if exists(&term)? {
            Some(unknown("terminal without original marker"))
        } else {
            None
        });
    }
    let m = regular(&marker, ENVELOPE_BYTES).and_then(|x| parse::<Started>(&x));
    let Ok(m) = m else {
        return Ok(Some(unknown("malformed marker")));
    };
    if m.schema != STARTED || m.base_bytes != base_raw {
        return Ok(Some(unknown("marker and base do not agree")));
    }
    if m.request_bytes != raw {
        return Ok(Some(conflict()));
    }
    if !exists(&term)? {
        return Ok(Some(unknown("started without terminal; never replay")));
    }
    let t = regular(&term, ENVELOPE_BYTES).and_then(|x| parse::<Terminal>(&x));
    let Ok(t) = t else {
        return Ok(Some(unknown("malformed terminal")));
    };
    if t.base_bytes != base_raw || t.request_bytes != raw || verify_terminal(b, s, r, &t).is_err() {
        return Ok(Some(unknown("terminal failed cold binding verification")));
    }
    Ok(Some(result(&t)))
}
fn query(args: &[String], write: bool) -> CliResult<Value> {
    if args.len() != 2 {
        return Err("usage: tomo3d kernel request-store apply|status <store directory> <exact request JSON>".into());
    }
    let path = store(Path::new(&args[0]))?;
    let Ok((base_raw, b, mut session)) = read_base(&path) else {
        return Ok(unknown("base unavailable or invalid"));
    };
    let raw = regular(Path::new(&args[1]), REQUEST_BYTES)?;
    let r = request(&raw, &b)?;
    if let Some(existing) = inspect(&path, &base_raw, &b, &session, &raw, &r)? {
        return Ok(existing);
    }
    if !write {
        return Ok(
            json!({"schema":TERMINAL,"status":"not_started","scope":"trusted_immutable_store","retry_allowed":true}),
        );
    }
    let started = Started {
        schema: STARTED.into(),
        base_bytes: base_raw.clone(),
        request_bytes: raw.clone(),
    };
    // Race winner is the only process allowed to execute. A loser returns
    // observed status; absence after publication uncertainty is UNKNOWN.
    if publish_new(&path.join("started.json"), &wire(&started)?).is_err() {
        return Ok(inspect(&path, &base_raw, &b, &session, &raw, &r)?
            .unwrap_or_else(|| unknown("marker publication uncertain")));
    }
    let output = execute_isolated(&mut session, &r);
    let (checkpoint, outcome) = match output {
        Ok(reply) if reply.revision == b.revision + 1 => (
            session
                .export_checkpoint_json_legacy()
                .map_err(|e| e.to_string())?,
            Outcome::Committed { reply },
        ),
        Ok(_) => {
            if session
                .export_checkpoint_json_legacy()
                .map_err(|e| e.to_string())?
                != b.checkpoint
            {
                return Ok(unknown("non-edit changed checkpoint"));
            }
            (
                b.checkpoint.clone(),
                Outcome::Refused {
                    reason: "command made no edit".into(),
                },
            )
        }
        Err(e) => {
            if session
                .export_checkpoint_json_legacy()
                .map_err(|e| e.to_string())?
                != b.checkpoint
            {
                return Ok(unknown("refused command changed checkpoint"));
            }
            (
                b.checkpoint.clone(),
                Outcome::Refused {
                    reason: e.to_string(),
                },
            )
        }
    };
    // Recover source independently; never promote a partial terminal.
    let original = load_checkpoint(&b.checkpoint)?;
    let t = Terminal {
        schema: TERMINAL.into(),
        request_bytes: raw,
        base_bytes: base_raw,
        checkpoint,
        outcome,
    };
    if verify_terminal(&b, &original, &r, &t).is_err() {
        return Ok(unknown("terminal candidate failed cold validation"));
    }
    if publish_new(&path.join("terminal.json"), &wire(&t)?).is_err() {
        return Ok(unknown("terminal publication uncertain"));
    }
    Ok(result(&t))
}
pub(crate) fn run(args: &[String]) -> CliResult<Value> {
    let (sub, args) = args
        .split_first()
        .ok_or("usage: tomo3d kernel request-store init|apply|status ...")?;
    match sub.as_str() {
        "init" => init(args),
        "apply" => query(args, true),
        "status" => query(args, false),
        _ => Err("unknown durable request-store operation".into()),
    }
}
