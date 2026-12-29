//! Read-only, carrier-independent current native document projection.
//! This is not a checkpoint encoder or a historical lineage attestation.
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
    session::KernelSessionV2,
    session_document::DocumentGraphV2,
};

const USAGE: &str = "kernel checkpoint-context <checkpoint> --expect-revision N --expect-sha256 HEX [--out NEW.json]";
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
}

pub(crate) fn run(args: &[String]) -> CliResult<Value> {
    let args = ToolArgs::new(
        args,
        &["--expect-revision", "--expect-sha256", "--out"],
        &[],
        USAGE,
    )?;
    let expected_revision = args
        .required("--expect-revision")?
        .parse::<u64>()
        .map_err(|_| "invalid expected checkpoint revision")?;
    let raw = read_limited_bytes(args.path, MAX_NATIVE_CHECKPOINT_BYTES)?;
    let pin = Sha256::digest(&raw)
        .iter()
        .map(|v| format!("{v:02x}"))
        .collect::<String>();
    if pin != args.required("--expect-sha256")? {
        return Err("checkpoint context SHA256 mismatch".into());
    }
    let CheckpointHeader { schema } =
        serde_json::from_slice(&raw).map_err(|e| format!("invalid checkpoint header: {e}"))?;
    let session = KernelSessionV2::import_checkpoint_json(
        "cli-checkpoint-context",
        std::str::from_utf8(&raw).map_err(|e| e.to_string())?,
    )
    .map_err(|e| format!("invalid kernel checkpoint: {e}"))?;
    drop(raw);
    if session.revision() != expected_revision {
        return Err(format!(
            "stale kernel revision: expected {expected_revision}, actual {}",
            session.revision()
        ));
    }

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
    };

    // Large current graphs can stream directly to a new host-owned evidence
    // file without building a second JSON tree or exporting any history.
    if let Some(output) = args.values.get("--out") {
        let path = Path::new(output);
        publish_new_file_with(path, |fd| {
            serde_json::to_writer(fd, &projection).map_err(io::Error::other)
        })
        .map_err(publication_message)?;
        return Ok(json!({
            "schema": "tomo.native-checkpoint-context-file/1",
            "ok": true,
            "checkpoint_sha256": pin,
            "checkpoint_schema": schema,
            "revision": expected_revision,
            "projection_out": path,
        }));
    }

    serde_json::to_value(&projection).map_err(|e| e.to_string())
}
