//! Read-only, carrier-independent current native document projection.
//! Optional prior input attests only the decoded forward history prefix.
use super::ToolArgs;
use crate::{
    arch_paths::{publication_message, publish_new_file_with},
    exact_io::{MAX_NATIVE_CHECKPOINT_BYTES, read_limited_bytes},
    scene::CliResult,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{io, path::Path};
use tomo_nurbs::brep::v2::{
    command::{EntityIdV2, KernelEntityV2},
    session::{ForwardHistoryPrefixV1, KernelSessionV2},
    session_document::DocumentGraphV2,
};

const USAGE: &str = "kernel checkpoint-context <checkpoint> --expect-revision N --expect-sha256 HEX [--prior-checkpoint OLD --expect-prior-sha256 HEX --expect-added-edits N] [--out NEW.json]";
const SCHEMA: &str = "tomo.native-checkpoint-context/1";

#[derive(Deserialize)]
struct CheckpointHeader {
    schema: String,
}

#[derive(Serialize)]
struct ActiveEntity<'a> {
    entity_id: &'a EntityIdV2,
    entity: &'a KernelEntityV2,
}

#[derive(Serialize)]
struct HistoryTransition {
    prior_checkpoint_sha256: String,
    prior_checkpoint_schema: String,
    #[serde(flatten)]
    proof: ForwardHistoryPrefixV1,
}

#[derive(Serialize)]
struct Context<'a> {
    schema: &'static str,
    ok: bool,
    checkpoint_sha256: &'a str,
    checkpoint_schema: &'a str,
    revision: u64,
    undo_depth: usize,
    redo_depth: usize,
    geometry_units: &'static str,
    document_graph: Option<&'a DocumentGraphV2>,
    active_entities: Vec<ActiveEntity<'a>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    history_transition: Option<HistoryTransition>,
}

pub(crate) fn run(args: &[String]) -> CliResult<Value> {
    let args = ToolArgs::new(
        args,
        &[
            "--expect-revision",
            "--expect-sha256",
            "--out",
            "--prior-checkpoint",
            "--expect-prior-sha256",
            "--expect-added-edits",
        ],
        &[],
        USAGE,
    )?;
    let expected_revision = args
        .required("--expect-revision")?
        .parse::<u64>()
        .map_err(|_| "invalid expected checkpoint revision")?;
    let (session, pin, schema) = load_context(args.path, args.required("--expect-sha256")?)?;
    if session.revision() != expected_revision {
        return Err(format!(
            "stale kernel revision: expected {expected_revision}, actual {}",
            session.revision()
        ));
    }

    let history_transition =
        match (
            args.values.get("--prior-checkpoint"),
            args.values.get("--expect-prior-sha256"),
            args.values.get("--expect-added-edits"),
        ) {
            (None, None, None) => None,
            (Some(prior_path), Some(prior_pin), Some(edits)) => {
                let expected = edits
                    .parse::<usize>()
                    .map_err(|_| "invalid expected added edit count")?;
                let (prior, pin, schema) = load_context(Path::new(prior_path), prior_pin)?;
                let proof = session
                    .verify_forward_history_prefix(&prior, expected)
                    .map_err(|e| e.to_string())?;
                Some(HistoryTransition {
                    prior_checkpoint_sha256: pin,
                    prior_checkpoint_schema: schema,
                    proof,
                })
            }
            _ => return Err(
                "prior checkpoint, prior SHA256 and expected added edits must be supplied together"
                    .into(),
            ),
        };

    let (undo_depth, redo_depth) = session.history_depths();
    let projection = Context {
        schema: SCHEMA,
        ok: true,
        checkpoint_sha256: &pin,
        checkpoint_schema: &schema,
        revision: expected_revision,
        undo_depth,
        redo_depth,
        geometry_units: "m",
        document_graph: session.document_graph(),
        active_entities: session
            .entities()
            .map(|(entity_id, entity)| ActiveEntity { entity_id, entity })
            .collect(),
        history_transition,
    };

    // Large current graphs can stream directly to a new host-owned evidence
    // file without building a second JSON tree or exporting any history.
    if let Some(output) = args.values.get("--out") {
        let path = Path::new(output);
        publish_new_file_with(path, |fd| {
            serde_json::to_writer(fd, &projection).map_err(io::Error::other)
        })
        .map_err(publication_message)?;
        let mut receipt = json!({
            "schema": "tomo.native-checkpoint-context-file/1",
            "ok": true,
            "checkpoint_sha256": pin,
            "checkpoint_schema": schema,
            "revision": expected_revision,
            "projection_out": path,
        });
        if let Some(proof) = &projection.history_transition {
            receipt["history_transition"] =
                serde_json::to_value(proof).map_err(|e| e.to_string())?;
        }
        return Ok(receipt);
    }

    serde_json::to_value(&projection).map_err(|e| e.to_string())
}

fn load_context(path: &Path, expected_pin: &str) -> CliResult<(KernelSessionV2, String, String)> {
    let raw = read_limited_bytes(path, MAX_NATIVE_CHECKPOINT_BYTES)?;
    let pin = Sha256::digest(&raw)
        .iter()
        .map(|v| format!("{v:02x}"))
        .collect::<String>();
    if pin != expected_pin {
        return Err("checkpoint context SHA256 mismatch".into());
    }
    // The native reader is authoritative for the entire archive. On a
    // canonical successful import its validated schema is exactly the first
    // named field; a second full JSON scan would only rediscover that field.
    // On failure, replay the old header check first so malformed or duplicate
    // fields retain their original diagnostic preference. Unusual key order,
    // escaped schema names, and unknown versions continue through the old path.
    if let Some(schema) = canonical_checkpoint_schema(&raw) {
        if let Ok(src) = std::str::from_utf8(&raw) {
            return match KernelSessionV2::import_checkpoint_json("cli-checkpoint-context", src) {
                Ok(session) => Ok((session, pin, schema.into())),
                Err(error) => {
                    let _: CheckpointHeader = serde_json::from_slice(&raw)
                        .map_err(|e| format!("invalid checkpoint header: {e}"))?;
                    Err(format!("invalid kernel checkpoint: {error}"))
                }
            };
        }
    }
    let CheckpointHeader { schema } =
        serde_json::from_slice(&raw).map_err(|e| format!("invalid checkpoint header: {e}"))?;
    let session = KernelSessionV2::import_checkpoint_json(
        "cli-checkpoint-context",
        std::str::from_utf8(&raw).map_err(|e| e.to_string())?,
    )
    .map_err(|e| format!("invalid kernel checkpoint: {e}"))?;
    Ok((session, pin, schema))
}


// Recognition only; this does not establish the archive's validity.
fn canonical_checkpoint_schema(raw: &[u8]) -> Option<&'static str> {
    match raw.strip_prefix(br#"{"schema":"tomo.session-history/"#)? {
        [b'1', b'"', ..] => Some("tomo.session-history/1"),
        [b'2', b'"', ..] => Some("tomo.session-history/2"),
        [b'3', b'"', ..] => Some("tomo.session-history/3"),
        [b'4', b'"', ..] => Some("tomo.session-history/4"),
        [b'5', b'"', ..] => Some("tomo.session-history/5"),
        [b'6', b'"', ..] => Some("tomo.session-history/6"),
        [b'7', b'"', ..] => Some("tomo.session-history/7"),
        _ => None,
    }
}
