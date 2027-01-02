//! Atomic file-oriented native append series. Each source is staged and committed
//! to a private in-memory target. Only the final, strict cold-checked compact
//! archive is published; every successful source remains a separate Undo edit.
use crate::checkpoint_carrier::CheckpointCarrier;
use super::{
    ToolArgs,
    append_document_cli::{digest, pinned},
};
use crate::{
    exact_io::{MAX_NATIVE_CHECKPOINT_BYTES, publish_new, read_limited_bytes},
    scene::CliResult,
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
};
use tomo_nurbs::brep::v2::{
    command::{KernelCommandV2, KernelOutputV2},
    session::KernelSessionV2,
    session_document::{DocumentGraphV2, DocumentIdV2},
};

const USAGE: &str = "kernel append-document-batch <target> --manifest <batch.json> --expect-revision N --expect-target-sha256 HEX --checkpoint-out NEW.json";
const MANIFEST_SCHEMA: &str = "tomo.cli.document-append-batch/1";
const MAX_MANIFEST_BYTES: usize = 4 * 1024 * 1024;

/// Ordered manifest. Relative source paths are interpreted beside the manifest,
/// never relative to the process's current working directory.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct BatchManifest {
    schema: String,
    sources: Vec<AppendSource>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AppendSource {
    path: PathBuf,
    sha256: String,
    #[serde(default)]
    reuse_definitions: Vec<DocumentIdV2>,
}

fn count_rows(graph: &DocumentGraphV2) -> Value {
    json!({
        "objects": graph.objects.len(),
        "definitions": graph.definitions.len(),
        "instances": graph.instances.len(),
        "groups": graph.groups.len(),
    })
}

fn append_one(target: &mut KernelSessionV2, parent: &Path, row: AppendSource) -> CliResult<Value> {
    if row.path.as_os_str().is_empty() {
        return Err("source checkpoint path is empty".into());
    }
    let mut reuse = BTreeSet::new();
    for id in row.reuse_definitions {
        if id.0.is_empty() || !reuse.insert(id) {
            return Err("invalid or duplicate reused definition UUID".into());
        }
    }
    let (source, source_sha, _, _) = pinned(&parent.join(row.path), &row.sha256, "source")?;
    let base_revision = target.revision();
    let old_depth = target.history_depths().0;
    let preview = target
        .preview_append_document_reusing_definitions_at(
            "cli-native-append-batch".into(),
            base_revision,
            &source,
            &reuse,
        )
        .map_err(|error| error.to_string())?;
    let KernelOutputV2::Preview { lease, .. } = preview.output else {
        return Err("native append did not return a lease".into());
    };
    let reply = target
        .execute(KernelCommandV2::CommitPreview { lease })
        .map_err(|error| error.to_string())?;
    let (undo_depth, redo_depth) = target.history_depths();
    let graph = target
        .document_graph()
        .ok_or("native append missing committed graph")?;
    if reply.base_revision != base_revision
        || base_revision.checked_add(1) != Some(reply.revision)
        || reply.revision != target.revision()
        || undo_depth != old_depth + 1
        || redo_depth != 0
    {
        return Err("native batch append did not produce one committed Undo edit".into());
    }
    Ok(json!({
        "base_revision": base_revision,
        "revision": reply.revision,
        "source_revision": source.revision(),
        "source_sha256": source_sha,
        "reused_definitions": reuse,
        "undo_depth": undo_depth,
        "redo_depth": redo_depth,
        "document": count_rows(graph),
    }))
}

pub(crate) fn run(args: &[String]) -> CliResult<Value> {
    let a = ToolArgs::new(
        args,
        &[
            "--manifest",
            "--expect-revision",
            "--expect-target-sha256",
            "--checkpoint-out",
        ],
        &[],
        USAGE,
    )?;
    let expected: u64 = a
        .required("--expect-revision")?
        .parse()
        .map_err(|_| "invalid expected revision")?;
    let out = Path::new(a.required("--checkpoint-out")?);
    let manifest_path = Path::new(a.required("--manifest")?);
    let manifest: BatchManifest =
        serde_json::from_slice(&read_limited_bytes(manifest_path, MAX_MANIFEST_BYTES)?)
            .map_err(|error| format!("invalid append batch manifest: {error}"))?;
    if manifest.schema != MANIFEST_SCHEMA || manifest.sources.is_empty() {
        return Err(format!(
            "append manifest requires schema {MANIFEST_SCHEMA} and at least one source"
        ));
    }
    let (mut target, target_sha, _, target_carrier) =
        pinned(a.path, a.required("--expect-target-sha256")?, "target")?;
    if expected != target.revision() {
        return Err(format!(
            "stale target revision: expected {expected}, actual {}",
            target.revision()
        ));
    }
    let parent = manifest_path.parent().unwrap_or_else(|| Path::new("."));
    let batches = manifest
        .sources
        .into_iter()
        .enumerate()
        .map(|(i, source)| {
            append_one(&mut target, parent, source)
                .map_err(|error| format!("append batch {}: {error}", i + 1))
        })
        .collect::<CliResult<Vec<_>>>()?;

    // Encode exactly once. The strict importer replays and validates the
    // retained history. Compare its complete live graph, IFC bindings, and
    // native entities with the session that actually executed the appends.
    let encoder = match target_carrier {
        CheckpointCarrier::Derived => CheckpointCarrier::Derived,
        _ => CheckpointCarrier::Compact,
    };
    let archive = encoder.export(&target)?;
    if archive.len() > MAX_NATIVE_CHECKPOINT_BYTES {
        return Err("native append checkpoint byte budget exceeded".into());
    }
    let cold = KernelSessionV2::import_checkpoint_json("batch-append-cold", &archive)
        .map_err(|error| error.to_string())?;
    if cold.revision() != target.revision()
        || cold.history_depths() != target.history_depths()
        || cold.document_graph() != target.document_graph()
        || cold.ifc_assignments() != target.ifc_assignments()
        || !cold.entities().eq(target.entities())
    {
        return Err("native batch append cold checkpoint proof failed".into());
    }
    let graph = cold
        .document_graph()
        .ok_or("native append missing cold document graph")?;
    let (undo_depth, redo_depth) = cold.history_depths();
    let receipt = json!({
        "ok": true,
        "schema": "tomo.cli.document-append-batch-receipt/1",
        "command": "kernel append-document-batch",
        "base_revision": expected,
        "revision": cold.revision(),
        "target_sha256": target_sha,
        "checkpoint_sha256": digest(archive.as_bytes()),
        "checkpoint_bytes": archive.len(),
        "checkpoint_out": out,
        "undo_depth": undo_depth,
        "redo_depth": redo_depth,
        "document": count_rows(graph),
        "batches": batches,
    });
    drop(cold);
    drop(target);
    publish_new(out, archive.as_bytes())?;
    Ok(receipt)
}
