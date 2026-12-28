//! Trusted, file-oriented native progressive document append. The caller owns
//! authorization; the command neither rekeys nor rewrites either input.
use super::ToolArgs;
use crate::checkpoint_carrier::CheckpointCarrier;
use crate::{
    exact_io::{publish_new, read_limited_bytes, MAX_NATIVE_CHECKPOINT_BYTES},
    scene::CliResult,
};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{collections::BTreeSet, path::Path};
use tomo_nurbs::brep::v2::session_document::DocumentIdV2;
use tomo_nurbs::brep::v2::{command::KernelOutputV2, session::KernelSessionV2};

const USAGE:&str="kernel append-document <target.checkpoint.json> --source <stage.checkpoint.json> --expect-revision N --expect-target-sha256 HEX --expect-source-sha256 HEX --checkpoint-out NEW.json [--reuse-definitions UUID[,UUID]] [--checkpoint-schema legacy|compact]";
fn digest(b: &[u8]) -> String {
    Sha256::digest(b)
        .iter()
        .map(|v| format!("{v:02x}"))
        .collect::<String>()
}
fn pinned(path: &Path, expected: &str, label: &str) -> CliResult<(KernelSessionV2, String)> {
    let bytes = read_limited_bytes(path, MAX_NATIVE_CHECKPOINT_BYTES)?;
    let sha = digest(&bytes);
    if sha != expected {
        return Err(format!("{label} checkpoint SHA256 mismatch").into());
    }
    let text = std::str::from_utf8(&bytes).map_err(|e| e.to_string())?;
    let session =
        KernelSessionV2::import_checkpoint_json(label, text).map_err(|e| e.to_string())?;
    Ok((session, sha))
}
pub(crate) fn run(args: &[String]) -> CliResult<Value> {
    let a = ToolArgs::new(
        args,
        &[
            "--source",
            "--expect-revision",
            "--expect-target-sha256",
            "--expect-source-sha256",
            "--checkpoint-out",
            "--reuse-definitions",
            "--checkpoint-schema",
        ],
        &[],
        USAGE,
    )?;
    let carrier = CheckpointCarrier::parse(a.get("--checkpoint-schema", "legacy"))?;
    let expected: u64 = a
        .required("--expect-revision")?
        .parse()
        .map_err(|_| "invalid expected revision")?;
    let out = Path::new(a.required("--checkpoint-out")?);
    let (mut target, target_sha) = pinned(a.path, a.required("--expect-target-sha256")?, "target")?;
    let (source, source_sha) = pinned(
        Path::new(a.required("--source")?),
        a.required("--expect-source-sha256")?,
        "source",
    )?;
    let source_revision = source.revision();
    let old_depth = target.history_depths();
    let mut reuse = BTreeSet::new();
    if let Some(ids) = a.values.get("--reuse-definitions") {
        for id in ids.split(',') {
            if id.is_empty() || !reuse.insert(DocumentIdV2(id.into())) {
                return Err("invalid or duplicate reused definition UUID".into());
            }
        }
    }
    let preview = target
        .preview_append_document_reusing_definitions_at(
            "cli-native-append".into(),
            expected,
            &source,
            &reuse,
        )
        .map_err(|e| e.to_string())?;
    let KernelOutputV2::Preview { lease, .. } = preview.output else {
        return Err("native append did not return a lease".into());
    };
    let candidate = target
        .preview_document_graph(&lease)
        .map_err(|e| e.to_string())?
        .ok_or("native append missing candidate graph")?
        .clone();
    let mut output_sha = String::new();
    let reply = target
        .commit_preview_with_carrier_checkpoint_at(expected, &lease, carrier.is_compact(), |archive, reply| -> CliResult<()> {
            if archive.len() > MAX_NATIVE_CHECKPOINT_BYTES {
                return Err("native append checkpoint byte budget exceeded".into());
            }
            let cold = KernelSessionV2::import_checkpoint_json("append-cold", archive)
                .map_err(|e| e.to_string())?;
            if cold.revision() != reply.revision
                || cold.history_depths() != (old_depth.0 + 1, 0)
                || cold.document_graph() != Some(&candidate)
                || carrier.export(&cold)? != archive
            {
                return Err("native append cold checkpoint proof failed".into());
            }
            output_sha = digest(archive.as_bytes());
            publish_new(out, archive.as_bytes())?;
            Ok(())
        })
        .map_err(|e| e.to_string())??;
    Ok(
        json!({"ok":true,"schema":"tomo.cli.document-append-receipt/1","command":"kernel append-document",
      "base_revision":expected,"revision":reply.revision,"source_revision":source_revision,
      "target_sha256":target_sha,"source_sha256":source_sha,"checkpoint_sha256":output_sha,
      "checkpoint_out":out,"reused_definitions":reuse,"undo_depth":target.history_depths().0,"redo_depth":target.history_depths().1,
      "document":{"objects":candidate.objects.len(),"definitions":candidate.definitions.len(),"instances":candidate.instances.len(),"groups":candidate.groups.len()}}),
    )
}
